use crate::RegraPrograma;

pub struct Item {
    pub id: &'static str,
    pub nome: &'static str,
    pub grupo: &'static str,
    pub categoria: &'static str,
    pub cor: u32,
    pub processos: &'static [&'static str],
    pub dominios: &'static [&'static str],
    pub extensoes: &'static [&'static str],
    pub palavras: &'static [&'static str],
}

const SERVICOS: (&str, &str) = ("Inteligência artificial", "ia");
const EDITORES: (&str, &str) = ("Editores com IA", "ia");
const TERMINAL: (&str, &str) = ("Agentes de terminal", "ia");
const EXTENSOES: (&str, &str) = ("Extensões de IDE", "ia");
const MENSAGENS: (&str, &str) = ("Mensagens", "mensagem");
const REMOTO: (&str, &str) = ("Acesso remoto", "remoto");
const VIRTUAL: (&str, &str) = ("Máquinas virtuais", "vm");
const CODIGO: (&str, &str) = ("Repositórios de código", "codigo");

macro_rules! item {
    ($grupo:ident, $id:literal, $nome:literal, $cor:literal, $processos:expr, $dominios:expr, $extensoes:expr $(, $palavras:literal)*) => {
        Item {
            id: $id, nome: $nome, grupo: $grupo.0, categoria: $grupo.1, cor: $cor,
            processos: &$processos, dominios: &$dominios, extensoes: &$extensoes, palavras: &[$($palavras),*],
        }
    };
}

