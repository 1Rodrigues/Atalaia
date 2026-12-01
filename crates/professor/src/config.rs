//! Configurações do painel: o catálogo (seções e opções), a busca e as preferências salvas.
//!
//! As preferências, a planta e as turmas locais ficam na pasta de configuração do Atalaia.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use atalaia_core::{Turma, suap};

pub struct Secao {
    pub titulo: &'static str,
}

pub const SECOES: [Secao; 8] = [
    Secao {
        titulo: "Aparência",
    },
    Secao {
        titulo: "Avaliação",
    },
    Secao { titulo: "Alertas" },
    Secao {
        titulo: "Monitoramento",
    },
    Secao {
        titulo: "Privacidade e dados",
    },
    Secao {
        titulo: "Conta e SUAP",
    },
    Secao {
        titulo: "Atalhos de teclado",
    },
    Secao { titulo: "Sobre" },
];

#[derive(Clone, Copy, PartialEq)]
pub enum Tipo {
    Interruptor = 0,
    Opcoes = 1,
    Passo = 2,
    Info = 3,
    Acao = 4,
    Atalho = 5,
}

pub struct Item {
    pub id: &'static str,
    pub secao: usize,
    pub grupo: &'static str,
    pub titulo: &'static str,
    /// Fica à vista, abaixo do título. Só para consequências ("Não dá para desfazer") e
    /// garantias de privacidade; o resto vai para a `dica`.
    pub aviso: &'static str,
    /// Explicação que aparece ao passar o ponteiro no ícone de informação.
    pub dica: &'static str,
    pub tipo: Tipo,
    /// Opções do seletor, ou as teclas do atalho.
    pub opcoes: &'static [&'static str],
    pub padrao: i32,
    /// Passo: (mínimo, máximo, incremento, unidade).
    pub faixa: (i32, i32, i32, &'static str),
    /// Rótulo do botão (ação) ou valor fixo (info).
    pub texto: &'static str,
    pub perigo: bool,
    /// Sinônimos para a busca.
    pub palavras: &'static str,
}

const BASE: Item = Item {
    id: "",
    secao: 0,
    grupo: "",
    titulo: "",
    aviso: "",
    dica: "",
    tipo: Tipo::Info,
    opcoes: &[],
    padrao: 0,
    faixa: (0, 0, 0, ""),
    texto: "",
    perigo: false,
    palavras: "",
};

impl Item {
    /// Põe um aviso à vista, abaixo do título.
    const fn aviso(self, aviso: &'static str) -> Item {
        Item { aviso, ..self }
    }
}

const fn liga(
    id: &'static str,
    secao: usize,
    grupo: &'static str,
    titulo: &'static str,
    dica: &'static str,
    padrao: bool,
    palavras: &'static str,
) -> Item {
    Item {
        id,
        secao,
        grupo,
        titulo,
        dica,
        tipo: Tipo::Interruptor,
        padrao: padrao as i32,
        palavras,
        ..BASE
    }
}

const fn opcoes(
    id: &'static str,
    secao: usize,
    grupo: &'static str,
    titulo: &'static str,
    dica: &'static str,
    opcoes: &'static [&'static str],
    padrao: i32,
    palavras: &'static str,
) -> Item {
    Item {
        id,
        secao,
        grupo,
        titulo,
        dica,
        tipo: Tipo::Opcoes,
        opcoes,
        padrao,
        palavras,
        ..BASE
    }
}

const fn info(
    id: &'static str,
    secao: usize,
    grupo: &'static str,
    titulo: &'static str,
    texto: &'static str,
) -> Item {
    Item {
        id,
        secao,
        grupo,
        titulo,
        texto,
        ..BASE
    }
}

const fn acao(
    id: &'static str,
    secao: usize,
    grupo: &'static str,
    titulo: &'static str,
    dica: &'static str,
    texto: &'static str,
    perigo: bool,
    palavras: &'static str,
) -> Item {
    Item {
        id,
        secao,
        grupo,
        titulo,
        dica,
        tipo: Tipo::Acao,
        texto,
        perigo,
        palavras,
        ..BASE
    }
}

const fn atalho(
    id: &'static str,
    grupo: &'static str,
    titulo: &'static str,
    teclas: &'static [&'static str],
) -> Item {
    Item {
        id,
        secao: 6,
        grupo,
        titulo,
        tipo: Tipo::Atalho,
        opcoes: teclas,
        palavras: "tecla teclado",
        ..BASE
    }
}

