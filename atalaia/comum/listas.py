"""Listas de bloqueio e a "política" de uma avaliação.

Analogia: a política é o conjunto de regras que o professor escreve no
quadro antes da prova ("sem celular, sem internet, pode consultar a
documentação"). Aqui ela vira um dicionário que o painel envia a cada
agente no início da sessão. Tudo é configurável pelo professor; os
valores abaixo são apenas o ponto de partida.
"""

from __future__ import annotations

import copy
import fnmatch
import ipaddress
import os

# --- Programas, por categoria -------------------------------------------
# Os nomes são comparados sem ".exe" e sem diferenciar maiúsculas.
# Um "*" funciona como curinga ("ollama*" pega "ollama" e "ollama_llama_server").
# O prefixo "cmd:" procura o trecho na linha de comando inteira — útil para
# ferramentas que rodam "dentro" de outro programa (ex.: python -m aider).
PROCESSOS_PADRAO: dict[str, list[str]] = {
    "ia": [
        # aplicativos de assistentes
        "chatgpt", "claude", "copilot", "gemini", "perplexity", "deepseek",
        # editores com IA embutida
        "cursor", "windsurf", "trae", "kiro", "antigravity", "zed",
        # assistentes de terminal
        "codex", "aider", "opencode", "cursor-agent", "goose", "amp", "qwen",
        "cmd:@anthropic-ai/claude-code", "cmd:@openai/codex",
        "cmd:@google/gemini-cli", "cmd:-m aider",
        # motores de plugins (aparecem quando o plugin está realmente ativo)
        "copilot-language-server*", "copilot-agent*", "language_server_*",
        "tabnine*", "codeium*", "supermaven*", "cody*",
        # modelos rodando na própria máquina
        "ollama*", "lm studio", "lmstudio", "lms", "llama-server", "llama-cli",
        "gpt4all", "jan", "koboldcpp*", "text-generation*", "msty",
    ],
    "navegador": [
        "chrome", "google-chrome*", "chromium*", "firefox*", "msedge",
        "microsoft-edge*", "opera*", "brave*", "vivaldi*", "iexplore",
        "epiphany", "konqueror", "falkon", "midori", "tor", "tor-browser*",
        "librewolf", "waterfox", "safari", "arc", "thorium*",
    ],
    "mensagem": [
        "whatsapp*", "telegram*", "discord*", "slack", "teams", "ms-teams",
        "msteams", "skype*", "signal*", "element*", "zoom", "thunderbird",
        "messenger",
    ],
    "vm": [
        "virtualbox*", "vboxheadless", "vboxsvc", "vmware*", "vmplayer",
        "qemu-system-*", "gnome-boxes", "virt-manager", "vmconnect",
        "vmwp", "wsl", "wslhost", "wslservice", "bluestacks*", "nox*",
    ],
    "remoto": [
        "anydesk*", "teamviewer*", "rustdesk*", "parsec*", "mstsc",
        "remmina", "vncviewer", "tightvnc*", "x11vnc", "chrome_remote*",
        "remoting_host", "quickassist", "scrcpy", "kdeconnect*",
    ],
    "outros": [],
}

# Programas que apenas executam outro programa (o "de verdade" vem no argumento).
INTERPRETES = {"node", "nodejs", "bun", "deno", "npx", "npm", "bash", "sh", "zsh",
               "ruby", "java", "javaw", "electron", "cmd", "powershell", "pwsh", "pythonw"}

ROTULO_CATEGORIA = {
    "ia": "assistente de IA",
    "navegador": "navegador",
    "mensagem": "aplicativo de mensagem",
    "vm": "máquina virtual",
    "remoto": "acesso remoto",
    "outros": "programa não autorizado",
}

