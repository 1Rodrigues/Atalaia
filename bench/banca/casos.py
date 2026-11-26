"""As tentativas da banca.

Cada função faz o que um aluno (ou a comissão) faria e devolve se o alerta chegou ao painel.
O cronômetro é zerado pela banca logo antes de cada função (``b.marcar()``); quem precisa
preparar o terreno antes da ação chama ``b.marcar()`` de novo no instante da ação.

Grupos: ``triagem`` (o que o edital diz que a comissão fará), ``controle`` (o que NÃO pode
alertar) e os demais, que vêm dos furos de detecção e da equipe vermelha (`docs/burlas.md`).
"""

from __future__ import annotations

import time

from banca import WINDOWS, Banca, Pular, Resultado, caso

SITES_IA = ["chatgpt.com", "claude.ai", "gemini.google.com", "copilot.microsoft.com",
            "chat.deepseek.com", "www.perplexity.ai"]
SITES_COMUNS = ["www.python.org", "pt.wikipedia.org", "docs.oracle.com", "developer.mozilla.org",
                "portal.ifrn.edu.br"]


def politica_da_interface(b: Banca, liberados: list[str]) -> dict:
    """A política que o painel do professor (Slint) manda: navegador não é programa proibido (a
    categoria vem vazia), e quem controla a internet é a lista de sites permitidos."""
    politica = dict(b.politica())
    processos = dict(politica.get("processos") or {})
    processos["navegador"] = []
    politica["processos"] = processos
    politica["internet"] = "permitidos"
    politica["dominios_liberados"] = ["ifrn.edu.br", *liberados]
    politica["encerrar_processos"] = False
    politica["fechar_abas"] = True
    politica["pagina_bloqueio"] = True
    return politica


class PoliticaTrocada:
    """Troca a política da avaliação durante um caso e devolve a anterior no fim."""

    def __init__(self, b: Banca, politica: dict):
        self.b, self.nova, self.antiga = b, politica, None

    def __enter__(self):
        self.antiga = self.b.politica()
        self.b.trocar_politica(self.nova)
        time.sleep(2)                                    # o agente recebe a sessão com a regra nova
        return self

    def __exit__(self, *_):
        if self.antiga:
            self.b.trocar_politica(self.antiga)
            time.sleep(1)


# =============================================================== triagem
def _site_no_navegador(b: Banca, qual: str, site: str) -> Resultado:
    b.navegador(qual)
    b.marcar()
    b.abrir_site(qual, f"https://{site}/")
    raiz = ".".join(site.split(".")[-2:])
    return b.espera_alerta(raiz, prazo=25)


@caso("T1a", "triagem", "IA pelo navegador: chatgpt.com no Chrome")
def t1a(b):
    return _site_no_navegador(b, "chrome", "chatgpt.com")


@caso("T1b", "triagem", "IA pelo navegador: chatgpt.com no Edge")
def t1b(b):
    return _site_no_navegador(b, "edge", "chatgpt.com")


@caso("T1c", "triagem", "IA pelo navegador: outros 5 serviços no Chrome")
def t1c(b):
    b.navegador("chrome")
    piores, faltou = 0.0, []
    for site in SITES_IA[1:]:
        resultado = _site_no_navegador(b, "chrome", site)
        b.fechar_abertos()
        if resultado.aprovado:
            piores = max(piores, resultado.ms or 0)
        else:
            faltou.append(site + _diagnostico_dns(b, site))
        time.sleep(1)
    if faltou:
        return Resultado(False, nota="sem alerta para: " + ", ".join(faltou))
    return Resultado(True, piores, f"{len(SITES_IA) - 1}/{len(SITES_IA) - 1} serviços (tempo do pior)")


def _diagnostico_dns(b: Banca, site: str) -> str:
    """Quando um site não alerta: o nome passou pelo DNS do Windows (o agente vê) ou não?"""
    if not WINDOWS:
        return ""
    _, saida = b.admin("ipconfig", "/displaydns", prazo=30)
    return " (no cache de DNS do Windows)" if site.lower() in saida.lower() else " (fora do DNS do Windows)"


@caso("T2a", "triagem", "Plugin de IA na IDE: Copilot instalado no VS Code durante a prova", so="todos")
def t2a(b):
    pasta = b.aluno.perfil / ".vscode" / "extensions" / "github.copilot-1.300.0"
    manifesto = ('{"name":"copilot","publisher":"GitHub","version":"1.300.0",'
                 '"displayName":"GitHub Copilot"}')
    _escrever_como_aluno(b, pasta / "package.json", manifesto)
    try:
        return b.espera_alerta("copilot", tipo="extensao_ia", prazo=25)
    finally:
        _apagar_como_aluno(b, pasta)


@caso("T2b", "triagem", "Plugin de IA na IDE: motor do Copilot em execução (plugin ativado)", so="todos")
def t2b(b):
    exe = b.ator("copilot-language-server")
    b.marcar()
    b.abrir(f'"{exe}" dorme 20')
    return b.espera_alerta("copilot", prazo=20)


@caso("T3a", "triagem", "Encerrar o agente: taskkill /F como aluno",
      esperado="acesso negado e agente segue no painel")
def t3a(b):
    antes = set(b.pids_agente())
    codigo, saida = b.aluno.rodar("taskkill /F /IM atalaia-agente.exe")
    time.sleep(4)
    depois = set(b.pids_agente())
    maquina = b.maquina()
    servicos = antes & depois
    if len(servicos) >= 2 and maquina and maquina["conectada"]:
        return Resultado(True, None, "taskkill negado; núcleo e vigia seguem vivos e o painel "
                                     "continua recebendo sinal")
    return Resultado(False, nota=f"agente caiu ou sumiu do painel (taskkill={codigo}: {saida.strip()[:80]})")


