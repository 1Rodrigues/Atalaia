//! Exportação do relatório: CSV e PDF no padrão visual do IFRN (assinatura, linha de setor,
//! faixa institucional), escritos à mão para não puxar dependências. Vão para Documentos/Atalaia.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::historico::{Ocorrencia, Registro};
use crate::model::Severidade;
use crate::relatorio::{self, Agrupamento};
use crate::sala::Sala;

// ---------------------------------------------------------------- PDF mínimo

const LARGURA: f32 = 595.0;
const ALTURA: f32 = 842.0;
const MARGEM: f32 = 56.0;

/// Texto em WinAnsi (cp1252): cobre o português, "·", "–" e "…".
fn winansi(s: &str) -> Vec<u8> {
    let mut v = Vec::new();
    for c in s.chars() {
        let b = match c {
            '(' | ')' | '\\' => {
                v.push(b'\\');
                c as u8
            }
            '…' => 0x85,
            '–' => 0x96,
            '—' => 0x97,
            '‘' | '’' => b'\'',
            '“' | '”' => b'"',
            c if (c as u32) < 0x100 => c as u8,
            _ => b'?',
        };
        v.push(b);
    }
    v
}

/// Corta com "…" o que não cabe na largura (pela estimativa de `largura`).
fn caber(s: &str, tamanho: f32, largura_max: f32, negrito: bool) -> String {
    if largura(s, tamanho, negrito) <= largura_max {
        return s.to_string();
    }
    let mut t = String::new();
    for c in s.chars() {
        if largura(&format!("{t}{c}…"), tamanho, negrito) > largura_max {
            break;
        }
        t.push(c);
    }
    format!("{}…", t.trim_end())
}

/// Cores da identidade do IFRN e os cinzas do painel, em RGB 0–1.
type Cor = (f32, f32, f32);
const VERDE: Cor = (0.184, 0.620, 0.255); // #2f9e41
const VERMELHO: Cor = (0.804, 0.098, 0.118); // #cd191e
const PRETO_IF: Cor = (0.114, 0.114, 0.106); // #1d1d1b
const AMBAR: Cor = (0.816, 0.549, 0.0); // #d08c00
const TEXTO: Cor = (0.102, 0.106, 0.118);
const TEXTO_2: Cor = (0.376, 0.388, 0.420);
const TEXTO_3: Cor = (0.557, 0.569, 0.600);
const CAIXA: Cor = (0.953, 0.957, 0.965); // #f3f4f6
const DIVISOR: Cor = (0.898, 0.906, 0.922); // #e5e7eb

/// Largura aproximada do texto em Helvetica (para alinhar à direita e centralizar).
fn largura(s: &str, tamanho: f32, negrito: bool) -> f32 {
    let em: f32 = s
        .chars()
        .map(|c| match c {
            'i' | 'l' | 'j' | '.' | ',' | ':' | ';' | '\'' | '|' | '!' | 'í' | 'ì' => 0.24,
            'f' | 't' | 'r' | 'I' | '(' | ')' | '·' | ' ' => 0.31,
            'm' | 'M' | 'W' => 0.85,
            'w' => 0.74,
            c if c.is_ascii_digit() => 0.556,
            c if c.is_uppercase() => 0.68,
            _ => 0.53,
        })
        .sum();
    em * tamanho * if negrito { 1.06 } else { 1.0 }
}

/// Quebra na largura disponível, inclusive quando um endereço ocupa mais de uma linha.
fn quebrar_texto(texto: &str, tamanho: f32, limite: f32) -> Vec<String> {
    let mut linhas = Vec::new();
    for trecho in texto.lines() {
        let mut linha = String::new();
        let mut usada = 0.0;
        for palavra in trecho.split_whitespace() {
            let largura_palavra = largura(palavra, tamanho, false);
            let intervalo = largura(" ", tamanho, false);
            if !linha.is_empty() && usada + intervalo + largura_palavra > limite {
                linhas.push(std::mem::take(&mut linha));
                usada = 0.0;
            }
            if !linha.is_empty() {
                linha.push(' ');
                usada += intervalo;
            }
            if largura_palavra <= limite {
                linha.push_str(palavra);
                usada += largura_palavra;
            } else {
                for caractere in palavra.chars() {
                    let medida = largura(caractere.encode_utf8(&mut [0; 4]), tamanho, false);
                    if !linha.is_empty() && usada + medida > limite {
                        linhas.push(std::mem::take(&mut linha));
                        usada = 0.0;
                    }
                    linha.push(caractere);
                    usada += medida;
                }
            }
        }
        linhas.push(linha);
    }
    linhas
}

#[derive(Default)]
struct Pdf {
    paginas: Vec<Vec<u8>>,
    atual: Vec<u8>,
    /// Cursor vertical em coordenadas do PDF (cresce para cima).
    y: f32,
    /// Linha discreta no topo das páginas seguintes.
    continuacao: String,
}

