//! Quem está usando a máquina, pelo logind (`/run/systemd/sessions`), sem D-Bus.
//!
//! O agente roda como root: o usuário dele não diz nada sobre o estudante. A sessão gráfica
//! ativa do assento principal é a de quem está na frente da tela (no laboratório, o login é a
//! matrícula, como no Windows).

use std::fs;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sessao {
    pub id: String,
    pub usuario: String,
    pub uid: u32,
    pub ativa: bool,
    /// `x11`, `wayland`, `tty`, `mir` ou `unspecified`.
    pub tipo: String,
    /// `user` para gente; `greeter` (tela de login), `manager` e outros são do sistema.
    pub classe: String,
    pub assento: String,
    pub remota: bool,
    pub maquina_remota: String,
    /// `:0` nas sessões X11.
    pub tela: String,
    pub lider: u32,
    /// Quando a sessão começou (µs desde 1970): muda a cada login.
    pub inicio: u64,
}

impl Sessao {
    pub fn grafica(&self) -> bool {
        matches!(self.tipo.as_str(), "x11" | "wayland" | "mir")
    }

    pub fn de_gente(&self) -> bool {
        self.classe == "user"
    }

    fn de_texto(id: &str, texto: &str) -> Sessao {
        let mut s = Sessao { id: id.to_string(), ..Default::default() };
        for linha in texto.lines() {
            let Some((chave, valor)) = linha.split_once('=') else { continue };
            match chave {
                "USER" => s.usuario = valor.to_string(),
                "UID" => s.uid = valor.parse().unwrap_or(0),
                "ACTIVE" => s.ativa = valor == "1",
                "TYPE" => s.tipo = valor.to_string(),
                "CLASS" => s.classe = valor.to_string(),
                "SEAT" => s.assento = valor.to_string(),
                "REMOTE" => s.remota = valor == "1",
                "REMOTE_HOST" => s.maquina_remota = valor.to_string(),
                "DISPLAY" => s.tela = valor.to_string(),
                "LEADER" => s.lider = valor.parse().unwrap_or(0),
                "REALTIME" => s.inicio = valor.parse().unwrap_or(0),
                _ => {}
            }
        }
        s
    }
}

pub fn sessoes() -> Vec<Sessao> {
    let Ok(itens) = fs::read_dir("/run/systemd/sessions") else { return Vec::new() };
    let mut saida: Vec<Sessao> = itens.flatten().filter_map(|item| {
        let nome = item.file_name().to_string_lossy().into_owned();
        if nome.contains('.') {
            return None;                                // "2.ref" e temporários
        }
        fs::read_to_string(item.path()).ok().map(|t| Sessao::de_texto(&nome, &t))
    }).filter(|s| s.de_gente()).collect();
    saida.sort_by(|a, b| a.id.cmp(&b.id));
    saida
}

/// A sessão de quem está na frente da tela: gráfica e ativa no assento principal; sem ela,
/// qualquer sessão ativa de gente.
pub fn da_frente() -> Option<Sessao> {
    let todas = sessoes();
    todas.iter().find(|s| s.ativa && s.grafica() && s.assento == "seat0").cloned()
        .or_else(|| todas.iter().find(|s| s.ativa && s.grafica()).cloned())
        .or_else(|| todas.into_iter().find(|s| s.ativa))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_a_sessao_do_logind() {
        let s = Sessao::de_texto("2", "UID=1001\nUSER=20251094010001\nACTIVE=1\nSTATE=active\nREMOTE=0\nTYPE=x11\nCLASS=user\nSEAT=seat0\nDISPLAY=:0\nLEADER=765\nREALTIME=1795780860439126\n");
        assert_eq!((s.usuario.as_str(), s.uid, s.tela.as_str(), s.lider), ("20251094010001", 1001, ":0", 765));
        assert!(s.ativa && s.grafica() && s.de_gente() && !s.remota);
        let tela_de_login = Sessao::de_texto("c1", "USER=gdm\nCLASS=greeter\nTYPE=wayland\nACTIVE=1\n");
        assert!(!tela_de_login.de_gente());
    }
}
