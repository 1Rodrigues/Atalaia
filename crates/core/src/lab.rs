//! Laboratórios: a planta das máquinas e os lugares sem computador. Dois formatos: fileiras
//! (dois lados com um corredor no meio) e em U (máquinas nas paredes, abertas para a mesa).
//! O professor escolhe, edita e cria laboratórios ao preparar a avaliação.

use crate::model::{Assento, Lado};

/// Limites do editor: cabem na grade do painel sem rolar demais.
pub const MAX_FILEIRAS: u8 = 10;
pub const MAX_POR_LADO: u8 = 5;

/// Como as máquinas ficam na sala.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato {
    /// Fileiras de frente para a mesa, com um corredor no meio.
    Fileiras,
    /// Nas paredes: lateral esquerda, fundo e lateral direita, abertas para a mesa.
    /// `fileiras` é quantas máquinas cabem em cada lateral e `esquerda`, a largura do fundo.
    U,
}

/// Onde fica a mesa do professor, na frente da sala.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mesa {
    Esquerda,
    Centro,
    Direita,
}

impl Formato {
    fn codigo(self) -> &'static str {
        match self {
            Formato::Fileiras => "fileiras",
            Formato::U => "u",
        }
    }
    pub fn de_codigo(c: &str) -> Option<Self> {
        match c {
            "fileiras" => Some(Formato::Fileiras),
            "u" => Some(Formato::U),
            _ => None,
        }
    }
}

impl Mesa {
    fn codigo(self) -> &'static str {
        match self {
            Mesa::Esquerda => "esquerda",
            Mesa::Centro => "centro",
            Mesa::Direita => "direita",
        }
    }
    pub fn de_codigo(c: &str) -> Option<Self> {
        match c {
            "esquerda" => Some(Mesa::Esquerda),
            "centro" => Some(Mesa::Centro),
            "direita" => Some(Mesa::Direita),
            _ => None,
        }
    }
}

/// Largura máxima do fundo no formato em U (sem corredor, cabe mais máquinas por linha).
pub const MAX_LARGURA_U: u8 = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Laboratorio {
    pub id: u32,
    pub nome: String,
    /// Prefixo do nome das máquinas: "LAB03" → "LAB03-PC01".
    pub prefixo: String,
    pub fileiras: u8,
    pub esquerda: u8,
    pub direita: u8,
    /// Lugares sem máquina (fileira e coluna a partir de 0; a coluna conta a esquerda e depois a direita).
    pub vazias: Vec<(u8, u8)>,
    pub formato: Formato,
    pub mesa: Mesa,
}

impl Laboratorio {
    pub fn colunas(&self) -> u8 {
        self.esquerda + self.direita
    }

    /// O lugar existe na planta. No U, o meio da sala não é lugar: só as paredes.
    pub fn e_lugar(&self, fileira: u8, coluna: u8) -> bool {
        if fileira >= self.fileiras || coluna >= self.colunas() {
            return false;
        }
        match self.formato {
            Formato::Fileiras => true,
            Formato::U => {
                coluna == 0 || coluna + 1 == self.colunas() || fileira + 1 == self.fileiras
            }
        }
    }

    pub fn tem_pc(&self, fileira: u8, coluna: u8) -> bool {
        self.e_lugar(fileira, coluna) && !self.vazias.contains(&(fileira, coluna))
    }

    pub fn maquinas(&self) -> usize {
        self.celulas().iter().filter(|&&c| c >= 0).count()
    }

    /// Para cada lugar da planta (fileira a fileira, da esquerda para a direita), o índice da
    /// máquina, -1 quando o lugar não tem computador e -2 quando nem é lugar (o meio do U).
    pub fn celulas(&self) -> Vec<i32> {
        let mut n = 0;
        let mut v = Vec::with_capacity(self.fileiras as usize * self.colunas() as usize);
        for f in 0..self.fileiras {
            for c in 0..self.colunas() {
                if self.tem_pc(f, c) {
                    v.push(n);
                    n += 1;
                } else if self.e_lugar(f, c) {
                    v.push(-1);
                } else {
                    v.push(-2);
                }
            }
        }
        v
    }

