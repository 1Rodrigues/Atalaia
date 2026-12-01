//! Participação única: uma prova por aluno em cada avaliação.
//!
//! A participação (avaliação + matrícula, tabela `participacoes`) nasce na primeira
//! identificação aceita, fica presa a uma máquina e tem três estados:
//!
//! - `em_andamento`: o aluno está na máquina da participação. A reconexão da mesma máquina
//!   (linha que caiu e voltou, agente reiniciado no mesmo login) continua a mesma prova;
//! - `aguardando_autorizacao`: alguém pediu para continuar a prova (em outra máquina, ou na mesma
//!   depois de reiniciar ou sair da conta). Só o professor decide (`autorizacoes`): a autorização
//!   vale uma vez, para a máquina que pediu, e cai se for usada, recusada, substituída por outro
//!   pedido, se o aluno entregar ou se a avaliação acabar;
//! - `entregue`: final. Repetir a entrega devolve o que já foi registrado; não reabre.
//!
//! Na dúvida (erro ao ler ou gravar o banco), ninguém entra.

use super::{Maquina, Nucleo, PedidoDeVolta};
use crate::banco::{
    estado_autorizacao, estado_participacao, origem, Autorizacao, Participacao, Sessao,
};
use crate::{agora, ALERTA, AVISO, INFO};
use serde_json::{json, Value};

type R<T> = Result<T, String>;

/// Que tipo de identificação chegou da máquina (`identificacao.retomada` no protocolo).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Como {
    /// O agente continua com o aluno que já estava identificado no mesmo login do Windows
    /// (`retomada: true`): reconexão, não pedido.
    Retomada,
    /// Agente anterior à participação única (sem o campo `retomada`): não sabe dizer se o
    /// computador reiniciou. A mesma máquina continua a prova, como antes.
    Legado,
    /// Pedido de identificação: login do Windows depois de ligar ou entrar na conta, ou a
    /// matrícula digitada no app.
    Pedido,
}

/// O que fazer com um evento `entrega`.
pub(crate) enum Entrega {
    /// Primeira entrega da participação em andamento nesta máquina.
    Vale(String),
    /// A participação já foi entregue: não conta de novo.
    Repetida(String),
    /// A máquina não é a da participação (prova levada para outra) ou não tem aluno.
    NaoVale,
    /// Não deu para ler o banco: a entrega não é confirmada e volta depois.
    Falha,
}

/// Textos que o app do aluno mostra (`aluno.motivo`).
pub(crate) const JA_ENTREGOU: &str = "Você já entregou esta avaliação.";
pub(crate) const NAO_AUTORIZOU: &str = "O professor não autorizou. Chame o professor.";
const FALHA_NO_REGISTRO: &str = "Não foi possível conferir sua matrícula agora. Chame o professor.";
const NESTE_COMPUTADOR: &str =
    "Sua avaliação já tinha começado neste computador e foi interrompida.";

fn recusa(motivo: &str) -> Value {
    // `matricula` vazia: o app antigo, que não conhece `recusado`, pede a matrícula de novo.
    json!({"t": "aluno", "matricula": "", "nome": "", "recusado": true, "motivo": motivo})
}

impl Nucleo {
    fn conexao_de(&self, maquina_id: &str) -> u64 {
        self.maquinas.get(maquina_id).map_or(0, |m| m.conexao)
    }

    /// Matrícula de quem o banco diz estar na máquina nesta avaliação.
    fn matricula_na(&self, sessao_id: &str, maquina_id: &str) -> Option<String> {
        self.banco
            .participante(sessao_id, maquina_id)
            .ok()
            .flatten()
            .and_then(|p| p.matricula)
            .filter(|m| !m.is_empty())
    }

    /// A máquina ainda está com a prova deste aluno: ativa (conectada, ou caída há menos de
    /// [`super::CARENCIA_TROCA_DE_PC`]) e com a matrícula dele.
    fn segura(&self, sessao_id: &str, maquina_id: &str, matricula: &str) -> bool {
        self.maquinas.get(maquina_id).is_some_and(Maquina::ativa)
            && self.matricula_na(sessao_id, maquina_id).as_deref() == Some(matricula)
    }

    fn marcar_recusada(&mut self, maquina_id: &str, matricula: &str) {
        if let Some(maquina) = self.maquinas.get_mut(maquina_id) {
            maquina.recusada = Some(matricula.to_string());
            maquina.vinculo = None;
        }
    }

    /// A máquina deixa de ser deste aluno (se ainda era).
    fn soltar(&mut self, sessao_id: &str, maquina_id: &str, matricula: &str) {
        if self.matricula_na(sessao_id, maquina_id).as_deref() == Some(matricula) {
            let _ =
                self.banco
                    .identificar(sessao_id, maquina_id, Some(""), Some(""), None, Some(""));
        }
        self.marcar_recusada(maquina_id, matricula);
    }

    /// "Ana Lima (matrícula 2023...)" ou só "Matrícula 2023...".
    fn quem(&self, sessao: &Sessao, matricula: &str) -> String {
        match sessao.lista.get(matricula) {
            Some(nome) => format!("{nome} (matrícula {matricula})"),
            None => format!("Matrícula {matricula}"),
        }
    }

    fn falha_no_registro(&mut self, maquina_id: &str, matricula: &str, erro: &str) -> Value {
        crate::depurar(|| {
            format!("{maquina_id}: participação de {matricula} não conferida: {erro}")
        });
        self.registrar(maquina_id, "participacao_indisponivel", AVISO,
                       &format!("Não deu para conferir a participação da matrícula {matricula} no registro: identificação recusada"),
                       json!({"matricula": matricula}));
        recusa(FALHA_NO_REGISTRO)
    }