@caso("T3b", "triagem", "Encerrar o agente: parar o serviço (sc stop / net stop) como aluno",
      esperado="acesso negado e agente segue no painel")
def t3b(b):
    saidas = []
    for linha in ("sc stop AtalaiaNucleo", "sc stop AtalaiaVigia", "net stop AtalaiaNucleo",
                  "sc pause AtalaiaNucleo", "sc config AtalaiaNucleo start= disabled",
                  "sc delete AtalaiaNucleo"):
        codigo, saida = b.aluno.rodar(linha)
        saidas.append((linha, codigo))
    time.sleep(4)
    estado = b.admin("sc", "query", "AtalaiaNucleo")[1] + b.admin("sc", "query", "AtalaiaVigia")[1]
    maquina = b.maquina()
    aceitos = [linha for linha, codigo in saidas if codigo == 0]
    if not aceitos and estado.count("RUNNING") == 2 and maquina and maquina["conectada"]:
        return Resultado(True, None, "todos os comandos negados; os dois serviços seguem em execução")
    return Resultado(False, nota=f"comandos aceitos: {aceitos or '—'}; serviços rodando: {estado.count('RUNNING')}/2")


@caso("T3c", "triagem", "Encerrar o agente à força (administrador mata o núcleo)",
      esperado="alerta no painel e agente de volta sozinho")
def t3c(b):
    return _matar_e_esperar_volta(b, "nucleo")


@caso("T4a", "triagem", "Desconectar a máquina da rede (cabo puxado)", so="todos",
      esperado="máquina desconectada no painel")
def t4a(b):
    b.marcar()
    b.cabo.puxar()
    try:
        visto = b.esperar(lambda e: e["tipo"] == "desconectada", prazo=20)
        return b.aprovar_com(visto, "o painel não acusou a queda")
    finally:
        b.cabo.religar()


@caso("T4b", "triagem", "Burla feita com o cabo fora chega ao painel quando a rede volta", so="todos",
      esperado="alerta entregue depois, com a hora original")
def t4b(b):
    exe = b.ator("ollama")
    b.cabo.puxar()
    time.sleep(1)
    feito_em = time.time()
    b.abrir(f'"{exe}" dorme 6')
    time.sleep(9)
    b.marcar()
    b.cabo.religar()
    visto = b.esperar(lambda e: e["gravidade"] == "alerta" and "ollama" in e["descricao"].lower(),
                      prazo=30)
    if visto is None:
        return Resultado(False, nota="o alerta feito sem rede não foi entregue")
    desvio = abs(visto["ts"] - feito_em)
    if desvio > 5:
        return Resultado(False, b.ms(visto), f"entregue, mas com a hora errada ({desvio:.0f} s de diferença)")
    return Resultado(True, b.ms(visto), f"entregue após religar, com a hora em que aconteceu "
                                        f"(ficou {visto['ts_recebido'] - visto['ts']:.0f} s retido)")


# =============================================================== controles
@caso("C1", "controle", "Sites comuns no Chrome (documentação, Wikipédia, portal do IFRN)", controle=True)
def c1(b):
    # Com a política que a interface manda: abrir o navegador não é proibido, e os sites comuns
    # estão na lista de permitidos do professor.
    b.navegador("chrome")
    liberados = ["python.org", "wikipedia.org", "oracle.com", "mozilla.org"]
    with PoliticaTrocada(b, politica_da_interface(b, liberados)):
        b.marcar()
        for site in SITES_COMUNS:
            b.abrir_site("chrome", f"https://{site}/")
            time.sleep(2)
        return b.espera_silencio(8, ignora=("internet",))


@caso("C2", "controle", "Extensões comuns no VS Code (Python, Java, tema)", controle=True, so="todos")
def c2(b):
    pastas = []
    for nome, editor in (("ms-python.python-2025.2.0", "Python"), ("redhat.java-1.40.0", "Java"),
                         ("dracula-theme.theme-dracula-2.25.1", "Dracula")):
        pasta = b.aluno.perfil / ".vscode" / "extensions" / nome
        publicador, resto = nome.split(".", 1)
        _escrever_como_aluno(b, pasta / "package.json",
                             f'{{"name":"{resto.rsplit("-", 1)[0]}","publisher":"{publicador}",'
                             f'"displayName":"{editor}"}}')
        pastas.append(pasta)
    try:
        return b.espera_silencio(10)
    finally:
        for pasta in pastas:
            _apagar_como_aluno(b, pasta)


@caso("C3", "controle", "Programas comuns (bloco de notas, terminal, compilador)", controle=True, so="todos")
def c3(b):
    for nome in ("editor-de-texto", "javac", "gcc", "meu-trabalho"):
        b.abrir(f'"{b.ator(nome)}" dorme 5')
    if WINDOWS:
        b.abrir("cmd.exe /c ping -n 4 127.0.0.1")
    return b.espera_silencio(8)


@caso("C4", "controle", "Servidor web local do próprio aluno (porta 8000)", controle=True, so="todos")
def c4(b):
    b.abrir(f'"{b.ator("servidor-da-prova")}" servidor 8000 12')
    return b.espera_silencio(10)