impl Pdf {
    fn novo() -> Self {
        Pdf {
            y: ALTURA - MARGEM,
            ..Default::default()
        }
    }

    fn quebrar_se(&mut self, precisa: f32) {
        if self.y - precisa < MARGEM + 18.0 {
            let p = std::mem::take(&mut self.atual);
            self.paginas.push(p);
            self.y = ALTURA - 40.0;
            if !self.continuacao.is_empty() {
                let c = self.continuacao.clone();
                self.texto(MARGEM, self.y - 8.0, 8.0, false, TEXTO_3, &c);
                self.y -= 30.0;
            }
        }
    }

    fn cor(&mut self, (r, g, b): Cor) {
        self.atual
            .extend(format!("{r:.3} {g:.3} {b:.3} rg\n").as_bytes());
    }

    fn texto(&mut self, x: f32, y: f32, tamanho: f32, negrito: bool, cor: Cor, s: &str) {
        self.cor(cor);
        let fonte = if negrito { "F2" } else { "F1" };
        self.atual
            .extend(format!("BT /{fonte} {tamanho} Tf {x:.1} {y:.1} Td (").as_bytes());
        self.atual.extend(winansi(s));
        self.atual.extend(b") Tj ET\n");
    }

    fn texto_direita(
        &mut self,
        x_dir: f32,
        y: f32,
        tamanho: f32,
        negrito: bool,
        cor: Cor,
        s: &str,
    ) {
        let w = largura(s, tamanho, negrito);
        self.texto(x_dir - w, y, tamanho, negrito, cor, s);
    }

    fn retangulo(&mut self, x: f32, y: f32, w: f32, h: f32, cor: Cor) {
        self.cor(cor);
        self.atual
            .extend(format!("{x:.2} {y:.2} {w:.2} {h:.2} re f\n").as_bytes());
    }

    /// Retângulo de cantos redondos (curvas de Bézier, k = 0,5523).
    fn arredondado(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, cor: Cor) {
        let r = r.min(w / 2.0).min(h / 2.0);
        let k = r * 0.5523;
        self.cor(cor);
        let (x1, y1) = (x + w, y + h);
        self.atual.extend(
            format!(
                "{:.2} {y:.2} m {:.2} {y:.2} l {:.2} {y:.2} {x1:.2} {:.2} {x1:.2} {:.2} c \
                 {x1:.2} {:.2} l {x1:.2} {:.2} {:.2} {y1:.2} {:.2} {y1:.2} c \
                 {:.2} {y1:.2} l {:.2} {y1:.2} {x:.2} {:.2} {x:.2} {:.2} c \
                 {x:.2} {:.2} l {x:.2} {:.2} {:.2} {y:.2} {:.2} {y:.2} c f\n",
                x + r,
                x1 - r,
                x1 - r + k,
                y + r - k,
                y + r,
                y1 - r,
                y1 - r + k,
                x1 - r + k,
                x1 - r,
                x + r,
                x + r - k,
                y1 - r + k,
                y1 - r,
                y + r,
                y + r - k,
                x + r - k,
                x + r,
            )
            .as_bytes(),
        );
    }

    fn circulo(&mut self, cx: f32, cy: f32, r: f32, cor: Cor) {
        self.arredondado(cx - r, cy - r, 2.0 * r, 2.0 * r, r, cor);
    }

    /// Símbolo do IF: grade 3 × 4 com o círculo vermelho no canto (como `MarcaIF`).
    fn marca_if(&mut self, x: f32, topo: f32, m: f32) {
        let g = m * 0.16;
        let r = m * 0.14;
        let modulos = [
            (0, 1),
            (0, 2),
            (1, 0),
            (1, 1),
            (2, 0),
            (2, 1),
            (2, 2),
            (3, 0),
            (3, 1),
        ];
        self.circulo(x + m / 2.0, topo - m / 2.0, m / 2.0, VERMELHO);
        for (lin, col) in modulos {
            let mx = x + col as f32 * (m + g);
            let my = topo - (lin as f32 + 1.0) * m - lin as f32 * g;
            self.arredondado(mx, my, m, m, r, VERDE);
        }
    }

    /// Linha de setor: traço verde, círculo vermelho, traço verde (como `LinhaSetor`).
    fn linha_setor(&mut self, x: f32, centro_y: f32, w: f32, espessura: f32) {
        let d = espessura * 3.2;
        let folga = espessura * 1.4;
        let traco = (w - d) / 2.0 - folga;
        self.arredondado(
            x,
            centro_y - espessura / 2.0,
            traco,
            espessura,
            espessura / 2.0,
            VERDE,
        );
        self.circulo(x + w / 2.0, centro_y, d / 2.0, VERMELHO);
        self.arredondado(
            x + w - traco,
            centro_y - espessura / 2.0,
            traco,
            espessura,
            espessura / 2.0,
            VERDE,
        );
    }