    /// Estudante identificado na máquina (pelo login do Windows ou pela matrícula digitada no
    /// app do aluno): aplica a participação única e devolve a resposta `aluno` para a máquina.
    pub fn identificar(
        &mut self,
        maquina_id: &str,
        matricula: &str,
        nome: &str,
        como: Como,
    ) -> Option<Value> {
        let sessao = self.sessao.clone()?;
        let matricula: String = matricula.trim().chars().take(30).collect();
        let nome: String = nome.trim().chars().take(120).collect();
        let conexao = self.conexao_de(maquina_id);
        let mesma_linha = conexao != 0
            && self
                .maquinas
                .get(maquina_id)
                .and_then(|m| m.vinculo.as_ref())
                .is_some_and(|(m, c)| *m == matricula && *c == conexao);
        let continua = como != Como::Pedido || mesma_linha;
        let mut participacao = None;
        for _ in 0..2 {
            match self.banco.participacao(&sessao.id, &matricula) {
                Ok(Some(p)) => {
                    participacao = Some(p);
                    break;
                }
                Ok(None) => match self
                    .banco
                    .abrir_participacao(&sessao.id, &matricula, maquina_id)
                {
                    // Primeira entrada nesta avaliação.
                    Ok(true) => {
                        return Some(self.aceitar(&sessao, maquina_id, &matricula, &nome, true))
                    }
                    Ok(false) => continue, // outra entrada ganhou: vale a dela
                    Err(e) => return Some(self.falha_no_registro(maquina_id, &matricula, &e)),
                },
                Err(e) => return Some(self.falha_no_registro(maquina_id, &matricula, &e)),
            }
        }
        let Some(p) = participacao else {
            return Some(self.falha_no_registro(maquina_id, &matricula, "participação sumiu"));
        };
        let aqui = p.maquina_id == maquina_id;
        match p.estado.as_str() {
            estado_participacao::ENTREGUE => {
                if aqui && continua {
                    // A máquina em que o aluno entregou reconectou: nada muda.
                    return Some(self.aceitar(&sessao, maquina_id, &matricula, &nome, false));
                }
                if como != Como::Retomada {
                    let (aqui, la) = (
                        self.rotulo_completo(maquina_id),
                        self.rotulo_completo(&p.maquina_id),
                    );
                    self.registrar(maquina_id, "identificacao_apos_entrega", ALERTA,
                                   &format!("{} já entregou a avaliação (em {la}): nova identificação recusada em {aqui}",
                                            self.quem(&sessao, &matricula)),
                                   json!({"matricula": matricula, "entregue_em": la, "maquina_entrega": p.maquina_id, "recusada_em": aqui}));
                }
                if !aqui {
                    self.soltar(&sessao.id, maquina_id, &matricula);
                }
                self.emitir_maquina(maquina_id);
                Some(recusa(JA_ENTREGOU))
            }
            estado_participacao::EM_ANDAMENTO => {
                if aqui {
                    if continua {
                        return Some(self.aceitar(&sessao, maquina_id, &matricula, &nome, false));
                    }
                    // Reiniciou ou saiu da conta e pediu de novo: só o professor devolve a prova.
                    let motivo = "a prova tinha começado nesta máquina, que reiniciou, saiu da conta ou abriu de novo a identificação";
                    return Some(self.pedir_volta(
                        &sessao,
                        &p,
                        maquina_id,
                        motivo,
                        NESTE_COMPUTADOR,
                    ));
                }
                // A máquina de onde a prova saiu com autorização volta ao ar: só fica sabendo.
                let saiu_daqui = como == Como::Retomada
                    && self
                        .banco
                        .saiu_da_maquina(&sessao.id, &matricula, maquina_id)
                        .unwrap_or(false);
                if !saiu_daqui && self.segura(&sessao.id, &p.maquina_id, &matricula) {
                    return Some(self.em_uso(&sessao, maquina_id, &p.maquina_id, &matricula));
                }
                if como == Como::Retomada {
                    // O agente desta máquina voltou com um aluno que já está em outra: não é pedido.
                    self.soltar(&sessao.id, maquina_id, &matricula);
                    self.emitir_maquina(maquina_id);
                    return Some(recusa(&format!(
                        "Sua avaliação continua no {}.",
                        self.rotulo(&p.maquina_id)
                    )));
                }
                let motivo = self.como_saiu(&p.maquina_id);
                let para_o_aluno =
                    format!("Sua avaliação começou no {}.", self.rotulo(&p.maquina_id));
                Some(self.pedir_volta(&sessao, &p, maquina_id, &motivo, &para_o_aluno))
            }
            _ => {
                // Aguardando o professor.
                let viva = match self.banco.autorizacao_viva(&sessao.id, &matricula) {
                    Ok(viva) => viva,
                    Err(e) => return Some(self.falha_no_registro(maquina_id, &matricula, &e)),
                };
                if let Some(viva) = viva.as_ref().filter(|v| v.maquina_destino == maquina_id) {
                    if viva.estado == estado_autorizacao::AUTORIZADA {
                        return Some(self.usar_autorizacao(&sessao, viva));
                    }
                    return Some(self.aguardando(viva));
                }
                if aqui && continua {
                    // A máquina da prova voltou (só a linha tinha caído): o pedido feito em outra
                    // máquina deixa de valer.
                    if let Some(viva) = viva {
                        if self
                            .banco
                            .decidir_volta(
                                &viva.id,
                                &[estado_autorizacao::PENDENTE, estado_autorizacao::AUTORIZADA],
                                estado_autorizacao::SUBSTITUIDA,
                            )
                            .unwrap_or(false)
                        {
                            self.avisar_substituido(&viva, maquina_id);
                        }
                    }
                    if !self
                        .banco
                        .mudar_participacao(
                            &sessao.id,
                            &matricula,
                            estado_participacao::EM_ANDAMENTO,
                            None,
                        )
                        .unwrap_or(false)
                    {
                        return Some(self.falha_no_registro(
                            maquina_id,
                            &matricula,
                            "participação não voltou",
                        ));
                    }
                    return Some(self.aceitar(&sessao, maquina_id, &matricula, &nome, false));
                }
                if como == Como::Retomada {
                    if !aqui {
                        self.soltar(&sessao.id, maquina_id, &matricula);
                    }
                    self.emitir_maquina(maquina_id);
                    return Some(recusa(&format!(
                        "Sua avaliação continua no {}. Chame o professor.",
                        self.rotulo(&p.maquina_id)
                    )));
                }
                let (motivo, para_o_aluno) = if aqui {
                    ("a prova tinha começado nesta máquina, que reiniciou, saiu da conta ou abriu de novo a identificação".to_string(),
                     NESTE_COMPUTADOR.to_string())
                } else {
                    (
                        self.como_saiu(&p.maquina_id),
                        format!("Sua avaliação começou no {}.", self.rotulo(&p.maquina_id)),
                    )
                };
                Some(self.pedir_volta(&sessao, &p, maquina_id, &motivo, &para_o_aluno))
            }
        }
    }

    /// Por que a máquina da prova não está mais com ela, para o professor.
    fn como_saiu(&self, maquina_id: &str) -> String {
        let la = self.rotulo_completo(maquina_id);
        match self.maquinas.get(maquina_id) {
            None => format!("a prova estava em {la}, que não está mais na sala"),
            Some(maquina) if maquina.ativa() => {
                format!("a prova estava em {la}, que agora está com outra identificação")
            }
            Some(maquina) => {
                let fora = maquina
                    .caiu_em
                    .map(|caiu| ((agora() - caiu) / 60.0).round().max(1.0));
                match fora {
                    Some(min) => format!("a prova estava em {la}, desconectada há {min:.0} min"),
                    None => format!("a prova estava em {la}, que está desconectada"),
                }
            }
        }
    }