# --- Domínios, por categoria ---------------------------------------------
# A comparação é por sufixo: "openai.com" também pega "api.openai.com".
DOMINIOS_PADRAO: dict[str, list[str]] = {
    "ia": [
        "openai.com", "chatgpt.com", "oaistatic.com", "oaiusercontent.com",
        "claude.ai", "anthropic.com", "claude.com",
        "gemini.google.com", "aistudio.google.com", "bard.google.com",
        "generativelanguage.googleapis.com", "notebooklm.google.com",
        "copilot.microsoft.com", "sydney.bing.com", "githubcopilot.com",
        "copilot-proxy.githubusercontent.com", "copilot.github.com",
        "perplexity.ai", "deepseek.com", "poe.com", "you.com", "phind.com",
        "huggingface.co", "hf.co", "mistral.ai", "groq.com", "x.ai",
        "grok.com", "meta.ai", "duck.ai", "character.ai", "qwen.ai",
        "kimi.com", "moonshot.cn", "manus.im", "lmarena.ai", "cohere.com",
        "together.ai", "openrouter.ai", "fireworks.ai", "replicate.com",
        "codeium.com", "windsurf.com", "tabnine.com", "cursor.sh",
        "cursor.com", "blackbox.ai", "sourcegraph.com", "supermaven.com",
        "continue.dev", "zed.dev", "kiro.dev", "api.jetbrains.ai",
        "codewhisperer.us-east-1.amazonaws.com", "q.us-east-1.amazonaws.com",
        "replit.com", "v0.dev", "bolt.new", "lovable.dev", "ollama.com",
    ],
    "mensagem": [
        "whatsapp.com", "whatsapp.net", "telegram.org", "t.me",
        "discord.com", "discord.gg", "discordapp.com", "messenger.com",
        "slack.com", "signal.org",
    ],
    "outros": [],
}

ROTULO_DOMINIO = {
    "ia": "serviço de IA",
    "mensagem": "serviço de mensagem",
    "outros": "site não autorizado",
}

# Domínios que o próprio sistema operacional acessa sozinho (atualizações,
# teste de conectividade, relógio). Ignorados para não poluir o painel.
DOMINIOS_SISTEMA = [
    "windowsupdate.com", "update.microsoft.com", "msftconnecttest.com",
    "msftncsi.com", "windows.com", "live.com", "msedge.net", "digicert.com",
    "lencr.org", "pki.goog", "ubuntu.com", "canonical.com", "debian.org",
    "snapcraft.io", "ntp.org", "connectivity-check.ubuntu.com",
    "detectportal.firefox.com", "gstatic.com", "in-addr.arpa", "ip6.arpa",
    "local", "localdomain", "lan", "home.arpa", "microsoft.com",
    "office.com", "trafficmanager.net", "akadns.net", "apple.com",
]

# --- Extensões de IA em editores -----------------------------------------
# Prefixo do identificador da extensão (VS Code e derivados) ou do nome da
# pasta do plugin (JetBrains). Valor = nome legível para o professor.
EXTENSOES_PADRAO: dict[str, str] = {
    "github.copilot": "GitHub Copilot",
    "codeium.": "Codeium / Windsurf",
    "tabnine.": "Tabnine",
    "continue.continue": "Continue",
    "saoudrizwan.claude-dev": "Cline",
    "rooveterinaryinc.roo-cline": "Roo Code",
    "kilocode.": "Kilo Code",
    "anthropic.claude-code": "Claude Code",
    "openai.chatgpt": "ChatGPT / Codex",
    "google.geminicodeassist": "Gemini Code Assist",
    "google.gemini-cli": "Gemini CLI",
    "amazonwebservices.amazon-q": "Amazon Q",
    "amazonwebservices.codewhisperer": "CodeWhisperer",
    "sourcegraph.cody": "Cody",
    "supermaven.": "Supermaven",
    "blackboxapp.": "Blackbox AI",
    "genieai.": "Genie AI",
    "danielsanmedium.dscodegpt": "CodeGPT",
    "bito.": "Bito",
    "ms-toolsai.vscode-ai": "Azure AI",
    "visualstudioexptteam.vscodeintellicode": "IntelliCode",
    "augment.": "Augment",
    "phind.": "Phind",
    "pieces.": "Pieces",
    # JetBrains (nomes de pasta)
    "github-copilot": "GitHub Copilot (JetBrains)",
    "ml-llm": "JetBrains AI Assistant",
    "codegpt": "CodeGPT (JetBrains)",
    "aws-toolkit": "Amazon Q (JetBrains)",
    "junie": "JetBrains Junie",
}

