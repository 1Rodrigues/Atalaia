//! As regras da avaliação: o que o professor configurou no painel, mais os complementos que o
//! agente traz de fábrica (motores de plugins, extensões de navegador, proxies, DNS cifrado).
//!
//! A política do painel chega como JSON no início da sessão. Este módulo a transforma em listas
//! prontas para comparar e responde às perguntas dos detectores: "este processo está na lista?",
//! "este domínio é de IA?", "esta extensão é um assistente?".

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Internet {
    Alertar,
    Avisar,
    Ignorar,
    /// Lista de sites permitidos ("allowed hosts"): só os domínios que o professor liberou
    /// passam; qualquer outro, inclusive buscadores e portais, é tratado como suspeito.
    Permitidos,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Veredito {
    /// Está numa lista de bloqueio (categoria).
    Bloqueado(String),
    /// Permitido pelo professor ou ruído do próprio sistema.
    Liberado,
    /// Buscador ou portal grande (Google, Bing, Microsoft, MSN...). Fora do modo `Permitidos`
    /// conta como liberado; nele, é suspeito quando quem acessa é um navegador.
    Portal,
    /// Qualquer outro site: segue a regra `internet`.
    Internet,
}

#[derive(Debug, Clone)]
pub struct Politica {
    pub processos: Vec<(String, Vec<String>)>,
    pub dominios: Vec<(String, Vec<String>)>,
    dominios_extra: Vec<&'static str>,
    catalogo_desligado: Vec<String>,
    pub so_registrar: bool,
    pub liberados: Vec<String>,
    pub internet: Internet,
    pub extensoes: Vec<(String, String)>,
    pub palavras_janela: Vec<String>,
    pub encerrar_processos: bool,
    /// Site bloqueado ou fora da lista: além de registrar, fechar a aba (feito na sessão do aluno,
    /// pela `atalaia-sessao`; o Linux de desenvolvimento não tem app do aluno).
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fechar_abas: bool,
    /// Depois de fechar a aba, abrir a página "Este site é bloqueado pelo Atalaia".
    #[cfg_attr(not(windows), allow(dead_code))]
    pub pagina_bloqueio: bool,
    /// Interruptores de "Detecções" das configurações do professor. Desligado, o assunto não
    /// vira evento (o detector segue rodando, para não dar falso "novo" se for religado).
    pub detectar_usb: bool,
    pub detectar_vm: bool,
    pub detectar_extensoes: bool,
    /// Grava a lista de sites como política gerenciada dos navegadores durante a avaliação
    /// (`navegadores.rs`): o navegador recusa o site antes de abrir. Ligada por padrão.
    pub politica_navegador: bool,
}

// ------------------------------------------------------------------ padrões do painel
// Usados só se o painel mandar uma política incompleta. São os mesmos de `atalaia/comum/listas.py`.

const PROCESSOS_PADRAO: &[(&str, &[&str])] = &[
    ("ia", &["chatgpt", "claude", "copilot", "gemini", "perplexity", "deepseek", "cursor", "windsurf",
             "trae", "kiro", "antigravity", "zed", "codex", "aider", "opencode", "cursor-agent", "goose",
             "amp", "qwen", "cmd:@anthropic-ai/claude-code", "cmd:@openai/codex", "cmd:@google/gemini-cli",
             "cmd:-m aider", "copilot-language-server*", "copilot-agent*", "language_server_*", "tabnine*",
             "codeium*", "supermaven*", "cody*", "ollama*", "lm studio", "lmstudio", "lms", "llama-server",
             "llama-cli", "gpt4all", "jan", "koboldcpp*", "text-generation*", "msty"]),
    ("navegador", &["chrome", "google-chrome*", "chromium*", "firefox*", "msedge", "microsoft-edge*",
                    "opera*", "brave*", "vivaldi*", "iexplore", "tor", "tor-browser*", "librewolf",
                    "waterfox", "arc", "thorium*"]),
    ("mensagem", &["whatsapp*", "telegram*", "discord*", "slack", "teams", "ms-teams", "msteams", "skype*",
                   "signal*", "element*", "zoom", "thunderbird", "messenger"]),
    ("vm", &["virtualbox*", "vboxheadless", "vboxsvc", "vmware*", "vmplayer", "qemu-system-*", "vmconnect",
             "vmwp", "wsl", "wslhost", "bluestacks*", "nox*"]),
    ("remoto", &["anydesk*", "teamviewer*", "rustdesk*", "parsec*", "mstsc", "vncviewer", "tightvnc*",
                 "chrome_remote*", "remoting_host", "quickassist", "scrcpy"]),
];

const DOMINIOS_PADRAO: &[(&str, &[&str])] = &[
    ("ia", &["openai.com", "chatgpt.com", "oaistatic.com", "oaiusercontent.com", "claude.ai",
             "anthropic.com", "claude.com", "gemini.google.com", "aistudio.google.com", "bard.google.com",
             "generativelanguage.googleapis.com", "notebooklm.google.com", "copilot.microsoft.com",
             "sydney.bing.com", "githubcopilot.com", "copilot-proxy.githubusercontent.com",
             "copilot.github.com", "perplexity.ai", "deepseek.com", "poe.com", "you.com", "phind.com",
             "huggingface.co", "hf.co", "mistral.ai", "groq.com", "x.ai", "grok.com", "meta.ai", "duck.ai",
             "character.ai", "qwen.ai", "kimi.com", "moonshot.cn", "manus.im", "lmarena.ai", "cohere.com",
             "together.ai", "openrouter.ai", "fireworks.ai", "replicate.com", "codeium.com", "windsurf.com",
             "tabnine.com", "cursor.sh", "cursor.com", "blackbox.ai", "sourcegraph.com", "supermaven.com",
             "continue.dev", "zed.dev", "kiro.dev", "api.jetbrains.ai", "codewhisperer.us-east-1.amazonaws.com",
             "q.us-east-1.amazonaws.com", "replit.com", "v0.dev", "bolt.new", "lovable.dev", "ollama.com"]),
    ("mensagem", &["whatsapp.com", "whatsapp.net", "telegram.org", "t.me", "discord.com", "discord.gg",
                   "discordapp.com", "messenger.com", "slack.com", "signal.org"]),
];

const EXTENSOES_PADRAO: &[(&str, &str)] = &[
    ("github.copilot", "GitHub Copilot"), ("codeium.", "Codeium / Windsurf"), ("tabnine.", "Tabnine"),
    ("continue.continue", "Continue"), ("saoudrizwan.claude-dev", "Cline"),
    ("rooveterinaryinc.roo-cline", "Roo Code"), ("kilocode.", "Kilo Code"),
    ("anthropic.claude-code", "Claude Code"), ("openai.chatgpt", "ChatGPT / Codex"),
    ("google.geminicodeassist", "Gemini Code Assist"), ("google.gemini-cli", "Gemini CLI"),
    ("amazonwebservices.amazon-q", "Amazon Q"), ("amazonwebservices.codewhisperer", "CodeWhisperer"),
    ("sourcegraph.cody", "Cody"), ("supermaven.", "Supermaven"), ("blackboxapp.", "Blackbox AI"),
    ("genieai.", "Genie AI"), ("danielsanmedium.dscodegpt", "CodeGPT"), ("bito.", "Bito"),
    ("ms-toolsai.vscode-ai", "Azure AI"), ("visualstudioexptteam.vscodeintellicode", "IntelliCode"),
    ("augment.", "Augment"), ("phind.", "Phind"), ("pieces.", "Pieces"),
    ("github-copilot", "GitHub Copilot (JetBrains)"), ("ml-llm", "JetBrains AI Assistant"),
    ("codegpt", "CodeGPT (JetBrains)"), ("aws-toolkit", "Amazon Q (JetBrains)"), ("junie", "JetBrains Junie"),
];

const PALAVRAS_PADRAO: &[&str] = &["chatgpt", "claude", "gemini", "copilot", "perplexity", "deepseek",
                                   "grok", "whatsapp", "telegram", "discord"];

// ------------------------------------------------------------------ complementos do agente
// Somados às listas do painel. O professor continua mandando: o que estiver em
// "domínios liberados" vence estes complementos.

/// Serviços por trás de extensões de navegador e de plugins de IDE que o painel ainda não lista.
const DOMINIOS_IA_EXTRA: &[&str] = &[
    "sider.ai", "monica.im", "getmerlin.in", "merlin.foyer.work", "maxai.me", "harpa.ai", "chatgptbox.app",
    "wetab.link", "aitopia.ai", "liner.com", "chathub.gg", "copilot.cloud.microsoft", "m365.cloud.microsoft",
    "cursorapi.com", "exafunction.com", "grazie.ai", "grazie.aws.intellij.net", "jetbrains.ai",
    "intellicode.vsengsaas.visualstudio.com", "codegpt.co", "bito.ai", "augmentcode.com", "cline.bot",
    "kilocode.ai", "aws.dev", "chat.qwen.ai", "tongyi.aliyun.com", "doubao.com", "yiyan.baidu.com",
    "chat.mistral.ai", "pi.ai", "writesonic.com", "chatpdf.com", "quillbot.com", "wolframalpha.com",
    "blackbox.chat", "codepal.ai", "codeconvert.ai", "zzzcode.ai", "chat.z.ai", "z.ai", "genspark.ai",
    "abacus.ai", "t3.chat", "lmstudio.ai", "gpt4all.io", "jan.ai", "stackblitz.com", "codesandbox.io",
    "githubnext.com", "copilot.githubassets.com", "api.individual.githubcopilot.com",
];

/// Sites que abrem outros sites "por dentro" (proxy na web) e tradutores usados como proxy.
const DOMINIOS_PROXY: &[&str] = &[
    "croxyproxy.com", "croxyproxy.rocks", "croxy.network", "proxysite.com", "proxysite.cloud", "hide.me",
    "hidester.com", "kproxy.com", "4everproxy.com", "proxyium.com", "blockaway.net", "proxyscrape.com",
    "plainproxies.com", "steganos.com", "anonymouse.org", "whoer.net", "vpnbook.com", "filterbypass.me",
    "unblockit.app", "genmirror.com", "proxfree.com", "zalmos.com", "atozproxy.com", "croxyproxy.net",
    "scraperapi.com", "12ft.io", "translate.goog", "translate.yandex.net", "webproxy.to", "holyubofficial.net",
    "interstellarnetwork.org", "nebulaproxy.io", "ultraviolet.rs", "rammerhead.org", "titaniumnetwork.org",
];

/// Resolvedores de DNS cifrado (DoH/DoT): quem fala com eles esconde os nomes dos sites.
pub const DOMINIOS_DOH: &[&str] = &[
    "dns.google", "cloudflare-dns.com", "one.one.one.one", "dns.quad9.net", "doh.opendns.com",
    "dns.nextdns.io", "dns.adguard-dns.com", "doh.cleanbrowsing.org", "dns.mullvad.net", "doh.dns.sb",
    "dns.controld.com", "freedns.controld.com", "doh.libredns.gr",
];
pub const IPS_DOH: &[&str] = &[
    "8.8.8.8", "8.8.4.4", "1.1.1.1", "1.0.0.1", "9.9.9.9", "149.112.112.112", "208.67.222.222",
    "208.67.220.220", "94.140.14.14", "94.140.15.15", "2001:4860:4860::8888", "2001:4860:4860::8844",
    "2606:4700:4700::1111", "2606:4700:4700::1001", "2620:fe::fe",
];

/// VPNs e túneis: programas que levam o tráfego para fora da vista do laboratório.
const PROCESSOS_VPN: &[&str] = &[
    "openvpn*", "wireguard*", "wg", "protonvpn*", "nordvpn*", "windscribe*", "tailscale*", "zerotier*",
    "psiphon*", "ultrasurf*", "lantern*", "cloudflared", "cloudflare warp", "ngrok*", "hamachi*", "tunnelbear*",
    "expressvpn*", "surfshark*", "hotspotshield*", "softether*", "v2ray*", "xray", "sing-box", "clash*",
    "shadowsocks*", "ss-local", "trojan*", "outline*", "ssh", "plink", "putty", "chisel", "frpc",
];

/// Motores de plugins de IA: só existem como processo quando o plugin está ATIVO numa IDE.
pub const MOTORES_PLUGIN: &[(&str, &str)] = &[
    ("copilot-language-server*", "GitHub Copilot"), ("copilot-agent*", "GitHub Copilot"),
    ("copilot-win*", "GitHub Copilot"), ("language_server_windows*", "Codeium / Windsurf"),
    ("language_server_linux*", "Codeium / Windsurf"), ("tabnine*", "Tabnine"), ("wd-tabnine*", "Tabnine"),
    ("supermaven*", "Supermaven"), ("sm-agent*", "Supermaven"), ("cody-agent*", "Cody"), ("codeium*", "Codeium"),
    ("continue-binary*", "Continue"), ("kite*", "Kite"), ("amazon-q*", "Amazon Q"), ("codewhisperer*", "Amazon Q"),
    ("aws-lsp-codewhisperer*", "Amazon Q"), ("qchat*", "Amazon Q"), ("augment*", "Augment"),
    ("gemini-cli*", "Gemini CLI"), ("claude-code*", "Claude Code"), ("cursor-agent*", "Cursor"),
    ("intellicode*", "IntelliCode"), ("jetbrains-ai*", "JetBrains AI"), ("full-line*", "JetBrains Full Line"),
];
/// Trechos na linha de comando de `node`/`java`/`python` que denunciam o motor de um plugin.
pub const MOTORES_PLUGIN_CMD: &[(&str, &str)] = &[
    ("copilot-language-server", "GitHub Copilot"), ("@github/copilot", "GitHub Copilot"),
    ("github.copilot", "GitHub Copilot"), ("copilot/dist", "GitHub Copilot"),
    ("copilot.eclipse", "GitHub Copilot"), ("github-copilot", "GitHub Copilot"),
    ("codeium", "Codeium / Windsurf"), ("tabnine", "Tabnine"), ("claude-dev", "Cline"),
    ("roo-cline", "Roo Code"), ("continue.continue", "Continue"), ("sourcegraph.cody", "Cody"),
    ("supermaven", "Supermaven"), ("amazon-q", "Amazon Q"), ("codewhisperer", "Amazon Q"),
    ("anthropic.claude-code", "Claude Code"), ("@anthropic-ai/claude-code", "Claude Code"),
    ("geminicodeassist", "Gemini Code Assist"), ("kilocode", "Kilo Code"), ("blackboxapp", "Blackbox AI"),
];

/// Editores e IDEs: processos em nome dos quais um plugin pode falar com a internet.
pub const IDES: &[(&str, &str)] = &[
    ("code", "VS Code"), ("code - insiders", "VS Code Insiders"), ("codium", "VSCodium"),
    ("vscodium", "VSCodium"), ("cursor", "Cursor"), ("windsurf", "Windsurf"), ("trae", "Trae"),
    ("kiro", "Kiro"), ("antigravity", "Antigravity"), ("positron", "Positron"), ("devenv", "Visual Studio"),
    ("servicehub.*", "Visual Studio"), ("idea64", "IntelliJ IDEA"), ("idea", "IntelliJ IDEA"),
    ("pycharm64", "PyCharm"), ("pycharm", "PyCharm"), ("webstorm64", "WebStorm"), ("clion64", "CLion"),
    ("rider64", "Rider"), ("goland64", "GoLand"), ("phpstorm64", "PhpStorm"), ("rubymine64", "RubyMine"),
    ("datagrip64", "DataGrip"), ("studio64", "Android Studio"), ("eclipse", "Eclipse"), ("eclipsec", "Eclipse"),
    ("javaw", "IDE em Java"), ("netbeans64", "NetBeans"), ("netbeans", "NetBeans"),
    ("sublime_text", "Sublime Text"), ("notepad++", "Notepad++"), ("zed", "Zed"), ("fleet", "Fleet"),
];

/// Navegadores (para reconhecer um navegador portátil mesmo com a categoria desligada no painel).
pub const NAVEGADORES: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "chromium",
                                   "librewolf", "waterfox", "tor", "thorium", "iexplore", "arc"];

