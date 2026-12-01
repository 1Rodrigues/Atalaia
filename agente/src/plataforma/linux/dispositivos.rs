//! Dispositivos, rede e sessão no Linux: pendrive e disco externo, USB novo, placa de rede nova
//! (celular por USB, Bluetooth, VPN, Wi-Fi), troca de rede, troca de usuário, sessão remota,
//! máquina virtual e sessão Wayland (sem leitura de janelas). Os mesmos eventos do Windows.
//!
//! O kernel avisa cada dispositivo que entra ou sai (uevents, por netlink): o agente acorda na
//! hora, confere o `/sys` e volta a dormir. Sem aviso, confere a cada 2 s (a troca de rede e de
//! usuário não gera uevent).

use super::sessoes::{sessoes, Sessao};
use crate::detectores::{Contexto, Detector, EmThread};
use crate::politica::classificar_rede;
use crate::protocolo::{ALERTA, AVISO, INFO};
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::time::Duration;

const NETLINK_KOBJECT_UEVENT: i32 = 15;

fn ler(caminho: impl AsRef<Path>) -> String {
    fs::read_to_string(caminho).map(|t| t.trim().to_string()).unwrap_or_default()
}

/// Avisos de dispositivos do kernel. Sem eles, a espera vira só o relógio.
struct Avisos(i32);

impl Drop for Avisos {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

impl Avisos {
    fn abrir() -> Option<Avisos> {
        unsafe {
            let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, NETLINK_KOBJECT_UEVENT);
            if fd < 0 {
                return None;
            }
            let avisos = Avisos(fd);
            let mut endereco: libc::sockaddr_nl = std::mem::zeroed();
            endereco.nl_family = libc::AF_NETLINK as u16;
            endereco.nl_groups = 1;
            if libc::bind(fd, &endereco as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_nl>() as u32) != 0 {
                return None;
            }
            Some(avisos)
        }
    }

    /// Espera um aviso por até `tempo`. Devolve se algum chegou (e esvazia a fila).
    fn esperar(&self, tempo: Duration) -> bool {
        let mut pfd = libc::pollfd { fd: self.0, events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut pfd, 1, tempo.as_millis() as i32) } <= 0 {
            return false;
        }
        let mut buffer = [0u8; 8192];
        while unsafe { libc::recv(self.0, buffer.as_mut_ptr() as *mut libc::c_void, buffer.len(), libc::MSG_DONTWAIT) } > 0 {}
        true
    }
}

// ------------------------------------------------------------------ o que há na máquina

/// Discos removíveis ou ligados por USB: nome (sdb) -> (classe, rótulo).
fn armazenamento() -> BTreeMap<String, (&'static str, String)> {
    let mut saida = BTreeMap::new();
    for item in fs::read_dir("/sys/block").into_iter().flatten().flatten() {
        let nome = item.file_name().to_string_lossy().into_owned();
        if nome.starts_with("loop") || nome.starts_with("ram") || nome.starts_with("zram") || nome.starts_with("dm-") {
            continue;
        }
        let base = item.path();
        if ler(base.join("size")).parse::<u64>().unwrap_or(0) == 0 {
            continue;                                    // leitor de cartão vazio
        }
        let caminho = fs::canonicalize(&base).map(|c| c.display().to_string()).unwrap_or_default();
        let removivel = ler(base.join("removable")) == "1";
        let por_usb = caminho.contains("/usb");
        let classe = if nome.starts_with("mmcblk") {
            "cartão de memória"
        } else if por_usb && removivel {
            "pendrive"
        } else if por_usb {
            "disco externo USB"
        } else if removivel {
            "mídia removível"
        } else {
            continue;
        };
        let rotulo = format!("{} {}", ler(base.join("device/vendor")), ler(base.join("device/model"))).trim().to_string();
        saida.insert(nome, (classe, rotulo));
    }
    saida
}