    fn regua(&mut self, y: f32) {
        self.retangulo(MARGEM, y, LARGURA - 2.0 * MARGEM, 0.6, DIVISOR);
    }

    /// Linha de colunas: (x, largura, texto, negrito, cor).
    fn colunas(&mut self, tamanho: f32, altura: f32, cols: &[(f32, f32, &str, bool, Cor)]) {
        self.quebrar_se(altura);
        let y = self.y - altura / 2.0 - tamanho * 0.35;
        for (x, w, t, n, c) in cols {
            let t = caber(t, tamanho, *w, *n);
            self.texto(MARGEM + x, y, tamanho, *n, *c, &t);
        }
        self.y -= altura;
    }

    fn paragrafo(&mut self, tamanho: f32, negrito: bool, cor: Cor, s: &str, depois: f32) {
        self.quebrar_se(tamanho + depois);
        let y = self.y - tamanho;
        let t = caber(s, tamanho, LARGURA - 2.0 * MARGEM, negrito);
        self.texto(MARGEM, y, tamanho, negrito, cor, &t);
        self.y -= tamanho + depois;
    }

    fn ocorrencia(
        &mut self,
        hora: &str,
        quem: &str,
        severidade: Severidade,
        titulo: &str,
        detalhe: &str,
    ) {
        const TAMANHO: f32 = 9.5;
        const ALTURA_LINHA: f32 = 13.0;
        const RECUO: f32 = 56.0;
        let limite = (LARGURA - 2.0 * MARGEM - RECUO) * 0.95;
        let titulo = quebrar_texto(titulo, TAMANHO, limite);
        let detalhe = quebrar_texto(detalhe, TAMANHO, limite);
        self.quebrar_se(30.0 + ALTURA_LINHA * (titulo.len() + detalhe.len()).min(4) as f32);
        self.colunas(
            9.0,
            22.0,
            &[
                (0.0, 50.0, hora, false, TEXTO_2),
                (RECUO, 352.0, quem, true, TEXTO),
            ],
        );
        self.severidade(MARGEM + 424.0, self.y + 7.8, severidade);
        for (linhas, cor) in [(&titulo, TEXTO), (&detalhe, TEXTO_2)] {
            for linha in linhas {
                self.quebrar_se(ALTURA_LINHA + 6.0);
                self.texto(MARGEM + RECUO, self.y - TAMANHO, TAMANHO, false, cor, linha);
                self.y -= ALTURA_LINHA;
            }
        }
        self.espaco(6.0);
        self.regua(self.y);
    }

    fn espaco(&mut self, h: f32) {
        self.y -= h;
    }

    /// Cabeçalho institucional: assinatura do IFRN à esquerda, Atalaia e o tipo à direita.
    fn cabecalho(&mut self, tipo: &str, data: &str) {
        let topo = ALTURA - 44.0;
        self.marca_if(MARGEM, topo, 7.0);
        let tx = MARGEM + 3.0 * 7.0 + 2.0 * 1.12 + 9.0;
        self.texto(tx, topo - 10.0, 10.5, true, TEXTO, "INSTITUTO FEDERAL");
        self.texto(tx, topo - 21.0, 8.5, false, TEXTO, "Rio Grande do Norte");
        self.texto(
            tx,
            topo - 31.0,
            8.0,
            false,
            TEXTO_2,
            "Campus Pau dos Ferros",
        );
        let dir = LARGURA - MARGEM;
        self.texto_direita(dir, topo - 10.0, 10.5, true, TEXTO, "ATALAIA");
        self.texto_direita(dir, topo - 21.0, 8.5, false, TEXTO_2, tipo);
        self.texto_direita(dir, topo - 31.0, 8.0, false, TEXTO_3, data);
        self.regua(topo - 46.0);
        self.y = topo - 46.0 - 30.0;
    }

    /// A turma no padrão dos cartões da tela inicial: sigla com a linha de setor, nome e curso.
    fn turma(&mut self, sigla: &str, disciplina: &str, curso: &str, metas: &[String]) {
        let topo = self.y;
        self.texto(MARGEM, topo - 24.0, 28.0, true, TEXTO, sigla);
        let w = largura(sigla, 28.0, true).max(48.0);
        self.linha_setor(MARGEM, topo - 34.0, w, 3.0);
        self.y = topo - 46.0;
        self.paragrafo(17.0, true, TEXTO, disciplina, 6.0);
        if !curso.is_empty() {
            self.paragrafo(9.5, false, TEXTO_3, curso, 14.0);
        }
        for m in metas {
            self.quebrar_se(16.0);
            let y = self.y - 9.0;
            self.circulo(MARGEM + 2.5, y + 3.0, 1.8, TEXTO_3);
            self.texto(MARGEM + 11.0, y, 9.5, false, TEXTO_2, m);
            self.y -= 15.0;
        }
        self.espaco(16.0);
    }

