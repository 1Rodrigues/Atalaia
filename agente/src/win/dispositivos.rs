//! Dispositivos, rede e sessão: pendrive e disco externo, USB novo, placa de rede nova (hotspot,
//! celular por USB ou Bluetooth, VPN), troca de rede, troca de usuário, sessão remota e máquina
//! virtual.

use super::adaptadores::{adaptadores, sessoes, Adaptador, Sessao, TIPO_PPP, TIPO_TUNEL, TIPO_VIRTUAL, TIPO_WIFI};
use super::processo;
use super::util::{de_w, registro_texto, w};
use crate::detectores::{Contexto, Detector, EmThread};
use crate::protocolo::{ALERTA, AVISO, INFO};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW, SetupDiGetDeviceRegistryPropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME, SP_DEVINFO_DATA};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};

fn rotulo_do_volume(letra: char) -> String {
    let mut nome = [0u16; 128];
    let ok = unsafe {
        GetVolumeInformationW(w(&format!("{letra}:\\")).as_ptr(), nome.as_mut_ptr(), nome.len() as u32, std::ptr::null_mut(),
                              std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0)
    };
    if ok != 0 { de_w(&nome) } else { String::new() }
}

/// Unidades de armazenamento que interessam: letra -> (tipo, rótulo).
fn unidades() -> HashMap<char, (&'static str, String)> {
    let mut saida = HashMap::new();
    let mascara = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mascara & (1 << i) == 0 {
            continue;
        }
        let letra = (b'A' + i as u8) as char;
        let tipo = unsafe { GetDriveTypeW(w(&format!("{letra}:\\")).as_ptr()) };
        let classe = match tipo {
            2 => "pendrive",
            3 if letra != 'C' && processo::unidade_externa(letra) => "disco externo USB",
            4 => "unidade de rede",
            5 => "CD/DVD",
            _ => continue,
        };
        saida.insert(letra, (classe, if tipo == 4 { String::new() } else { rotulo_do_volume(letra) }));
    }
    saida
}