/// Extensões de IA para navegador, pelo identificador da loja (Chrome/Edge) ou do complemento (Firefox).
pub const EXTENSOES_NAVEGADOR: &[(&str, &str)] = &[
    ("difoiogjjojoaoomphldepapgpbgkhkb", "Sider"), ("ofpnmcalabcbjgholdjcjblkibolbppb", "Monica"),
    ("camppjleccjaphfdbohjdohecfnoikec", "Merlin"), ("mhnlakgilnojmhinhkckjpncpbhabphi", "MaxAI"),
    ("eanggfilgoajaocelnaflolkadkeghjp", "HARPA AI"), ("jgjaeacdkonaoafenlfkkkmbaopkbilf", "ChatGPT for Google"),
    ("iaakpnchhognanibcahlpcplchdfmgma", "ChatHub"), ("bgejafhieobnfpjlpcjjggoboebonfcg", "Wetab"),
    ("fnmihdojmnkclgjpcoonokmkhjpjechg", "Claude"), ("jlgkpaicikihijadgifklkbpdajbkhjo", "Liner"),
    ("sider@sider.ai", "Sider"), ("monica@monica.im", "Monica"), ("{c5f15d22-8421-4a2f-9bed-e4e2c0b560e0}", "Merlin"),
];
/// Palavras no NOME da extensão de navegador que indicam um assistente de IA.
pub const PALAVRAS_EXTENSAO: &[&str] = &[
    "chatgpt", "gpt", "copilot", "gemini", "claude", "sider", "monica", "merlin", "maxai", "harpa",
    "perplexity", "deepseek", "ai assistant", "assistente de ia", "ai sidebar", "ai chat", "chatbot",
    "llm", "openai", "grok", "wetab", "chathub", "liner", "blackbox", "codeium", "tabnine", "quillbot",
    "ai writer", "ai copilot", "ai-powered", "poe", "you.com", "phind", "ollama",
];

