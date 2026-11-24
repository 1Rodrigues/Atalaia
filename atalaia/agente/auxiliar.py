"""Auxiliar de tela: a parte do agente que roda na sessão do estudante.

Analogia: o cartaz na parede e o balcão de identificação. Ele faz quatro
coisas, todas SÓ durante a avaliação:

1. avisa na tela que o computador está sendo monitorado (transparência
   exigida pelo item 11.3 do edital) e pede a matrícula;
2. mantém uma pequena faixa "Avaliação monitorada" sempre visível;
3. tira uma foto da tela quando o professor pede;
4. olha o título da janela em foco e avisa SOMENTE se ele contiver uma
   palavra da lista (ex.: "ChatGPT"). Títulos que não batem com a lista
   nunca saem deste processo.

Não registra teclas, não lê a área de transferência, não lê arquivos.
"""

from __future__ import annotations

import base64
import getpass
import io
import json
import queue
import shutil
import socket
import subprocess
import sys
import threading
import time

from ..comum import protocolo as P

LARGURA_MAXIMA = 1600       # a captura é reduzida: serve para conferir, não para vigiar detalhes


def capturar_tela() -> str:
    """Foto de todos os monitores, em JPEG reduzido, codificada em base64."""
    import mss
    from PIL import Image
    with mss.mss() as captura:
        bruto = captura.grab(captura.monitors[0])            # [0] = todos os monitores juntos
    imagem = Image.frombytes("RGB", bruto.size, bruto.bgra, "raw", "BGRX")
    if imagem.width > LARGURA_MAXIMA:
        imagem.thumbnail((LARGURA_MAXIMA, LARGURA_MAXIMA))
    saida = io.BytesIO()
    imagem.save(saida, "JPEG", quality=55)
    return base64.b64encode(saida.getvalue()).decode()


def titulo_em_foco() -> str:
    """Título da janela que está na frente (vazio se não der para saber)."""
    try:
        if sys.platform.startswith("win"):
            import ctypes
            usuario32 = ctypes.windll.user32
            janela = usuario32.GetForegroundWindow()
            tamanho = usuario32.GetWindowTextLengthW(janela)
            texto = ctypes.create_unicode_buffer(tamanho + 1)
            usuario32.GetWindowTextW(janela, texto, tamanho + 1)
            return texto.value
        if shutil.which("xdotool"):
            return subprocess.run(["xdotool", "getactivewindow", "getwindowname"],
                                  capture_output=True, text=True, timeout=1.5).stdout.strip()
        if shutil.which("xprop"):
            ativa = subprocess.run(["xprop", "-root", "_NET_ACTIVE_WINDOW"],
                                   capture_output=True, text=True, timeout=1.5).stdout
            identificador = ativa.rsplit(" ", 1)[-1].strip()
            if identificador.startswith("0x"):
                nome = subprocess.run(["xprop", "-id", identificador, "_NET_WM_NAME"],
                                      capture_output=True, text=True, timeout=1.5).stdout
                return nome.split("=", 1)[-1].strip().strip('"')
    except Exception:
        pass
    return ""


class Auxiliar:
    def __init__(self, porta: int = P.PORTA_AUXILIAR):
        self.porta = porta
        self.sessao: dict | None = None
        self.soquete: socket.socket | None = None
        self.trava = threading.Lock()
        self.para_tela: queue.Queue = queue.Queue()       # recados da rede para a janela
        self.ativo = True

    # ------------------------------------------------------------------ rede
    def enviar(self, mensagem: dict):
        with self.trava:
            if self.soquete is None:
                return
            try:
                self.soquete.sendall(json.dumps(mensagem).encode() + b"\n")
            except OSError:
                pass

    def laco_rede(self):
        """Liga para o núcleo e fica na linha; se cair, liga de novo."""
        while self.ativo:
            try:
                soquete = socket.create_connection(("127.0.0.1", self.porta), timeout=5)
                soquete.settimeout(None)
                self.soquete = soquete
                self.enviar({"t": "ola", "usuario": getpass.getuser()})
                for linha in soquete.makefile("rb"):
                    self._tratar(json.loads(linha))
            except (OSError, ValueError):
                pass
            self.soquete = None
            if self.sessao is not None:                   # sem núcleo, sem avaliação visível
                self.sessao = None
                self.para_tela.put(("sessao", None))
            time.sleep(2)

    def _tratar(self, dados: dict):
        if dados.get("t") == "sessao":
            antes, self.sessao = self.sessao, dados.get("sessao")
            if (antes is None) != (self.sessao is None):
                self.para_tela.put(("sessao", self.sessao))
        elif dados.get("t") == "comando" and dados.get("acao") == "captura":
            resposta = {"t": "resposta", "id": dados.get("id"), "ok": False}
            if not self.sessao or not self.sessao.get("permitir_captura", True):
                resposta["erro"] = "captura fora de avaliação não é permitida"
            else:
                try:
                    resposta.update(ok=True, imagem=capturar_tela())
                except Exception as erro:
                    resposta["erro"] = f"falha na captura: {erro}"
            self.enviar(resposta)

    def laco_janela(self):
        """Confere o título da janela em foco contra a lista de palavras."""
        avisadas: dict[str, float] = {}
        while self.ativo:
            time.sleep(2)
            sessao = self.sessao
            if not sessao:
                avisadas.clear()
                continue
            titulo = titulo_em_foco()
            minusculo = titulo.lower()
            for palavra in sessao.get("palavras_janela", []):
                if palavra in minusculo and time.monotonic() - avisadas.get(palavra, -1e9) > 60:
                    avisadas[palavra] = time.monotonic()
                    self.enviar({"t": "janela", "palavra": palavra, "titulo": titulo[:90]})

    # ------------------------------------------------------------------ tela
    def rodar(self):
        threading.Thread(target=self.laco_rede, daemon=True).start()
        threading.Thread(target=self.laco_janela, daemon=True).start()
        try:
            import tkinter
        except ImportError:                               # sem interface gráfica: segue sem janelas
            tkinter = None
        if tkinter is None:
            while True:
                time.sleep(3600)
        Tela(self, tkinter).rodar()


