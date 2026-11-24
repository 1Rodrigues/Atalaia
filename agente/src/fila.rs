//! Fila em disco: um arquivo por evento, apagado só depois da confirmação do painel.
//!
//! - **Sem perda**: o evento é gravado (com `fsync`) antes de qualquer tentativa de envio e só
//!   sai do disco quando o painel responde `recebido` com o `id` dele. Queda de rede, de energia
//!   ou do próprio agente não apaga nada.
//! - **Sem duplicação**: cada evento tem `id` único e o painel ignora `id` repetido; reenviar
//!   depois de uma queda é seguro.
//! - **Vários escritores**: núcleo e vigia gravam na mesma pasta sem trava, porque cada arquivo
//!   tem nome único e aparece de uma vez (escrita ao lado + troca de nome).

use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Teto de eventos guardados sem entrega; acima disso os mais antigos são descartados.
pub const LIMITE_FILA: usize = 20_000;

pub struct Fila {
    pasta: PathBuf,
    contador: AtomicU64,
    /// Levantada por quem grava, para o canal não precisar varrer a pasta à toa.
    pub novidade: AtomicBool,
}

impl Fila {
    pub fn abrir(pasta: PathBuf) -> Fila {
        let _ = fs::create_dir_all(&pasta);
        // Restos de uma gravação interrompida por queda de energia.
        if let Ok(itens) = fs::read_dir(&pasta) {
            for item in itens.flatten() {
                if item.file_name().to_string_lossy().ends_with(".tmp") {
                    let _ = fs::remove_file(item.path());
                }
            }
        }
        Fila { pasta, contador: AtomicU64::new(0), novidade: AtomicBool::new(true) }
    }

    /// Grava um evento. Devolve falso se o disco recusou.
    pub fn adicionar(&self, evento: &Value) -> bool {
        let Some(id) = evento["id"].as_str() else { return false };
        let agora = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let n = self.contador.fetch_add(1, Ordering::Relaxed);
        let nome = format!("{:013}-{:05}{:06}-{}", agora, std::process::id() % 100_000, n % 1_000_000, id);
        let temporario = self.pasta.join(format!("{nome}.tmp"));
        let gravou = (|| -> std::io::Result<()> {
            let mut f = fs::File::create(&temporario)?;
            f.write_all(evento.to_string().as_bytes())?;
            f.sync_data()?;
            fs::rename(&temporario, self.pasta.join(format!("{nome}.ev")))
        })();
        if gravou.is_err() {
            let _ = fs::remove_file(&temporario);
            return false;
        }
        self.novidade.store(true, Ordering::Release);
        if n % 512 == 511 {
            self.aparar();
        }
        true
    }

    fn nomes(&self) -> Vec<String> {
        let mut nomes: Vec<String> = fs::read_dir(&self.pasta).map(|itens| {
            itens.flatten().map(|i| i.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".ev")).collect()
        }).unwrap_or_default();
        nomes.sort_unstable();
        nomes
    }

    /// Os eventos mais antigos ainda não confirmados, na ordem em que aconteceram.
    pub fn lote(&self, quantidade: usize) -> Vec<Value> {
        let mut saida = Vec::new();
        for nome in self.nomes() {
            if saida.len() >= quantidade {
                break;
            }
            let caminho = self.pasta.join(&nome);
            match fs::read_to_string(&caminho).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                Some(evento) if evento["id"].is_string() => saida.push(evento),
                // Arquivo estragado (disco cheio no meio da gravação): não trava a fila.
                _ => { let _ = fs::remove_file(&caminho); }
            }
        }
        saida
    }

    /// O painel acusou o recebimento: pode apagar do disco.
    pub fn confirmar(&self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        for nome in self.nomes() {
            let id = nome.trim_end_matches(".ev").rsplit('-').next().unwrap_or("");
            if ids.iter().any(|i| i == id) {
                let _ = fs::remove_file(self.pasta.join(&nome));
            }
        }
    }

    pub fn tamanho(&self) -> usize {
        self.nomes().len()
    }

    fn aparar(&self) {
        let nomes = self.nomes();
        if nomes.len() > LIMITE_FILA {
            for nome in &nomes[..nomes.len() - LIMITE_FILA] {
                let _ = fs::remove_file(self.pasta.join(nome));
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::protocolo::{novo_evento, novo_id};
    use serde_json::json;

    fn fila_nova() -> (Fila, PathBuf) {
        let pasta = std::env::temp_dir().join(format!("atalaia-fila-{}", novo_id()));
        (Fila::abrir(pasta.clone()), pasta)
    }

    #[test]
    fn entrega_em_ordem_e_so_apaga_o_confirmado() {
        let (fila, pasta) = fila_nova();
        let ids: Vec<String> = (0..5).map(|i| {
            let e = novo_evento("s", i as f64, "t", "info", &format!("evento {i}"), json!({}));
            assert!(fila.adicionar(&e));
            e["id"].as_str().unwrap().to_string()
        }).collect();
        let lote = fila.lote(3);
        assert_eq!(lote.iter().map(|e| e["descricao"].as_str().unwrap()).collect::<Vec<_>>(),
                   ["evento 0", "evento 1", "evento 2"]);
        fila.confirmar(&ids[..2]);
        assert_eq!(fila.tamanho(), 3);
        assert_eq!(fila.lote(10)[0]["descricao"], "evento 2");
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn sobrevive_a_reinicio_e_ignora_arquivo_estragado() {
        let (fila, pasta) = fila_nova();
        let e = novo_evento("s", 1.0, "t", "alerta", "antes da queda", json!({"pid": 7}));
        fila.adicionar(&e);
        fs::write(pasta.join("0000000000001-0000000000-lixo.ev"), "{metade").unwrap();
        fs::write(pasta.join("resto.tmp"), "x").unwrap();
        drop(fila);
        let reaberta = Fila::abrir(pasta.clone());
        let lote = reaberta.lote(10);
        assert_eq!(lote.len(), 1);
        assert_eq!(lote[0], e);
        assert!(!pasta.join("resto.tmp").exists());
        // reenviar o mesmo lote não duplica nada: os ids são os mesmos
        assert_eq!(reaberta.lote(10)[0]["id"], e["id"]);
        fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn dois_escritores_ao_mesmo_tempo() {
        let (fila, pasta) = fila_nova();
        let fila = std::sync::Arc::new(fila);
        let outra = std::sync::Arc::new(Fila::abrir(pasta.clone()));
        let tarefas: Vec<_> = [fila.clone(), outra].into_iter().map(|f| std::thread::spawn(move || {
            for i in 0..200 {
                f.adicionar(&novo_evento("s", i as f64, "t", "info", "x", json!({})));
            }
        })).collect();
        for t in tarefas {
            t.join().unwrap();
        }
        assert_eq!(fila.tamanho(), 400);
        fs::remove_dir_all(pasta).unwrap();
    }
}