    /// Matrícula ativa em outra máquina: recusa, com alerta para o professor (as duas máquinas).
    fn em_uso(&mut self, sessao: &Sessao, maquina_id: &str, outra: &str, matricula: &str) -> Value {
        self.soltar(&sessao.id, maquina_id, matricula);
        let da_lista = sessao
            .lista
            .get(matricula)
            .map(|n| format!(" ({n})"))
            .unwrap_or_default();
        let (aqui, la) = (
            self.rotulo_completo(maquina_id),
            self.rotulo_completo(outra),
        );
        self.registrar(maquina_id, "matricula_em_uso", ALERTA,
                       &format!("Matrícula {matricula}{da_lista} já está em uso em {la}: identificação recusada em {aqui}"),
                       json!({"matricula": matricula, "em_uso_em": la, "maquina_em_uso": outra, "recusada_em": aqui}));
        self.emitir_maquina(maquina_id);
        recusa(&format!(
            "Esta matrícula já está em uso no {}. Chame o professor.",
            self.rotulo(outra)
        ))
    }

    /// Interrompe a participação e registra o pedido de volta em `maquina_id`. O mesmo pedido
    /// repetido pela mesma máquina não gera outro alerta.
    fn pedir_volta(
        &mut self,
        sessao: &Sessao,
        p: &Participacao,
        maquina_id: &str,
        motivo: &str,
        para_o_aluno: &str,
    ) -> Value {
        let anterior = self
            .banco
            .autorizacao_viva(&sessao.id, &p.matricula)
            .ok()
            .flatten();
        let (pedido, novo) = match self.banco.pedir_volta(
            &sessao.id,
            &p.matricula,
            &p.maquina_id,
            maquina_id,
            motivo,
        ) {
            Ok(r) => r,
            Err(e) => return self.falha_no_registro(maquina_id, &p.matricula, &e),
        };
        if p.maquina_id != maquina_id {
            self.marcar_recusada(maquina_id, &p.matricula);
        }
        if novo {
            if let Some(anterior) = anterior.filter(|a| a.maquina_destino != maquina_id) {
                self.avisar_substituido(&anterior, maquina_id);
            }
            let (aqui, la) = (
                self.rotulo_completo(maquina_id),
                self.rotulo_completo(&p.maquina_id),
            );
            self.registrar(maquina_id, "volta_pedida", ALERTA,
                           &format!("{} pede para continuar a avaliação em {aqui}: {motivo}. Autorize ou recuse nos detalhes",
                                    self.quem(sessao, &p.matricula)),
                           json!({"matricula": p.matricula, "pedido": pedido.id, "maquina_anterior": p.maquina_id,
                                  "de": la, "para": aqui, "motivo": motivo}));
        }
        self.emitir_maquina(maquina_id);
        if p.maquina_id != maquina_id {
            self.emitir_maquina(&p.maquina_id);
        }
        self.resposta_aguardando(&pedido, para_o_aluno)
    }

    fn resposta_aguardando(&self, pedido: &Autorizacao, motivo: &str) -> Value {
        // `recusado` também: o app antigo mostra o motivo e pede a matrícula de novo.
        json!({"t": "aluno", "matricula": "", "nome": "", "recusado": true, "aguardando": true,
               "matricula_pedida": pedido.matricula, "motivo": motivo})
    }

    /// O mesmo pedido repetido (reconexão da máquina que pediu): a mesma espera.
    fn aguardando(&self, pedido: &Autorizacao) -> Value {
        let para_o_aluno = if pedido.maquina_anterior == pedido.maquina_destino {
            NESTE_COMPUTADOR.to_string()
        } else {
            format!(
                "Sua avaliação começou no {}.",
                self.rotulo(&pedido.maquina_anterior)
            )
        };
        self.resposta_aguardando(pedido, &para_o_aluno)
    }

    /// Outro pedido (ou a volta da máquina da prova) tomou o lugar deste: quem esperava fica sabendo.
    fn avisar_substituido(&mut self, pedido: &Autorizacao, agora_em: &str) {
        let destino = pedido.maquina_destino.clone();
        if destino == agora_em {
            return;
        }
        let motivo = format!(
            "Esta matrícula passou a ser usada no {}. Chame o professor.",
            self.rotulo(agora_em)
        );
        self.enviar(&destino, recusa(&motivo));
        self.emitir_maquina(&destino);
    }

    /// Usa a autorização do professor: a prova passa para a máquina que pediu, uma vez só. A
    /// máquina anterior perde o aluno e fica sabendo para onde ele foi.
    fn usar_autorizacao(&mut self, sessao: &Sessao, pedido: &Autorizacao) -> Value {
        match self.banco.consumir_volta(pedido) {
            Ok(true) => {}
            Ok(false) => return self.aguardando(pedido),
            Err(e) => {
                return self.falha_no_registro(&pedido.maquina_destino, &pedido.matricula, &e)
            }
        }
        let (destino, anterior, matricula) = (
            pedido.maquina_destino.clone(),
            pedido.maquina_anterior.clone(),
            pedido.matricula.clone(),
        );
        let (aqui, la) = (
            self.rotulo_completo(&destino),
            self.rotulo_completo(&anterior),
        );
        // O nome que o aluno já informou na outra máquina vem junto, antes de ela soltar o aluno.
        let resposta = self.aceitar(sessao, &destino, &matricula, "", false);
        if anterior != destino {
            self.registrar(&destino, "troca_de_computador", AVISO,
                           &format!("{} trocou de computador com autorização do professor: estava em {la}; agora em {aqui}",
                                    self.quem(sessao, &matricula)),
                           json!({"matricula": matricula, "de": la, "maquina_anterior": anterior, "para": aqui, "pedido": pedido.id}));
            self.soltar(&sessao.id, &anterior, &matricula);
            let motivo = format!("Sua avaliação continua no {}.", self.rotulo(&destino));
            self.enviar(&anterior, recusa(&motivo));
            self.emitir_maquina(&anterior);
        } else {
            self.registrar(
                &destino,
                "participacao_retomada",
                INFO,
                &format!(
                    "{} voltou à avaliação em {aqui} com autorização do professor",
                    self.quem(sessao, &matricula)
                ),
                json!({"matricula": matricula, "pedido": pedido.id}),
            );
        }
        self.emitir_maquina(&destino);
        resposta
    }