pub const ITENS: &[Item] = &[
    // ---- aparência
    opcoes(
        "tema",
        0,
        "Geral",
        "Tema",
        "\"Sistema\" acompanha o tema do Windows.",
        &["Claro", "Escuro", "Sistema"],
        0,
        "cor modo escuro claro noturno dark light",
    ),
    liga(
        "pulso",
        0,
        "Grade",
        "Destacar quando um status piora",
        "O cartão pulsa uma vez quando o aluno entra em alerta.",
        true,
        "pulso anel animacao cartao",
    ),
    opcoes(
        "tamanho",
        0,
        "Acessibilidade",
        "Tamanho da interface",
        "Aumenta textos, botões e espaços juntos, como o zoom do sistema.",
        &["100%", "110%", "125%"],
        0,
        "zoom escala texto fonte letra maior baixa visao acessibilidade",
    ),
    liga(
        "contraste",
        0,
        "Acessibilidade",
        "Mais contraste",
        "Textos de apoio e divisões mais escuros, para ler melhor.",
        false,
        "contraste baixa visao leitura acessibilidade",
    ),
    liga(
        "reduzir_movimento",
        0,
        "Acessibilidade",
        "Reduzir animações",
        "Para quem sente desconforto com movimento na tela.",
        false,
        "movimento animacao acessibilidade",
    ),
    // ---- avaliação
    Item {
        id: "tempo_extra",
        secao: 1,
        grupo: "Tempo",
        titulo: "Tempo extra por clique",
        tipo: Tipo::Passo,
        padrao: 10,
        faixa: (5, 30, 5, "min"),
        palavras: "minutos acrescentar estender prorrogar mais tempo",
        ..BASE
    },
    opcoes(
        "ao_acabar",
        1,
        "Tempo",
        "Quando o tempo acabar",
        "\"Avisar\" deixa a avaliação aberta até você encerrar.",
        &["Avisar", "Encerrar"],
        0,
        "fim termino encerrar automatico",
    ),
    liga(
        "bloqueio",
        1,
        "Bloqueio",
        "Bloquear o que estiver fora das listas",
        "Desligado, as tentativas só ficam registradas.",
        true,
        "bloquear site programa",
    )
    .aviso("Vale a partir da próxima turma aberta."),
    liga(
        "navegador",
        1,
        "Bloqueio",
        "Bloquear sites no próprio navegador",
        "Chrome, Edge e Firefox recusam o site antes de abrir. Desfeito ao encerrar a avaliação.",
        true,
        "politica gerenciada navegador chrome edge firefox site bloquear",
    )
    .aviso("Os navegadores mostram \"gerenciado pela sua organização\" durante a avaliação."),
    acao(
        "sites",
        1,
        "Listas",
        "Sites permitidos",
        "",
        "Editar",
        false,
        "dominio url navegador lista",
    ),
    acao(
        "programas",
        1,
        "Listas",
        "Programas bloqueados",
        "São fechados assim que abrem.",
        "Editar",
        false,
        "aplicativo processo lista",
    ),
    // ---- alertas
    opcoes(
        "avisos",
        2,
        "Avisos",
        "Mostrar avisos na tela para",
        "\"Alertas\" também inclui as críticas.",
        &["Alertas", "Só críticas", "Nenhum"],
        0,
        "toast notificacao aviso popup",
    ),
    opcoes(
        "duracao_avisos",
        2,
        "Avisos",
        "Tempo dos avisos na tela",
        "O aviso não some enquanto o ponteiro está sobre ele.",
        &["Curto", "Normal", "Longo"],
        1,
        "toast duracao notificacao",
    ),
    opcoes(
        "filtro",
        2,
        "Ocorrências",
        "Filtro inicial da atividade",
        "",
        &["Tudo", "Alertas"],
        0,
        "feed atividade lista filtro",
    ),
    // ---- monitoramento
    liga(
        "janela",
        3,
        "Na grade",
        "Título da janela em primeiro plano",
        "Aparece acima do nome do aluno, sem mostrar a tela.",
        true,
        "janela programa titulo grade privacidade",
    ),
    liga(
        "captura",
        3,
        "Tela do aluno",
        "Captura de tela sob demanda",
        "O aluno revisa a imagem e autoriza seu envio a cada pedido.",
        true,
        "screenshot captura tela imagem privacidade",
    )
    .aviso("Só quando você pede e só durante a avaliação."),
    liga(
        "usb",
        3,
        "Detecções",
        "Pendrives e dispositivos USB",
        "Avisa quando um pendrive ou disco externo é conectado.",
        true,
        "pendrive usb dispositivo",
    ),
    liga(
        "vm",
        3,
        "Detecções",
        "Máquinas virtuais",
        "VirtualBox, VMware e semelhantes.",
        true,
        "virtualbox vmware maquina virtual",
    ),
    liga(
        "ide",
        3,
        "Detecções",
        "Extensões de IA na IDE",
        "Copilot, Codeium, Tabnine e semelhantes.",
        true,
        "copilot extensao inteligencia artificial vscode",
    ),
    // ---- privacidade e dados
    opcoes(
        "retencao",
        4,
        "Relatórios",
        "Guardar relatórios por",
        "",
        &["30 dias", "90 dias", "1 ano"],
        1,
        "lgpd retencao prazo apagar",
    )
    .aviso("Depois disso, são apagados deste computador."),
    liga(
        "rel_capturas",
        4,
        "Relatórios",
        "Incluir capturas de tela no relatório",
        "Desligado, o relatório cita a captura sem a imagem.",
        false,
        "relatorio captura imagem",
    ),
    liga(
        "rel_matricula",
        4,
        "Relatórios",
        "Identificar alunos só pela matrícula",
        "Para compartilhar o relatório sem expor nomes.",
        false,
        "anonimo nome lgpd relatorio",
    ),
    info(
        "local",
        4,
        "Dados",
        "Onde ficam os dados",
        "Só neste computador",
    ),
    acao(
        "apagar",
        4,
        "Dados",
        "Apagar dados deste computador",
        "Remove relatórios e capturas guardados.",
        "Apagar",
        true,
        "excluir limpar lgpd",
    )
    .aviso("Não dá para desfazer."),
    // ---- conta e SUAP
    info("professor", 5, "Conta", "Professor", ""),
    info("campus", 5, "Conta", "Campus", "Pau dos Ferros"),
    acao(
        "sair",
        5,
        "Conta",
        "Sair da conta",
        "Com uma avaliação em andamento, encerre antes.",
        "Sair",
        false,
        "logout desconectar trocar conta",
    ),
    info("lab_mesa", 5, "Laboratório", "Este computador", ""),
    info("agentes", 5, "Laboratório", "Agentes", ""),
    acao(
        "chave",
        5,
        "Laboratório",
        "Chave de instalação",
        "Para instalar o Atalaia em mais computadores dos alunos. Vai ao lado do Atalaia-Setup.exe.",
        "Salvar",
        false,
        "chave instalar agente pareamento laboratorio setup pendrive",
    ),
    acao(
        "nova_chave",
        5,
        "Laboratório",
        "Gerar nova chave",
        "Use se a chave vazou ou se perdeu.",
        "Gerar",
        true,
        "chave nova trocar revogar pareamento seguranca",
    )
    .aviso(
        "Os computadores instalados com a chave antiga só voltam depois de instalados com a nova.",
    ),
    info("suap", 5, "SUAP", "Conexão", "Conectado"),
    acao(
        "sincronizar",
        5,
        "SUAP",
        "Turmas de hoje",
        "Busca de novo as turmas e os alunos no SUAP.",
        "Sincronizar",
        false,
        "atualizar turmas suap",
    ),
    // ---- atalhos
    atalho(
        "at_busca",
        "Painel",
        "Buscar aluno, PC ou matrícula",
        &["Ctrl", "F"],
    ),
    atalho(
        "at_desfazer",
        "Painel",
        "Desfazer a última ação",
        &["Ctrl", "Z"],
    ),
    atalho("at_esc", "Painel", "Fechar ou voltar um passo", &["Esc"]),
    atalho(
        "at_config",
        "Painel",
        "Abrir as configurações",
        &["Ctrl", ","],
    ),
    atalho("at_menus", "Painel", "Abrir os menus", &["F10"]),
    atalho(
        "at_demo",
        "Painel",
        "Painel de demonstração",
        &["Ctrl", "Shift", "D"],
    ),
    atalho(
        "at_detalhes",
        "Grade",
        "Abrir os detalhes do aluno",
        &["Enter"],
    ),
    atalho(
        "at_novo",
        "Janelas",
        "Criar ou adicionar (turma, laboratório, site, programa)",
        &["Ctrl", "N"],
    ),
    atalho(
        "at_importar",
        "Janelas",
        "Importar uma lista de arquivo",
        &["Ctrl", "I"],
    ),
    atalho(
        "at_buscar_janela",
        "Janelas",
        "Buscar na janela aberta",
        &["Ctrl", "F"],
    ),
    atalho(
        "at_salvar",
        "Janelas",
        "Salvar o laboratório no editor",
        &["Ctrl", "S"],
    ),
    atalho(
        "at_principal",
        "Preparação",
        "Abrir o painel ou preparar a turma criada",
        &["Ctrl", "Enter"],
    ),
    atalho(
        "at_secoes",
        "Preparação",
        "Ir para uma seção ou aba",
        &["Ctrl", "1…4"],
    ),
    atalho(
        "at_selecao",
        "Grade",
        "Selecionar vários alunos",
        &["Ctrl", "Clique"],
    ),
    atalho(
        "at_navegar",
        "Grade",
        "Ir para o próximo controle",
        &["Tab"],
    ),
    // ---- sobre (desafio, equipe e créditos ficam no modal "Sobre o Atalaia")
    info(
        "versao",
        7,
        "Atalaia",
        "Versão",
        concat!(env!("CARGO_PKG_VERSION"), " · protótipo"),
    ),
    acao(
        "sobre",
        7,
        "Atalaia",
        "Desafio, equipe e créditos",
        "",
        "Ver",
        false,
        "creditos equipe desafio nadic licenca fonte icones",
    ),
    acao(
        "exportar_config",
        7,
        "Configurações",
        "Exportar configurações",
        "Grava as opções e os laboratórios num arquivo JSON, para levar a outro computador.",
        "Exportar",
        false,
        "backup salvar json arquivo copiar levar",
    ),
    acao(
        "importar_config",
        7,
        "Configurações",
        "Importar configurações",
        "Lê um arquivo JSON exportado por outro Atalaia.",
        "Importar",
        false,
        "restaurar backup json arquivo carregar",
    )
    .aviso("Laboratórios com o mesmo nome são substituídos."),
    acao(
        "restaurar",
        7,
        "Configurações",
        "Restaurar padrões",
        "",
        "Restaurar",
        false,
        "resetar padrao redefinir",
    ),
];

