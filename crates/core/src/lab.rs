//! Laboratórios: a planta das máquinas (fileiras, dois lados com um corredor no meio) e os
//! lugares sem computador. O professor escolhe, edita e cria laboratórios ao preparar a avaliação.

use crate::model::{Assento, Lado};

/// Limites do editor: cabem na grade do painel sem rolar demais.
pub const MAX_FILEIRAS: u8 = 10;
pub const MAX_POR_LADO: u8 = 5;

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
}

impl Laboratorio {
    pub fn colunas(&self) -> u8 {
        self.esquerda + self.direita
    }

    pub fn tem_pc(&self, fileira: u8, coluna: u8) -> bool {
        fileira < self.fileiras && coluna < self.colunas() && !self.vazias.contains(&(fileira, coluna))
    }

    pub fn maquinas(&self) -> usize {
        self.celulas().iter().filter(|&&c| c >= 0).count()
    }

    /// Para cada lugar da planta (fileira a fileira, da esquerda para a direita), o índice da
    /// máquina ou -1 quando o lugar não tem computador.
    pub fn celulas(&self) -> Vec<i32> {
        let mut n = 0;
        let mut v = Vec::with_capacity(self.fileiras as usize * self.colunas() as usize);
        for f in 0..self.fileiras {
            for c in 0..self.colunas() {
                if self.tem_pc(f, c) {
                    v.push(n);
                    n += 1;
                } else {
                    v.push(-1);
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
                let (lado, posicao) = if c < self.esquerda { (Lado::Esquerdo, c) } else { (Lado::Direito, c - self.esquerda) };
                v.push(Assento { id, fileira: f + 1, lado, posicao, pc: format!("{}-PC{:02}", self.prefixo, id + 1) });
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
        let esquerda = esquerda.min(MAX_POR_LADO);
        let direita = direita.min(MAX_POR_LADO);
        if esquerda + direita == 0 {
            return;
        }
        let antes = self.esquerda;
        self.vazias = self
            .vazias
            .iter()
            .filter_map(|&(f, c)| {
                let c = if c < antes { (c < esquerda).then_some(c)? } else { c - antes + esquerda };
                (f < fileiras && c < esquerda + direita).then_some((f, c))
            })
            .collect();
        self.fileiras = fileiras;
        self.esquerda = esquerda;
        self.direita = direita;
        // Uma planta só de lugares vazios não serve: devolve a primeira máquina.
        if self.maquinas() == 0 {
            self.vazias.clear();
        }
    }

    /// Resumo curto: "42 máquinas · 7 fileiras".
    pub fn resumo(&self) -> String {
        let m = self.maquinas();
        let f = self.fileiras;
        format!(
            "{} · {}",
            if m == 1 { "1 máquina".to_string() } else { format!("{m} máquinas") },
            if f == 1 { "1 fileira".to_string() } else { format!("{f} fileiras") }
        )
    }
}

/// Os laboratórios do campus que já vêm cadastrados.
pub fn padrao() -> Vec<Laboratorio> {
    vec![
        Laboratorio {
            id: 1,
            nome: "Laboratório 03".into(),
            prefixo: "LAB03".into(),
            fileiras: 7,
            esquerda: 3,
            direita: 3,
            vazias: vec![],
        },
        Laboratorio {
            id: 2,
            nome: "Laboratório 01".into(),
            prefixo: "LAB01".into(),
            fileiras: 5,
            esquerda: 4,
            direita: 4,
            vazias: vec![(4, 0), (4, 7)],
        },
        Laboratorio {
            id: 3,
            nome: "Laboratório de Redes".into(),
            prefixo: "REDES".into(),
            fileiras: 5,
            esquerda: 2,
            direita: 2,
            vazias: vec![],
        },
    ]
}

/// Uma linha por laboratório: `id|nome|prefixo|fileiras|esquerda|direita|f.c,f.c`.
pub fn escrever(labs: &[Laboratorio]) -> String {
    labs.iter()
        .map(|l| {
            let vazias: Vec<String> = l.vazias.iter().map(|(f, c)| format!("{f}.{c}")).collect();
            format!(
                "{}|{}|{}|{}|{}|{}|{}\n",
                l.id,
                l.nome.replace('|', " "),
                l.prefixo.replace('|', " "),
                l.fileiras,
                l.esquerda,
                l.direita,
                vazias.join(",")
            )
        })
        .collect()
}

/// Lê o que `escrever` gravou. Linhas estragadas são ignoradas; sem nenhuma válida, volta ao padrão.
pub fn ler(texto: &str) -> Vec<Laboratorio> {
    let labs: Vec<Laboratorio> = texto
        .lines()
        .filter_map(|linha| {
            let p: Vec<&str> = linha.split('|').collect();
            if p.len() != 7 {
                return None;
            }
            let (fileiras, esquerda, direita): (u8, u8, u8) = (p[3].parse().ok()?, p[4].parse().ok()?, p[5].parse().ok()?);
            if esquerda.min(MAX_POR_LADO) + direita.min(MAX_POR_LADO) == 0 {
                return None;
            }
            let mut l = Laboratorio {
                id: p[0].parse().ok()?,
                nome: p[1].trim().to_string(),
                prefixo: p[2].trim().to_string(),
                fileiras: fileiras.clamp(1, MAX_FILEIRAS),
                esquerda: esquerda.min(MAX_POR_LADO),
                direita: direita.min(MAX_POR_LADO),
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
        let lab = &padrao()[1];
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
        let mut lab = padrao()[1].clone();
        lab.redimensionar(5, 3, 4);
        // (4,7) era a última da direita: continua sendo.
        assert!(lab.vazias.contains(&(4, 6)));
        assert!(lab.vazias.contains(&(4, 0)));
        lab.redimensionar(3, 3, 4);
        assert!(lab.vazias.is_empty());
    }

    #[test]
    fn nunca_fica_sem_maquina() {
        let mut lab = Laboratorio { id: 9, nome: "X".into(), prefixo: "X".into(), fileiras: 1, esquerda: 1, direita: 0, vazias: vec![] };
        lab.alternar(0, 0);
        assert_eq!(lab.maquinas(), 1);
    }

    #[test]
    fn grava_e_le() {
        let labs = padrao();
        assert_eq!(ler(&escrever(&labs)), labs);
        assert_eq!(ler("lixo"), padrao());
    }
}