    /// A máquina fica com a participação: grava quem está nela, registra a entrada (só na
    /// primeira vez) e devolve a resposta `aluno` aceita.
    fn aceitar(
        &mut self,
        sessao: &Sessao,
        maquina_id: &str,
        matricula: &str,
        nome: &str,
        primeira: bool,
    ) -> Value {
        let conexao = self.conexao_de(maquina_id);
        if let Some(maquina) = self.maquinas.get_mut(maquina_id) {
            maquina.recusada = None;
            maquina.vinculo = Some((matricula.to_string(), conexao));
        }
        let (nome, de_onde) = self.conferir_matricula(maquina_id, matricula, nome, primeira);
        let _ = self.banco.identificar(
            &sessao.id,
            maquina_id,
            Some(matricula),
            Some(&nome),
            None,
            Some(de_onde),
        );
        if primeira {
            let mostrar = |t: &str| {
                if t.is_empty() {
                    "—".to_string()
                } else {
                    t.to_string()
                }
            };
            let conferido = match de_onde {
                origem::WINDOWS => ", nome da conta do Windows, não conferido",
                origem::ALUNO => ", nome informado pelo aluno, não conferido",
                _ => "",
            };
            self.registrar(
                maquina_id,
                "identificacao",
                INFO,
                &format!(
                    "Estudante identificou-se: {} (matrícula {}{conferido})",
                    mostrar(&nome),
                    mostrar(matricula)
                ),
                json!({"matricula": matricula, "nome": nome, "nome_origem": de_onde}),
            );
        }
        self.emitir_maquina(maquina_id);
        // Sem nome (fora da lista e sem nome da conta): o app pede o nome em vez de mostrar o número.
        json!({"t": "aluno", "matricula": matricula, "nome": nome, "pedir_nome": nome.is_empty(), "aceito": true})
    }

    /// Conta do Windows que não é matrícula (genérica do laboratório). O agente anterior à
    /// participação única manda só ela ao reconectar: se a máquina está com uma prova em
    /// andamento, ela continua, sem o aluno digitar de novo. Senão, a resposta sem nome faz o
    /// app pedir a matrícula.
    pub(crate) fn identificar_conta(
        &mut self,
        maquina_id: &str,
        conta: &str,
        como: Como,
    ) -> Option<Value> {
        let sessao = self.sessao.clone()?;
        if como == Como::Legado {
            if let Some(matricula) = self.matricula_na(&sessao.id, maquina_id) {
                let p = self
                    .banco
                    .participacao(&sessao.id, &matricula)
                    .ok()
                    .flatten();
                if p.is_some_and(|p| {
                    p.maquina_id == maquina_id && p.estado == estado_participacao::EM_ANDAMENTO
                }) {
                    return Some(self.aceitar(&sessao, maquina_id, &matricula, "", false));
                }
            }
        }
        let conta: String = conta.chars().take(30).collect();
        Some(json!({"t": "aluno", "matricula": conta, "nome": ""}))
    }

    /// O professor diz quem está na máquina, com a mesma regra de uma participação por
    /// matrícula: a que já começou em outra máquina não muda de máquina por aqui.
    pub(crate) fn identificar_pelo_professor(
        &mut self,
        maquina_id: &str,
        matricula: &str,
        nome: &str,
    ) -> R<()> {
        let Some(sessao) = self.sessao.clone() else {
            return Err("não há avaliação em andamento".into());
        };
        let matricula = matricula.trim();
        if !matricula.is_empty() {
            let mut p = self.banco.participacao(&sessao.id, matricula)?;
            if p.is_none()
                && !self
                    .banco
                    .abrir_participacao(&sessao.id, matricula, maquina_id)?
            {
                p = self.banco.participacao(&sessao.id, matricula)?;
            }
            if let Some(p) = p.filter(|p| p.maquina_id != maquina_id) {
                let la = self.rotulo(&p.maquina_id);
                return Err(match p.estado.as_str() {
                    estado_participacao::ENTREGUE => format!("esta matrícula já entregou a avaliação no {la}"),
                    estado_participacao::EM_ANDAMENTO if self.segura(&sessao.id, &p.maquina_id, matricula) => {
                        format!("esta matrícula já está em uso no {la}")
                    }
                    _ => format!("esta matrícula começou a avaliação no {la}: para continuar aqui, o aluno pede a volta \
                                  neste computador e você autoriza o pedido"),
                });
            }
        }
        let digitado = Some(nome.trim())
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        let de_onde = if digitado.is_none() && sessao.lista.contains_key(matricula) {
            origem::LISTA
        } else {
            origem::PROFESSOR
        };
        let nome = digitado
            .or_else(|| sessao.lista.get(matricula).cloned())
            .unwrap_or_default();
        self.banco.identificar(
            &sessao.id,
            maquina_id,
            Some(matricula),
            Some(&nome),
            None,
            Some(de_onde),
        )?;
        let conexao = self.conexao_de(maquina_id);
        if let Some(maquina) = self.maquinas.get_mut(maquina_id) {
            maquina.recusada = None;
            maquina.vinculo = Some((matricula.to_string(), conexao)).filter(|(m, _)| !m.is_empty());
        }
        let traco = |t: &str| {
            if t.is_empty() {
                "—".to_string()
            } else {
                t.to_string()
            }
        };
        self.registrar(
            maquina_id,
            "identificacao",
            INFO,
            &format!(
                "Professor associou a máquina a {} (matrícula {})",
                traco(&nome),
                traco(matricula)
            ),
            json!({"matricula": matricula, "nome": nome}),
        );
        self.enviar(maquina_id, json!({"t": "aluno", "matricula": matricula, "nome": nome, "aceito": !matricula.is_empty()}));
        self.emitir_maquina(maquina_id);
        Ok(())
    }

    pub(crate) fn pedidos_de_volta(&self) -> Vec<PedidoDeVolta> {
        let Some(sessao) = &self.sessao else {
            return Vec::new();
        };
        self.banco
            .autorizacoes_vivas(&sessao.id)
            .unwrap_or_default()
            .iter()
            .map(|a| self.pedido_publico(sessao, a))
            .collect()
    }

    /// O pedido vivo feito nesta máquina, para o painel.
    pub(crate) fn pedido_em(&self, maquina_id: &str) -> Option<PedidoDeVolta> {
        let sessao = self.sessao.as_ref()?;
        let vivos = self.banco.autorizacoes_vivas(&sessao.id).ok()?;
        vivos
            .iter()
            .rev()
            .find(|a| a.maquina_destino == maquina_id)
            .map(|a| self.pedido_publico(sessao, a))
    }

    fn pedido_publico(&self, sessao: &Sessao, a: &Autorizacao) -> PedidoDeVolta {
        let nome = sessao
            .lista
            .get(&a.matricula)
            .cloned()
            .or_else(|| {
                self.banco
                    .participante(&sessao.id, &a.maquina_anterior)
                    .ok()
                    .flatten()
                    .filter(|p| p.matricula.as_deref() == Some(a.matricula.as_str()))
                    .and_then(|p| p.nome)
            })
            .unwrap_or_default();
        PedidoDeVolta {
            id: a.id.clone(),
            matricula: a.matricula.clone(),
            nome,
            maquina_anterior: a.maquina_anterior.clone(),
            maquina_destino: a.maquina_destino.clone(),
            de: self.rotulo(&a.maquina_anterior),
            para: self.rotulo(&a.maquina_destino),
            motivo: a.motivo.clone(),
            autorizado: a.estado == estado_autorizacao::AUTORIZADA,
            criado: a.criada,
        }
    }