    /// As máquinas, numeradas na ordem da planta.
    pub fn assentos(&self) -> Vec<Assento> {
        let mut v = Vec::new();
        for f in 0..self.fileiras {
            for c in 0..self.colunas() {
                if !self.tem_pc(f, c) {
                    continue;
                }
                let id = v.len();
                let (lado, posicao) = if c < self.esquerda {
                    (Lado::Esquerdo, c)
                } else {
                    (Lado::Direito, c - self.esquerda)
                };
                v.push(Assento {
                    id,
                    fileira: f + 1,
                    lado,
                    posicao,
                    pc: format!("{}-PC{:02}", self.prefixo, id + 1),
                });
            }
        }
        v
    }

    /// Põe ou tira o computador de um lugar. Nunca deixa o laboratório sem nenhuma máquina.
    pub fn alternar(&mut self, fileira: u8, coluna: u8) {
        if let Some(p) = self.vazias.iter().position(|&x| x == (fileira, coluna)) {
            self.vazias.remove(p);
        } else if self.tem_pc(fileira, coluna) && self.maquinas() > 1 {
            self.vazias.push((fileira, coluna));
        }
    }

    /// Muda o tamanho da planta. Lugares vazios que saem da planta são esquecidos; os que
    /// ficam do lado direito acompanham a mudança de colunas do lado esquerdo.
    pub fn redimensionar(&mut self, fileiras: u8, esquerda: u8, direita: u8) {
        let fileiras = fileiras.clamp(1, MAX_FILEIRAS);
        // No U só há a largura do fundo (sem corredor); precisa de pelo menos duas paredes.
        let (esquerda, direita) = match self.formato {
            Formato::Fileiras => (esquerda.min(MAX_POR_LADO), direita.min(MAX_POR_LADO)),
            Formato::U => (esquerda.clamp(2, MAX_LARGURA_U), 0),
        };
        if esquerda + direita == 0 {
            return;
        }
        let antes = self.esquerda;
        self.vazias = self
            .vazias
            .iter()
            .filter_map(|&(f, c)| {
                let c = if c < antes {
                    (c < esquerda).then_some(c)?
                } else {
                    c - antes + esquerda
                };
                (f < fileiras && c < esquerda + direita).then_some((f, c))
            })
            .collect();
        self.fileiras = fileiras;
        self.esquerda = esquerda;
        self.direita = direita;
        // No U, o que caiu no meio da sala deixa de ser lugar.
        let lab = self.clone();
        self.vazias.retain(|&(f, c)| lab.e_lugar(f, c));
        // Uma planta só de lugares vazios não serve: devolve a primeira máquina.
        if self.maquinas() == 0 {
            self.vazias.clear();
        }
    }

    /// Troca o formato mantendo um tamanho que faça sentido no novo.
    pub fn mudar_formato(&mut self, formato: Formato) {
        if self.formato == formato {
            return;
        }
        self.formato = formato;
        self.vazias.clear();
        match formato {
            Formato::U => {
                let largura = self.colunas().clamp(4, MAX_LARGURA_U);
                self.redimensionar(self.fileiras.max(3), largura, 0);
            }
            Formato::Fileiras => {
                let lado = (self.esquerda / 2).clamp(1, MAX_POR_LADO);
                self.redimensionar(self.fileiras, lado, lado);
            }
        }
    }

    /// Resumo curto: "42 máquinas · 7 fileiras" ou "18 máquinas · em U".
    pub fn resumo(&self) -> String {
        let m = self.maquinas();
        let f = self.fileiras;
        format!(
            "{} · {}",
            if m == 1 {
                "1 máquina".to_string()
            } else {
                format!("{m} máquinas")
            },
            match self.formato {
                Formato::U => "em U".to_string(),
                Formato::Fileiras if f == 1 => "1 fileira".to_string(),
                Formato::Fileiras => format!("{f} fileiras"),
            }
        )
    }
}

fn fileiras(id: u32, numero: &str, mesa: Mesa) -> Laboratorio {
    Laboratorio {
        id,
        nome: format!("Laboratório {numero}"),
        prefixo: format!("LAB{numero}"),
        fileiras: 7,
        esquerda: 3,
        direita: 3,
        vazias: vec![],
        formato: Formato::Fileiras,
        mesa,
    }
}

