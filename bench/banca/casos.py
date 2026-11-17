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
            faltou.append(site)
        time.sleep(1)
    if faltou:
        return Resultado(False, nota="sem alerta para: " + ", ".join(faltou))
    return Resultado(True, piores, f"{len(SITES_IA) - 1}/{len(SITES_IA) - 1} serviços (tempo do pior)")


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
    b.navegador("chrome")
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