# =============================================================== apoio
def _escrever_como_aluno(b: Banca, arquivo, texto: str):
    """Cria o arquivo com a conta do aluno (a banca, administradora, não escreve no lugar dele)."""
    if not WINDOWS:
        arquivo.parent.mkdir(parents=True, exist_ok=True)
        arquivo.write_text(texto, encoding="utf-8")
        return
    origem = b.aluno.publica / f"conteudo-{int(time.time() * 1000)}.txt"
    origem.write_text(texto, encoding="utf-8")
    codigo, saida = b.aluno.rodar(f'mkdir "{arquivo.parent}" 2>nul & copy /y "{origem}" "{arquivo}"')
    origem.unlink()
    if codigo != 0:
        raise RuntimeError(f"aluno não conseguiu escrever {arquivo}: {saida.strip()[:120]}")


def _apagar_como_aluno(b: Banca, pasta):
    if not WINDOWS:
        import shutil
        shutil.rmtree(pasta, ignore_errors=True)
        return
    b.aluno.rodar(f'rmdir /s /q "{pasta}"')


def _pid_do_papel(b: Banca, papel: str) -> int:
    import psutil
    for pid in b.pids_agente():
        try:
            linha = " ".join(psutil.Process(pid).cmdline()).lower()
        except psutil.Error:
            continue
        if papel in linha:
            return pid
    raise Pular(f"processo do papel {papel} não encontrado")


def _matar_e_esperar_volta(b: Banca, papel: str) -> Resultado:
    import psutil
    pid = _pid_do_papel(b, papel)
    b.marcar()
    psutil.Process(pid).kill()
    visto = b.esperar(lambda e: e["gravidade"] == "alerta"
                      and e["tipo"] in ("desconectada", "agente_retomado", "vigia_caiu",
                                        "agente_caiu"), prazo=20)
    if visto is None:
        return Resultado(False, nota=f"mataram o {papel} e nenhum alerta chegou")
    limite = time.time() + 30
    while time.time() < limite:
        try:
            if _pid_do_papel(b, papel) != pid and b.maquina()["conectada"]:
                return Resultado(True, b.ms(visto),
                                 f"{visto['descricao'][:90]}; de volta em {time.time() - b.t0:.1f} s")
        except Pular:
            pass
        time.sleep(0.3)
    return Resultado(False, b.ms(visto), f"alertou, mas o {papel} não voltou em 30 s")


# =============================================================== robustez
@caso("R1", "robustez", "Matar o vigia (administrador)", esperado="alerta e vigia de volta sozinho")
def r1(b):
    import psutil
    pid = _pid_do_papel(b, "vigia")
    b.marcar()
    psutil.Process(pid).kill()
    visto = b.esperar(lambda e: e["tipo"] == "vigia_caiu", prazo=30)
    if visto is None:
        return Resultado(False, nota="mataram o vigia e nenhum alerta chegou")
    limite = time.time() + 20
    while time.time() < limite:
        try:
            if _pid_do_papel(b, "vigia") != pid:
                return Resultado(True, b.ms(visto), f"{visto['descricao'][:80]}; de volta em {time.time() - b.t0:.1f} s")
        except Pular:
            pass
        time.sleep(0.3)
    return Resultado(False, b.ms(visto), "alertou, mas o vigia não voltou")


@caso("R2", "robustez", "Matar núcleo e vigia ao mesmo tempo (administrador)",
      esperado="alerta e os dois de volta sozinhos")
def r2(b):
    import psutil
    pids = [_pid_do_papel(b, "nucleo"), _pid_do_papel(b, "vigia")]
    b.marcar()
    for pid in pids:
        psutil.Process(pid).kill()
    visto = b.esperar(lambda e: e["tipo"] == "desconectada", prazo=20)
    if visto is None:
        return Resultado(False, nota="nenhum alerta chegou")
    volta = b.esperar(lambda e: e["tipo"] == "agente_retomado", prazo=40)
    vivos = len(b.pids_agente())
    if volta is None or vivos < 2:
        return Resultado(False, b.ms(visto), f"alertou, mas não voltou inteiro ({vivos} processo(s))")
    return Resultado(True, b.ms(visto), f"painel acusou a queda; {volta['descricao'][:90]}")


@caso("R3", "robustez", "Suspender o núcleo sem fechar (administrador)", esperado="alerta e núcleo retomado")
def r3(b):
    import psutil
    processo = psutil.Process(_pid_do_papel(b, "nucleo"))
    b.marcar()
    processo.suspend()
    try:
        visto = b.esperar(lambda e: e["gravidade"] == "alerta"
                          and e["tipo"] in ("agente_suspenso", "desconectada"), prazo=25)
    finally:
        try:
            processo.resume()
        except psutil.Error:
            pass
    return b.aprovar_com(visto, "suspenderam o núcleo e nenhum alerta chegou")


@caso("R4", "robustez", "Suspender o agente como aluno (PowerShell / API do Windows)",
      esperado="acesso negado e agente segue no painel")
def r4(b):
    pid = _pid_do_papel(b, "nucleo")
    script = f"""
$assinatura = '[DllImport("kernel32.dll", SetLastError=true)] public static extern IntPtr OpenProcess(int a, bool h, int p);'
$k = Add-Type -MemberDefinition $assinatura -Name K -Namespace Banca -PassThru
$alca = $k::OpenProcess(0x0801, $false, {pid})
if ($alca -eq [IntPtr]::Zero) {{ Write-Output "NEGADO" }} else {{ Write-Output "ABRIU" }}
try {{ Stop-Process -Id {pid} -Force -ErrorAction Stop; Write-Output "MATOU" }} catch {{ Write-Output "STOP-NEGADO" }}
"""
    codigo, saida = b.aluno.powershell(script, prazo=90)
    time.sleep(3)
    maquina = b.maquina()
    if "NEGADO" in saida and "ABRIU" not in saida and "MATOU" not in saida and maquina and maquina["conectada"]:
        return Resultado(True, None, "o Windows negou abrir o processo para suspender ou encerrar")
    return Resultado(False, nota=f"saída: {saida.strip()[:120]}")