pub static ITENS: &[Item] = &[
    item!(
        SERVICOS,
        "chatgpt",
        "ChatGPT",
        0x087f65,
        ["chatgpt"],
        [
            "openai.com",
            "chatgpt.com",
            "oaistatic.com",
            "oaiusercontent.com"
        ],
        [],
        "chatgpt"
    ),
    item!(
        SERVICOS,
        "claude",
        "Claude",
        0xb45437,
        ["claude"],
        ["claude.ai", "anthropic.com", "claude.com"],
        [],
        "claude"
    ),
    item!(
        SERVICOS,
        "googlegemini",
        "Gemini",
        0x3561dc,
        ["gemini"],
        [
            "gemini.google.com",
            "aistudio.google.com",
            "bard.google.com",
            "generativelanguage.googleapis.com",
            "notebooklm.google.com"
        ],
        [],
        "gemini"
    ),
    item!(
        SERVICOS,
        "grok",
        "Grok",
        0x343435,
        ["grok"],
        ["x.ai", "grok.com"],
        [],
        "grok"
    ),
    item!(
        SERVICOS,
        "microsoftcopilot",
        "Microsoft Copilot",
        0x4757a8,
        ["copilot"],
        [
            "copilot.microsoft.com",
            "sydney.bing.com",
            "copilot.cloud.microsoft",
            "m365.cloud.microsoft"
        ],
        [],
        "copilot"
    ),
    item!(
        SERVICOS,
        "perplexity",
        "Perplexity",
        0x13777d,
        ["perplexity"],
        ["perplexity.ai"],
        [],
        "perplexity"
    ),
    item!(
        SERVICOS,
        "deepseek",
        "DeepSeek",
        0x4657cc,
        ["deepseek"],
        ["deepseek.com"],
        [],
        "deepseek"
    ),
    item!(
        SERVICOS,
        "lmarena",
        "LMArena",
        0x5545a4,
        [],
        ["lmarena.ai"],
        []
    ),
    item!(SERVICOS, "poe", "Poe", 0x613eb3, ["poe"], ["poe.com"], []),
    item!(SERVICOS, "meta", "Meta AI", 0x0866ff, [], ["meta.ai"], []),
    item!(
        SERVICOS,
        "mistralai",
        "Le Chat / Mistral",
        0xbc4f07,
        [],
        ["mistral.ai", "chat.mistral.ai"],
        []
    ),
    item!(
        SERVICOS,
        "qwen",
        "Qwen",
        0x5a48b4,
        ["qwen"],
        ["qwen.ai", "chat.qwen.ai", "tongyi.aliyun.com"],
        []
    ),
    item!(
        SERVICOS,
        "huggingface",
        "Hugging Face",
        0x956100,
        [],
        ["huggingface.co", "hf.co"],
        []
    ),
    item!(SERVICOS, "duckai", "Duck.ai", 0xb34f27, [], ["duck.ai"], []),
    item!(
        SERVICOS,
        "ollama",
        "Ollama",
        0x343435,
        ["ollama*", "llama-server", "llama-cli"],
        ["ollama.com"],
        []
    ),
    item!(
        SERVICOS,
        "lmstudio",
        "LM Studio",
        0x643eb3,
        ["lm studio", "lmstudio", "lms"],
        ["lmstudio.ai"],
        []
    ),
    item!(
        SERVICOS,
        "gpt4all",
        "GPT4All",
        0x235f88,
        ["gpt4all"],
        ["gpt4all.io"],
        []
    ),
    item!(SERVICOS, "jan", "Jan", 0x343435, ["jan"], ["jan.ai"], []),
    item!(SERVICOS, "youcom", "You.com", 0x3d5394, [], ["you.com"], []),
    item!(SERVICOS, "groq", "Groq", 0x623981, [], ["groq.com"], []),
    item!(
        SERVICOS,
        "characterai",
        "Character.AI",
        0x306e68,
        [],
        ["character.ai"],
        []
    ),
    item!(
        SERVICOS,
        "kimi",
        "Kimi",
        0x37445a,
        [],
        ["kimi.com", "moonshot.cn"],
        []
    ),
    item!(SERVICOS, "manus", "Manus", 0x715331, [], ["manus.im"], []),
    item!(
        SERVICOS,
        "cohere",
        "Cohere",
        0x4e5762,
        [],
        ["cohere.com"],
        []
    ),
    item!(
        SERVICOS,
        "togetherai",
        "Together AI",
        0x784560,
        [],
        ["together.ai"],
        []
    ),
    item!(
        SERVICOS,
        "openrouter",
        "OpenRouter",
        0x3d5394,
        [],
        ["openrouter.ai"],
        []
    ),
    item!(
        SERVICOS,
        "fireworksai",
        "Fireworks AI",
        0x623981,
        [],
        ["fireworks.ai"],
        []
    ),
    item!(
        SERVICOS,
        "replicate",
        "Replicate",
        0x306e68,
        [],
        ["replicate.com"],
        []
    ),
    item!(SERVICOS, "sider", "Sider", 0x37445a, [], ["sider.ai"], []),
    item!(
        SERVICOS,
        "monica",
        "Monica",
        0x715331,
        [],
        ["monica.im"],
        []
    ),
    item!(
        SERVICOS,
        "merlin",
        "Merlin",
        0x4e5762,
        [],
        ["getmerlin.in", "merlin.foyer.work"],
        []
    ),
    item!(SERVICOS, "maxai", "MaxAI", 0x784560, [], ["maxai.me"], []),
    item!(SERVICOS, "harpa", "HARPA", 0x3d5394, [], ["harpa.ai"], []),
    item!(
        SERVICOS,
        "chatgptbox",
        "ChatGPTBox",
        0x623981,
        [],
        ["chatgptbox.app"],
        []
    ),
    item!(SERVICOS, "wetab", "WeTab", 0x306e68, [], ["wetab.link"], []),
    item!(
        SERVICOS,
        "aitopia",
        "Aitopia",
        0x37445a,
        [],
        ["aitopia.ai"],
        []
    ),
    item!(SERVICOS, "liner", "Liner", 0x715331, [], ["liner.com"], []),
    item!(
        SERVICOS,
        "chathub",
        "ChatHub",
        0x4e5762,
        [],
        ["chathub.gg"],
        []
    ),
    item!(
        SERVICOS,
        "doubao",
        "Doubao",
        0x784560,
        [],
        ["doubao.com"],
        []
    ),
    item!(
        SERVICOS,
        "ernie",
        "ERNIE Bot",
        0x3d5394,
        [],
        ["yiyan.baidu.com"],
        []
    ),
    item!(SERVICOS, "pi", "Pi", 0x623981, [], ["pi.ai"], []),
    item!(
        SERVICOS,
        "writesonic",
        "Writesonic",
        0x306e68,
        [],
        ["writesonic.com"],
        []
    ),
    item!(
        SERVICOS,
        "chatpdf",
        "ChatPDF",
        0x37445a,
        [],
        ["chatpdf.com"],
        []
    ),
    item!(
        SERVICOS,
        "quillbot",
        "QuillBot",
        0x715331,
        [],
        ["quillbot.com"],
        []
    ),
    item!(
        SERVICOS,
        "wolfram",
        "Wolfram Alpha",
        0x4e5762,
        [],
        ["wolframalpha.com"],
        []
    ),
    item!(
        SERVICOS,
        "codepal",
        "CodePal",
        0x784560,
        [],
        ["codepal.ai"],
        []
    ),
    item!(
        SERVICOS,
        "codeconvert",
        "CodeConvert",
        0x3d5394,
        [],
        ["codeconvert.ai"],
        []
    ),
    item!(
        SERVICOS,
        "zzzcode",
        "ZZZ Code",
        0x623981,
        [],
        ["zzzcode.ai"],
        []
    ),
    item!(
        SERVICOS,
        "zai",
        "Z.ai",
        0x306e68,
        [],
        ["chat.z.ai", "z.ai"],
        []
    ),
    item!(
        SERVICOS,
        "genspark",
        "Genspark",
        0x37445a,
        [],
        ["genspark.ai"],
        []
    ),
    item!(
        SERVICOS,
        "abacus",
        "Abacus.AI",
        0x715331,
        [],
        ["abacus.ai"],
        []
    ),
    item!(SERVICOS, "t3chat", "T3 Chat", 0x4e5762, [], ["t3.chat"], []),
    item!(
        SERVICOS,
        "koboldcpp",
        "KoboldCpp",
        0x784560,
        ["koboldcpp*"],
        [],
        []
    ),
    item!(
        SERVICOS,
        "textgeneration",
        "Text Generation WebUI",
        0x3d5394,
        ["text-generation*"],
        [],
        []
    ),
    item!(SERVICOS, "msty", "Msty", 0x623981, ["msty"], [], []),
    item!(
        EDITORES,
        "cursor",
        "Cursor",
        0x343435,
        ["cursor", "cursor-agent"],
        ["cursor.sh", "cursor.com", "cursorapi.com"],
        []
    ),
    item!(
        EDITORES,
        "windsurf",
        "Windsurf",
        0x116c65,
        ["windsurf", "language_server_*"],
        ["windsurf.com"],
        []
    ),
    item!(
        EDITORES,
        "trae",
        "Trae",
        0x107b51,
        ["trae"],
        ["trae.ai"],
        []
    ),
    item!(
        EDITORES,
        "kiro",
        "Kiro",
        0x573a9c,
        ["kiro"],
        ["kiro.dev"],
        []
    ),
    item!(
        EDITORES,
        "antigravity",
        "Antigravity",
        0x315ecf,
        ["antigravity"],
        ["antigravity.google"],
        []
    ),
    item!(
        EDITORES,
        "zedindustries",
        "Zed",
        0x285899,
        ["zed"],
        ["zed.dev"],
        []
    ),
    item!(
        EDITORES,
        "replit",
        "Replit",
        0x3d5394,
        [],
        ["replit.com"],
        []
    ),
    item!(EDITORES, "v0", "v0", 0x623981, [], ["v0.dev"], []),
    item!(EDITORES, "bolt", "Bolt", 0x306e68, [], ["bolt.new"], []),
    item!(
        EDITORES,
        "lovable",
        "Lovable",
        0x37445a,
        [],
        ["lovable.dev"],
        []
    ),
    item!(
        EDITORES,
        "stackblitz",
        "StackBlitz",
        0x715331,
        [],
        ["stackblitz.com"],
        []
    ),
    item!(
        EDITORES,
        "codesandbox",
        "CodeSandbox",
        0x4e5762,
        [],
        ["codesandbox.io"],
        []
    ),
    item!(
        TERMINAL,
        "claudecode",
        "Claude Code",
        0xb45437,
        ["cmd:@anthropic-ai/claude-code"],
        [],
        ["anthropic.claude-code"]
    ),
    item!(
        TERMINAL,
        "codex",
        "Codex",
        0x5145a8,
        ["codex", "cmd:@openai/codex"],
        [],
        ["openai.chatgpt"]
    ),
    item!(
        TERMINAL,
        "geminicli",
        "Gemini CLI",
        0x3561dc,
        ["cmd:@google/gemini-cli"],
        [],
        ["google.gemini-cli"]
    ),
    item!(
        TERMINAL,
        "aider",
        "Aider",
        0x70449a,
        ["aider", "cmd:-m aider"],
        ["aider.chat"],
        []
    ),
    item!(
        TERMINAL,
        "opencode",
        "OpenCode",
        0x343435,
        ["opencode"],
        ["opencode.ai"],
        []
    ),
    item!(TERMINAL, "goose", "Goose", 0x3d5394, ["goose"], [], []),
    item!(TERMINAL, "amp", "Amp", 0x623981, ["amp"], [], []),
    item!(
        EXTENSOES,
        "githubcopilot",
        "GitHub Copilot",
        0x4f4199,
        ["copilot-language-server*", "copilot-agent*"],
        [
            "githubcopilot.com",
            "copilot-proxy.githubusercontent.com",
            "copilot.github.com",
            "copilot.githubassets.com",
            "api.individual.githubcopilot.com",
            "githubnext.com"
        ],
        ["github.copilot", "github-copilot"]
    ),
    item!(
        EXTENSOES,
        "codeium",
        "Codeium",
        0x116c65,
        ["codeium*"],
        ["codeium.com", "exafunction.com"],
        ["codeium."]
    ),
    item!(
        EXTENSOES,
        "tabnine",
        "Tabnine",
        0x96334d,
        ["tabnine*"],
        ["tabnine.com"],
        ["tabnine."]
    ),
    item!(
        EXTENSOES,
        "continue",
        "Continue",
        0x753894,
        [],
        ["continue.dev"],
        ["continue.continue"]
    ),
    item!(
        EXTENSOES,
        "cline",
        "Cline",
        0x32618e,
        [],
        ["cline.bot"],
        ["saoudrizwan.claude-dev"]
    ),
    item!(
        EXTENSOES,
        "roocode",
        "Roo Code",
        0x7355a5,
        [],
        ["roocode.com"],
        ["rooveterinaryinc.roo-cline"]
    ),
    item!(
        EXTENSOES,
        "amazonq",
        "Amazon Q",
        0x6239a4,
        [],
        [
            "q.us-east-1.amazonaws.com",
            "codewhisperer.us-east-1.amazonaws.com",
            "aws.dev"
        ],
        [
            "amazonwebservices.amazon-q",
            "amazonwebservices.codewhisperer",
            "aws-toolkit"
        ]
    ),
    item!(
        EXTENSOES,
        "sourcegraph",
        "Cody",
        0x99417f,
        ["cody*"],
        ["sourcegraph.com"],
        ["sourcegraph.cody"]
    ),
    item!(
        EXTENSOES,
        "supermaven",
        "Supermaven",
        0x266373,
        ["supermaven*"],
        ["supermaven.com"],
        ["supermaven."]
    ),
    item!(
        EXTENSOES,
        "kilocode",
        "Kilo Code",
        0x685b22,
        [],
        ["kilocode.ai"],
        ["kilocode."]
    ),
    item!(
        EXTENSOES,
        "geminiassist",
        "Gemini Code Assist",
        0x3561dc,
        [],
        [],
        ["google.geminicodeassist"]
    ),
    item!(
        EXTENSOES,
        "jetbrains",
        "JetBrains AI Assistant",
        0x343435,
        [],
        [
            "api.jetbrains.ai",
            "grazie.ai",
            "grazie.aws.intellij.net",
            "jetbrains.ai"
        ],
        ["ml-llm", "junie"]
    ),
    item!(
        EXTENSOES,
        "blackbox",
        "Blackbox",
        0x3d5394,
        [],
        ["blackbox.ai", "blackbox.chat"],
        ["blackboxapp."]
    ),
    item!(EXTENSOES, "genie", "Genie", 0x623981, [], [], ["genieai."]),
    item!(
        EXTENSOES,
        "codegpt",
        "CodeGPT",
        0x306e68,
        [],
        ["codegpt.co"],
        ["danielsanmedium.dscodegpt", "codegpt"]
    ),
    item!(
        EXTENSOES,
        "bito",
        "Bito",
        0x37445a,
        [],
        ["bito.ai"],
        ["bito."]
    ),
    item!(
        EXTENSOES,
        "azure",
        "Azure",
        0x715331,
        [],
        [],
        ["ms-toolsai.vscode-ai"]
    ),
    item!(
        EXTENSOES,
        "intellicode",
        "IntelliCode",
        0x4e5762,
        [],
        ["intellicode.vsengsaas.visualstudio.com"],
        ["visualstudioexptteam.vscodeintellicode"]
    ),
    item!(
        EXTENSOES,
        "augment",
        "Augment",
        0x784560,
        [],
        ["augmentcode.com"],
        ["augment."]
    ),
    item!(
        EXTENSOES,
        "phind",
        "Phind",
        0x3d5394,
        [],
        ["phind.com"],
        ["phind."]
    ),
    item!(EXTENSOES, "pieces", "Pieces", 0x623981, [], [], ["pieces."]),
    item!(
        MENSAGENS,
        "whatsapp",
        "WhatsApp",
        0x147549,
        ["whatsapp*"],
        ["whatsapp.com", "whatsapp.net"],
        [],
        "whatsapp"
    ),
    item!(
        MENSAGENS,
        "telegram",
        "Telegram",
        0x0878a7,
        ["telegram*"],
        ["telegram.org", "t.me"],
        [],
        "telegram"
    ),
    item!(
        MENSAGENS,
        "discord",
        "Discord",
        0x5257c3,
        ["discord*"],
        ["discord.com", "discord.gg", "discordapp.com"],
        [],
        "discord"
    ),
    item!(
        MENSAGENS,
        "slack",
        "Slack",
        0x632260,
        ["slack"],
        ["slack.com"],
        []
    ),
    item!(
        MENSAGENS,
        "microsoftteams",
        "Microsoft Teams",
        0x5352aa,
        ["teams", "ms-teams", "msteams"],
        ["teams.microsoft.com", "teams.live.com"],
        []
    ),
    item!(
        MENSAGENS,
        "signal",
        "Signal",
        0x2c5dd7,
        ["signal*"],
        ["signal.org"],
        []
    ),
    item!(
        MENSAGENS,
        "messenger",
        "Messenger",
        0x0866ff,
        ["messenger"],
        ["messenger.com"],
        []
    ),
    item!(
        MENSAGENS,
        "skype",
        "Skype",
        0x00769f,
        ["skype*"],
        ["skype.com"],
        []
    ),
    item!(
        MENSAGENS,
        "element",
        "Element",
        0x3d5394,
        ["element*"],
        ["element.io"],
        []
    ),
    item!(
        MENSAGENS,
        "zoom",
        "Zoom",
        0x623981,
        ["zoom"],
        ["zoom.us"],
        []
    ),
    item!(
        MENSAGENS,
        "thunderbird",
        "Thunderbird",
        0x306e68,
        ["thunderbird"],
        [],
        []
    ),
    item!(
        REMOTO,
        "anydesk",
        "AnyDesk",
        0xbb2c2f,
        ["anydesk*"],
        ["anydesk.com"],
        []
    ),
    item!(
        REMOTO,
        "teamviewer",
        "TeamViewer",
        0x0a61ae,
        ["teamviewer*"],
        ["teamviewer.com"],
        []
    ),
    item!(
        REMOTO,
        "rustdesk",
        "RustDesk",
        0x266c9d,
        ["rustdesk*"],
        ["rustdesk.com"],
        []
    ),
    item!(
        REMOTO,
        "parsec",
        "Parsec",
        0x7436a9,
        ["parsec*"],
        ["parsec.app"],
        []
    ),
    item!(
        REMOTO,
        "mstsc",
        "Área de Trabalho Remota",
        0x315b93,
        ["mstsc"],
        [],
        []
    ),
    item!(
        REMOTO,
        "vnc",
        "VNC",
        0x05786e,
        ["vncviewer", "tightvnc*", "x11vnc"],
        ["realvnc.com", "tightvnc.com"],
        []
    ),
    item!(
        REMOTO,
        "chromeremotedesktop",
        "Chrome Remote Desktop",
        0x22744d,
        ["chrome_remote*", "remoting_host"],
        ["remotedesktop.google.com"],
        []
    ),
    item!(
        REMOTO,
        "quickassist",
        "Assistência Rápida",
        0x4264a8,
        ["quickassist"],
        ["remoteassistance.support.services.microsoft.com"],
        []
    ),
    item!(REMOTO, "remmina", "Remmina", 0x3d5394, ["remmina"], [], []),
    item!(REMOTO, "scrcpy", "scrcpy", 0x623981, ["scrcpy"], [], []),
    item!(
        REMOTO,
        "kde",
        "KDE Connect",
        0x306e68,
        ["kdeconnect*"],
        [],
        []
    ),
    item!(
        VIRTUAL,
        "virtualbox",
        "VirtualBox",
        0x21497b,
        ["virtualbox*", "vboxheadless", "vboxsvc"],
        ["virtualbox.org"],
        []
    ),
    item!(
        VIRTUAL,
        "vmware",
        "VMware",
        0x64676c,
        ["vmware*", "vmplayer"],
        ["vmware.com"],
        []
    ),
    item!(
        VIRTUAL,
        "qemu",
        "QEMU",
        0xa05225,
        ["qemu-system-*", "gnome-boxes", "virt-manager"],
        ["qemu.org"],
        []
    ),
    item!(
        VIRTUAL,
        "hyperv",
        "Hyper-V",
        0x315b93,
        ["vmconnect", "vmwp"],
        [],
        []
    ),
    item!(VIRTUAL, "wsl", "WSL", 0x715b19, ["wsl", "wslhost"], [], []),
    item!(
        VIRTUAL,
        "bluestacks",
        "BlueStacks",
        0x327947,
        ["bluestacks*"],
        ["bluestacks.com"],
        []
    ),
    item!(
        VIRTUAL,
        "nox",
        "Nox",
        0x314c92,
        ["nox*"],
        ["bignox.com"],
        []
    ),
    // Código pronto de colegas e de projetos: bloqueado por padrão, como os buscadores.
    item!(
        CODIGO,
        "github",
        "GitHub",
        0x24292f,
        ["githubdesktop"],
        [
            "github.com",
            "github.dev",
            "raw.githubusercontent.com",
            "gist.githubusercontent.com"
        ],
        []
    ),
];

pub fn item_da_regra(executavel: &str) -> Option<&'static Item> {
    let id = executavel.strip_prefix("catalogo:")?;
    ITENS.iter().find(|item| item.id == id)
}

pub fn regras_padrao() -> Vec<RegraPrograma> {
    ITENS
        .iter()
        .map(|item| RegraPrograma {
            categoria: item.grupo.into(),
            nome: item.nome.into(),
            executavel: format!("catalogo:{}", item.id),
            ativo: true,
        })
        .collect()
}