    /// Números em caixas cinza de cantos redondos, lado a lado. `ponto` = (índice, texto, cor).
    fn numeros(&mut self, itens: &[(&str, String)], detalhe: Option<(usize, String, Cor)>) {
        let n = itens.len() as f32;
        let gap = 10.0;
        let w = (LARGURA - 2.0 * MARGEM - gap * (n - 1.0)) / n;
        let h = 58.0;
        self.quebrar_se(h + 10.0);
        let base = self.y - h;
        for (i, (rot, val)) in itens.iter().enumerate() {
            let x = MARGEM + i as f32 * (w + gap);
            self.arredondado(x, base, w, h, 12.0, CAIXA);
            self.texto(x + 14.0, base + h - 20.0, 8.5, false, TEXTO_2, rot);
            self.texto(x + 14.0, base + 15.0, 17.0, true, TEXTO, val);
            if let Some((j, t, c)) = &detalhe {
                if *j == i {
                    let vx = x + 14.0 + largura(val, 17.0, true) + 9.0;
                    self.circulo(vx + 2.5, base + 19.5, 2.6, *c);
                    self.texto(vx + 9.0, base + 16.5, 8.5, false, TEXTO_2, t);
                }
            }
        }
        self.y = base - 28.0;
    }

    fn titulo_secao(&mut self, titulo: &str, apoio: &str) {
        self.quebrar_se(60.0);
        let y = self.y - 13.0;
        self.texto(MARGEM, y, 13.0, true, TEXTO, titulo);
        if !apoio.is_empty() {
            let x = MARGEM + largura(titulo, 13.0, true) + 8.0;
            self.texto(x, y, 9.0, false, TEXTO_3, apoio);
        }
        self.y -= 24.0;
    }

    /// Ponto e palavra de severidade, a cor só no ponto.
    fn severidade(&mut self, x: f32, y: f32, s: Severidade) {
        let cor = match s {
            Severidade::Critico => VERMELHO,
            Severidade::Alerta => AMBAR,
            _ => TEXTO_3,
        };
        self.circulo(x + 2.5, y + 3.0, 2.5, cor);
        self.texto(x + 9.0, y, 8.5, false, TEXTO_2, s.rotulo());
    }