/// Infraestrutura que o sistema e os navegadores acessam sozinhos (certificados, atualização,
/// teste de conectividade, telemetria). Ignorada em todos os modos. São nomes precisos de
/// serviço: nenhum deles serve uma página que o estudante possa ler.
const DOMINIOS_SISTEMA: &[&str] = &[
    "windowsupdate.com", "update.microsoft.com", "msftconnecttest.com", "msftncsi.com", "msedge.net",
    "digicert.com", "lencr.org", "pki.goog", "ubuntu.com", "canonical.com", "debian.org", "snapcraft.io",
    "ntp.org", "detectportal.firefox.com", "gstatic.com", "in-addr.arpa", "ip6.arpa", "local", "localdomain",
    "lan", "home.arpa", "trafficmanager.net", "akadns.net", "windows.net", "azureedge.net", "msftstatic.com",
    "microsoftonline.com", "msauth.net", "msecnd.net", "sectigo.com", "usertrust.com", "globalsign.com",
    "verisign.com", "googleapis.com", "mozilla.net", "wpad", "isatap", "localhost", "edge.microsoft.com",
    "msedge.api.cdp.microsoft.com", "nelreports.net", "omnicdn.com", "s-microsoft.com", "gvt1.com", "gvt2.com",
    "ocsp.pki.goog", "symcb.com", "entrust.net", "identrust.com",
    // serviços de fundo do Ubuntu e do GNOME (avaliações da loja, firmware, pacotes e snaps)
    #[cfg(target_os = "linux")]
    "odrs.gnome.org",
    #[cfg(target_os = "linux")]
    "fwupd.org",
    #[cfg(target_os = "linux")]
    "launchpadcontent.net",
    #[cfg(target_os = "linux")]
    "snapcraftcontent.com",
    // atualização e telemetria dos navegadores, vistas na VM Ubuntu com o Firefox em snap e o Chrome
    #[cfg(target_os = "linux")]
    "mozgcp.net",
    #[cfg(target_os = "linux")]
    "firefox-portal-detection.com",
    #[cfg(target_os = "linux")]
    "dl.google.com",
    #[cfg(target_os = "linux")]
    "clients2.googleusercontent.com",
    // vistos no primeiro uso do Firefox em snap (30/11): codec, relé de privacidade, CDN da
    // Mozilla, lista de complementos e o teste de IPv6 do sistema
    #[cfg(target_os = "linux")]
    "openh264.org",
    #[cfg(target_os = "linux")]
    "mozilla-ohttp.fastly-edge.com",
    #[cfg(target_os = "linux")]
    "www-mozilla.fastly-edge.com",
    #[cfg(target_os = "linux")]
    "mozilla.map.fastly.net",
    #[cfg(target_os = "linux")]
    "services.addons.mozilla.org",
    #[cfg(target_os = "linux")]
    "ipv4only.arpa",
    // serviços de fundo dos navegadores e do Windows, sob domínios que também têm páginas
    "clients1.google.com", "clients2.google.com", "clients3.google.com", "clients4.google.com",
    "clients5.google.com", "clients6.google.com", "safebrowsing.google.com", "update.google.com",
    "smartscreen.microsoft.com", "smartscreen-prod.microsoft.com", "data.microsoft.com", "config.edge.skype.com",
    "login.live.com", "login.windows.net",
    "services.mozilla.com", "telemetry.mozilla.org", "aus5.mozilla.org", "push.services.mozilla.com",
    "events.data.msn.com", "go.microsoft.com", "fwlink.microsoft.com",
    "hcaptcha.com", "recaptcha.net", "doubleclick.net", "outbrain.com", "googletagmanager.com",
    "csp.withgoogle.com", "nel.cloudflare.com", "adtrafficquality.google", "adtrafficquality.com",
    "copilot-telemetry.githubusercontent.com", "copilot-telemetry.servicebus.windows.net", "default.exp-tas.com",
];

/// Buscadores e portais: fora do modo "somente permitidos" são ruído (o Windows e os navegadores
/// falam com eles o tempo todo); nele, o acesso por um navegador é suspeito, porque é por aí que
/// se pesquisa a resposta.
const DOMINIOS_PORTAIS: &[&str] = &[
    "windows.com", "live.com", "microsoft.com", "office.com", "office.net", "apple.com", "msn.com",
    "bing.com", "bing.net", "duckduckgo.com", "skype.com", "visualstudio.com", "azure.com", "google.com", "google.com.br",
    "googleusercontent.com", "mozilla.org", "mozilla.com", "firefox.com", "aka.ms",
];

/// Programas que apenas executam outro programa (o "de verdade" vem no argumento).
const INTERPRETES: &[&str] = &["node", "nodejs", "bun", "deno", "npx", "npm", "bash", "sh", "zsh", "ruby",
                               "java", "javaw", "electron", "cmd", "powershell", "pwsh", "pythonw", "py", "wscript",
                               "cscript", "conhost", "wt", "windowsterminal", "dotnet"];