/// Dispositivos USB (sem os hubs): identificador -> descrição.
fn dispositivos_usb() -> BTreeMap<String, String> {
    let mut saida = BTreeMap::new();
    for item in fs::read_dir("/sys/bus/usb/devices").into_iter().flatten().flatten() {
        let base = item.path();
        let vendedor = ler(base.join("idVendor"));
        if vendedor.is_empty() || ler(base.join("bDeviceClass")) == "09" {
            continue;
        }
        let descricao = format!("{} {}", ler(base.join("manufacturer")), ler(base.join("product"))).trim().to_string();
        let id = format!("{vendedor}:{}@{}", ler(base.join("idProduct")), item.file_name().to_string_lossy());
        saida.insert(id, descricao);
    }
    saida
}

#[derive(Clone, PartialEq)]
struct Placa {
    nome: String,
    descricao: String,
    ativa: bool,
    tem_ipv4: bool,
    tipo: u32,
    roteador: Option<String>,
}

/// Rotas padrão: placa -> roteador.
fn roteadores() -> HashMap<String, String> {
    let rotas = fs::read_to_string("/proc/net/route").unwrap_or_default();
    rotas.lines().skip(1).filter_map(|l| {
        let c: Vec<&str> = l.split_whitespace().collect();
        (c.len() > 2 && c[1] == "00000000").then(|| {
            let ip = u32::from_str_radix(c[2], 16).unwrap_or(0);
            (c[0].to_string(), std::net::Ipv4Addr::from(u32::from_be(ip)).to_string())
        })
    }).collect()
}

fn com_ipv4() -> Vec<String> {
    super::enderecos_por_placa()
}

fn placas() -> BTreeMap<String, Placa> {
    let rotas = roteadores();
    let ipv4 = com_ipv4();
    let mut saida = BTreeMap::new();
    for item in fs::read_dir("/sys/class/net").into_iter().flatten().flatten() {
        let nome = item.file_name().to_string_lossy().into_owned();
        if nome == "lo" {
            continue;
        }
        let base = item.path();
        let driver = fs::read_link(base.join("device/driver")).ok()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        let sem_dispositivo = !base.join("device").exists();
        // Tipo no formato do Windows (IfType), para a mesma classificação.
        let arphrd = ler(base.join("type")).parse::<u32>().unwrap_or(1);
        let tipo = if base.join("wireless").exists() || base.join("phy80211").exists() {
            71
        } else if arphrd == 512 {
            23                                           // PPP
        } else if arphrd == 65534 || nome.starts_with("tun") || nome.starts_with("wg") || nome.starts_with("tailscale") {
            131                                          // túnel
        } else if sem_dispositivo || nome.starts_with("veth") || nome.starts_with("docker") || nome.starts_with("virbr") || nome.starts_with("br-") {
            53                                           // virtual
        } else if nome.starts_with("wwan") || driver.contains("qmi") || driver.contains("cdc_mbim") {
            243
        } else {
            6
        };
        // O driver diz o que é: rndis_host/cdc_ether/ipheth = celular ligado por USB. O cdc_ether
        // e o cdc_ncm também servem adaptadores de rede com fio e docks USB-C: aí o nome do
        // aparelho USB desempata.
        let descricao = match driver.as_str() {
            "rndis_host" | "rndis_wlan" => "Remote NDIS (celular por USB)".to_string(),
            "ipheth" => "Apple Mobile Device (iPhone por USB)".to_string(),
            "cdc_ether" | "cdc_ncm" => {
                let aparelho = base.join("device/..");
                let nome_usb = format!("{} {}", ler(aparelho.join("manufacturer")), ler(aparelho.join("product"))).trim().to_string();
                if adaptador_com_fio(&nome_usb) {
                    format!("{nome} ({driver}: {nome_usb})")
                } else {
                    "USB tethering (celular ou modem USB)".to_string()
                }
            }
            "bnep" => "Bluetooth".to_string(),
            "" => nome.clone(),
            outro => format!("{nome} ({outro})"),
        };
        let ativa = ler(base.join("operstate")) == "up" || (ler(base.join("operstate")) == "unknown" && ler(base.join("carrier")) == "1");
        saida.insert(nome.clone(), Placa { tem_ipv4: ipv4.contains(&nome), roteador: rotas.get(&nome).cloned(), nome, descricao, ativa, tipo });
    }
    saida
}