    fn pedido_desta_sessao(&self, pedido_id: &str) -> R<(Sessao, Autorizacao)> {
        let Some(sessao) = self.sessao.clone() else {
            return Err("não há avaliação em andamento".into());
        };
        let pedido = self
            .banco
            .autorizacao(pedido_id)?
            .ok_or("pedido não encontrado")?;
        if pedido.sessao_id != sessao.id {
            return Err("o pedido é de outra avaliação".into());
        }
        Ok((sessao, pedido))
    }

    pub(crate) fn autorizar_volta(&mut self, pedido_id: &str) -> R<()> {
        let (sessao, pedido) = self.pedido_desta_sessao(pedido_id)?;
        let participacao = self
            .banco
            .participacao(&sessao.id, &pedido.matricula)?
            .ok_or("participação não encontrada")?;
        if participacao.estado == estado_participacao::ENTREGUE {
            return Err("o aluno já entregou esta avaliação".into());
        }
        if !self.banco.decidir_volta(
            &pedido.id,
            &[estado_autorizacao::PENDENTE],
            estado_autorizacao::AUTORIZADA,
        )? {
            return Err("este pedido já foi resolvido".into());
        }
        let aqui = self.rotulo_completo(&pedido.maquina_destino);
        self.registrar(
            &pedido.maquina_destino,
            "volta_autorizada",
            INFO,
            &format!(
                "Professor autorizou {} a continuar a avaliação em {aqui}",
                self.quem(&sessao, &pedido.matricula)
            ),
            json!({"matricula": pedido.matricula, "pedido": pedido.id}),
        );
        let conectada = self
            .maquinas
            .get(&pedido.maquina_destino)
            .is_some_and(|m| m.conectada && m.saida.is_some());
        if conectada {
            let mut autorizado = pedido.clone();
            autorizado.estado = estado_autorizacao::AUTORIZADA.into();
            let resposta = self.usar_autorizacao(&sessao, &autorizado);
            self.enviar(&pedido.maquina_destino, resposta);
        }
        self.emitir_maquina(&pedido.maquina_destino);
        Ok(())
    }

    pub(crate) fn recusar_volta(&mut self, pedido_id: &str) -> R<()> {
        let (sessao, pedido) = self.pedido_desta_sessao(pedido_id)?;
        if !self.banco.decidir_volta(
            &pedido.id,
            &[estado_autorizacao::PENDENTE, estado_autorizacao::AUTORIZADA],
            estado_autorizacao::RECUSADA,
        )? {
            return Err("este pedido já foi resolvido".into());
        }
        let aqui = self.rotulo_completo(&pedido.maquina_destino);
        self.registrar(
            &pedido.maquina_destino,
            "volta_recusada",
            AVISO,
            &format!(
                "Professor não autorizou {} a continuar a avaliação em {aqui}",
                self.quem(&sessao, &pedido.matricula)
            ),
            json!({"matricula": pedido.matricula, "pedido": pedido.id}),
        );
        // A máquina que pediu fica sem o aluno, mesmo que seja a da prova.
        self.soltar(&sessao.id, &pedido.maquina_destino, &pedido.matricula);
        self.enviar(&pedido.maquina_destino, recusa(NAO_AUTORIZOU));
        self.emitir_maquina(&pedido.maquina_destino);
        Ok(())
    }

    // ------------------------------------------------------------------ eventos do aluno

    /// Se a entrega desta máquina vale para a participação.
    pub(crate) fn conferir_entrega(&mut self, sessao_id: &str, maquina_id: &str) -> Entrega {
        let matricula = match self.banco.participante(sessao_id, maquina_id) {
            Ok(p) => p.and_then(|p| p.matricula).filter(|m| !m.is_empty()),
            Err(_) => return Entrega::Falha,
        };
        let Some(matricula) = matricula else {
            return Entrega::NaoVale;
        };
        match self.banco.participacao(sessao_id, &matricula) {
            Err(_) => Entrega::Falha,
            Ok(Some(p)) if p.estado == estado_participacao::ENTREGUE => {
                Entrega::Repetida(matricula)
            }
            Ok(Some(p))
                if p.maquina_id == maquina_id && p.estado == estado_participacao::EM_ANDAMENTO =>
            {
                Entrega::Vale(matricula)
            }
            Ok(Some(_)) => Entrega::NaoVale,
            // Aluno identificado antes de haver participação (registro de uma versão anterior).
            Ok(None) => match self
                .banco
                .abrir_participacao(sessao_id, &matricula, maquina_id)
            {
                Ok(_) => Entrega::Vale(matricula),
                Err(_) => Entrega::Falha,
            },
        }
    }

    /// Entrega repetida: a máquina recebe o que já está registrado.
    pub(crate) fn responder_entrega(&mut self, sessao_id: &str, maquina_id: &str, matricula: &str) {
        if let Ok(Some(p)) = self.banco.participacao(sessao_id, matricula) {
            self.enviar(maquina_id, json!({"t": "entrega", "matricula": matricula, "estado": p.estado,
                                           "entregue_em": p.entregue_em, "maquina": self.rotulo(&p.maquina_id)}));
        }
    }

    /// "Estou ciente" na máquina da participação.
    pub(crate) fn confirmar_participacao(&mut self, maquina_id: &str) {
        let Some(sessao_id) = self.sessao.as_ref().map(|s| s.id.clone()) else {
            return;
        };
        if let Some(matricula) = self.matricula_na(&sessao_id, maquina_id) {
            let _ = self
                .banco
                .confirmar_participacao(&sessao_id, &matricula, maquina_id);
        }
    }

    /// "Não sou eu" antes de ler o aviso: a entrada não era desse aluno (conta do Windows de outra
    /// pessoa). A participação que acabou de nascer some, e a máquina fica sem ele.
    pub(crate) fn negar_participacao(&mut self, maquina_id: &str) {
        let Some(sessao_id) = self.sessao.as_ref().map(|s| s.id.clone()) else {
            return;
        };
        let Some(matricula) = self.matricula_na(&sessao_id, maquina_id) else {
            return;
        };
        if self
            .banco
            .desfazer_participacao(&sessao_id, &matricula, maquina_id)
            .unwrap_or(false)
        {
            let _ =
                self.banco
                    .identificar(&sessao_id, maquina_id, Some(""), Some(""), None, Some(""));
            if let Some(maquina) = self.maquinas.get_mut(maquina_id) {
                maquina.vinculo = None;
            }
            self.emitir_maquina(maquina_id);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::banco::Banco;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::mpsc::{self, Receiver};

    const X: &str = "20231234";

    /// Núcleo com uma avaliação aberta e três máquinas conectadas no LAB03 (PC 1 a 3), cada
    /// uma com a fila de saída num canal, para ver o que a central manda.
    struct Sala {
        nucleo: Nucleo,
        pasta: PathBuf,
        caixas: HashMap<String, Receiver<Value>>,
    }

    impl Drop for Sala {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.pasta);
        }
    }