/// Os laboratórios do campus que já vêm cadastrados: quatro em fileiras (a mesa do professor
/// na esquerda, só no 04 na direita) e o de Redes, com as máquinas nas paredes, em U.
/// O número de máquinas é uma estimativa: o professor ajusta no editor.
pub fn padrao() -> Vec<Laboratorio> {
    vec![
        fileiras(1, "01", Mesa::Esquerda),
        fileiras(2, "02", Mesa::Esquerda),
        fileiras(3, "03", Mesa::Esquerda),
        fileiras(4, "04", Mesa::Direita),
        Laboratorio {
            id: 5,
            nome: "Laboratório de Redes".into(),
            prefixo: "REDES".into(),
            fileiras: 6,
            esquerda: 8,
            direita: 0,
            vazias: vec![],
            formato: Formato::U,
            mesa: Mesa::Centro,
        },
    ]
}

/// Laboratórios de um PC da mesa: só o dele, achado pelo prefixo entre os cadastrados, ou entre
/// os de fábrica. Um prefixo que não existe vira um laboratório novo em fileiras (o professor
/// ajusta a planta no editor).
pub fn so_o_da_mesa(labs: Vec<Laboratorio>, prefixo: &str) -> Vec<Laboratorio> {
    let prefixo = prefixo.trim().to_uppercase();
    let achado = labs
        .into_iter()
        .find(|l| l.prefixo.eq_ignore_ascii_case(&prefixo))
        .or_else(|| {
            padrao()
                .into_iter()
                .find(|l| l.prefixo.eq_ignore_ascii_case(&prefixo))
        });
    vec![achado.unwrap_or_else(|| {
        let mut novo = fileiras(1, "", Mesa::Esquerda);
        novo.nome = format!("Laboratório {prefixo}");
        novo.prefixo = prefixo;
        novo
    })]
}

/// Uma linha por laboratório: `id|nome|prefixo|fileiras|esquerda|direita|f.c,f.c|formato|mesa`.
pub fn escrever(labs: &[Laboratorio]) -> String {
    labs.iter()
        .map(|l| {
            let vazias: Vec<String> = l.vazias.iter().map(|(f, c)| format!("{f}.{c}")).collect();
            format!(
                "{}|{}|{}|{}|{}|{}|{}|{}|{}\n",
                l.id,
                l.nome.replace('|', " "),
                l.prefixo.replace('|', " "),
                l.fileiras,
                l.esquerda,
                l.direita,
                vazias.join(","),
                l.formato.codigo(),
                l.mesa.codigo()
            )
        })
        .collect()
}