/// Adaptador USB de rede com fio ou dock (pelo nome do aparelho USB), e não um celular.
fn adaptador_com_fio(nome_usb: &str) -> bool {
    let texto = nome_usb.to_lowercase();
    let palavras: Vec<&str> = texto.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let celular = ["android", "iphone", "ipad", "phone", "pixel", "galaxy", "samsung", "xiaomi", "redmi", "motorola", "moto",
                   "oneplus", "huawei", "honor", "oppo", "vivo", "realme", "nokia", "rndis", "modem", "lte", "wwan"];
    if palavras.iter().any(|p| celular.contains(p)) {
        return false;
    }
    let com_fio = ["ethernet", "lan", "gbe", "gigabit", "dock", "r8152", "r8153", "rtl8153", "rtl8152", "ax88179", "ax88772"];
    palavras.iter().any(|p| com_fio.contains(p)) || texto.contains("10/100")
}

/// Hipervisor, pelo que o firmware conta ao sistema.
fn maquina_virtual() -> Option<String> {
    let texto = ["sys_vendor", "product_name", "bios_vendor", "board_vendor", "board_name"].iter()
        .map(|c| ler(format!("/sys/class/dmi/id/{c}"))).collect::<Vec<_>>().join(" ").to_lowercase();
    for (marca, rotulo) in [("vmware", "VMware"), ("virtualbox", "VirtualBox"), ("innotek", "VirtualBox"), ("qemu", "QEMU/KVM"),
                            ("kvm", "KVM"), ("xen", "Xen"), ("parallels", "Parallels"), ("virtual machine", "Hyper-V"),
                            ("bochs", "Bochs"), ("google compute", "Google Cloud"), ("amazon ec2", "Amazon EC2")] {
        if texto.contains(marca) {
            return Some(rotulo.to_string());
        }
    }
    // Sem DMI (alguns contêineres): o processador marca "hypervisor".
    fs::read_to_string("/proc/cpuinfo").ok().filter(|c| c.lines().any(|l| l.starts_with("flags") && l.contains(" hypervisor")))
        .map(|_| "hipervisor não identificado".to_string())
}

fn descrever(s: &Sessao) -> String {
    let remota = if s.remota { format!(", remota de {}", if s.maquina_remota.is_empty() { "outra máquina" } else { &s.maquina_remota }) } else { String::new() };
    format!("{} (sessão {}{remota})", s.usuario, s.id)
}

// ------------------------------------------------------------------ detector

