//! Captura local: somente a imagem que o estudante viu pode ser enviada, uma única vez.
//! Nenhum arquivo é criado antes da autorização.

#[cfg(any(windows, target_os = "linux", test))]
use serde_json::{json, Value};
#[cfg(any(windows, target_os = "linux", test))]
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};

#[cfg(any(windows, target_os = "linux", test))]
pub(crate) struct Pendente {
    pub id: String,
    pub imagem: Arc<Vec<u8>>,
    pub largura: u32,
    pub altura: u32,
    pub prazo: Instant,
    pub sessao_valida: Arc<AtomicBool>,
}

#[cfg(any(windows, target_os = "linux", test))]
impl Pendente {
    pub fn valida(&self) -> bool {
        Instant::now() < self.prazo && self.sessao_valida.load(Ordering::Acquire)
    }

    pub fn responder(self, permitir: bool) -> Value {
        if !permitir || !self.valida() {
            return json!({"id": self.id, "ok": false, "erro": "envio da captura não autorizado, expirado ou avaliação encerrada"});
        }
        json!({"id": self.id, "ok": true, "consentida": true, "formato": "jpeg",
            "largura": self.largura, "altura": self.altura, "imagem": crate::comum::base64(&self.imagem)})
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::time::Duration;

    fn captura() -> Pendente {
        Pendente {
            id: "pedido-1".into(),
            imagem: Arc::new(vec![1, 2, 3]),
            largura: 2,
            altura: 1,
            prazo: Instant::now() + Duration::from_secs(45),
            sessao_valida: Arc::new(AtomicBool::new(true)),
        }
    }

    #[test]
    fn envia_exatamente_a_imagem_da_previa() {
        let pedido = captura();
        let previa = pedido.imagem.clone();
        let resposta = pedido.responder(true);
        assert_eq!(resposta["imagem"], crate::comum::base64(&previa));
        assert_eq!(resposta["id"], "pedido-1");
        assert_eq!(resposta["consentida"], true);
    }

    #[test]
    fn recusa_expiracao_e_fim_nao_enviam_imagem() {
        let recusada = captura().responder(false);
        let mut expirada = captura();
        expirada.prazo = Instant::now() - Duration::from_secs(1);
        let encerrada = captura();
        encerrada.sessao_valida.store(false, Ordering::Release);
        for resposta in [
            recusada,
            expirada.responder(true),
            encerrada.responder(true),
        ] {
            assert_eq!(resposta["ok"], false);
            assert!(resposta.get("imagem").is_none());
        }
    }
}