/// Lê o que `escrever` gravou. Linhas estragadas são ignoradas; sem nenhuma válida, volta ao padrão.
/// Um arquivo do formato antigo (sem formato e mesa) também volta ao padrão, que agora traz
/// os cinco laboratórios do campus.
pub fn ler(texto: &str) -> Vec<Laboratorio> {
    if texto.lines().any(|l| l.split('|').count() == 7) {
        return padrao();
    }
    let labs: Vec<Laboratorio> = texto
        .lines()
        .filter_map(|linha| {
            let p: Vec<&str> = linha.split('|').collect();
            if p.len() != 9 {
                return None;
            }
            let formato = Formato::de_codigo(p[7].trim())?;
            let mesa = Mesa::de_codigo(p[8].trim())?;
            let (fileiras, esquerda, direita): (u8, u8, u8) =
                (p[3].parse().ok()?, p[4].parse().ok()?, p[5].parse().ok()?);
            if formato == Formato::Fileiras
                && esquerda.min(MAX_POR_LADO) + direita.min(MAX_POR_LADO) == 0
            {
                return None;
            }
            let mut l = Laboratorio {
                id: p[0].parse().ok()?,
                nome: p[1].trim().to_string(),
                prefixo: p[2].trim().to_string(),
                fileiras: fileiras.clamp(1, MAX_FILEIRAS),
                esquerda,
                direita,
                formato,
                mesa,
                vazias: p[6]
                    .split(',')
                    .filter_map(|x| {
                        let (f, c) = x.split_once('.')?;
                        Some((f.parse().ok()?, c.parse().ok()?))
                    })
                    .collect(),
            };
            // Mesmo tamanho: só descarta o que estiver fora da planta.
            l.redimensionar(l.fileiras, l.esquerda, l.direita);
            (!l.nome.is_empty()).then_some(l)
        })
        .collect();
    if labs.is_empty() { padrao() } else { labs }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn numera_pulando_lugares_vazios() {
        let mut lab = padrao()[0].clone();
        lab.redimensionar(5, 4, 4);
        lab.vazias = vec![(4, 0), (4, 7)];
        let lab = &lab;
        assert_eq!(lab.maquinas(), 38);
        let a = lab.assentos();
        assert_eq!(a.len(), 38);
        assert_eq!(a[0].pc, "LAB01-PC01");
        // Última fileira começa na coluna 1 (a 0 não tem máquina).
        let ultima: Vec<&Assento> = a.iter().filter(|x| x.fileira == 5).collect();
        assert_eq!(ultima.len(), 6);
        assert_eq!(ultima[0].posicao, 1);
        let cel = lab.celulas();
        assert_eq!(cel[32], -1);
        assert_eq!(cel.iter().filter(|&&c| c >= 0).count(), 38);
    }

    #[test]
    fn redimensionar_leva_os_vazios_do_lado_direito() {
        let mut lab = padrao()[0].clone();
        lab.redimensionar(5, 4, 4);
        lab.vazias = vec![(4, 0), (4, 7)];
        lab.redimensionar(5, 3, 4);
        // (4,7) era a última da direita: continua sendo.
        assert!(lab.vazias.contains(&(4, 6)));
        assert!(lab.vazias.contains(&(4, 0)));
        lab.redimensionar(3, 3, 4);
        assert!(lab.vazias.is_empty());
    }

    #[test]
    fn nunca_fica_sem_maquina() {
        let mut lab = Laboratorio {
            id: 9,
            nome: "X".into(),
            prefixo: "X".into(),
            fileiras: 1,
            esquerda: 1,
            direita: 0,
            vazias: vec![],
            formato: Formato::Fileiras,
            mesa: Mesa::Centro,
        };
        lab.alternar(0, 0);
        assert_eq!(lab.maquinas(), 1);
    }

    #[test]
    fn grava_e_le() {
        let labs = padrao();
        assert_eq!(ler(&escrever(&labs)), labs);
        assert_eq!(ler("lixo"), padrao());
        // Arquivo do formato antigo volta ao padrão novo.
        assert_eq!(ler("1|Laboratório 03|LAB03|7|3|3|\n"), padrao());
    }

    #[test]
    fn u_so_tem_maquinas_nas_paredes() {
        let redes = padrao()
            .into_iter()
            .find(|l| l.formato == Formato::U)
            .unwrap();
        // 6 em cada lateral e o fundo sem os cantos (8 - 2).
        assert_eq!(redes.maquinas(), 18);
        let cel = redes.celulas();
        // Meio da primeira fileira não é lugar; as pontas têm máquina.
        assert_eq!(cel[1], -2);
        assert!(cel[0] >= 0 && cel[7] >= 0);
        // O fundo inteiro tem máquina.
        assert!(cel[5 * 8..6 * 8].iter().all(|&c| c >= 0));
        // Clicar no meio do U não cria máquina.
        let mut l = redes.clone();
        l.alternar(0, 3);
        assert_eq!(l.maquinas(), 18);
    }

    #[test]
    fn trocar_formato_ajusta_o_tamanho() {
        let mut l = padrao()[0].clone();
        l.mudar_formato(Formato::U);
        assert_eq!((l.direita, l.formato), (0, Formato::U));
        assert!(l.esquerda >= 4);
        l.mudar_formato(Formato::Fileiras);
        assert!(l.esquerda > 0 && l.direita > 0);
    }
}

#[cfg(test)]
mod testes_da_mesa {
    use super::*;

    #[test]
    fn mesa_fica_so_com_o_seu_laboratorio() {
        let labs = so_o_da_mesa(padrao(), "lab03");
        assert_eq!(labs.len(), 1);
        assert_eq!(labs[0].prefixo, "LAB03");
        let novo = so_o_da_mesa(padrao(), "INFO7");
        assert_eq!(
            (novo[0].prefixo.as_str(), novo[0].nome.as_str()),
            ("INFO7", "Laboratório INFO7")
        );
    }
}