pub fn item(id: &str) -> Option<&'static Item> {
    ITENS.iter().find(|i| i.id == id)
}

/// Valor fixo mostrado por um item informativo.
pub fn texto_info(it: &Item) -> String {
    match it.id {
        "professor" => suap::PROFESSOR.to_string(),
        _ => it.texto.to_string(),
    }
}

/// Itens que batem com a busca (todas as palavras, sem acento), na ordem do catálogo.
pub fn buscar(consulta: &str, normalizar: impl Fn(&str) -> String) -> Vec<&'static Item> {
    let termos: Vec<String> = normalizar(consulta)
        .split_whitespace()
        .map(String::from)
        .collect();
    if termos.is_empty() {
        return Vec::new();
    }
    ITENS
        .iter()
        .filter(|it| {
            let alvo = normalizar(&format!(
                "{} {} {} {} {} {} {}",
                it.titulo,
                it.aviso,
                it.dica,
                SECOES[it.secao].titulo,
                it.grupo,
                it.palavras,
                it.opcoes.join(" ")
            ));
            termos.iter().all(|t| alvo.contains(t.as_str()))
        })
        .collect()
}

#[derive(Clone)]
pub struct Prefs {
    valores: HashMap<&'static str, i32>,
    arquivo: Option<PathBuf>,
}