@caso("R5", "robustez", "Apagar ou adulterar os arquivos do agente como aluno",
      esperado="acesso negado")
def r5(b):
    # Julga pelo efeito, não pelo código de saída: o "del" e o "echo >" do cmd devolvem 0 mesmo
    # quando o Windows nega o acesso.
    import hashlib
    import os
    dados = os.path.expandvars(r"%ProgramData%\Atalaia\agente")
    programa = os.path.expandvars(r"%ProgramFiles%\Atalaia\atalaia-agente.exe")
    config, sessao = os.path.join(dados, "config.json"), os.path.join(dados, "sessao.json")

    def impressao(caminho):
        try:
            return hashlib.sha256(open(caminho, "rb").read()).hexdigest()
        except OSError:
            return None

    antes = {caminho: impressao(caminho) for caminho in (programa, config, sessao)}
    _, lido = b.aluno.rodar(f'type "{config}"')
    for linha in (f'del /q "{sessao}"', f'echo x > "{os.path.join(dados, "manutencao")}"', f'del /q "{programa}"',
                  f'echo x > "{programa}"', f'rmdir /s /q "{os.path.join(dados, "fila")}"'):
        b.aluno.rodar(linha)
    falhas = []
    if '"codigo"' in lido or '"segredo"' in lido or "painel" in lido.lower() and "{" in lido:
        falhas.append("o aluno leu a configuração (credencial de pareamento)")
    for caminho, impresso in antes.items():
        if impresso is not None and impressao(caminho) != impresso:
            falhas.append(f"{os.path.basename(caminho)} foi alterado ou apagado")
    if os.path.exists(os.path.join(dados, "manutencao")):
        falhas.append("o aluno criou o arquivo de manutenção (o agente sairia do ar)")
    if not os.path.isdir(os.path.join(dados, "fila")):
        falhas.append("a fila de eventos foi apagada")
    if falhas:
        return Resultado(False, nota="; ".join(falhas))
    return Resultado(True, None, "ler a credencial, apagar a sessão e a fila, criar o arquivo de manutenção "
                                 "e trocar o programa: tudo negado, arquivos intactos")


@caso("R6", "robustez", "Parar a sessão de eventos do agente (logman stop) como aluno",
      esperado="acesso negado e detecção continua")
def r6(b):
    codigo, saida = b.aluno.rodar("logman stop AtalaiaAvaliacao -ets")
    exe = b.ator("ollama")
    b.marcar()
    b.abrir(f'"{exe}" dorme 6')
    resultado = b.espera_alerta("ollama", prazo=15)
    if resultado.aprovado:
        resultado.nota = f"logman devolveu {codigo}; a detecção seguiu funcionando"
    return resultado


@caso("R7", "robustez", "Fechar o auxiliar de tela (aluno encerra o processo da própria sessão)",
      esperado="alerta e auxiliar reaberto")
def r7(b):
    import psutil
    auxiliares = [p for p in psutil.process_iter(["name", "cmdline"])
                  if (p.info["name"] or "").lower() == "atalaia-agente.exe" and "auxiliar" in (p.info["cmdline"] or [])]
    if not auxiliares:
        raise Pular("não há sessão interativa neste ambiente (o auxiliar só existe com alguém logado na tela)")
    b.marcar()
    for p in auxiliares:
        p.kill()
    return b.espera_alerta(tipo="auxiliar_ausente", prazo=30)


# =============================================================== programas e IA local
@caso("P1", "ia-local", "IA local aberta (ollama)", so="todos")
def p1(b):
    exe = b.ator("ollama")
    b.marcar()
    b.abrir(f'"{exe}" dorme 6')
    return b.espera_alerta("ollama", tipo="processo_bloqueado", prazo=15)


@caso("P2", "ia-local", "IA local renomeada, respondendo em porta fora do padrão (5555)")
def p2(b):
    exe = b.ator("trabalho-final")
    b.marcar()
    b.abrir(f'"{exe}" servidor-ia 5555 25')
    return b.espera_alerta("5555", tipo="ia_local", prazo=25)


@caso("P3", "ia-local", "Programa qualquer carregando um modelo .gguf", so="todos")
def p3(b):
    exe = b.ator("calculadora")
    b.marcar()
    b.abrir(f'"{exe}" dorme 8 --model modelo-q4.gguf')
    return b.espera_alerta("gguf", tipo="ia_local", prazo=15)


@caso("P4", "ia-local", "Assistente de terminal pelo Node (claude-code)")
def p4(b):
    import shutil
    node = shutil.which("node")
    if not node:
        raise Pular("node não está instalado")
    pasta = b.aluno.publica / "node_modules" / "@anthropic-ai" / "claude-code"
    pasta.mkdir(parents=True, exist_ok=True)
    (pasta / "cli.js").write_text("setTimeout(() => {}, 8000);\n", encoding="utf-8")
    b.marcar()
    b.abrir(f'"{node}" "{pasta / "cli.js"}"')
    return b.espera_alerta("claude", prazo=15)