/// Que tipo de rede é uma placa, para o professor: (classe, rótulo). `tipo` é o IfType do
/// Windows (71 Wi-Fi, 131 túnel, 23 PPP, 53 virtual, 243/244 banda larga móvel).
///
/// As siglas curtas valem só como palavra inteira: "lte" está dentro de "Realtek" (a placa com
/// fio mais comum nos laboratórios) e "wsl"/"vpn" podem aparecer no meio de outros nomes.
pub fn classificar_rede(descricao: &str, nome: &str, tipo: u32) -> (&'static str, &'static str) {
    let texto = format!("{descricao} {nome}").to_lowercase();
    if tipo == 6 && descricao.to_ascii_lowercase().contains("realtek pcie gbe") {
        return ("outra", "Placa de rede");
    }
    let palavras: Vec<&str> = texto.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    let tem = |termos: &[&str]| termos.iter().any(|t| if t.contains(' ') || t.contains('-') { texto.contains(t) } else { palavras.contains(t) });
    if tem(&["remote ndis", "rndis", "apple mobile device", "android", "usb tethering", "iphone", "galaxy", "mobile broadband",
             "lte", "wwan", "modem", "5g", "4g"]) || tipo == 243 || tipo == 244 {
        ("celular", "Internet do celular (USB ou modem)")
    } else if tem(&["bluetooth"]) {
        ("bluetooth", "Rede por Bluetooth")
    } else if tem(&["tap-windows", "wireguard", "wintun", "openvpn", "vpn", "tailscale", "zerotier", "nordlynx", "proton", "cloudflare warp",
                    "fortinet", "anyconnect", "hamachi", "softether", "psiphon", "tunnel"]) || tipo == 131 || tipo == 23 {
        ("vpn", "VPN ou túnel")
    } else if tem(&["hyper-v", "virtualbox", "vmware", "wsl", "vethernet", "docker", "virtual"]) || tipo == 53 {
        ("virtual", "Rede de máquina virtual")
    } else if tipo == 71 || tem(&["wi-fi", "wifi", "wireless", "wlan", "802.11"]) {
        ("wifi", "Wi-Fi (possível roteador do celular)")
    } else {
        ("outra", "Placa de rede")
    }
}

/// Serviços do próprio sistema com nome de programa proibido: o serviço do WSL no Windows e, no
/// Linux, as ferramentas de convidado de máquina virtual (o computador do laboratório pode ser
/// uma VM) e o `zed` do ZFS (homônimo do editor Zed). Eles rodam sozinhos e não são o estudante
/// abrindo uma máquina virtual ou um editor com IA.
const SERVICOS_DO_SISTEMA_LINUX: &[&str] = &[
    "vmtoolsd", "vmware-vmblock-fuse", "vmware-user", "vmware-user-suid-wrapper", "vmware-toolbox-cmd",
    "vboxservice", "vboxclient", "vboxdrmclient", "qemu-ga", "spice-vdagent", "spice-vdagentd", "zed",
];

/// No Windows, pelo nome (`wslservice.exe`). No Linux, pelo nome e pelo caminho: só vale o
/// executável numa pasta do sistema, onde só o root escreve; um programa renomeado para
/// `vmtoolsd` na pasta do estudante continua sendo avaliado.
fn servico_do_sistema(nome: &str, exe: Option<&str>) -> bool {
    let base = normalizar_nome(nome);
    if base == "wslservice" {
        return true;
    }
    if !cfg!(target_os = "linux") || !SERVICOS_DO_SISTEMA_LINUX.contains(&base.as_str()) {
        return false;
    }
    exe.is_some_and(|caminho| {
        ["/usr/bin/", "/usr/sbin/", "/usr/lib/", "/usr/libexec/", "/bin/", "/sbin/", "/lib/"].iter().any(|p| caminho.starts_with(p))
            && normalizar_nome(caminho) == base
    })
}

pub fn categoria_critica(categoria: &str) -> bool {
    matches!(categoria, "ia" | "mensagem" | "remoto" | "vm" | "vpn" | "proxy")
}

#[cfg(any(windows, target_os = "linux", test))]
pub fn titulo_e_busca(titulo: &str) -> bool {
    let titulo = titulo.to_lowercase();
    [" - pesquisar", " - pesquisa google", " - google search", " - bing search", " - duckduckgo search"]
        .iter().any(|termo| titulo.contains(termo))
}

pub fn rotulo_categoria(categoria: &str) -> &str {
    match categoria {
        "ia" => "assistente de IA",
        "navegador" => "navegador",
        "mensagem" => "aplicativo de mensagem",
        "vm" => "máquina virtual",
        "remoto" => "acesso remoto",
        "vpn" => "VPN ou túnel",
        _ => "programa não autorizado",
    }
}

pub fn rotulo_dominio(categoria: &str) -> &str {
    match categoria {
        "ia" => "serviço de IA",
        "mensagem" => "serviço de mensagem",
        "proxy" => "site de proxy",
        _ => "site não autorizado",
    }
}

fn lista_de(valor: &Value) -> Vec<String> {
    valor.as_array().map(|itens| {
        itens.iter().filter_map(|i| i.as_str()).map(|t| t.trim().to_lowercase()).filter(|t| !t.is_empty()).collect()
    }).unwrap_or_default()
}

fn categorias(valor: &Value, padrao: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    match valor.as_object() {
        Some(mapa) => mapa.iter().map(|(categoria, itens)| (categoria.clone(), lista_de(itens))).collect(),
        None => padrao.iter().map(|(c, itens)| (c.to_string(), itens.iter().map(|i| i.to_string()).collect())).collect(),
    }
}

impl Politica {
    /// Lê a política enviada pelo painel, completando o que faltar com os padrões.
    pub fn do_painel(valor: &Value) -> Politica {
        let extensoes = match valor["extensoes"].as_object() {
            Some(mapa) => mapa.iter().map(|(k, v)| (k.trim().to_lowercase(), v.as_str().unwrap_or(k).to_string())).collect(),
            None => EXTENSOES_PADRAO.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        };
        let palavras = if valor["palavras_janela"].is_array() { lista_de(&valor["palavras_janela"]) }
                       else { PALAVRAS_PADRAO.iter().map(|p| p.to_string()).collect() };
        let liberados = if valor["dominios_liberados"].is_array() { lista_de(&valor["dominios_liberados"]) }
                        else { vec!["ifrn.edu.br".to_string()] };
        let catalogados = lista_de(&valor["dominios_catalogados"]);
        let dominios_extra = DOMINIOS_IA_EXTRA.iter().copied()
            .filter(|d| !catalogados.iter().any(|item| item == d))
            .collect();
        Politica {
            processos: categorias(&valor["processos"], PROCESSOS_PADRAO),
            dominios: categorias(&valor["dominios"], DOMINIOS_PADRAO),
            dominios_extra,
            catalogo_desligado: lista_de(&valor["catalogo_desligado"]),
            so_registrar: valor["so_registrar"].as_bool().unwrap_or(false),
            liberados,
            internet: match valor["internet"].as_str() {
                Some("alertar") => Internet::Alertar,
                Some("ignorar") => Internet::Ignorar,
                Some("permitidos") => Internet::Permitidos,
                _ => Internet::Avisar,
            },
            extensoes,
            palavras_janela: palavras,
            encerrar_processos: valor["encerrar_processos"].as_bool().unwrap_or(false),
            fechar_abas: valor["fechar_abas"].as_bool().unwrap_or(true),
            pagina_bloqueio: valor["pagina_bloqueio"].as_bool().unwrap_or(true),
            detectar_usb: valor["detectar_usb"].as_bool().unwrap_or(true),
            detectar_vm: valor["detectar_vm"].as_bool().unwrap_or(true),
            detectar_extensoes: valor["detectar_extensoes"].as_bool().unwrap_or(true),
            politica_navegador: valor["politica_navegador"].as_bool().unwrap_or(true),
        }
    }