# Palavras que, no título da janela em foco, indicam uso de IA.
PALAVRAS_JANELA_PADRAO = [
    "chatgpt", "claude", "gemini", "copilot", "perplexity", "deepseek",
    "grok", "whatsapp", "telegram", "discord",
]

POLITICA_PADRAO: dict = {
    "processos": PROCESSOS_PADRAO,
    "dominios": DOMINIOS_PADRAO,
    "dominios_liberados": ["ifrn.edu.br"],
    # o que fazer com acesso à internet fora das listas acima:
    # "alertar" (prova sem internet), "permitidos" (só os sites de
    # dominios_liberados; qualquer outro é suspeito), "avisar" (registra) ou "ignorar".
    "internet": "avisar",
    "extensoes": EXTENSOES_PADRAO,
    "palavras_janela": PALAVRAS_JANELA_PADRAO,
    "encerrar_processos": False,     # bloqueio ativo (requisito desejável c)
    "permitir_captura": True,        # captura de tela sob demanda
    "pedir_matricula": True,         # pergunta a matrícula no início
}


def politica_padrao() -> dict:
    """Cópia independente da política padrão (mexer nela não altera o molde)."""
    return copy.deepcopy(POLITICA_PADRAO)


def normalizar_politica(dados: dict | None) -> dict:
    """Completa uma política vinda do painel com o que estiver faltando.

    É como conferir um formulário: campos em branco recebem o valor
    padrão e campos com formato errado são corrigidos, para que o agente
    nunca receba uma regra que não sabe ler.
    """
    politica = politica_padrao()
    if not isinstance(dados, dict):
        return politica                               # formulário ilegível: vale o padrão
    for chave, valor in dados.items():
        if chave not in politica:
            continue                                  # campo desconhecido: fora
        if chave in ("processos", "dominios"):
            if not isinstance(valor, dict):
                continue                              # formato errado: mantém o padrão
            politica[chave] = {str(categoria): _limpar_lista(itens) for categoria, itens in valor.items()}
        elif chave in ("dominios_liberados", "palavras_janela"):
            if isinstance(valor, (list, tuple)):
                politica[chave] = _limpar_lista(valor)
        elif chave == "extensoes":
            if isinstance(valor, dict):
                politica[chave] = {str(k).strip().lower(): str(v).strip()
                                   for k, v in valor.items() if str(k).strip()}
        elif chave == "internet":
            politica[chave] = valor if valor in ("alertar", "permitidos", "avisar", "ignorar") else "avisar"
        else:
            politica[chave] = bool(valor)
    return politica


def _limpar_lista(itens) -> list[str]:
    """Tira espaços, linhas vazias e repetições, preservando a ordem."""
    vistos, saida = set(), []
    if not isinstance(itens, (list, tuple)):
        return saida                                  # um texto seria lido letra por letra
    for item in itens:
        if not isinstance(item, (str, int, float)) or isinstance(item, bool):
            continue
        texto = str(item).strip().lower()
        if texto and texto not in vistos:
            vistos.add(texto)
            saida.append(texto)
    return saida


# --- Comparações -----------------------------------------------------------

def normalizar_nome(nome: str) -> str:
    """"C:\\Apps\\Chrome.EXE" → "chrome". Deixa só o nome, minúsculo, sem extensão."""
    base = os.path.basename(str(nome).replace("\\", "/")).lower().strip()
    for sufixo in (".exe", ".appimage", ".bin", ".js", ".py", ".sh", ".cmd", ".bat"):
        if base.endswith(sufixo):
            base = base[: -len(sufixo)]
    return base