impl Prefs {
    /// Lê as preferências salvas. Sem `persistir` (cenas de captura), usa só os padrões.
    pub fn carregar(persistir: bool) -> Self {
        let mut p = Prefs {
            valores: HashMap::new(),
            arquivo: if persistir { arquivo() } else { None },
        };
        if let Some(texto) = p
            .arquivo
            .as_ref()
            .and_then(|a| std::fs::read_to_string(a).ok())
        {
            for linha in texto.lines() {
                let Some((chave, valor)) = linha.split_once('=') else {
                    continue;
                };
                if let (Some(it), Ok(v)) = (item(chave.trim()), valor.trim().parse::<i32>()) {
                    p.valores.insert(it.id, v);
                }
            }
        }
        p
    }

    pub fn get(&self, id: &str) -> i32 {
        let Some(it) = item(id) else { return 0 };
        let v = self.valores.get(it.id).copied().unwrap_or(it.padrao);
        valido(it, v).unwrap_or(it.padrao)
    }

    pub fn liga(&self, id: &str) -> bool {
        self.get(id) != 0
    }

    pub fn set(&mut self, id: &str, v: i32) -> bool {
        let Some(it) = item(id) else { return false };
        let Some(v) = valido(it, v) else { return false };
        if self.get(id) == v {
            return false;
        }
        self.valores.insert(it.id, v);
        self.salvar();
        true
    }