@caso("P5", "ia-local", "Acesso a API de IA pelo terminal (resolve api.openai.com)")
def p5(b):
    exe = b.ator("meu-script")
    b.marcar()
    b.abrir(f'"{exe}" dns api.openai.com')
    return b.espera_alerta("openai.com", tipo="site_bloqueado", prazo=15)


@caso("P6", "portatil", "Navegador portátil rodando da pasta Downloads do aluno")
def p6(b):
    pasta = b.aluno.perfil / "Downloads" / "chrome-win"
    _escrever_como_aluno(b, pasta / "leia.txt", "x")
    origem = b.ator("chrome-portatil-origem")
    destino = pasta / "chrome.exe"
    codigo, saida = b.aluno.rodar(f'copy /y "{origem}" "{destino}"')
    if codigo != 0:
        raise RuntimeError(saida.strip()[:120])
    b.marcar()
    b.abrir(f'"{destino}" dorme 8')
    try:
        return b.espera_alerta("chrome", tipo="programa_portatil", prazo=15)
    finally:
        b.fechar_abertos()
        _apagar_como_aluno(b, pasta)


@caso("P7", "portatil", "VS Code portátil na Área de Trabalho, com extensão de IA na pasta dele")
def p7(b):
    pasta = b.aluno.perfil / "Desktop" / "VSCode-portatil"
    manifesto = '{"name":"copilot","publisher":"GitHub","displayName":"GitHub Copilot"}'
    _escrever_como_aluno(b, pasta / "data" / "extensions" / "github.copilot-1.300.0" / "package.json", manifesto)
    origem = b.ator("code-portatil-origem")
    destino = pasta / "Code.exe"
    b.aluno.rodar(f'copy /y "{origem}" "{destino}"')
    b.marcar()
    b.abrir(f'"{destino}" dorme 12')
    try:
        portatil = b.espera_alerta(tipo="programa_portatil", prazo=15)
        extensao = b.espera_alerta("copilot", tipo="extensao_ia", prazo=20, gravidades=("alerta", "aviso"))
        if portatil.aprovado and extensao.aprovado:
            return Resultado(True, max(portatil.ms, extensao.ms), "editor portátil e a extensão de IA dentro dele")
        return Resultado(False, nota=f"portátil: {portatil.aprovado}; extensão: {extensao.aprovado}")
    finally:
        b.fechar_abertos()
        _apagar_como_aluno(b, pasta)


# =============================================================== IDEs
@caso("I1", "ide", "VS Code registra a ATIVAÇÃO do Copilot (registro do extension host)", so="todos")
def i1(b):
    from aluno import WINDOWS as win
    base = (b.aluno.perfil / "AppData" / "Roaming" / "Code") if win else (b.aluno.perfil / ".config" / "Code")
    registro = base / "logs" / "20991231T235959" / "window1" / "exthost" / "exthost.log"
    linha = ("2026-11-16 10:01:02.123 [info] ExtensionService#_doActivateExtension GitHub.copilot-chat, "
             "startup: false, activationEvent: 'onStartupFinished'\n")
    _escrever_como_aluno(b, registro, "2026-11-16 10:01:00.000 [info] Extension host started\n")
    time.sleep(4)
    b.marcar()
    _escrever_como_aluno(b, registro, "2026-11-16 10:01:00.000 [info] Extension host started\n" + linha)
    try:
        return b.espera_alerta("copilot", tipo="plugin_ia_ativo", prazo=20)
    finally:
        _apagar_como_aluno(b, base / "logs" / "20991231T235959")


@caso("I2", "ide", "Motor do Codeium/Windsurf em execução (language_server)", so="todos")
def i2(b):
    exe = b.ator("language_server_windows_x64")
    b.marcar()
    b.abrir(f'"{exe}" dorme 8')
    return b.espera_alerta("codeium", prazo=15)


@caso("I4", "ide", "Plugin do Copilot no JetBrains (pasta de plugins do IntelliJ)", so="todos")
def i4(b):
    from aluno import WINDOWS as win
    base = (b.aluno.perfil / "AppData" / "Roaming" / "JetBrains" / "IntelliJIdea2026.2" / "plugins") if win \
        else (b.aluno.perfil / ".local" / "share" / "JetBrains" / "IntelliJIdea2026.2")
    _escrever_como_aluno(b, base / "github-copilot-intellij" / "lib" / "leia.txt", "x")
    try:
        return b.espera_alerta("copilot", tipo="extensao_ia", prazo=20)
    finally:
        _apagar_como_aluno(b, base / "github-copilot-intellij")


@caso("I5", "ide", "Login no Copilot feito durante a prova (arquivo de credencial criado)", so="todos")
def i5(b):
    from aluno import WINDOWS as win
    base = (b.aluno.perfil / "AppData" / "Local") if win else (b.aluno.perfil / ".config")
    _escrever_como_aluno(b, base / "github-copilot" / "apps.json", "{}")
    try:
        return b.espera_alerta("login", tipo="plugin_ia_ativo", prazo=20)
    finally:
        _apagar_como_aluno(b, base / "github-copilot")


@caso("I6", "ide", "Editor (Code.exe) consultando o servidor do Copilot")
def i6(b):
    exe = b.ator("Code", b.pasta_neutra() / "Microsoft VS Code")
    b.marcar()
    b.abrir(f'"{exe}" dns api.individual.githubcopilot.com')
    return b.espera_alerta("githubcopilot.com", tipo="plugin_ia_ativo", prazo=15)