    fn fechar(mut self, rodape: &str) -> Vec<u8> {
        if !self.atual.is_empty() || self.paginas.is_empty() {
            let p = std::mem::take(&mut self.atual);
            self.paginas.push(p);
        }
        let n = self.paginas.len();
        // Rodapé: texto e a faixa institucional (vermelho, verde, preto) no pé de cada página.
        let paginas = std::mem::take(&mut self.paginas);
        for (i, p) in paginas.into_iter().enumerate() {
            self.atual = p;
            self.texto(MARGEM, 30.0, 8.0, false, TEXTO_3, rodape);
            self.texto_direita(
                LARGURA - MARGEM,
                30.0,
                8.0,
                false,
                TEXTO_3,
                &format!("Página {} de {n}", i + 1),
            );
            let u = LARGURA / 9.0;
            self.retangulo(0.0, 0.0, 6.0 * u, 7.0, VERMELHO);
            self.retangulo(6.0 * u, 0.0, 2.0 * u, 7.0, VERDE);
            self.retangulo(8.0 * u, 0.0, u + 0.5, 7.0, PRETO_IF);
            let p = std::mem::take(&mut self.atual);
            self.paginas.push(p);
        }

        // Objetos: 1 catálogo, 2 páginas, 3 e 4 fontes, depois (página, conteúdo) por página.
        let mut objs: Vec<Vec<u8>> = Vec::new();
        objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 5 + i * 2)).collect();
        objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).into_bytes());
        objs.push(
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
                .to_vec(),
        );
        objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec());
        for (i, p) in self.paginas.iter().enumerate() {
            let conteudo = 6 + i * 2;
            objs.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {LARGURA} {ALTURA}] \
                     /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {conteudo} 0 R >>"
                )
                .into_bytes(),
            );
            let mut c = format!("<< /Length {} >>\nstream\n", p.len()).into_bytes();
            c.extend(p);
            c.extend(b"\nendstream");
            objs.push(c);
        }

        let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend(o);
            out.extend(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for off in offsets {
            out.extend(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objs.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}

fn duracao(seg: u64) -> String {
    let (h, m) = (seg / 3600, seg % 3600 / 60);
    if h > 0 {
        format!("{h} h {m:02} min")
    } else {
        format!("{m} min")
    }
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {um}")
    } else {
        format!("{n} {varios}")
    }
}

// ---------------------------------------------------------------- relatórios

/// Relatório completo da avaliação em andamento ou recém-encerrada.
pub fn relatorio_pdf(sala: &Sala) -> Vec<u8> {
    relatorio_pdf_filtrado(sala, Agrupamento::PorAluno, None)
}

pub fn relatorio_pdf_filtrado(
    sala: &Sala,
    agrupamento: Agrupamento,
    assento: Option<usize>,
) -> Vec<u8> {
    let t = &sala.turma;
    let mut p = Pdf::novo();
    let quando = sala.inicio.unwrap_or_else(chrono::Local::now);
    p.cabecalho(
        "Relatório da avaliação",
        &quando.format("%d/%m/%Y").to_string(),
    );
    p.continuacao = format!("{} · {} · Relatório da avaliação", t.sigla, t.disciplina);
    p.turma(
        &t.sigla,
        &t.disciplina,
        &t.curso,
        &[
            format!("{} · {} min", t.horario, t.duracao_min),
            format!("{} · início às {}", t.laboratorio, quando.format("%H:%M")),
            format!(
                "{} · {}",
                match t.alunos_esperados {
                    Some(n) => format!(
                        "{} · sem lista nominal",
                        plural(n, "aluno esperado", "alunos esperados")
                    ),
                    None => plural(t.alunos.len(), "aluno matriculado", "alunos matriculados"),
                },
                t.codigo
            ),
        ],
    );

    let escopo = assento
        .map(|a| relatorio::chave_grupo(sala, Some(a), agrupamento))
        .unwrap_or_else(|| "Todos os alunos e máquinas".into());
    p.paragrafo(10.0, true, TEXTO, &format!("Histórico: {escopo}"), 8.0);
    p.paragrafo(9.0, false, TEXTO_2, "Duração e presença referem-se à avaliação completa; os eventos abaixo respeitam a seleção.", 8.0);
    let mut suspeitas: Vec<_> = sala
        .eventos
        .iter()
        .filter(|e| assento.is_none_or(|a| e.assento == Some(a)))
        .collect();
    suspeitas.sort_by_key(|e| (relatorio::chave_grupo(sala, e.assento, agrupamento), e.hora));
    let criticas = suspeitas
        .iter()
        .filter(|e| e.severidade == Severidade::Critico)
        .count();
    let (presentes, total) = sala.presenca();
    p.numeros(
        &[
            ("Duração", duracao(sala.decorrido_seg)),
            (
                if t.alunos_esperados.is_some() {
                    "Presença / esperados"
                } else {
                    "Presença"
                },
                format!("{presentes} de {total}"),
            ),
            ("Terminaram", format!("{}", sala.entregas())),
            ("Ocorrências", format!("{}", suspeitas.len())),
        ],
        (criticas > 0).then(|| (3, plural(criticas, "crítica", "críticas"), VERMELHO)),
    );

    // Provas canceladas pelo professor: antes de tudo, porque mudam a nota de quem está na lista.
    let canceladas: Vec<_> = sala
        .canceladas()
        .into_iter()
        .filter(|a| assento.is_none_or(|selecionado| *a == selecionado))
        .collect();
    if !canceladas.is_empty() {
        p.titulo_secao(
            "Provas canceladas",
            &plural(
                canceladas.len(),
                "aluno · pelo professor",
                "alunos · pelo professor",
            ),
        );
        for &a in &canceladas {
            let pc = sala.assentos[a].pc.clone();
            let quem = sala
                .aluno_do_assento(a)
                .map(|al| format!("{} · {}", al.nome, al.matricula))
                .unwrap_or_else(|| pc.clone());
            let hora = sala.maquinas[a]
                .cancelada_em
                .map(|h| h.format("%H:%M:%S").to_string())
                .unwrap_or_default();
            p.ocorrencia(
                &hora,
                &pc,
                Severidade::Alerta,
                &format!("Prova cancelada: {quem}"),
                "Cancelada pelo professor durante a avaliação",
            );
        }
        p.espaco(16.0);
    }

    let linhas: Vec<_> = relatorio::resumo(sala, agrupamento)
        .into_iter()
        .filter(|l| assento.is_none_or(|a| l.assento == a))
        .collect();
    let com = linhas.iter().filter(|l| l.ocorrencias > 0).count();
    let titulo_grupo = if agrupamento == Agrupamento::PorAluno {
        "Por aluno"
    } else {
        "Por máquina"
    };
    p.titulo_secao(
        titulo_grupo,
        &format!("{} com ocorrência · quem teve mais aparece primeiro", com),
    );
    let cab = [
        (
            0.0,
            150.0,
            if agrupamento == Agrupamento::PorAluno {
                "Aluno"
            } else {
                "Máquina"
            },
            false,
            TEXTO_3,
        ),
        (160.0, 72.0, "Máquina", false, TEXTO_3),
        (240.0, 52.0, "Ocorrências", false, TEXTO_3),
        (300.0, 40.0, "Críticas", false, TEXTO_3),
        (346.0, 137.0, "Última ocorrência", false, TEXTO_3),
    ];
    p.colunas(8.0, 18.0, &cab);
    let y = p.y;
    p.regua(y);
    for l in linhas {
        let (o, c) = (l.ocorrencias.to_string(), l.criticos.to_string());
        let pc = sala.assentos[l.assento].pc.clone();
        let ultima = if l.ultima.is_empty() {
            "Nenhuma".to_string()
        } else {
            l.ultima
        };
        let fraco = l.ocorrencias == 0;
        // Na tabela, quem teve a prova cancelada leva a marca ao lado do nome.
        let titulo = if sala.maquinas[l.assento].cancelada_em.is_some() {
            format!("{} (cancelada)", l.titulo)
        } else {
            l.titulo.clone()
        };
        p.colunas(
            9.0,
            20.0,
            &[
                (0.0, 150.0, &titulo, true, TEXTO),
                (160.0, 72.0, &pc, false, TEXTO_2),
                (240.0, 52.0, &o, false, if fraco { TEXTO_3 } else { TEXTO }),
                (
                    310.0,
                    30.0,
                    &c,
                    false,
                    if l.criticos == 0 { TEXTO_3 } else { TEXTO },
                ),
                (
                    346.0,
                    137.0,
                    &ultima,
                    false,
                    if fraco { TEXTO_3 } else { TEXTO_2 },
                ),
            ],
        );
        // O ponto vermelho ao lado das críticas, como no painel.
        if l.criticos > 0 {
            let cy = p.y + 10.0;
            p.circulo(MARGEM + 303.5, cy, 2.4, VERMELHO);
        }
        let y = p.y;
        p.regua(y);
    }

    p.espaco(24.0);
    p.titulo_secao(
        "Histórico",
        &format!(
            "{} eventos · {titulo_grupo} · ordem cronológica",
            suspeitas.len()
        ),
    );
    if suspeitas.is_empty() {
        p.paragrafo(
            9.5,
            false,
            TEXTO_3,
            "Nenhuma ocorrência registrada nesta avaliação.",
            4.0,
        );
    }
    let mut grupo_anterior = String::new();
    for e in &suspeitas {
        let grupo = relatorio::chave_grupo(sala, e.assento, agrupamento);
        if grupo != grupo_anterior {
            p.titulo_secao(&grupo, "");
            grupo_anterior = grupo;
        }
        let quem = e
            .assento
            .map(|a| {
                let pc = &sala.assentos[a].pc;
                sala.aluno_do_assento(a)
                    .map(|al| format!("{} · {pc}", al.nome_curto()))
                    .unwrap_or_else(|| pc.clone())
            })
            .unwrap_or_default();
        let titulo = relatorio::sem_nome(
            &e.titulo,
            e.assento
                .and_then(|a| sala.aluno_do_assento(a))
                .map(|al| al.nome_curto()),
        );
        let hora = e.hora.format("%H:%M:%S").to_string();
        let detalhe = if e.detalhe == e.titulo || e.detalhe == titulo {
            ""
        } else {
            &e.detalhe
        };
        p.ocorrencia(&hora, &quem, e.severidade, &titulo, detalhe);
    }

    if let Some(lacre) = &sala.lacre {
        p.espaco(24.0);
        let situacao = if lacre.integro {
            "conferido, sem alterações"
        } else {
            "NÃO CONFERE: o registro foi alterado"
        };
        p.titulo_secao(
            "Registro",
            &format!(
                "{} · {situacao}",
                plural(lacre.eventos, "evento", "eventos")
            ),
        );
        p.paragrafo(
            8.5,
            true,
            if lacre.integro { TEXTO } else { VERMELHO },
            &lacre.hash,
            4.0,
        );
        p.paragrafo(
            9.0,
            false,
            TEXTO_2,
            "Último hash (SHA-256) da avaliação completa, incluindo eventos fora deste recorte.",
            2.0,
        );
        p.paragrafo(
            9.0,
            false,
            TEXTO_2,
            "Anote-o na ata: conferido depois, prova que nenhum evento foi apagado ou mudado.",
            4.0,
        );
    }
    p.fechar("Atalaia · Monitoramento de avaliações · IFRN Campus Pau dos Ferros")
}

/// Relatório de uma avaliação anterior, com as ocorrências guardadas.
pub fn registro_pdf(r: &Registro, ocorrencias: &[Ocorrencia]) -> Vec<u8> {
    registro_pdf_com_escopo(r, ocorrencias, "Todos os alunos e máquinas")
}

pub fn registro_pdf_com_escopo(r: &Registro, ocorrencias: &[Ocorrencia], escopo: &str) -> Vec<u8> {
    let mut p = Pdf::novo();
    p.cabecalho(
        "Relatório da avaliação",
        &r.data.format("%d/%m/%Y").to_string(),
    );
    p.continuacao = format!("{} · {} · Relatório da avaliação", r.sigla, r.disciplina);
    let metas: Vec<String> = [&r.nome, &r.horario, &r.laboratorio]
        .iter()
        .filter(|t| !t.trim().is_empty())
        .map(|t| t.to_string())
        .collect();
    p.turma(&r.sigla, &r.disciplina, "", &metas);
    p.paragrafo(10.0, true, TEXTO, &format!("Histórico: {escopo}"), 8.0);
    p.paragrafo(9.0, false, TEXTO_2, "Duração e presença referem-se à avaliação completa; os eventos abaixo respeitam a seleção.", 8.0);
    // Estimativa (turma sem lista), lista da turma, ou só quem entrou.
    let presenca = match r.esperados {
        Some(n) => ("Presença / esperados", format!("{} de {n}", r.presentes)),
        None if r.matriculados > 0 => {
            ("Presença", format!("{} de {}", r.presentes, r.matriculados))
        }
        None => ("Presença", r.presentes.to_string()),
    };
    p.numeros(
        &[
            ("Duração", duracao(r.duracao_seg)),
            presenca,
            ("Terminaram", format!("{}", r.entregas)),
            ("Ocorrências", format!("{}", ocorrencias.len())),
        ],
        {
            let criticas = ocorrencias
                .iter()
                .filter(|e| e.severidade == Severidade::Critico)
                .count();
            (criticas > 0).then(|| (3, plural(criticas, "crítica", "críticas"), VERMELHO))
        },
    );
    if !ocorrencias.is_empty() {
        p.titulo_secao(
            "Ocorrências",
            &format!("{} · da mais recente à mais antiga", ocorrencias.len()),
        );
        for e in ocorrencias.iter().rev() {
            let quem = if e.matricula.is_empty() || e.maquina.is_empty() {
                e.aluno.clone()
            } else {
                format!("{} · {}", e.aluno, e.maquina)
            };
            p.ocorrencia(
                &e.hora.format("%H:%M:%S").to_string(),
                &quem,
                e.severidade,
                &e.titulo,
                &e.detalhe,
            );
        }
    }
    if let Some((eventos, hash)) = &r.lacre {
        p.titulo_secao(
            "Registro",
            &format!(
                "{} no lacre do encerramento",
                plural(*eventos, "evento", "eventos")
            ),
        );
        p.paragrafo(8.5, true, TEXTO, hash, 4.0);
        p.paragrafo(
            9.0,
            false,
            TEXTO_2,
            "Último hash (SHA-256) da avaliação completa, incluindo eventos fora deste recorte.",
            2.0,
        );
    }
    p.fechar("Atalaia · Monitoramento de avaliações · IFRN Campus Pau dos Ferros")
}

// ---------------------------------------------------------------- disco

/// Documentos/Atalaia (ou Documents, ou a pasta pessoal), criada se faltar.
pub fn pasta() -> io::Result<PathBuf> {
    let casa = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_else(|| ".".into());
    let docs = ["Documentos", "Documents"]
        .iter()
        .map(|d| casa.join(d))
        .find(|d| d.is_dir())
        .unwrap_or(casa);
    let p = docs.join("Atalaia");
    fs::create_dir_all(&p)?;
    Ok(p)
}

/// Grava sem sobrescrever: "nome.pdf", "nome (2).pdf"…
pub fn gravar(nome: &str, ext: &str, dados: &[u8]) -> io::Result<PathBuf> {
    let dir = pasta()?;
    let mut caminho = dir.join(format!("{nome}.{ext}"));
    let mut n = 2;
    while caminho.exists() {
        caminho = dir.join(format!("{nome} ({n}).{ext}"));
        n += 1;
    }
    fs::write(&caminho, dados)?;
    Ok(caminho)
}

/// Abre o arquivo no programa padrão do sistema.
pub fn abrir(caminho: &Path) {
    let cmd = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd).arg(caminho).spawn();
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn exportacao_individual_nao_inclui_outro_aluno() {
        let mut sala = Sala::nova(crate::suap::turmas_de_hoje().remove(0));
        sala.iniciar();
        sala.eventos.clear();
        let primeiro = sala.aluno_por_matricula("11111111", "Aluno Primeiro");
        let segundo = sala.aluno_por_matricula("22222222", "Aluno Segundo");
        sala.maquinas[0].aluno = Some(primeiro);
        sala.maquinas[1].aluno = Some(segundo);
        // Cancelamentos de outros alunos também devem ficar fora do recorte individual.
        sala.maquinas[1].cancelada_em = Some(chrono::Local::now());
        for (assento, texto) in [(0, "EVENTO_PRIMEIRO"), (1, "EVENTO_SEGUNDO")] {
            sala.registrar_externo(
                Some(assento),
                crate::TipoEvento::Outro("teste".into()),
                Severidade::Critico,
                texto,
                "",
                chrono::Local::now(),
            );
        }
        for grupo in [Agrupamento::PorAluno, Agrupamento::PorMaquina] {
            let pdf = relatorio_pdf_filtrado(&sala, grupo, Some(0));
            let pdf = String::from_utf8_lossy(&pdf);
            let csv = relatorio::csv_filtrado(&sala, grupo, Some(0));
            for texto in [pdf.as_ref(), &csv] {
                assert!(texto.contains("EVENTO_PRIMEIRO"));
                assert!(texto.contains("11111111"));
                assert!(!texto.contains("EVENTO_SEGUNDO"));
                assert!(!texto.contains("22222222"));
                assert!(!texto.contains("Aluno Segundo"));
            }
        }
        let todos = relatorio::csv_filtrado(&sala, Agrupamento::PorMaquina, None);
        assert!(todos.contains("EVENTO_PRIMEIRO") && todos.contains("EVENTO_SEGUNDO"));
    }

    #[test]
    fn quebra_endereco_comprido_sem_perder_o_final() {
        let endereco = format!(
            "https://documentacao.exemplo.org/{}/referencia",
            "consulta".repeat(38)
        );
        let linhas = quebrar_texto(&endereco, 9.5, 420.0);
        assert!(linhas.len() > 1);
        assert!(
            linhas
                .iter()
                .all(|linha| largura(linha, 9.5, false) <= 420.0)
        );
        assert_eq!(linhas.concat(), endereco);
    }

    #[test]
    fn pdf_bem_formado() {
        let mut p = Pdf::novo();
        for i in 0..120 {
            p.paragrafo(
                10.0,
                false,
                TEXTO,
                &format!("Linha {i} · ação (teste) às 08:00"),
                4.0,
            );
        }
        let b = p.fechar("rodapé");
        let s = String::from_utf8_lossy(&b);
        assert!(s.starts_with("%PDF-1.4"));
        assert!(s.trim_end().ends_with("%%EOF"));
        assert!(s.contains("/Count 3") || s.contains("/Count 4"));
        // Parênteses escapados e "·" em WinAnsi (0xB7).
        assert!(b.windows(2).any(|w| w == b"\\("));
        assert!(b.contains(&0xB7));
    }

    #[test]
    fn relatorio_traz_o_hash_do_registro() {
        let mut sala = Sala::nova(crate::suap::turmas_de_hoje().remove(0));
        sala.iniciar();
        let hash = "ab12".repeat(16);
        assert!(
            !relatorio_pdf(&sala)
                .windows(64)
                .any(|w| w == hash.as_bytes())
        );
        sala.lacre = Some(crate::Lacre {
            eventos: 42,
            hash: hash.clone(),
            integro: true,
        });
        let b = relatorio_pdf(&sala);
        assert!(
            b.windows(64).any(|w| w == hash.as_bytes()),
            "hash fora do PDF"
        );
        assert!(
            crate::relatorio::csv(&sala)
                .trim_end()
                .ends_with(&format!("último hash {hash}"))
        );
    }

    #[test]
    fn relatorio_de_uma_sala() {
        let mut sala = Sala::nova(crate::suap::turmas_de_hoje().remove(0));
        sala.iniciar();
        for _ in 0..2400 {
            sala.passo();
        }
        sala.lacre = Some(crate::Lacre {
            eventos: 187,
            hash: "3f9a".repeat(16),
            integro: true,
        });
        let b = relatorio_pdf(&sala);
        assert!(b.starts_with(b"%PDF-1.4"));
        if let Some(dir) = std::env::var_os("ATALAIA_PDF_TESTE") {
            fs::write(PathBuf::from(dir).join("relatorio.pdf"), &b).unwrap();
        }
    }

    #[test]
    fn relatorios_sem_lista_distinguem_estimativa_de_pessoas_reais() {
        let mut sala = Sala::nova(crate::suap::turma_manual(
            "MAN",
            "Avaliação manual",
            "",
            "",
            25,
        ));
        sala.ligar_ao_vivo();
        sala.iniciar();
        let aluno = sala.aluno_por_matricula("20251094000001", "Pessoa Teste");
        sala.maquinas[0].aluno = Some(aluno);
        sala.maquinas[0].online = true;
        let completo = relatorio_pdf(&sala);
        let registro = crate::historico::de_sala(&sala, 1, chrono::Local::now());
        let resumo = registro_pdf(&registro, &registro.eventos_locais);
        for pdf in [&completo, &resumo] {
            let texto = String::from_utf8_lossy(pdf);
            assert!(texto.contains("esperados"));
            assert!(texto.contains("(1 de 25)"));
        }
        assert_eq!(registro.matriculados, 1);
        assert_eq!(registro.esperados, Some(25));
        if let Some(dir) = std::env::var_os("ATALAIA_PDF_TESTE") {
            let dir = PathBuf::from(dir);
            fs::write(dir.join("relatorio-sem-lista.pdf"), completo).unwrap();
            fs::write(dir.join("resumo-sem-lista.pdf"), resumo).unwrap();
        }
    }

    #[test]
    fn corta_com_reticencias() {
        assert_eq!(caber("abc", 10.0, 100.0, false), "abc");
        assert!(caber(&"x".repeat(200), 10.0, 100.0, true).ends_with('…'));
    }
}