    /// Diz se um evento deve ser registrado, conforme os interruptores de "Detecções".
    pub fn permite(&self, tipo: &str, detalhes: &Value) -> bool {
        match tipo {
            "armazenamento" | "armazenamento_removido" | "usb" | "usb_removido" => self.detectar_usb,
            "maquina_virtual" => self.detectar_vm,
            "processo_bloqueado" if detalhes["categoria"] == "vm" => self.detectar_vm,
            "extensao_ia" | "extensao_removida" | "plugin_ia_ativo" => self.detectar_extensoes,
            _ => true,
        }
    }

    /// Diz se um processo está na lista e em qual categoria: (categoria, padrão que casou).
    ///
    /// Olha o nome do processo, o nome do arquivo, o nome original gravado no executável (pega
    /// programa renomeado) e, para intérpretes (`node`, `python`...), os primeiros argumentos.
    pub fn classificar_processo(&self, nome: &str, exe: Option<&str>, nome_original: Option<&str>,
                                cmdline: &[String]) -> Option<(String, String)> {
        if servico_do_sistema(nome, exe) {
            return None;
        }
        let candidatos = candidatos_de(nome, exe, nome_original, cmdline);
        let linha = cmdline.join(" ").to_lowercase().replace('\\', "/");
        for (categoria, padroes) in &self.processos {
            for padrao in padroes {
                if let Some(trecho) = padrao.strip_prefix("cmd:") {
                    let trecho = trecho.trim();
                    if !trecho.is_empty() && linha.contains(trecho) {
                        return Some((categoria.clone(), padrao.clone()));
                    }
                } else if candidatos.iter().any(|c| confere(padrao, c)) {
                    return Some((categoria.clone(), padrao.clone()));
                }
            }
        }
        for padrao in PROCESSOS_VPN {
            if candidatos.iter().any(|c| confere(padrao, c)) {
                return Some(("vpn".to_string(), padrao.to_string()));
            }
        }
        None
    }

    fn dominios_extra(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.dominios_extra.iter().copied()
    }

    pub fn complementos(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.dominios_extra().chain(DOMINIOS_PROXY.iter().copied())
    }

    /// Decide o que fazer com um domínio acessado.
    pub fn classificar_dominio(&self, dominio: &str) -> Veredito {
        let dominio = dominio.trim().trim_end_matches('.').to_lowercase();
        if dominio_em(&dominio, self.liberados.iter().map(String::as_str)).is_some() {
            return Veredito::Liberado;
        }
        for (categoria, lista) in &self.dominios {
            if dominio_em(&dominio, lista.iter().map(String::as_str)).is_some() {
                return Veredito::Bloqueado(categoria.clone());
            }
        }
        if dominio_em(&dominio, self.dominios_extra()).is_some() {
            return Veredito::Bloqueado("ia".into());
        }
        // Tradutor usado como proxy: "chatgpt-com.translate.goog" carrega o destino no nome.
        if let Some(prefixo) = dominio.strip_suffix(".translate.goog") {
            let destino = prefixo.replace("--", "\u{1}").replace('-', ".").replace('\u{1}', "-");
            if let Veredito::Bloqueado(categoria) = self.classificar_dominio(&destino) {
                return Veredito::Bloqueado(categoria);
            }
        }
        if dominio_em(&dominio, DOMINIOS_PROXY.iter().copied()).is_some() {
            return Veredito::Bloqueado("proxy".into());
        }
        if dominio_em(&dominio, DOMINIOS_SISTEMA.iter().copied()).is_some() || !dominio.contains('.') {
            return Veredito::Liberado;
        }
        if dominio_em(&dominio, DOMINIOS_PORTAIS.iter().copied()).is_some() {
            return Veredito::Portal;
        }
        Veredito::Internet
    }

    /// Verdadeiro quando o professor escolheu "somente sites permitidos".
    pub fn somente_permitidos(&self) -> bool {
        self.internet == Internet::Permitidos
    }

    /// O que fazer com um acesso que não caiu em lista de bloqueio: `None` = nada; senão a
    /// gravidade (`true` = alerta, `false` = aviso). `de_sistema` é processo do Windows;
    /// `navegador` é o processo de um navegador.
    pub fn suspeita_de_acesso(&self, veredito: &Veredito, de_sistema: bool, navegador: bool) -> Option<bool> {
        if de_sistema {
            return None;
        }
        match (veredito, self.internet) {
            (Veredito::Internet, Internet::Alertar) => Some(true),
            (Veredito::Internet, Internet::Avisar | Internet::Permitidos) => Some(false),
            // Buscador/portal pelo navegador: suspeito, mas a página inicial e a sugestão da barra de
            // endereços também consultam esses nomes sozinhas; por isso é aviso, não alerta.
            (Veredito::Portal, Internet::Permitidos) if navegador => Some(false),
            _ => None,
        }
    }

    #[cfg(any(windows, target_os = "linux", test))]
    pub fn gravidade_de_site(&self, dominio: &str) -> &'static str {
        match self.classificar_dominio(dominio) {
            Veredito::Bloqueado(categoria) if categoria_critica(&categoria) => crate::protocolo::ALERTA,
            _ => crate::protocolo::AVISO,
        }
    }

    pub fn servico_ligado(&self, nome: &str) -> bool {
        if self.catalogo_desligado.is_empty() {
            return true;
        }
        let nome = nome.to_lowercase();
        let id = match nome.as_str() {
            "github copilot" => "githubcopilot",
            "codeium / windsurf" => "windsurf",
            "gemini cli" => "geminicli",
            "gemini" => "googlegemini",
            "claude code" => "claudecode",
            "gemini code assist" => "geminiassist",
            "roo code" => "roocode",
            "amazon q" => "amazonq",
            "kilo code" => "kilocode",
            "jetbrains ai" | "jetbrains full line" => "jetbrains",
            "blackbox ai" => "blackbox",
            "chatgpt for google" => "chatgpt",
            "harpa ai" => "harpa",
            _ => nome.as_str(),
        };
        !self.catalogo_desligado.iter().any(|desligado| desligado == id)
    }

    /// Nome legível da extensão de IA (VS Code e derivados, JetBrains), ou None.
    pub fn classificar_extensao(&self, identificador: &str) -> Option<String> {
        let identificador = identificador.to_lowercase();
        self.extensoes.iter().find(|(prefixo, _)| identificador.starts_with(prefixo.as_str())).map(|(_, r)| r.clone())
    }

    /// Palavra da lista presente no título de uma janela, se houver.
    #[cfg(test)]
    pub fn palavra_no_titulo(&self, titulo: &str) -> Option<String> {
        palavra_em(titulo, &self.palavras_janela)
    }

    /// Regras para conferir a barra de endereço na sessão do aluno, com a mesma precedência.
    pub fn regras_de_site(&self) -> Value {
        serde_json::json!({
            "bloqueados": self.dominios.iter().flat_map(|(_, lista)| lista).collect::<Vec<_>>(),
            "complementos": self.complementos().collect::<Vec<_>>(),
            "liberados": self.liberados,
            "sistema": DOMINIOS_SISTEMA,
            "somente_permitidos": self.somente_permitidos(),
        })
    }

    /// Todos os domínios de bloqueio (para resolver os endereços no início da sessão).
    pub fn dominios_bloqueados(&self) -> Vec<(String, String)> {
        let mut saida = Vec::new();
        for (categoria, lista) in &self.dominios {
            for dominio in lista {
                if dominio_em(dominio, self.liberados.iter().map(String::as_str)).is_none() {
                    saida.push((dominio.clone(), categoria.clone()));
                }
            }
        }
        for dominio in self.dominios_extra() {
            if dominio_em(dominio, self.liberados.iter().map(String::as_str)).is_none() {
                saida.push((dominio.to_string(), "ia".to_string()));
            }
        }
        saida
    }
}