def _confere(padrao: str, nome: str) -> bool:
    """Igualdade simples, ou curinga quando o padrão tem * ou ?."""
    if "*" in padrao or "?" in padrao:
        return fnmatch.fnmatchcase(nome, padrao)
    return nome == padrao


def classificar_processo(nome: str, exe: str | None, cmdline: list[str] | None,
                         processos: dict[str, list[str]]) -> tuple[str, str] | None:
    """Diz se um processo está na lista e em qual categoria.

    Olha três lugares, como quem confere um crachá: o nome do processo, o
    nome do arquivo executável e os primeiros argumentos (onde aparece o
    script quando o programa roda via ``node`` ou ``python``).
    Devolve (categoria, padrão) ou None.
    """
    candidatos = {normalizar_nome(nome)}
    if exe:
        candidatos.add(normalizar_nome(exe))
    # Só olha os argumentos quando o processo é um "intérprete": aí o
    # programa de verdade é o script (node .../claude, python .../aider).
    # Sem essa trava, "vim gemini.py" pareceria o aplicativo Gemini.
    if candidatos & INTERPRETES or any(c.startswith("python") for c in candidatos):
        for argumento in (cmdline or [])[1:3]:
            if argumento and not argumento.startswith("-"):
                candidatos.add(normalizar_nome(argumento))
    candidatos.discard("")
    linha = " ".join(cmdline or []).lower().replace("\\", "/")

    for categoria, padroes in processos.items():
        for padrao in padroes:
            if padrao.startswith("cmd:"):
                trecho = padrao[4:].strip()
                if trecho and trecho in linha:
                    return categoria, padrao
            elif any(_confere(padrao, c) for c in candidatos):
                return categoria, padrao
    return None


def dominio_em(dominio: str, lista: list[str]) -> str | None:
    """Devolve a entrada da lista que cobre o domínio (por sufixo), se houver."""
    dominio = dominio.lower().rstrip(".")
    for entrada in lista:
        if dominio == entrada or dominio.endswith("." + entrada):
            return entrada
    return None


def classificar_dominio(dominio: str, politica: dict) -> tuple[str, str | None]:
    """Decide o que fazer com um domínio acessado.

    Devolve (veredito, categoria), em que veredito é:
    ``"bloqueado"`` (está numa lista de bloqueio → alerta),
    ``"liberado"`` (permitido pelo professor ou ruído do sistema → ignora),
    ``"internet"`` (qualquer outro site → segue a regra ``internet``).
    A lista de bloqueio é conferida primeiro: "copilot.microsoft.com"
    continua bloqueado mesmo com "microsoft.com" na lista de ruído.
    """
    for categoria, lista in politica.get("dominios", {}).items():
        if dominio_em(dominio, lista):
            return "bloqueado", categoria
    if dominio_em(dominio, politica.get("dominios_liberados", [])):
        return "liberado", None
    if dominio_em(dominio, DOMINIOS_SISTEMA) or "." not in dominio.rstrip("."):
        return "liberado", None
    return "internet", None


def ip_publico(ip: str) -> bool:
    """True se o endereço fica fora da rede local (ou seja, é "internet")."""
    try:
        endereco = ipaddress.ip_address(ip.split("%")[0])
    except ValueError:
        return False
    if getattr(endereco, "ipv4_mapped", None):       # ::ffff:10.0.0.1 → 10.0.0.1
        endereco = endereco.ipv4_mapped
    return endereco.is_global


def classificar_extensao(identificador: str, extensoes: dict[str, str]) -> str | None:
    """Nome legível da extensão de IA, ou None se não for uma delas."""
    identificador = identificador.lower()
    for prefixo, rotulo in extensoes.items():
        if identificador.startswith(prefixo):
            return rotulo
    return None