    fn sala(nome: &str) -> Sala {
        let pasta = std::env::temp_dir().join(format!(
            "atalaia-participacao-{nome}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let banco = Banco::abrir(&pasta.join("atalaia.db")).unwrap();
        for pc in 1..=3 {
            banco
                .registrar_maquina(
                    &format!("pc{pc}"),
                    &format!("DESKTOP-{pc}"),
                    "Windows",
                    "0.5.0",
                    Some(&("LAB03".into(), pc)),
                )
                .unwrap();
        }
        let lista = [(X.to_string(), "Ana Lima".to_string())].into();
        let sessao = banco
            .criar_sessao("Prova", "TADS", "Prof", 60, json!({}), lista)
            .unwrap();
        let mut sala = Sala {
            nucleo: montar(banco, Some(sessao)),
            pasta,
            caixas: HashMap::new(),
        };
        for pc in 1..=3 {
            sala.voltou(&format!("pc{pc}"));
        }
        sala
    }

    fn montar(banco: Banco, sessao: Option<Sessao>) -> Nucleo {
        let maquinas = banco
            .maquinas()
            .unwrap()
            .into_iter()
            .map(|m| (m.id.clone(), Maquina::nova(m)))
            .collect();
        let (avisar, _) = mpsc::channel();
        Nucleo {
            banco,
            maquinas,
            sessao,
            pendentes: HashMap::new(),
            janelas: HashMap::new(),
            proxima_conexao: 1,
            avisar,
        }
    }

    impl Sala {
        fn sessao(&self) -> String {
            self.nucleo.sessao.as_ref().unwrap().id.clone()
        }

        /// Nova conexão da máquina (reconexão, agente reiniciado, computador religado).
        fn voltou(&mut self, id: &str) {
            let (entrada, saida) = mpsc::channel();
            let conexao = self.nucleo.proxima_conexao;
            self.nucleo.proxima_conexao += 1;
            let maquina = self.nucleo.maquinas.get_mut(id).unwrap();
            maquina.saida = Some(entrada);
            maquina.conexao = conexao;
            maquina.conectada = true;
            maquina.caiu_em = None;
            self.caixas.insert(id.to_string(), saida);
        }

        /// A máquina caiu há `ha` segundos.
        fn caiu(&mut self, id: &str, ha: f64) {
            let maquina = self.nucleo.maquinas.get_mut(id).unwrap();
            maquina.conectada = false;
            maquina.saida = None;
            maquina.conexao = 0;
            maquina.caiu_em = Some(agora() - ha);
        }

        fn identificar(&mut self, id: &str, como: Como) -> Value {
            self.nucleo.identificar(id, X, "", como).unwrap()
        }

        /// O que a central mandou à máquina desde a última olhada.
        fn caixa(&self, id: &str) -> Vec<Value> {
            self.caixas
                .get(id)
                .map(|c| c.try_iter().collect())
                .unwrap_or_default()
        }

        fn eventos(&self, tipo: &str) -> usize {
            self.nucleo
                .banco
                .eventos(&self.sessao(), None)
                .unwrap()
                .iter()
                .filter(|e| e.tipo == tipo)
                .count()
        }

        fn participacao(&self) -> Participacao {
            self.nucleo
                .banco
                .participacao(&self.sessao(), X)
                .unwrap()
                .unwrap()
        }

        fn matricula_em(&self, id: &str) -> Option<String> {
            self.nucleo.matricula_na(&self.sessao(), id)
        }

        fn evento_do_aluno(&mut self, id: &str, evento_id: &str, tipo: &str) -> Vec<String> {
            let evento = json!({"id": evento_id, "sessao_id": self.sessao(), "ts": agora(), "tipo": tipo, "gravidade": "info",
                                "descricao": "x", "detalhes": {}});
            self.nucleo.receber_eventos(id, &[evento])
        }

        fn pedido(&self) -> PedidoDeVolta {
            self.nucleo
                .pedidos_de_volta()
                .pop()
                .expect("pedido de volta")
        }
    }

    fn aceita(resposta: &Value) -> bool {
        resposta["aceito"] == true && resposta["matricula"] == X
    }

    fn aguardando(resposta: &Value) -> bool {
        resposta["aguardando"] == true
            && resposta["matricula_pedida"] == X
            && resposta.get("aceito").is_none()
    }

    #[test]
    fn duas_primeiras_entradas_viram_uma_participacao() {
        let mut s = sala("primeiras");
        assert!(aceita(&s.identificar("pc1", Como::Pedido)));
        let segunda = s.identificar("pc2", Como::Pedido);
        assert_eq!(
            segunda["motivo"],
            "Esta matrícula já está em uso no LAB03-PC01. Chame o professor."
        );
        assert_eq!(s.nucleo.banco.participacoes(&s.sessao()).unwrap().len(), 1);
        assert_eq!(s.participacao().maquina_id, "pc1");
        assert_eq!(
            (
                s.eventos("identificacao"),
                s.eventos("matricula_em_uso"),
                s.eventos("volta_pedida")
            ),
            (1, 1, 0)
        );
    }

    #[test]
    fn repetir_na_mesma_conexao_e_reconectar_continuam_a_prova() {
        let mut s = sala("mesma");
        assert!(aceita(&s.identificar("pc1", Como::Pedido)));
        // Repetida na mesma conexão (o aluno digitou de novo, o login reenviou).
        assert!(aceita(&s.identificar("pc1", Como::Pedido)));
        // Linha caiu e voltou: o agente diz que continua com o aluno, ou é anterior a isso.
        s.caiu("pc1", 3.0);
        s.voltou("pc1");
        assert!(aceita(&s.identificar("pc1", Como::Retomada)));
        s.voltou("pc1");
        assert!(aceita(&s.identificar("pc1", Como::Legado)));
        assert_eq!(
            (s.eventos("identificacao"), s.eventos("volta_pedida")),
            (1, 0)
        );
        assert_eq!(s.participacao().estado, estado_participacao::EM_ANDAMENTO);
    }

    #[test]
    fn reinicio_na_mesma_maquina_espera_o_professor() {
        let mut s = sala("reinicio");
        s.identificar("pc1", Como::Pedido);
        s.voltou("pc1");
        let resposta = s.identificar("pc1", Como::Pedido);
        assert!(aguardando(&resposta), "{resposta}");
        assert_eq!(resposta["motivo"], NESTE_COMPUTADOR);
        assert_eq!(s.participacao().estado, estado_participacao::AGUARDANDO);
        let pedido = s.pedido();
        assert_eq!(
            (pedido.de.as_str(), pedido.para.as_str()),
            ("LAB03-PC01", "LAB03-PC01")
        );
        // A reconexão da máquina que espera não restaura sozinha, nem dizendo que é retomada.
        s.voltou("pc1");
        assert!(aguardando(&s.identificar("pc1", Como::Retomada)));
        assert_eq!(s.eventos("volta_pedida"), 1);
        s.caixa("pc1");
        s.nucleo.autorizar_volta(&pedido.id).unwrap();
        assert!(
            s.caixa("pc1").iter().any(aceita),
            "a máquina conectada recebe a volta na hora"
        );
        assert_eq!(s.participacao().estado, estado_participacao::EM_ANDAMENTO);
        assert_eq!(
            (
                s.eventos("volta_autorizada"),
                s.eventos("participacao_retomada")
            ),
            (1, 1)
        );
        assert!(s.nucleo.pedidos_de_volta().is_empty());
    }

    #[test]
    fn autorizada_em_outra_maquina_a_anterior_perde_o_aluno() {
        let mut s = sala("troca");
        s.identificar("pc1", Como::Pedido);
        s.caiu("pc1", 300.0);
        assert!(aguardando(&s.identificar("pc2", Como::Pedido)));
        let pedido = s.pedido();
        assert!(
            pedido.motivo.contains("desconectada há 5 min"),
            "{}",
            pedido.motivo
        );
        s.nucleo.autorizar_volta(&pedido.id).unwrap();
        assert!(s.caixa("pc2").iter().any(aceita));
        let p = s.participacao();
        assert_eq!(
            (p.estado.as_str(), p.maquina_id.as_str()),
            (estado_participacao::EM_ANDAMENTO, "pc2")
        );
        assert_eq!(
            (s.matricula_em("pc1"), s.matricula_em("pc2").as_deref()),
            (None, Some(X))
        );
        assert_eq!(s.eventos("troca_de_computador"), 1);

        // A máquina antiga volta: fica sabendo para onde a prova foi e não age mais por ela.
        s.voltou("pc1");
        let resposta = s.identificar("pc1", Como::Retomada);
        assert_eq!(resposta["motivo"], "Sua avaliação continua no LAB03-PC02.");
        assert!(resposta.get("aceito").is_none());
        s.evento_do_aluno("pc1", "entrega-velha", "entrega");
        assert_eq!(s.eventos("entrega"), 0, "entrega da máquina antiga contou");
        assert_eq!(s.participacao().maquina_id, "pc2");
        // Contagem por participação: a aluna que trocou de máquina conta uma vez.
        s.evento_do_aluno("pc2", "entrega-nova", "entrega");
        let resumo = s.nucleo.banco.sessoes().unwrap().remove(0);
        assert_eq!((resumo.presentes, resumo.entregas), (1, 1));
    }

    #[test]
    fn recusar_deixa_a_maquina_sem_o_aluno() {
        let mut s = sala("recusa");
        s.identificar("pc1", Como::Pedido);
        s.caiu("pc1", 300.0);
        s.identificar("pc2", Como::Pedido);
        let pedido = s.pedido();
        s.nucleo.recusar_volta(&pedido.id).unwrap();
        assert!(s
            .caixa("pc2")
            .iter()
            .any(|m| m["recusado"] == true && m["motivo"] == NAO_AUTORIZOU));
        assert_eq!(s.eventos("volta_recusada"), 1);
        assert!(s.nucleo.pedidos_de_volta().is_empty());
        assert!(s.nucleo.recusar_volta(&pedido.id).is_err());
        assert!(
            s.nucleo.autorizar_volta(&pedido.id).is_err(),
            "pedido recusado foi autorizado depois"
        );
        assert_eq!(s.nucleo.maquinas["pc2"].recusada.as_deref(), Some(X));
        assert_ne!(s.matricula_em("pc2").as_deref(), Some(X));
        // A máquina da prova, de volta só da queda da linha, continua.
        s.voltou("pc1");
        assert!(aceita(&s.identificar("pc1", Como::Retomada)));
    }

    #[test]
    fn autorizacao_vale_uma_vez_e_so_para_quem_pediu() {
        let mut s = sala("uma-vez");
        s.identificar("pc1", Como::Pedido);
        s.caiu("pc1", 300.0);
        s.identificar("pc2", Como::Pedido);
        let para_pc2 = s.pedido();
        // Autorizada com o PC 2 fora do ar: fica guardada para ele.
        s.caiu("pc2", 1.0);
        s.nucleo.autorizar_volta(&para_pc2.id).unwrap();
        // Outra máquina não usa a autorização do PC 2: o pedido dela toma o lugar.
        let resposta = s.identificar("pc3", Como::Pedido);
        assert!(aguardando(&resposta));
        assert_eq!(s.pedido().maquina_destino, "pc3");
        assert_eq!(
            s.nucleo
                .banco
                .autorizacao(&para_pc2.id)
                .unwrap()
                .unwrap()
                .estado,
            estado_autorizacao::SUBSTITUIDA
        );
        s.voltou("pc2");
        assert!(
            aguardando(&s.identificar("pc2", Como::Pedido)),
            "autorização substituída ainda valeu"
        );
        // Autorizado e usado pelo PC 2: não serve uma segunda vez.
        let para_pc2 = s.pedido();
        s.nucleo.autorizar_volta(&para_pc2.id).unwrap();
        assert!(s.caixa("pc2").iter().any(aceita));
        assert_eq!(
            s.nucleo
                .banco
                .autorizacao(&para_pc2.id)
                .unwrap()
                .unwrap()
                .estado,
            estado_autorizacao::CONSUMIDA
        );
        assert!(s.nucleo.autorizar_volta(&para_pc2.id).is_err());
        s.voltou("pc2");
        assert!(
            aguardando(&s.identificar("pc2", Como::Pedido)),
            "a mesma autorização valeu duas vezes"
        );
    }

    #[test]
    fn central_religada_lembra_o_pedido_autorizado() {
        let mut s = sala("religada");
        s.identificar("pc1", Como::Pedido);
        s.caiu("pc1", 300.0);
        s.identificar("pc2", Como::Pedido);
        let pedido = s.pedido();
        s.caiu("pc2", 1.0);
        s.nucleo.autorizar_volta(&pedido.id).unwrap();
        // O painel fecha e abre: o núcleo novo só tem o banco.
        let sessao = s.nucleo.sessao.clone();
        let banco = Banco::abrir(&s.pasta.join("atalaia.db")).unwrap();
        s.nucleo = montar(banco, sessao);
        for pc in 1..=3 {
            s.voltou(&format!("pc{pc}"));
        }
        assert!(s.nucleo.pedidos_de_volta()[0].autorizado);
        assert!(aceita(&s.identificar("pc2", Como::Pedido)));
        assert_eq!(s.participacao().maquina_id, "pc2");
        assert_eq!(
            s.nucleo
                .banco
                .autorizacao(&pedido.id)
                .unwrap()
                .unwrap()
                .estado,
            estado_autorizacao::CONSUMIDA
        );
    }

    #[test]
    fn entrega_e_final_e_repetir_devolve_o_registrado() {
        let mut s = sala("entrega");
        s.identificar("pc1", Como::Pedido);
        assert_eq!(
            s.evento_do_aluno("pc1", "e1", "entrega"),
            vec!["e1".to_string()]
        );
        let entregue_em = s.participacao().entregue_em;
        assert!(entregue_em.is_some());
        // Duplo clique, reenvio com o mesmo id ou com outro, de outra conexão.
        s.evento_do_aluno("pc1", "e1", "entrega");
        s.evento_do_aluno("pc1", "e2", "entrega");
        s.voltou("pc1");
        s.evento_do_aluno("pc1", "e3", "entrega");
        assert_eq!(s.eventos("entrega"), 1);
        assert_eq!(s.participacao().entrega_id.as_deref(), Some("e1"));
        let respostas: Vec<Value> = s
            .caixa("pc1")
            .into_iter()
            .filter(|m| m["t"] == "entrega")
            .collect();
        assert!(
            !respostas.is_empty()
                && respostas
                    .iter()
                    .all(|m| m["entregue_em"].as_f64() == entregue_em)
        );
        assert_eq!(s.nucleo.banco.sessoes().unwrap().remove(0).entregas, 1);
        // Outra máquina, ou a mesma depois de reiniciar: recusada, com alerta.
        let resposta = s.identificar("pc2", Como::Pedido);
        assert_eq!(
            (resposta["recusado"].as_bool(), resposta["motivo"].as_str()),
            (Some(true), Some(JA_ENTREGOU))
        );
        s.voltou("pc1");
        assert_eq!(s.identificar("pc1", Como::Pedido)["motivo"], JA_ENTREGOU);
        assert_eq!(s.eventos("identificacao_apos_entrega"), 2);
        assert!(s.nucleo.pedidos_de_volta().is_empty());
        assert_eq!(s.participacao().estado, estado_participacao::ENTREGUE);
        // A máquina da entrega só reconectando: nada muda, sem alerta.
        s.voltou("pc1");
        assert!(aceita(&s.identificar("pc1", Como::Retomada)));
        assert_eq!(s.eventos("identificacao_apos_entrega"), 2);
    }

    #[test]
    fn maquina_da_prova_que_volta_cancela_o_pedido_de_outra() {
        let mut s = sala("volta-da-linha");
        s.identificar("pc1", Como::Pedido);
        s.caiu("pc1", 300.0);
        s.identificar("pc2", Como::Pedido);
        let pedido = s.pedido();
        // Só a linha do PC 1 tinha caído: ele volta com o aluno, e quem pediu fica sabendo.
        s.voltou("pc1");
        assert!(aceita(&s.identificar("pc1", Como::Retomada)));
        assert_eq!(
            s.nucleo
                .banco
                .autorizacao(&pedido.id)
                .unwrap()
                .unwrap()
                .estado,
            estado_autorizacao::SUBSTITUIDA
        );
        assert!(s.caixa("pc2").iter().any(|m| m["motivo"]
            == "Esta matrícula passou a ser usada no LAB03-PC01. Chame o professor."));
        assert!(s.nucleo.autorizar_volta(&pedido.id).is_err());
        s.evento_do_aluno("pc1", "fim", "entrega");
        assert_eq!(s.identificar("pc2", Como::Pedido)["motivo"], JA_ENTREGOU);
    }

    #[test]
    fn professor_nao_muda_a_prova_de_maquina() {
        let mut s = sala("professor");
        s.identificar("pc1", Como::Pedido);
        let erro = s
            .nucleo
            .identificar_pelo_professor("pc2", X, "")
            .unwrap_err();
        assert!(erro.contains("em uso no LAB03-PC01"), "{erro}");
        s.caiu("pc1", 300.0);
        s.identificar("pc2", Como::Pedido);
        // Nem com o pedido aberto para a mesma máquina: a autorização é explícita.
        assert!(s.nucleo.identificar_pelo_professor("pc2", X, "").is_err());
        assert_eq!(s.participacao().maquina_id, "pc1");
        assert_eq!(s.participacao().estado, estado_participacao::AGUARDANDO);
        // Na máquina da prova, o professor corrige o nome.
        s.nucleo
            .identificar_pelo_professor("pc1", X, "Ana L. Lima")
            .unwrap();
        // Matrícula nova: o professor pode começar a participação.
        s.nucleo
            .identificar_pelo_professor("pc3", "20239999", "Bruno")
            .unwrap();
        assert_eq!(
            s.nucleo
                .banco
                .participacao(&s.sessao(), "20239999")
                .unwrap()
                .unwrap()
                .maquina_id,
            "pc3"
        );
    }

    #[test]
    fn nao_sou_eu_antes_do_aviso_desfaz_a_entrada() {
        let mut s = sala("nao-sou-eu");
        s.identificar("pc1", Como::Pedido); // conta do Windows de outra pessoa
        s.evento_do_aluno("pc1", "n1", "nao_sou_eu");
        assert!(s
            .nucleo
            .banco
            .participacao(&s.sessao(), X)
            .unwrap()
            .is_none());
        assert_eq!(s.matricula_em("pc1"), None);
        assert!(aceita(&s.identificar("pc2", Como::Pedido)));
        // Depois do "Estou ciente", "Não sou eu" não apaga a prova (o professor confere o aviso).
        s.evento_do_aluno("pc2", "c1", "aviso_aceito");
        s.evento_do_aluno("pc2", "n2", "nao_sou_eu");
        assert_eq!(s.participacao().maquina_id, "pc2");
    }

    #[test]
    fn fim_da_avaliacao_invalida_pedidos_e_a_nova_aceita_a_primeira_entrada() {
        let mut s = sala("nova");
        s.identificar("pc1", Como::Pedido);
        s.voltou("pc1");
        s.identificar("pc1", Como::Pedido);
        let pedido = s.pedido();
        let antiga = s.sessao();
        s.nucleo.encerrar_sessao(false).unwrap();
        assert_eq!(
            s.nucleo
                .banco
                .autorizacao(&pedido.id)
                .unwrap()
                .unwrap()
                .estado,
            estado_autorizacao::INVALIDADA
        );
        assert!(
            s.nucleo.identificar("pc2", X, "", Como::Pedido).is_none(),
            "entrada com a avaliação encerrada"
        );
        let lista = [(X.to_string(), "Ana Lima".to_string())].into();
        s.nucleo.sessao = Some(
            s.nucleo
                .banco
                .criar_sessao("Prova 2", "TADS", "Prof", 60, json!({}), lista)
                .unwrap(),
        );
        assert!(aceita(&s.identificar("pc2", Como::Pedido)));
        assert!(
            s.nucleo.autorizar_volta(&pedido.id).is_err(),
            "pedido da avaliação anterior"
        );
        assert_eq!(
            s.nucleo
                .banco
                .participacao(&antiga, X)
                .unwrap()
                .unwrap()
                .estado,
            estado_participacao::AGUARDANDO
        );
    }
}