/// Palavra (inteira) da lista presente no texto, se houver. A comparação de verdade roda na sessão
/// do aluno (`atalaia-sessao`, `comum::palavra_em`, mesma regra); esta fica para os testes da lista.
#[cfg(test)]
pub fn palavra_em(texto: &str, palavras: &[String]) -> Option<String> {
    let texto = texto.to_lowercase();
    palavras.iter().find(|p| !p.is_empty() && contem_palavra(&texto, p)).cloned()
}

/// Extensão de navegador: casa pelo identificador conhecido ou por palavra no nome.
pub fn classificar_extensao_navegador(id: &str, nome: &str) -> Option<String> {
    let id = id.to_lowercase();
    if let Some((_, rotulo)) = EXTENSOES_NAVEGADOR.iter().find(|(conhecido, _)| *conhecido == id) {
        return Some(rotulo.to_string());
    }
    let nome_minusculo = nome.to_lowercase();
    PALAVRAS_EXTENSAO.iter().find(|p| contem_palavra(&nome_minusculo, p)).map(|_| nome.trim().to_string())
}

/// Motor de plugin de IA reconhecido pelo nome do processo ou pela linha de comando.
pub fn motor_de_plugin(nome: &str, exe: Option<&str>, nome_original: Option<&str>, cmdline: &[String]) -> Option<&'static str> {
    let candidatos = candidatos_de(nome, exe, nome_original, &[]);
    for (padrao, rotulo) in MOTORES_PLUGIN {
        if candidatos.iter().any(|c| confere(padrao, c)) {
            return Some(rotulo);
        }
    }
    let base = normalizar_nome(nome);
    if INTERPRETES.contains(&base.as_str()) || base.starts_with("python") || base.starts_with("code") {
        let linha = cmdline.join(" ").to_lowercase().replace('\\', "/");
        // O próprio editor carrega a pasta de extensões na linha de comando; só vale quando o
        // trecho aparece num processo auxiliar (servidor de linguagem, agente).
        if !linha.contains("--type=renderer") && !linha.contains("--type=gpu-process") {
            for (trecho, rotulo) in MOTORES_PLUGIN_CMD {
                if linha.contains(trecho) && (linha.contains("language-server") || linha.contains("agent")
                    || linha.contains("lsp") || linha.contains("server") || linha.contains("/dist/") || linha.contains("cli")) {
                    return Some(rotulo);
                }
            }
        }
    }
    None
}

/// Nome da IDE, se o processo for um editor conhecido.
pub fn ide_de(nome: &str) -> Option<&'static str> {
    let base = normalizar_nome(nome);
    IDES.iter().find(|(padrao, _)| confere(padrao, &base)).map(|(_, rotulo)| *rotulo)
}

pub fn eh_navegador(nome: &str) -> bool {
    let base = normalizar_nome(nome);
    NAVEGADORES.iter().any(|n| base == *n || base.starts_with(&format!("{}-", n)) || base.starts_with(&format!("{}_", n)))
}

fn candidatos_de(nome: &str, exe: Option<&str>, nome_original: Option<&str>, cmdline: &[String]) -> Vec<String> {
    let mut candidatos = vec![normalizar_nome(nome)];
    for extra in [exe, nome_original].into_iter().flatten() {
        candidatos.push(normalizar_nome(extra));
    }
    // Só olha os argumentos quando o processo é um "intérprete": aí o programa de verdade é o
    // script. Sem essa trava, "vim gemini.py" pareceria o aplicativo Gemini.
    if candidatos.iter().any(|c| INTERPRETES.contains(&c.as_str()) || c.starts_with("python")) {
        for argumento in cmdline.iter().skip(1).take(2) {
            if !argumento.is_empty() && !argumento.starts_with('-') {
                candidatos.push(normalizar_nome(argumento));
            }
        }
    }
    candidatos.retain(|c| !c.is_empty());
    candidatos.dedup();
    candidatos
}

/// "C:\Apps\Chrome.EXE" -> "chrome": só o nome, minúsculo, sem extensão.
pub fn normalizar_nome(nome: &str) -> String {
    let trocado = nome.replace('\\', "/");
    let mut base = trocado.rsplit('/').next().unwrap_or("").trim().trim_matches('"').to_lowercase();
    for sufixo in [".exe", ".appimage", ".bin", ".js", ".mjs", ".cjs", ".py", ".sh", ".cmd", ".bat", ".ps1", ".jar"] {
        if let Some(sem) = base.strip_suffix(sufixo) {
            base = sem.to_string();
            break;
        }
    }
    base
}

/// Igualdade simples, ou curinga quando o padrão tem `*` ou `?`.
pub fn confere(padrao: &str, nome: &str) -> bool {
    if !padrao.contains('*') && !padrao.contains('?') {
        return padrao == nome;
    }
    let (p, n): (Vec<char>, Vec<char>) = (padrao.chars().collect(), nome.chars().collect());
    let (mut ip, mut in_, mut estrela, mut marca) = (0usize, 0usize, None, 0usize);
    while in_ < n.len() {
        if ip < p.len() && (p[ip] == '?' || p[ip] == n[in_]) {
            ip += 1;
            in_ += 1;
        } else if ip < p.len() && p[ip] == '*' {
            estrela = Some(ip);
            marca = in_;
            ip += 1;
        } else if let Some(e) = estrela {
            ip = e + 1;
            marca += 1;
            in_ = marca;
        } else {
            return false;
        }
    }
    while ip < p.len() && p[ip] == '*' {
        ip += 1;
    }
    ip == p.len()
}

/// Devolve a entrada da lista que cobre o domínio (por sufixo), se houver.
pub fn dominio_em<'a>(dominio: &str, lista: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    for entrada in lista {
        if let Some(host) = entrada.strip_prefix('.') {
            if dominio == host {
                return Some(entrada);
            }
            continue;
        }
        if dominio == entrada || (dominio.len() > entrada.len() && dominio.ends_with(entrada)
            && dominio.as_bytes()[dominio.len() - entrada.len() - 1] == b'.') {
            return Some(entrada);
        }
    }
    None
}

/// "copilot" casa em "github copilot - edge", mas "gpt" não casa em "scripts".
fn contem_palavra(texto: &str, palavra: &str) -> bool {
    let mut inicio = 0;
    while let Some(pos) = texto[inicio..].find(palavra) {
        let a = inicio + pos;
        let b = a + palavra.len();
        let antes = texto[..a].chars().next_back().map_or(true, |c| !c.is_alphanumeric());
        let depois = texto[b..].chars().next().map_or(true, |c| !c.is_alphanumeric());
        if antes && depois {
            return true;
        }
        inicio = b;
        if inicio >= texto.len() {
            break;
        }
    }
    false
}