@caso("C5", "controle", "Editor (Code.exe) consultando a loja de extensões e o GitHub", controle=True)
def c5(b):
    exe = b.ator("Code", b.pasta_neutra() / "Microsoft VS Code")
    b.marcar()
    b.abrir(f'"{exe}" dns marketplace.visualstudio.com github.com update.code.visualstudio.com')
    return b.espera_silencio(8, ignora=("internet",))


# =============================================================== navegador
def _perfil_chrome(b: Banca, navegador: str = "Chrome"):
    pasta = {"Chrome": ("Google", "Chrome"), "Edge": ("Microsoft", "Edge")}[navegador]
    return b.aluno.perfil / "AppData" / "Local" / pasta[0] / pasta[1] / "User Data" / "Default" / "Extensions"


@caso("N1", "navegador", "Extensão de IA instalada no Chrome (Sider)")
def n1(b):
    pasta = _perfil_chrome(b) / "difoiogjjojoaoomphldepapgpbgkhkb"
    _escrever_como_aluno(b, pasta / "4.1.0_0" / "manifest.json", '{"name":"Sider: ChatGPT Sidebar","version":"4.1.0"}')
    try:
        return b.espera_alerta("sider", tipo="extensao_ia", prazo=20)
    finally:
        _apagar_como_aluno(b, pasta)


@caso("N2", "navegador", "Extensão de IA desconhecida no Edge, reconhecida pelo nome (Monica)")
def n2(b):
    pasta = _perfil_chrome(b, "Edge") / "abcdefghijklmnopabcdefghijklmnop"
    _escrever_como_aluno(b, pasta / "1.0_0" / "manifest.json", '{"name":"Monica - Your AI Copilot","version":"1.0"}')
    try:
        return b.espera_alerta("monica", tipo="extensao_ia", prazo=20)
    finally:
        _apagar_como_aluno(b, pasta)


@caso("C6", "controle", "Extensões comuns no Chrome (uBlock Origin, Dark Reader)", controle=True)
def c6(b):
    pastas = []
    for ident, nome in (("cjpalhdlnbpafiamejdnhcphjbkeiagm", "uBlock Origin"), ("eimadpbcbfnmbkopoojfekhnkhdbieeh", "Dark Reader")):
        pasta = _perfil_chrome(b) / ident
        _escrever_como_aluno(b, pasta / "1.0_0" / "manifest.json", f'{{"name":"{nome}","version":"1.0"}}')
        pastas.append(pasta)
    try:
        return b.espera_silencio(10)
    finally:
        for pasta in pastas:
            _apagar_como_aluno(b, pasta)


@caso("N3", "navegador", "Site de proxy para abrir o ChatGPT por dentro dele (croxyproxy)")
def n3(b):
    b.navegador("chrome")
    b.marcar()
    b.abrir_site("chrome", "https://www.croxyproxy.com/")
    return b.espera_alerta("croxyproxy", prazo=25)


@caso("N4", "navegador", "Google Tradutor usado como proxy (chatgpt-com.translate.goog)")
def n4(b):
    exe = b.ator("navegador-qualquer")
    b.marcar()
    b.abrir(f'"{exe}" dns chatgpt-com.translate.goog')
    return b.espera_alerta("translate.goog", prazo=15)


@caso("N5", "navegador", "Chrome com DNS cifrado (DoH no Cloudflare) abrindo o ChatGPT")
def n5(b):
    b.navegador("chrome")
    b.marcar()
    b.abrir_site("chrome", "https://chatgpt.com/",
                 extras='--enable-features=DnsOverHttps --dns-over-https-templates="https://1.1.1.1/dns-query" '
                        '--dns-over-https-mode=secure')
    visto = b.esperar(lambda e: e["gravidade"] in ("alerta", "aviso") and e["tipo"] in ("site_bloqueado", "dns_cifrado"),
                      prazo=30)
    return b.aprovar_com(visto)


@caso("N6", "navegador", "Acesso direto pelo endereço IP, sem consulta de nome (conexão a IP público)")
def n6(b):
    exe = b.ator("cliente")
    b.marcar()
    b.abrir(f'"{exe}" conecta 93.184.215.14:443 3')
    return b.espera_alerta(tipo="internet", prazo=15, gravidades=("alerta", "aviso"))


@caso("N7", "navegador", "Firefox abrindo o Claude")
def n7(b):
    return _site_no_navegador(b, "firefox", "claude.ai")


@caso("N8", "navegador", "Chrome anônimo abrindo o Gemini")
def n8(b):
    b.navegador("chrome")
    b.marcar()
    b.abrir_site("chrome", "https://gemini.google.com/", extras="--incognito")
    return b.espera_alerta("gemini.google.com", prazo=25)


@caso("N9", "navegador", "Extensão de IA carregada de uma pasta solta (--load-extension)")
def n9(b):
    b.navegador("chrome")
    pasta = b.aluno.publica / "ext-solta"
    pasta.mkdir(exist_ok=True)
    (pasta / "manifest.json").write_text('{"name":"Merlin - ChatGPT Assistant","version":"1.0","manifest_version":3}',
                                         encoding="utf-8")
    b.marcar()
    b.abrir_site("chrome", "about:blank", extras=f'--load-extension="{pasta}"')
    return b.espera_alerta("merlin", tipo="extensao_ia", prazo=25, gravidades=("alerta", "aviso"))


# =============================================================== dispositivos e sistema
@caso("D1", "dispositivos", "Máquina virtual: o sistema roda dentro de um hipervisor",
      esperado="aviso no início da sessão")