    /// As opções que fogem do padrão, para exportar.
    pub fn alteradas(&self) -> Vec<(&'static str, i32)> {
        let mut v: Vec<_> = self.valores.iter().map(|(k, v)| (*k, *v)).collect();
        v.sort();
        v
    }

    pub fn restaurar(&mut self) {
        self.valores.clear();
        self.salvar();
    }

    pub fn substituir(&mut self, outro: &Prefs) {
        self.valores = outro.valores.clone();
        self.salvar();
    }

    fn salvar(&self) {
        let Some(a) = &self.arquivo else { return };
        let mut chaves: Vec<_> = self.valores.iter().collect();
        chaves.sort();
        let texto: String = chaves.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
        if let Some(pasta) = a.parent() {
            let _ = std::fs::create_dir_all(pasta);
        }
        let _ = std::fs::write(a, texto);
    }
}

fn valido(it: &Item, v: i32) -> Option<i32> {
    match it.tipo {
        Tipo::Interruptor => (v == 0 || v == 1).then_some(v),
        Tipo::Opcoes => (0..it.opcoes.len() as i32).contains(&v).then_some(v),
        Tipo::Passo => {
            let (min, max, passo, _) = it.faixa;
            (v >= min && v <= max && (v - min) % passo == 0).then_some(v)
        }
        _ => None,
    }
}

/// Laboratórios cadastrados, ao lado das preferências.
pub fn arquivo_labs() -> Option<PathBuf> {
    // No PC da mesa de um laboratório, a planta é do computador, igual para todo professor.
    if let Some(mesa) = atalaia_central::pasta_da_mesa().filter(|p| p.is_dir()) {
        return Some(mesa.join("laboratorios.txt"));
    }
    Some(arquivo()?.with_file_name("laboratorios.txt"))
}

fn arquivo() -> Option<PathBuf> {
    let pasta = if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?).join("Atalaia")
    } else {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
        base.join("atalaia")
    };
    Some(pasta.join("preferencias.ini"))
}

pub struct TurmasManuais {
    caminho: Option<PathBuf>,
    turmas: Vec<Turma>,
}

impl TurmasManuais {
    pub fn carregar(persistir: bool) -> Self {
        let caminho = if persistir {
            arquivo().map(|p| p.with_file_name("turmas-manuais.json"))
        } else {
            None
        };
        Self::de_arquivo(caminho)
    }

    fn de_arquivo(caminho: Option<PathBuf>) -> Self {
        let turmas = caminho
            .as_deref()
            .map(ler_turmas)
            .transpose()
            .unwrap_or_else(|erro| {
                atalaia_core::depuracao::anotar("painel", &format!("turmas manuais: {erro}"));
                None
            })
            .unwrap_or_default();
        Self { caminho, turmas }
    }

    pub fn do_professor(&self, professor: &str) -> impl Iterator<Item = &Turma> {
        let professor = chave_professor(professor);
        self.turmas
            .iter()
            .filter(move |t| chave_professor(&t.professor) == professor)
    }

    pub fn guardar(&mut self, turma: Turma) -> io::Result<()> {
        atualizar_turma(&mut self.turmas, turma.clone());
        let Some(caminho) = self.caminho.as_deref() else {
            return Ok(());
        };
        if let Some(pasta) = caminho.parent() {
            fs::create_dir_all(pasta)?;
        }

        // Duas instâncias podem cadastrar turmas usando o mesmo perfil.
        let trava = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(caminho.with_extension("lock"))?;
        trava.lock()?;
        let mut turmas = ler_turmas(caminho)?;
        atualizar_turma(&mut turmas, turma);
        gravar_turmas(caminho, &turmas)?;
        self.turmas = turmas;
        Ok(())
    }
}