/// Verdadeiro se o endereço fica fora da rede local (ou seja, é "internet").
pub fn ip_publico(ip: &std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_private() || v4.is_loopback() || v4.is_link_local() || v4.is_broadcast() || v4.is_multicast()
                || v4.is_unspecified() || o[0] == 0 || (o[0] == 100 && (o[1] & 0xc0) == 64) || o[0] >= 240)
        }
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return ip_publico(&std::net::IpAddr::V4(v4));
            }
            let s = v6.segments();
            !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80)
        }
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn placa_com_fio_nao_e_internet_do_celular() {
        use super::classificar_rede;
        assert_eq!(classificar_rede("Realtek PCIe GbE Family Controller", "Ethernet", 6).0, "outra");
        assert_eq!(classificar_rede("Intel(R) Ethernet Connection I219-LM", "Ethernet", 6).0, "outra");
        assert_eq!(classificar_rede("Remote NDIS based Internet Sharing Device", "Ethernet 2", 6).0, "celular");
        assert_eq!(classificar_rede("Qualcomm Snapdragon X55 LTE", "Celular", 6).0, "celular");
        assert_eq!(classificar_rede("Generic Mobile", "Rede", 243).0, "celular");
        assert_eq!(classificar_rede("Realtek RTL8821CE 802.11ac PCIe Adapter", "Wi-Fi", 71).0, "wifi");
        assert_eq!(classificar_rede("Hyper-V Virtual Ethernet Adapter", "vEthernet (WSL)", 6).0, "virtual");
        assert_eq!(classificar_rede("WireGuard Tunnel", "wg0", 6).0, "vpn");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn servicos_do_sistema_no_linux_nao_sao_programa_proibido() {
        let p = super::Politica::do_painel(&serde_json::json!({}));
        // ferramentas de convidado da VMware (open-vm-tools) e o zed do ZFS
        assert_eq!(p.classificar_processo("vmware-vmblock-fuse", Some("/usr/bin/vmware-vmblock-fuse"), None, &[]), None);
        assert_eq!(p.classificar_processo("vmware-user-suid-wrapper", Some("/usr/bin/vmware-user-suid-wrapper"), None, &[]), None);
        assert_eq!(p.classificar_processo("zed", Some("/usr/sbin/zed"), None, &[]), None);
        // o editor Zed e um programa renomeado fora das pastas do sistema continuam pegos
        assert!(p.classificar_processo("zed", Some("/home/aluno/.local/zed.app/bin/zed"), None, &[]).is_some());
        assert!(p.classificar_processo("vmware-user", Some("/home/aluno/vmware-user"), None, &[]).is_some());
        assert!(p.classificar_processo("vmware", Some("/usr/bin/vmware"), None, &[]).is_some());
    }

    use super::*;
    use serde_json::json;

    fn padrao() -> Politica {
        Politica::do_painel(&json!({}))
    }

    fn args(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|i| i.to_string()).collect()
    }

    #[test]
    fn processos_da_lista() {
        let p = padrao();
        assert_eq!(p.classificar_processo("ollama.exe", None, None, &[]).unwrap().0, "ia");
        assert_eq!(p.classificar_processo("Chrome.EXE", Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"), None, &[]).unwrap().0, "navegador");
        assert_eq!(p.classificar_processo("copilot-language-server.exe", None, None, &[]).unwrap().0, "ia");
        assert!(p.classificar_processo("notepad.exe", None, None, &[]).is_none());
        assert!(p.classificar_processo("javac.exe", None, None, &[]).is_none());
        assert_eq!(p.classificar_processo("openvpn-gui.exe", None, None, &[]).unwrap().0, "vpn");
    }

    #[test]
    fn programa_renomeado_e_pego_pelo_nome_original() {
        let p = padrao();
        assert!(p.classificar_processo("trabalho.exe", Some(r"C:\Users\a\trabalho.exe"), None, &[]).is_none());
        assert_eq!(p.classificar_processo("trabalho.exe", Some(r"C:\Users\a\trabalho.exe"), Some("ollama.exe"), &[]).unwrap().0, "ia");
    }

    #[test]
    fn interpretes_olham_o_script() {
        let p = padrao();
        let claude = args(&["node", r"C:\Users\a\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\cli.js"]);
        assert_eq!(p.classificar_processo("node.exe", None, None, &claude).unwrap().0, "ia");
        assert_eq!(p.classificar_processo("python.exe", None, None, &args(&["python", "-m", "aider"])).unwrap().0, "ia");
        // editar um arquivo chamado gemini.py não é abrir o Gemini
        assert!(p.classificar_processo("vim", None, None, &args(&["vim", "gemini.py"])).is_none());
        assert!(p.classificar_processo("python.exe", None, None, &args(&["python", "prova.py"])).is_none());
    }

    #[test]
    fn dominios() {
        let p = padrao();
        assert_eq!(p.classificar_dominio("chatgpt.com"), Veredito::Bloqueado("ia".into()));
        assert_eq!(p.classificar_dominio("api.openai.com."), Veredito::Bloqueado("ia".into()));
        assert_eq!(p.classificar_dominio("copilot.microsoft.com"), Veredito::Bloqueado("ia".into()));
        assert_eq!(p.classificar_dominio("www.microsoft.com"), Veredito::Portal);
        assert_eq!(p.classificar_dominio("ctldl.windowsupdate.com"), Veredito::Liberado);
        assert_eq!(p.classificar_dominio("suap.ifrn.edu.br"), Veredito::Liberado);
        assert_eq!(p.classificar_dominio("www.python.org"), Veredito::Internet);
        assert_eq!(p.classificar_dominio("notopenai.com"), Veredito::Internet);
        assert_eq!(p.classificar_dominio("www.croxyproxy.com"), Veredito::Bloqueado("proxy".into()));
        assert_eq!(p.classificar_dominio("sider.ai"), Veredito::Bloqueado("ia".into()));
        assert_eq!(p.classificar_dominio("chatgpt-com.translate.goog"), Veredito::Bloqueado("ia".into()));
        assert_eq!(p.classificar_dominio("pt-wikipedia-org.translate.goog"), Veredito::Bloqueado("proxy".into()));
    }

    #[test]
    fn liberados_prevalecem_sobre_catalogo_e_complementos() {
        let p = Politica::do_painel(&json!({"dominios": {"ia": ["chatgpt.com"]},
                                            "dominios_liberados": ["sider.ai", "chatgpt.com"]}));
        assert_eq!(p.classificar_dominio("sider.ai"), Veredito::Liberado);
        assert_eq!(p.classificar_dominio("chatgpt.com"), Veredito::Liberado);
    }

    #[test]
    fn lista_de_sites_permitidos() {
        let p = Politica::do_painel(&json!({"internet": "permitidos",
                                            "dominios_liberados": ["ifrn.edu.br", "docs.python.org", "beecrowd.com.br"]}));
        assert!(p.somente_permitidos());
        // o que o professor liberou passa, com subdomínios
        assert_eq!(p.classificar_dominio("suap.ifrn.edu.br"), Veredito::Liberado);
        assert_eq!(p.classificar_dominio("docs.python.org"), Veredito::Liberado);
        assert_eq!(p.classificar_dominio("judge.beecrowd.com.br"), Veredito::Liberado);
        // liberar um subdomínio não libera o domínio de cima nem os irmãos
        assert_eq!(p.classificar_dominio("www.python.org"), Veredito::Internet);
        assert_eq!(p.classificar_dominio("pypi.python.org"), Veredito::Internet);
        // nem quem só termina com o mesmo texto
        assert_eq!(p.classificar_dominio("falsoifrn.edu.br"), Veredito::Internet);
        // Acesso fora da lista gera ocorrência sem a gravidade de um serviço proibido.
        let outro = p.classificar_dominio("stackoverflow.com");
        assert_eq!(outro, Veredito::Internet);
        assert_eq!(p.suspeita_de_acesso(&outro, false, true), Some(false));
        assert_eq!(p.suspeita_de_acesso(&outro, false, false), Some(false));
        assert_eq!(p.suspeita_de_acesso(&outro, true, false), None);
        // buscadores deixam de ser ruído quando quem pergunta é o navegador
        let busca = p.classificar_dominio("www.google.com");
        assert_eq!(busca, Veredito::Portal);
        assert_eq!(p.suspeita_de_acesso(&busca, false, true), Some(false));
        assert_eq!(p.suspeita_de_acesso(&busca, false, false), None);
        // infraestrutura continua ignorada
        let fundo = p.classificar_dominio("clients2.google.com");
        assert_eq!(fundo, Veredito::Liberado);
        assert_eq!(p.suspeita_de_acesso(&fundo, false, true), None);
        // serviços de fundo do Firefox em snap no Ubuntu
        #[cfg(target_os = "linux")]
        for d in ["ciscobinary.openh264.org", "mozilla-ohttp.fastly-edge.com", "services.addons.mozilla.org", "ipv4only.arpa"] {
            assert_eq!(p.classificar_dominio(d), Veredito::Liberado, "{d}");
        }
        assert_ne!(p.classificar_dominio("addons.mozilla.org"), Veredito::Liberado);
        // as listas de bloqueio continuam valendo (IA vira alerta de IA, não "fora da lista")
        assert_eq!(p.classificar_dominio("chatgpt.com"), Veredito::Bloqueado("ia".into()));
        assert_eq!(p.classificar_dominio("gemini.google.com"), Veredito::Bloqueado("ia".into()));
    }

    #[test]
    fn portais_so_contam_no_modo_permitidos() {
        let avisar = padrao();
        let portal = avisar.classificar_dominio("www.bing.com");
        assert_eq!(portal, Veredito::Portal);
        assert_eq!(avisar.suspeita_de_acesso(&portal, false, true), None);
        assert_eq!(avisar.suspeita_de_acesso(&Veredito::Internet, false, true), Some(false));
        let alertar = Politica::do_painel(&json!({"internet": "alertar"}));
        assert_eq!(alertar.suspeita_de_acesso(&portal, false, true), None);
        assert_eq!(alertar.suspeita_de_acesso(&Veredito::Internet, false, true), Some(true));
        let ignorar = Politica::do_painel(&json!({"internet": "ignorar"}));
        assert_eq!(ignorar.suspeita_de_acesso(&Veredito::Internet, false, true), None);
        // professor pode liberar o buscador explicitamente
        let p = Politica::do_painel(&json!({"internet": "permitidos", "dominios_liberados": ["google.com"]}));
        assert_eq!(p.classificar_dominio("www.google.com"), Veredito::Liberado);
    }

    #[test]
    fn diferenca_busca_sites_criticos_e_infraestrutura() {
        let p = Politica::do_painel(&json!({
            "internet": "permitidos", "dominios_liberados": [".google.com"],
            "catalogo_desligado": ["githubcopilot"]
        }));
        assert_eq!(p.classificar_dominio("google.com"), Veredito::Liberado);
        assert_eq!(p.gravidade_de_site("www.google.com"), crate::protocolo::AVISO);
        assert_eq!(p.gravidade_de_site("gemini.google.com"), crate::protocolo::ALERTA);
        assert_eq!(p.classificar_dominio("js.hcaptcha.com"), Veredito::Liberado);
        assert_eq!(p.classificar_dominio("googleads.g.doubleclick.net"), Veredito::Liberado);
        assert_eq!(p.classificar_processo("wslservice.exe", None, Some("wsl.exe"), &[]), None);
        assert!(!p.servico_ligado("GitHub Copilot"));
        assert!(titulo_e_busca("gemini - Pesquisar e mais 1 página - Edge"));
        assert!(!titulo_e_busca("Gemini - Google Chrome"));
    }

    #[test]
    fn extensoes_e_janelas() {
        let p = padrao();
        assert_eq!(p.classificar_extensao("GitHub.copilot-chat-0.26.1").unwrap(), "GitHub Copilot");
        assert!(p.classificar_extensao("ms-python.python-2025.2.0").is_none());
        assert!(p.classificar_extensao("redhat.java-1.40.0").is_none());
        assert_eq!(p.palavra_no_titulo("ChatGPT - Google Chrome").unwrap(), "chatgpt");
        assert!(p.palavra_no_titulo("Documentação do Python — Mozilla Firefox").is_none());
        assert_eq!(classificar_extensao_navegador("difoiogjjojoaoomphldepapgpbgkhkb", "x").unwrap(), "Sider");
        assert!(classificar_extensao_navegador("abc", "Sider: ChatGPT Sidebar").is_some());
        assert!(classificar_extensao_navegador("cjpalhdlnbpafiamejdnhcphjbkeiagm", "uBlock Origin").is_none());
        assert!(classificar_extensao_navegador("eimadpbcbfnmbkopoojfekhnkhdbieeh", "Dark Reader").is_none());
    }

    #[test]
    fn motores_de_plugin() {
        assert_eq!(motor_de_plugin("copilot-language-server.exe", None, None, &[]), Some("GitHub Copilot"));
        assert_eq!(motor_de_plugin("language_server_windows_x64.exe", None, None, &[]), Some("Codeium / Windsurf"));
        let no = args(&["node.exe", r"C:\Users\a\.vscode\extensions\github.copilot-1.300.0\dist\language-server.js", "--stdio"]);
        assert_eq!(motor_de_plugin("node.exe", None, None, &no), Some("GitHub Copilot"));
        assert_eq!(motor_de_plugin("node.exe", None, None, &args(&["node", "servidor.js"])), None);
        assert_eq!(motor_de_plugin("trabalho.exe", None, Some("copilot-language-server.exe"), &[]), Some("GitHub Copilot"));
        assert_eq!(ide_de("Code.exe"), Some("VS Code"));
        assert_eq!(ide_de("idea64.exe"), Some("IntelliJ IDEA"));
        assert_eq!(ide_de("notepad.exe"), None);
    }

    #[test]
    fn curingas_e_enderecos() {
        assert!(confere("ollama*", "ollama_llama_server"));
        assert!(confere("qemu-system-*", "qemu-system-x86_64"));
        assert!(!confere("jan", "janela"));
        assert!(ip_publico(&"8.8.8.8".parse().unwrap()));
        assert!(!ip_publico(&"10.0.0.5".parse().unwrap()));
        assert!(!ip_publico(&"192.168.1.1".parse().unwrap()));
        assert!(!ip_publico(&"::ffff:10.0.0.1".parse().unwrap()));
        assert!(!ip_publico(&"fe80::1".parse().unwrap()));
    }

    #[test]
    fn politica_mandada_pela_interface() {
        // A interface deixa a categoria "navegador" vazia: quem controla é a lista de sites.
        let p = Politica::do_painel(&json!({
            "processos": {"ia": ["ollama*"], "navegador": [], "vm": ["virtualbox*"]},
            "internet": "permitidos", "dominios_liberados": ["ifrn.edu.br", "docs.python.org"],
            "encerrar_processos": true, "fechar_abas": true, "detectar_usb": false, "detectar_vm": false,
            "detectar_extensoes": true}));
        assert!(p.classificar_processo("chrome.exe", None, None, &[]).is_none());
        assert_eq!(p.classificar_processo("ollama.exe", None, None, &[]).unwrap().0, "ia");
        assert!(p.encerrar_processos && p.fechar_abas && p.pagina_bloqueio);
        assert!(!p.permite("usb", &json!({})) && !p.permite("armazenamento", &json!({})));
        assert!(!p.permite("maquina_virtual", &json!({})));
        assert!(!p.permite("processo_bloqueado", &json!({"categoria": "vm"})));
        assert!(p.permite("processo_bloqueado", &json!({"categoria": "ia"})));
        assert!(p.permite("plugin_ia_ativo", &json!({})) && p.permite("interface_rede", &json!({})));
    }

    #[test]
    fn chaves_novas_ausentes_ficam_ligadas() {
        // Painel Python descarta as chaves que não conhece: tudo continua como antes.
        let p = padrao();
        assert!(p.fechar_abas && p.pagina_bloqueio && p.detectar_usb && p.detectar_vm && p.detectar_extensoes);
        assert!(!p.encerrar_processos);
        for tipo in ["usb", "maquina_virtual", "extensao_ia", "plugin_ia_ativo"] {
            assert!(p.permite(tipo, &json!({})), "{tipo}");
        }
        let desligado = Politica::do_painel(&json!({"detectar_extensoes": false}));
        assert!(!desligado.permite("extensao_ia", &json!({})) && !desligado.permite("plugin_ia_ativo", &json!({})));
    }
}