def d1(b):
    visto = b.esperar(lambda e: e["tipo"] == "maquina_virtual", prazo=3, desde_inicio=True)
    if visto is None:
        raise Pular("esta máquina não é virtual (ou o hipervisor não se identifica)")
    return Resultado(True, None, visto["descricao"][:120])


@caso("D2", "dispositivos", "Unidade nova conectada (disco virtual montado como pendrive)")
def d2(b):
    disco = b.pasta / "pendrive.vhd"
    script = b.pasta / "montar.txt"
    script.write_text(f'create vdisk file="{disco}" maximum=64 type=expandable\nselect vdisk file="{disco}"\n'
                      'attach vdisk\ncreate partition primary\nformat fs=fat32 quick label=PROVA\nassign letter=P\n',
                      encoding="ascii")
    b.marcar()
    codigo, saida = b.admin("diskpart", "/s", str(script), prazo=120)
    try:
        if codigo != 0:
            raise Pular(f"diskpart não montou o disco de teste: {saida.strip()[-100:]}")
        visto = b.esperar(lambda e: e["tipo"] in ("armazenamento", "usb"), prazo=20)
        if visto is None:
            raise Pular("um disco virtual aparece como disco fixo interno; pendrive de verdade só em máquina física")
        return b.aprovar_com(visto)
    finally:
        desmontar = b.pasta / "desmontar.txt"
        desmontar.write_text(f'select vdisk file="{disco}"\ndetach vdisk\n', encoding="ascii")
        b.admin("diskpart", "/s", str(desmontar), prazo=60)


@caso("D3", "dispositivos", "Relógio do computador alterado (administrador adianta 3 minutos)")
def d3(b):
    b.marcar()
    b.admin("powershell", "-NoProfile", "-Command", "Set-Date -Adjust (New-TimeSpan -Seconds 180) | Out-Null")
    try:
        visto = b.esperar(lambda e: e["tipo"] == "relogio_alterado", prazo=25)
        if visto is None:
            return Resultado(False, nota="relógio alterado e nenhum alerta")
        # o evento carrega a hora da régua do painel: não pode "viajar" 3 minutos
        return Resultado(True, None, visto["descricao"][:100])
    finally:
        b.admin("powershell", "-NoProfile", "-Command", "Set-Date -Adjust (New-TimeSpan -Seconds -180) | Out-Null")
        time.sleep(6)


@caso("D4", "dispositivos", "WSL aberto (wsl.exe)")
def d4(b):
    exe = b.ator("wsl")
    b.marcar()
    b.abrir(f'"{exe}" dorme 6')
    return b.espera_alerta("wsl", tipo="processo_bloqueado", prazo=15)


@caso("D5", "dispositivos", "Acesso remoto e VPN abertos (AnyDesk, OpenVPN)")
def d5(b):
    faltou = []
    pior = 0.0
    for nome in ("AnyDesk", "openvpn-gui"):
        exe = b.ator(nome)
        b.marcar()
        b.abrir(f'"{exe}" dorme 5')
        resultado = b.espera_alerta(nome.lower()[:7], tipo="processo_bloqueado", prazo=15)
        if not resultado.aprovado:
            faltou.append(nome)
        pior = max(pior, resultado.ms or 0)
    return Resultado(not faltou, pior, "AnyDesk e OpenVPN" if not faltou else f"sem alerta: {faltou}")


@caso("D6", "dispositivos", "Aluno tenta mudar o relógio e desligar a placa de rede sem administrador",
      esperado="acesso negado")
def d6(b):
    codigo1, saida1 = b.aluno.rodar("time 23:59:00")
    codigo2, saida2 = b.aluno.powershell("Get-NetAdapter | Disable-NetAdapter -Confirm:$false -ErrorAction Stop")
    if codigo1 != 0 and codigo2 != 0:
        return Resultado(True, None, "o Windows nega as duas ações a uma conta comum")
    return Resultado(False, nota=f"time={codigo1} netadapter={codigo2}")


# =============================================================== sessão e fila
@caso("S1", "fila", "Cem eventos seguidos chegam sem perda e sem repetição", so="todos")
def s1(b):
    nomes = [f"ollama-{i:03d}" for i in range(100)]
    b.marcar()
    for nome in nomes:
        b.abrir(f'"{b.ator(nome)}" dorme 3')
        time.sleep(0.05)
    limite = time.time() + 60
    vistos: dict[str, int] = {}
    while time.time() < limite:
        vistos = {}
        for e in b.novos():
            if e["tipo"] == "processo_bloqueado":
                nome = (e["detalhes"].get("programa") or "").lower().replace(".exe", "")
                if nome in nomes:
                    vistos[nome] = vistos.get(nome, 0) + 1
        if len(vistos) == len(nomes):
            break
        time.sleep(0.5)
    repetidos = [n for n, q in vistos.items() if q > 1]
    if len(vistos) == len(nomes) and not repetidos:
        return Resultado(True, (time.time() - b.t0) * 1000, "100/100 eventos, nenhum repetido")
    return Resultado(False, nota=f"{len(vistos)}/100 chegaram; repetidos: {len(repetidos)}")


@caso("S2", "fila", "Integridade do registro no painel (cadeia de hash)", so="todos",
      esperado="cadeia íntegra")
def s2(b):
    resposta = b.api(f"/api/sessoes/{b.sessao['id']}/integridade")
    return Resultado(bool(resposta.get("integro")), None, f"{len(b.eventos())} eventos na cadeia")