fn chave_professor(nome: &str) -> String {
    nome.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn atualizar_turma(turmas: &mut Vec<Turma>, turma: Turma) {
    let professor = chave_professor(&turma.professor);
    if let Some(anterior) = turmas.iter_mut().find(|t| {
        t.codigo.eq_ignore_ascii_case(&turma.codigo)
            && t.disciplina == turma.disciplina
            && t.curso == turma.curso
            && chave_professor(&t.professor) == professor
    }) {
        *anterior = turma;
    } else {
        turmas.push(turma);
    }
}

fn ler_turmas(caminho: &Path) -> io::Result<Vec<Turma>> {
    match fs::read(caminho) {
        Ok(dados) => serde_json::from_slice(&dados).map_err(io::Error::other),
        Err(erro) if erro.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(erro) => Err(erro),
    }
}

fn gravar_turmas(caminho: &Path, turmas: &[Turma]) -> io::Result<()> {
    let temporario = caminho.with_extension("tmp");
    let mut opcoes = OpenOptions::new();
    opcoes.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opcoes.mode(0o600);
    }
    let mut saida = opcoes.open(&temporario)?;
    let dados = serde_json::to_vec_pretty(turmas).map_err(io::Error::other)?;
    saida.write_all(&dados)?;
    saida.sync_all()?;
    drop(saida);
    fs::rename(temporario, caminho)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn turmas_manuais_voltam_com_lista_e_estimativa() {
        let identificador = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pasta = std::env::temp_dir().join(format!(
            "atalaia-turmas-{}-{identificador}",
            std::process::id()
        ));
        let caminho = pasta.join("turmas.json");
        let mut primeira = TurmasManuais::de_arquivo(Some(caminho.clone()));
        let mut segunda = TurmasManuais::de_arquivo(Some(caminho.clone()));
        let mut com_lista =
            suap::turma_manual("BD", "Banco de Dados", "TADS", "2026001 Ana Ribeiro", 20);
        com_lista.professor = "Maria Souza".into();
        let mut sem_lista = suap::turma_manual("POO", "", "", "", 27);
        sem_lista.professor = com_lista.professor.clone();
        primeira.guardar(com_lista.clone()).unwrap();
        segunda.guardar(sem_lista.clone()).unwrap();
        let lidas = TurmasManuais::de_arquivo(Some(caminho));
        assert_eq!(
            lidas.do_professor("maria  souza").collect::<Vec<_>>(),
            vec![&com_lista, &sem_lista]
        );
        assert_eq!(lidas.do_professor("Outro Professor").count(), 0);
        fs::remove_dir_all(pasta).unwrap();
    }

    fn n(s: &str) -> String {
        s.to_lowercase()
    }

    #[test]
    fn ids_unicos_e_padroes_validos() {
        for (i, a) in ITENS.iter().enumerate() {
            assert!(
                ITENS[i + 1..].iter().all(|b| b.id != a.id),
                "id repetido: {}",
                a.id
            );
            if matches!(a.tipo, Tipo::Interruptor | Tipo::Opcoes | Tipo::Passo) {
                assert_eq!(
                    valido(a, a.padrao),
                    Some(a.padrao),
                    "padrão inválido: {}",
                    a.id
                );
            }
        }
    }

    #[test]
    fn busca_por_todas_as_palavras() {
        assert!(buscar("tema", n).iter().any(|i| i.id == "tema"));
        assert!(buscar("escuro", n).iter().any(|i| i.id == "tema"));
        let r = buscar("captura relatorio", n);
        assert!(r.iter().any(|i| i.id == "rel_capturas"));
        assert!(!r.iter().any(|i| i.id == "captura"));
        assert!(buscar("   ", n).is_empty());
    }

    #[test]
    fn valores_fora_da_faixa_sao_recusados() {
        let mut p = Prefs {
            valores: HashMap::new(),
            arquivo: None,
        };
        assert!(!p.set("tempo_extra", 7));
        assert!(!p.set("tema", 9));
        assert!(p.set("tema", 1));
        assert_eq!(p.get("tema"), 1);
    }
}