class Tela:
    """Janelas do auxiliar: aviso + identificação e a faixa permanente."""

    def __init__(self, auxiliar: Auxiliar, tkinter):
        self.auxiliar, self.tk = auxiliar, tkinter
        self.raiz = tkinter.Tk()
        self.raiz.withdraw()                              # a janela principal fica escondida
        self.dialogo = None
        self.faixa = None

    def rodar(self):
        self.raiz.after(300, self._conferir_recados)
        self.raiz.mainloop()

    def _conferir_recados(self):
        try:
            while True:
                _, sessao = self.auxiliar.para_tela.get_nowait()
                self._fechar(self.dialogo)
                self._fechar(self.faixa)
                self.dialogo = self.faixa = None
                if sessao:
                    self._abrir_dialogo(sessao)
        except queue.Empty:
            pass
        self.raiz.after(300, self._conferir_recados)

    @staticmethod
    def _fechar(janela):
        try:
            if janela is not None:
                janela.destroy()
        except Exception:
            pass

    def _abrir_dialogo(self, sessao: dict):
        tk = self.tk
        janela = self.dialogo = tk.Toplevel(self.raiz)
        janela.title("Avaliação monitorada — Atalaia")
        janela.attributes("-topmost", True)
        janela.resizable(False, False)
        janela.protocol("WM_DELETE_WINDOW", lambda: None)        # só fecha confirmando
        quadro = tk.Frame(janela, padx=22, pady=18)
        quadro.pack()
        tk.Label(quadro, text="Este computador está sendo monitorado",
                 font=("Helvetica", 14, "bold")).pack(anchor="w")
        tk.Label(quadro, justify="left", wraplength=430, font=("Helvetica", 10), text=(
            f"\nAvaliação: {sessao.get('nome', '')}\n\n"
            "Durante esta avaliação o professor é avisado se forem abertos programas não "
            "autorizados, se houver acesso à internet ou a serviços de IA, se dispositivos forem "
            "conectados ou se o monitoramento for interrompido. A tela pode ser capturada a pedido "
            "do professor.\n\nNão são coletadas senhas, teclas digitadas nem conteúdo de mensagens. "
            "O monitoramento termina quando o professor encerrar a avaliação.\n")).pack(anchor="w")
        campos = {}
        if sessao.get("pedir_matricula", True):
            for rotulo in ("Matrícula", "Nome completo"):
                tk.Label(quadro, text=rotulo, font=("Helvetica", 10, "bold")).pack(anchor="w")
                campos[rotulo] = tk.Entry(quadro, width=44, font=("Helvetica", 11))
                campos[rotulo].pack(anchor="w", pady=(0, 8))
            campos["Matrícula"].focus_set()

        def confirmar(_=None):
            if campos:
                matricula = campos["Matrícula"].get().strip()
                if not matricula:
                    return                                         # matrícula é obrigatória
                self.auxiliar.enviar({"t": "identificacao", "matricula": matricula,
                                      "nome": campos["Nome completo"].get().strip()})
            self._fechar(janela)
            self.dialogo = None
            self._abrir_faixa()

        tk.Button(quadro, text="Estou ciente — iniciar", command=confirmar,
                  font=("Helvetica", 11, "bold"), padx=12, pady=4).pack(anchor="e", pady=(6, 0))
        janela.bind("<Return>", confirmar)

    def _abrir_faixa(self):
        tk = self.tk
        faixa = self.faixa = tk.Toplevel(self.raiz)
        faixa.overrideredirect(True)                               # sem borda nem botão de fechar
        faixa.attributes("-topmost", True)
        tk.Label(faixa, text="●  Avaliação monitorada · Atalaia", fg="#ffffff", bg="#1f2937",
                 font=("Helvetica", 9, "bold"), padx=10, pady=3).pack()
        faixa.update_idletasks()
        faixa.geometry(f"+{faixa.winfo_screenwidth() - faixa.winfo_width() - 12}+6")


def rodar_auxiliar():
    Auxiliar().rodar()