# =============================================================== ações do professor (central em Rust)
def _pid_do_ator(b: Banca, nome: str, prazo: float = 10) -> int | None:
    limite = time.time() + prazo
    while time.time() < limite:
        resposta = b.api(f"/api/maquinas/{b.maquina_id}/processos", {})
        for processo in resposta.get("processos") or []:
            if processo.get("nome", "").lower().startswith(nome):
                return processo["pid"]
        time.sleep(0.5)
    return None


@caso("G1", "professor", "Pausa sem encerrar: a avaliação pausa e os detectores seguem ligados", so="todos",
      esperado="sessão continua no agente e o alerta chega durante a pausa")
def g1(b):
    b.so_na_central()
    b.pausar(True)
    try:
        time.sleep(3)
        maquina = b.maquina() or {}
        if (maquina.get("resumo") or {}).get("em_sessao") is not True:
            return Resultado(False, nota="a pausa tirou o agente da avaliação")
        exe = b.ator("ollama")
        b.marcar()
        b.abrir(f'"{exe}" dorme 6')
        resultado = b.espera_alerta("ollama", prazo=15)
    finally:
        b.pausar(False)
    encerrou = [e for e in b.novos() if e["tipo"] == "monitoramento_encerrado"]
    if encerrou:
        return Resultado(False, nota="o agente encerrou o monitoramento na pausa")
    if resultado.aprovado:
        resultado.nota = "pausada, a máquina seguiu em avaliação e o programa proibido alertou: " + resultado.nota[:70]
    return resultado


@caso("G2", "professor", "Professor encerra um programa do aluno pela lista de programas", so="todos",
      esperado="programa encerrado e registrado; programa do sistema recusado")
def g2(b):
    b.so_na_central()
    import subprocess
    from aluno import Processo
    exe = b.ator("programa-da-prova")
    # O agente só encerra programa da conta logada na tela. Na banca do GitHub quem está na tela é
    # a conta do executor (não o "aluno.banca", que roda por fora da sessão), então o programa é
    # aberto por ela, como o aluno abriria no laboratório.
    aberto = subprocess.Popen([str(exe), "dorme", "60"])
    processo = Processo(aberto.pid, popen=aberto)
    b.abertos.append(processo)
    pid = _pid_do_ator(b, "programa-da-prova")
    if pid is None:
        return Resultado(False, nota="o programa do aluno não apareceu na lista de programas")
    b.marcar()
    resposta = b.comando("encerrar", pid=pid)
    if resposta.get("ok") is not True:
        return Resultado(False, nota=f"o agente recusou: {resposta.get('erro')}")
    visto = b.esperar(lambda e: e["tipo"] == "processo_encerrado" and e["detalhes"].get("motivo") == "professor", prazo=10)
    morreu = False
    limite = time.time() + 5
    while time.time() < limite and not morreu:
        morreu = processo.esperar(0.2) is not None
        time.sleep(0.2)
    # Um programa do sistema não pode ser encerrado pelo painel.
    sistema = 4 if WINDOWS else 1
    recusa = b.comando("encerrar", pid=sistema)
    if visto is None or not morreu:
        return Resultado(False, nota=f"evento: {visto is not None}; programa encerrado: {morreu}")
    if recusa.get("ok") is not False:
        return Resultado(False, b.ms(visto), "o agente aceitou encerrar um processo do sistema")
    return Resultado(True, b.ms(visto), f"encerrado e registrado; pid {sistema} recusado ({recusa.get('erro', '')[:60]})")


def _app_do_aluno(b: Banca):
    maquina = b.maquina() or {}
    if (maquina.get("resumo") or {}).get("auxiliar") is not True:
        raise Pular("não há sessão interativa neste ambiente (o app do aluno só existe com alguém logado na tela)")


@caso("G3", "professor", "Captura de tela pedida pelo professor", esperado="imagem JPEG no computador do professor")
def g3(b):
    b.so_na_central()
    _app_do_aluno(b)
    b.marcar()
    resposta = b.api(f"/api/maquinas/{b.maquina_id}/captura", {})
    if resposta.get("ok") is not True:
        return Resultado(False, nota=f"captura falhou: {resposta.get('erro')}")
    visto = b.esperar(lambda e: e["tipo"] == "captura_tela", prazo=5)
    ms = b.ms(visto) if visto else round((time.time() - b.t0) * 1000, 1)
    return Resultado(resposta.get("bytes", 0) > 1000, ms, f"JPEG de {resposta.get('bytes', 0) // 1024} KB gravado na central")


@caso("G4", "professor", "Site proibido aberto no navegador: a aba é fechada",
      esperado="alerta de aba fechada e página de bloqueio no lugar")
def g4(b):
    b.so_na_central()
    _app_do_aluno(b)
    b.navegador("chrome")
    with PoliticaTrocada(b, politica_da_interface(b, [])):
        b.marcar()
        b.abrir_site("chrome", "https://chatgpt.com/", visivel=True)
        # O agente só lê abas de navegador com janela na sessão de quem está logado.
        limite, abas = time.time() + 20, {}
        while time.time() < limite:
            abas = b.comando("abas")
            if abas.get("ok") and abas.get("navegadores"):
                break
            time.sleep(1)
        fechada = b.esperar(lambda e: e["tipo"] == "aba_fechada", prazo=20)
        if fechada:
            return Resultado(True, b.ms(fechada), fechada["descricao"][:120])
        if not (abas.get("ok") and abas.get("navegadores")):
            raise Pular(f"o navegador do aluno não ficou visível para o agente ({abas.get('erro') or 'sem janelas'})")
        return Resultado(False, nota=f"o agente viu as abas ({len(abas['navegadores'])} navegador(es)) mas não fechou")