pub fn detector() -> Box<dyn Detector> {
    EmThread::novo("dispositivos", |contexto: Contexto| {
        let e = &contexto.emissor;
        let quando = if contexto.retomada { "quando o agente voltou" } else { "no início" };

        // --- retrato inicial -------------------------------------------------------------
        if let Some(marca) = maquina_virtual() {
            e.emitir("maquina_virtual", AVISO, &format!("O sistema está rodando dentro de uma máquina virtual ({marca})"),
                     json!({"hipervisor": marca}));
        }
        let mut discos = armazenamento();
        for (nome, (classe, rotulo)) in &discos {
            e.emitir("armazenamento", AVISO, &format!("Armazenamento removível já conectado {quando}: {classe} {nome}: {rotulo}"),
                     json!({"unidade": nome, "classe": classe, "rotulo": rotulo, "no_inicio": true}));
        }
        let mut usb = dispositivos_usb();
        let mut redes = placas();
        for p in redes.values().filter(|p| p.ativa) {
            let (classe, rotulo) = classificar_rede(&p.descricao, &p.nome, p.tipo);
            if matches!(classe, "celular" | "bluetooth" | "vpn") {
                e.emitir("interface_rede", ALERTA, &format!("{rotulo} já ligada {quando}: {}", p.descricao),
                         json!({"classe": classe, "nome": p.nome, "descricao": p.descricao, "no_inicio": true}));
            }
        }
        let mut gente: BTreeMap<String, Sessao> = sessoes().into_iter().map(|s| (s.id.clone(), s)).collect();
        for s in gente.values().filter(|s| s.remota) {
            e.emitir("sessao_remota", ALERTA, &format!("Sessão remota aberta {quando}: {}", descrever(s)),
                     json!({"usuario": s.usuario, "sessao": s.id, "no_inicio": true}));
        }
        let usuarios: Vec<&str> = {
            let mut u: Vec<&str> = gente.values().map(|s| s.usuario.as_str()).collect();
            u.sort();
            u.dedup();
            u
        };
        if usuarios.len() > 1 {
            let nomes: Vec<String> = gente.values().map(descrever).collect();
            e.emitir("troca_usuario", AVISO, &format!("Mais de um usuário com sessão aberta {quando}: {}", nomes.join(", ")),
                     json!({"usuarios": nomes}));
        }
        let mut wayland_avisado = false;
        let mut sem_rede = !redes.values().any(|p| p.ativa && p.tem_ipv4);
        let avisos = Avisos::abrir();

        loop {
            // Sessão Wayland: o sistema não deixa ler janelas nem capturar a tela.
            if !wayland_avisado {
                if let Some(s) = super::sessoes::da_frente().filter(|s| s.tipo == "wayland") {
                    wayland_avisado = true;
                    e.emitir("sessao_wayland", AVISO,
                        &format!("Sessão gráfica Wayland ({}): título das janelas e captura de tela indisponíveis nesta máquina", s.usuario),
                        json!({"usuario": s.usuario, "sessao": s.id}));
                }
            }
            let acordou = match &avisos {
                Some(a) => a.esperar(Duration::from_secs(2)),
                None => {
                    std::thread::sleep(Duration::from_secs(2));
                    false
                }
            };
            if contexto.parando() {
                break;
            }
            if acordou {
                // O disco aparece no /sys um pouco depois do aviso do USB.
                std::thread::sleep(Duration::from_millis(400));
            }

            // --- armazenamento ---------------------------------------------------------------
            let atuais = armazenamento();
            for (nome, (classe, rotulo)) in &atuais {
                if !discos.contains_key(nome) {
                    let gravidade = if *classe == "pendrive" || *classe == "disco externo USB" { ALERTA } else { AVISO };
                    e.emitir("armazenamento", gravidade, &format!("Conectou {classe}: {nome} {rotulo}"),
                             json!({"unidade": nome, "classe": classe, "rotulo": rotulo}));
                }
            }
            for (nome, (classe, _)) in &discos {
                if !atuais.contains_key(nome) {
                    e.emitir("armazenamento_removido", INFO, &format!("Removeu {classe}: {nome}"), json!({"unidade": nome, "classe": classe}));
                }
            }
            discos = atuais;

            // --- dispositivos USB --------------------------------------------------------------
            let atuais = dispositivos_usb();
            for (id, descricao) in &atuais {
                if !usb.contains_key(id) {
                    e.emitir_espacado(&format!("usb|{id}"), Duration::from_secs(5), "usb", AVISO,
                        &format!("Dispositivo USB conectado: {}", if descricao.is_empty() { "sem descrição" } else { descricao }),
                        json!({"dispositivo": descricao, "id": id.split('@').next()}));
                }
            }
            for (id, descricao) in &usb {
                if !atuais.contains_key(id) {
                    e.emitir_espacado(&format!("usb-saiu|{id}"), Duration::from_secs(5), "usb_removido", INFO,
                        &format!("Dispositivo USB removido: {descricao}"), json!({"dispositivo": descricao}));
                }
            }
            usb = atuais;

            // --- sessões -------------------------------------------------------------------------
            let atuais: BTreeMap<String, Sessao> = sessoes().into_iter().map(|s| (s.id.clone(), s)).collect();
            for (id, s) in &atuais {
                match gente.get(id) {
                    None if s.remota => e.emitir("sessao_remota", ALERTA, &format!("Sessão remota aberta: {}", descrever(s)),
                                                 json!({"usuario": s.usuario, "sessao": id})),
                    None if gente.values().all(|g| g.usuario != s.usuario) => e.emitir("troca_usuario", ALERTA,
                        &format!("Outro usuário entrou na máquina: {}", descrever(s)), json!({"usuario": s.usuario, "sessao": id})),
                    Some(antes) if antes.ativa && !s.ativa => e.emitir("usuario_saiu", AVISO,
                        &format!("Sessão de {} deixou de estar ativa (bloqueou a tela ou trocou de usuário)", s.usuario), json!({"usuario": s.usuario})),
                    Some(antes) if !antes.ativa && s.ativa => e.emitir("usuario_voltou", INFO,
                        &format!("Sessão de {} voltou a ficar ativa", s.usuario), json!({"usuario": s.usuario})),
                    _ => {}
                }
            }
            for (id, s) in &gente {
                if !atuais.contains_key(id) && s.grafica() {
                    e.emitir("usuario_saiu", AVISO, &format!("Usuário saiu da máquina (logoff): {}", s.usuario), json!({"usuario": s.usuario}));
                }
            }
            gente = atuais;

            // --- placas de rede ------------------------------------------------------------------
            let atuais = placas();
            for (nome, p) in &atuais {
                let antes = redes.get(nome);
                let (classe, rotulo) = classificar_rede(&p.descricao, &p.nome, p.tipo);
                if p.ativa && antes.is_none_or(|x| !x.ativa) {
                    let gravidade = if classe == "outra" || classe == "virtual" { AVISO } else { ALERTA };
                    e.emitir("interface_rede", gravidade, &format!("Rede nova ligada: {rotulo} — {}", p.descricao),
                             json!({"classe": classe, "nome": p.nome, "descricao": p.descricao}));
                } else if let Some(antes) = antes.filter(|x| x.ativa && p.ativa) {
                    if let (Some(de), Some(para)) = (&antes.roteador, &p.roteador) {
                        if de != para {
                            e.emitir("interface_rede", ALERTA, &format!("Trocou de rede em {nome}: o roteador passou de {de} para {para}"),
                                     json!({"classe": "troca", "nome": nome, "de": de, "para": para}));
                        }
                    }
                }
                if !p.ativa && antes.is_some_and(|x| x.ativa) {
                    e.emitir("interface_rede_caiu", INFO, &format!("Rede desligada: {nome} ({})", p.descricao), json!({"nome": nome}));
                }
            }
            redes = atuais;
            let agora_sem = !redes.values().any(|p| p.ativa && p.tem_ipv4);
            if agora_sem != sem_rede {
                sem_rede = agora_sem;
                if sem_rede {
                    e.emitir("rede_caiu", ALERTA, "Máquina ficou sem nenhuma rede (cabo desconectado ou placa desativada)", json!({}));
                } else {
                    e.emitir("rede_voltou", INFO, "Máquina voltou a ter rede", json!({}));
                }
            }
        }
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_a_maquina_sem_panico() {
        // Na máquina de quem roda o teste: só confere que a leitura do /sys não quebra.
        let _ = armazenamento();
        let _ = dispositivos_usb();
        let _ = placas();
        let _ = maquina_virtual();
    }

    #[test]
    fn celular_por_usb_e_vpn() {
        assert_eq!(classificar_rede("Remote NDIS (celular por USB)", "usb0", 6).0, "celular");
        assert_eq!(classificar_rede("wg0", "wg0", 131).0, "vpn");
        assert_eq!(classificar_rede("wlp2s0 (iwlwifi)", "wlp2s0", 71).0, "wifi");
        assert_eq!(classificar_rede("enp3s0 (r8169)", "enp3s0", 6).0, "outra");
    }

    #[test]
    fn adaptador_usb_com_fio_nao_e_celular() {
        for nome in ["Realtek USB 10/100/1000 LAN", "Lenovo USB-C Dock Ethernet", "ASIX AX88179 Gigabit Ethernet",
                     "Dell Inc. Dell USB-C Mobile Adapter Ethernet"] {
            assert!(adaptador_com_fio(nome), "{nome}");
            let descricao = format!("enx00e04c680001 (cdc_ether: {nome})");
            assert_eq!(classificar_rede(&descricao, "enx00e04c680001", 6).0, "outra", "{nome}");
        }
        for nome in ["SAMSUNG SAMSUNG_Android", "Google Pixel 7", "motorola moto g(60)", "Xiaomi Redmi Note 12", ""] {
            assert!(!adaptador_com_fio(nome), "{nome}");
        }
    }
}