/// Dispositivos USB presentes: identificador -> descrição.
fn dispositivos_usb() -> HashMap<String, String> {
    let mut saida = HashMap::new();
    unsafe {
        let conjunto = SetupDiGetClassDevsW(std::ptr::null(), w("USB").as_ptr(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_ALLCLASSES);
        if conjunto == -1 {
            return saida;
        }
        let mut indice = 0;
        loop {
            let mut dados: SP_DEVINFO_DATA = std::mem::zeroed();
            dados.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(conjunto, indice, &mut dados) == 0 {
                break;
            }
            indice += 1;
            let mut id = [0u16; 400];
            if SetupDiGetDeviceInstanceIdW(conjunto, &dados, id.as_mut_ptr(), id.len() as u32, std::ptr::null_mut()) == 0 {
                continue;
            }
            let id = de_w(&id);
            let mut descricao = String::new();
            for propriedade in [SPDRP_FRIENDLYNAME, SPDRP_DEVICEDESC] {
                let mut texto = [0u16; 256];
                if SetupDiGetDeviceRegistryPropertyW(conjunto, &dados, propriedade, std::ptr::null_mut(), texto.as_mut_ptr() as *mut u8,
                                                     (texto.len() * 2) as u32, std::ptr::null_mut()) != 0 {
                    descricao = de_w(&texto);
                    if !descricao.is_empty() {
                        break;
                    }
                }
            }
            // Concentradores e controladoras são a "tomada", não o dispositivo.
            let baixo = descricao.to_lowercase();
            if id.to_uppercase().contains("ROOT_HUB") || baixo.contains("hub") || baixo.contains("host controller") || baixo.contains("controlador host") {
                continue;
            }
            saida.insert(id, descricao);
        }
        SetupDiDestroyDeviceInfoList(conjunto);
    }
    saida
}

/// Que tipo de rede é esta placa, para o professor.
pub fn classificar_adaptador(a: &Adaptador) -> (&'static str, &'static str) {
    let texto = format!("{} {}", a.descricao, a.nome).to_lowercase();
    let tem = |palavras: &[&str]| palavras.iter().any(|p| texto.contains(p));
    if tem(&["remote ndis", "rndis", "apple mobile device", "android", "usb tethering", "iphone", "galaxy", "mobile broadband", "lte", "wwan", "modem"])
        || a.tipo == 243 || a.tipo == 244 {
        ("celular", "Internet do celular (USB ou modem)")
    } else if tem(&["bluetooth"]) {
        ("bluetooth", "Rede por Bluetooth")
    } else if tem(&["tap-windows", "wireguard", "wintun", "openvpn", "vpn", "tailscale", "zerotier", "nordlynx", "proton", "cloudflare warp",
                    "fortinet", "anyconnect", "hamachi", "softether", "psiphon", "tunnel"]) || a.tipo == TIPO_TUNEL || a.tipo == TIPO_PPP {
        ("vpn", "VPN ou túnel")
    } else if tem(&["hyper-v", "virtualbox", "vmware", "wsl", "vethernet", "docker", "virtual"]) || a.tipo == TIPO_VIRTUAL {
        ("virtual", "Rede de máquina virtual")
    } else if a.tipo == TIPO_WIFI || tem(&["wi-fi", "wireless", "wlan", "802.11"]) {
        ("wifi", "Wi-Fi (possível roteador do celular)")
    } else {
        ("outra", "Placa de rede")
    }
}

/// Fabricante de máquina virtual, se o sistema estiver dentro de uma.
pub fn maquina_virtual() -> Option<String> {
    let chave = r"HARDWARE\DESCRIPTION\System\BIOS";
    let texto = ["SystemManufacturer", "SystemProductName", "BIOSVendor", "BaseBoardManufacturer", "BaseBoardProduct"].iter()
        .filter_map(|v| registro_texto(chave, v)).collect::<Vec<_>>().join(" ");
    let baixo = texto.to_lowercase();
    for (marca, rotulo) in [("vmware", "VMware"), ("virtualbox", "VirtualBox"), ("innotek", "VirtualBox"), ("qemu", "QEMU/KVM"),
                            ("kvm", "KVM"), ("xen", "Xen"), ("parallels", "Parallels"), ("virtual machine", "Hyper-V"),
                            ("bochs", "Bochs"), ("google compute", "Google Cloud"), ("amazon ec2", "Amazon EC2")] {
        if baixo.contains(marca) {
            return Some(rotulo.to_string());
        }
    }
    None
}

fn descrever_sessao(s: &Sessao) -> String {
    format!("{} (sessão {}{})", s.usuario, s.id, if s.remota { ", remota" } else { "" })
}

pub fn detector() -> Box<dyn Detector> {
    EmThread::novo("dispositivos", |contexto: Contexto| {
        let e = &contexto.emissor;
        let quando = if contexto.retomada { "quando o agente voltou" } else { "no início" };

        // --- retrato inicial -------------------------------------------------------------
        if let Some(marca) = maquina_virtual() {
            e.emitir("maquina_virtual", AVISO, &format!("O sistema está rodando dentro de uma máquina virtual ({marca})"),
                     json!({"hipervisor": marca}));
        }
        let mut drives = unidades();
        for (letra, (classe, rotulo)) in &drives {
            if *classe == "pendrive" || *classe == "disco externo USB" {
                e.emitir("armazenamento", AVISO, &format!("Armazenamento removível já conectado {quando}: {classe} {letra}: {rotulo}"),
                         json!({"unidade": letra.to_string(), "classe": classe, "rotulo": rotulo, "no_inicio": true}));
            }
        }
        let mut usb = dispositivos_usb();
        let mut placas: HashMap<String, Adaptador> = adaptadores().into_iter().map(|a| (a.id.clone(), a)).collect();
        for a in placas.values().filter(|a| a.ativo) {
            let (classe, rotulo) = classificar_adaptador(a);
            if matches!(classe, "celular" | "bluetooth" | "vpn") {
                e.emitir("interface_rede", ALERTA, &format!("{rotulo} já ligada {quando}: {}", a.descricao),
                         json!({"classe": classe, "nome": a.nome, "descricao": a.descricao, "no_inicio": true}));
            }
        }
        let mut gente: HashMap<u32, Sessao> = sessoes().into_iter().map(|s| (s.id, s)).collect();
        for s in gente.values().filter(|s| s.remota) {
            e.emitir("sessao_remota", ALERTA, &format!("Sessão de área de trabalho remota aberta {quando}: {}", descrever_sessao(s)),
                     json!({"usuario": s.usuario, "sessao": s.id, "no_inicio": true}));
        }
        if gente.len() > 1 {
            let nomes: Vec<String> = gente.values().map(descrever_sessao).collect();
            e.emitir("troca_usuario", AVISO, &format!("Mais de um usuário com sessão aberta {quando}: {}", nomes.join(", ")),
                     json!({"usuarios": nomes}));
        }
        let mut sem_rede = !placas.values().any(|a| a.ativo && !a.ipv4.is_empty());
        let mut volta = 0u32;

        while contexto.dormir(Duration::from_millis(1000)) {
            volta += 1;

            // --- armazenamento (a cada 1 s: uma chamada barata) -----------------------------
            let agora = unidades_se_mudou(&drives);
            if let Some(atuais) = agora {
                processo::esquecer_unidades();
                let atuais = if atuais.is_empty() { atuais } else { unidades() };
                for (letra, (classe, rotulo)) in &atuais {
                    if !drives.contains_key(letra) {
                        let gravidade = if *classe == "CD/DVD" || *classe == "unidade de rede" { AVISO } else { ALERTA };
                        e.emitir("armazenamento", gravidade, &format!("Conectou {classe}: unidade {letra}: {rotulo}"),
                                 json!({"unidade": letra.to_string(), "classe": classe, "rotulo": rotulo}));
                    }
                }
                for (letra, (classe, _)) in &drives {
                    if !atuais.contains_key(letra) {
                        e.emitir("armazenamento_removido", INFO, &format!("Removeu {classe}: unidade {letra}:"),
                                 json!({"unidade": letra.to_string(), "classe": classe}));
                    }
                }
                drives = atuais;
            }

            // --- sessões de usuário ------------------------------------------------------------
            let atuais: HashMap<u32, Sessao> = sessoes().into_iter().map(|s| (s.id, s)).collect();
            for (id, s) in &atuais {
                match gente.get(id) {
                    None if s.remota => e.emitir("sessao_remota", ALERTA,
                        &format!("Sessão de área de trabalho remota aberta: {}", descrever_sessao(s)), json!({"usuario": s.usuario, "sessao": id})),
                    None => e.emitir("troca_usuario", ALERTA, &format!("Outro usuário entrou na máquina: {}", descrever_sessao(s)),
                                     json!({"usuario": s.usuario, "sessao": id})),
                    Some(antes) if antes.usuario != s.usuario => e.emitir("troca_usuario", ALERTA,
                        &format!("Usuário da sessão {id} mudou de {} para {}", antes.usuario, s.usuario),
                        json!({"de": antes.usuario, "para": s.usuario})),
                    Some(antes) if !antes.remota && s.remota => e.emitir("sessao_remota", ALERTA,
                        &format!("Sessão passou a ser controlada remotamente: {}", descrever_sessao(s)), json!({"usuario": s.usuario, "sessao": id})),
                    Some(antes) if antes.estado == 0 && s.estado != 0 => e.emitir("usuario_saiu", AVISO,
                        &format!("Sessão de {} deixou de estar ativa (bloqueou a tela ou trocou de usuário)", s.usuario), json!({"usuario": s.usuario})),
                    Some(antes) if antes.estado != 0 && s.estado == 0 => e.emitir("usuario_voltou", INFO,
                        &format!("Sessão de {} voltou a ficar ativa", s.usuario), json!({"usuario": s.usuario})),
                    _ => {}
                }
            }
            for (id, s) in &gente {
                if !atuais.contains_key(id) {
                    e.emitir("usuario_saiu", AVISO, &format!("Usuário saiu da máquina (logoff): {}", s.usuario), json!({"usuario": s.usuario}));
                }
            }
            gente = atuais;

            if volta % 2 != 0 {
                continue;
            }

            // --- placas de rede (a cada 2 s) -----------------------------------------------------
            let atuais: HashMap<String, Adaptador> = adaptadores().into_iter().map(|a| (a.id.clone(), a)).collect();
            for (id, a) in &atuais {
                let antes = placas.get(id);
                let (classe, rotulo) = classificar_adaptador(a);
                if a.ativo && antes.map_or(true, |x| !x.ativo) {
                    let gravidade = if classe == "outra" || classe == "virtual" { AVISO } else { ALERTA };
                    e.emitir("interface_rede", gravidade, &format!("Rede nova ligada: {rotulo} — {}", a.descricao),
                             json!({"classe": classe, "nome": a.nome, "descricao": a.descricao}));
                } else if let Some(antes) = antes.filter(|x| x.ativo && a.ativo) {
                    // Mesma placa, outra rede: o gateway mudou (trocou o Wi-Fi do laboratório pelo do celular).
                    if !antes.gateways.is_empty() && !a.gateways.is_empty() && antes.gateways != a.gateways {
                        e.emitir("interface_rede", ALERTA,
                            &format!("Trocou de rede em {}: o roteador passou de {} para {}", a.nome, antes.gateways[0], a.gateways[0]),
                            json!({"classe": "troca", "nome": a.nome, "de": antes.gateways[0].to_string(), "para": a.gateways[0].to_string()}));
                    }
                }
                if !a.ativo && antes.map_or(false, |x| x.ativo) {
                    e.emitir("interface_rede_caiu", INFO, &format!("Rede desligada: {} ({})", a.nome, a.descricao), json!({"nome": a.nome}));
                }
            }
            placas = atuais;
            let agora_sem = !placas.values().any(|a| a.ativo && !a.ipv4.is_empty());
            if agora_sem != sem_rede {
                sem_rede = agora_sem;
                if sem_rede {
                    e.emitir("rede_caiu", ALERTA, "Máquina ficou sem nenhuma rede (cabo desconectado ou placa desativada)", json!({}));
                } else {
                    e.emitir("rede_voltou", INFO, "Máquina voltou a ter rede", json!({}));
                }
            }

            // --- dispositivos USB (a cada 2 s) ---------------------------------------------------
            let atuais = dispositivos_usb();
            let novos: HashSet<&String> = atuais.keys().filter(|id| !usb.contains_key(*id)).collect();
            for id in novos {
                let descricao = &atuais[id];
                e.emitir_espacado(&format!("usb|{}", id.split('\\').take(2).collect::<Vec<_>>().join("\\")), Duration::from_secs(5),
                    "usb", AVISO, &format!("Dispositivo USB conectado: {}", if descricao.is_empty() { "sem descrição" } else { descricao }),
                    json!({"dispositivo": descricao, "id": id.split('\\').nth(1)}));
            }
            for (id, descricao) in &usb {
                if !atuais.contains_key(id) {
                    e.emitir_espacado(&format!("usb-saiu|{}", id.split('\\').take(2).collect::<Vec<_>>().join("\\")), Duration::from_secs(5),
                        "usb_removido", INFO, &format!("Dispositivo USB removido: {descricao}"), json!({"dispositivo": descricao}));
                }
            }
            usb = atuais;
        }
    })
}

/// Devolve o novo conjunto só se as letras mudaram (a máscara de unidades é uma chamada trivial).
fn unidades_se_mudou(antes: &HashMap<char, (&'static str, String)>) -> Option<HashMap<char, (&'static str, String)>> {
    static ULTIMA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let mascara = unsafe { GetLogicalDrives() };
    if ULTIMA.swap(mascara, std::sync::atomic::Ordering::Relaxed) == mascara && !antes.is_empty() {
        return None;
    }
    let atuais = unidades();
    (atuais.keys().collect::<HashSet<_>>() != antes.keys().collect::<HashSet<_>>()).then_some(atuais)
}
