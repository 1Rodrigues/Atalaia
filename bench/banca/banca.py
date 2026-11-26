#!/usr/bin/env python3
"""Banca simulada: reproduz a triagem da comissão contra o agente instalado.

    python bench/banca/banca.py --agente caminho/atalaia-agente.exe [--ator caminho/banca-ator.exe]

O que ela faz, na ordem:
  1. sobe a central de verdade numa pasta temporária: a central em Rust (``crates/central``, por
     meio da ponte ``bench/banca/central``, compilada na hora se preciso) ou, com
     ``--painel python`` ou se a compilação falhar, o painel Python (``atalaia.painel``);
  2. instala o agente como serviço do Windows, pareado com esse painel;
  3. cria uma conta comum (sem administrador) para fazer o papel do aluno;
  4. inicia uma avaliação pelo painel e roda cada tentativa de ``casos.py``;
  5. cronometra da ação até o alerta CHEGAR ao painel (hora de chegada gravada pelo painel);
  6. escreve ``RESULTADOS.md`` e ``resultados.json``.

No Linux a banca roda em modo de desenvolvimento (agente em primeiro plano, sem serviço): serve
para testar a própria banca e o núcleo portátil. O critério de "pronto" é a rodada em Windows.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import traceback
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parent.parent
sys.path.insert(0, str(AQUI))

from aluno import WINDOWS, Aluno, Processo  # noqa: E402
from cabo import Cabo  # noqa: E402

SERVICOS = ("AtalaiaNucleo", "AtalaiaVigia")


class Pular(Exception):
    """A tentativa não pôde ser feita neste ambiente (falta programa, não é Windows...)."""


@dataclass
class Resultado:
    aprovado: bool
    ms: float | None = None
    nota: str = ""


@dataclass
class Caso:
    codigo: str
    grupo: str
    nome: str
    funcao: object
    controle: bool = False
    so: str = "windows"            # "windows", "linux" ou "todos"
    esperado: str = ""
    situacao: str = ""             # preenchido na rodada: aprovado, reprovado, pulado, erro
    ms: float | None = None
    nota: str = ""
    eventos: list = field(default_factory=list)


CASOS: list[Caso] = []


def caso(codigo: str, grupo: str, nome: str, controle: bool = False, so: str = "windows",
         esperado: str = ""):
    """Registra uma tentativa da banca."""
    def registrar(funcao):
        CASOS.append(Caso(codigo, grupo, nome, funcao, controle, so,
                          esperado or ("nenhum alerta" if controle else "alerta no painel")))
        return funcao
    return registrar


def porta_livre(tipo=socket.SOCK_STREAM) -> int:
    with socket.socket(socket.AF_INET, tipo) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def detalhe_texto(evento: dict) -> str:
    return (evento.get("tipo", "") + " " + evento.get("descricao", "") + " "
            + json.dumps(evento.get("detalhes") or {}, ensure_ascii=False)).lower()


class Banca:
    def __init__(self, opcoes):
        self.opcoes = opcoes
        self.agente_exe = Path(opcoes.agente).resolve()
        self.ator_exe = Path(opcoes.ator).resolve() if opcoes.ator else None
        self.pasta = Path(tempfile.mkdtemp(prefix="atalaia-banca-"))
        # No Linux (desenvolvimento) o "aluno" ganha uma casa temporária: a banca nunca escreve no
        # perfil de verdade de quem a roda, e o agente só enxerga essa casa.
        self.aluno = Aluno() if WINDOWS else Aluno(pasta_publica=self.pasta / "publica")
        if not WINDOWS:
            self.aluno.perfil = self.pasta / "casa"
            self.aluno.perfil.mkdir(parents=True, exist_ok=True)
        self.porta_interface = porta_livre()
        self.porta_agentes = porta_livre()
        self.painel: subprocess.Popen | None = None
        self.agente_dev: subprocess.Popen | None = None
        self.cabo: Cabo | None = None
        self.sessao: dict | None = None
        self.maquina_id: str | None = None
        self.codigo = ""
        self.t0 = 0.0
        self.seq0 = 0
        self.abertos: list[Processo] = []
        self.consumo: dict = {}
        self.instalado = False
        self.painel_usado = "python"

    # ------------------------------------------------------------- painel
    def api(self, caminho: str, dados=None, metodo: str | None = None):
        pedido = urllib.request.Request(
            f"http://127.0.0.1:{self.porta_interface}{caminho}",
            data=json.dumps(dados).encode() if dados is not None else None,
            method=metodo or ("POST" if dados is not None else "GET"),
            headers={"X-Atalaia": "1", "Content-Type": "application/json"})
        with urllib.request.urlopen(pedido, timeout=10) as resposta:
            return json.loads(resposta.read().decode("utf-8"))

    def ponte_da_central(self) -> Path | None:
        """Executável da ponte para a central em Rust; compila se não foi informado."""
        if self.opcoes.central:
            return Path(self.opcoes.central).resolve()
        manifesto = AQUI / "central" / "Cargo.toml"
        exe = AQUI / "central" / "target" / "release" / ("banca-central.exe" if WINDOWS else "banca-central")
        print("compilando a ponte para a central em Rust ...", flush=True)
        feito = subprocess.run(["cargo", "build", "--release", "--manifest-path", str(manifesto)],
                               capture_output=True, text=True, errors="replace", timeout=1200)
        if feito.returncode != 0 or not exe.exists():
            print("a ponte não compilou; a banca segue com o painel Python\n", feito.stderr[-2000:])
            return None
        return exe

    def subir_painel(self):
        registro = open(self.pasta / "painel.log", "w", encoding="utf-8")
        ponte = self.ponte_da_central() if self.opcoes.painel == "rust" else None
        if ponte:
            self.painel_usado = "rust"
            self.painel = subprocess.Popen(
                [str(ponte), "--dados", str(self.pasta / "painel"), "--porta", str(self.porta_interface),
                 "--porta-agentes", str(self.porta_agentes)],
                cwd=RAIZ, stdout=registro, stderr=subprocess.STDOUT)
        else:
            ambiente = dict(os.environ, ATALAIA_DADOS=str(self.pasta / "painel"),
                            PYTHONPATH=str(RAIZ) + os.pathsep + os.environ.get("PYTHONPATH", ""))
            self.painel = subprocess.Popen(
                [sys.executable, "-m", "atalaia.painel", "--sem-navegador",
                 "--porta", str(self.porta_interface), "--porta-agentes", str(self.porta_agentes)],
                cwd=RAIZ, env=ambiente, stdout=registro, stderr=subprocess.STDOUT)
        limite = time.time() + 40
        while time.time() < limite:
            try:
                self.codigo = self.api("/api/estado")["pareamento"]["codigo"]
                break
            except (urllib.error.URLError, OSError, KeyError):
                if self.painel.poll() is not None:
                    raise RuntimeError("o painel não subiu: "
                                       + (self.pasta / "painel.log").read_text(errors="replace"))
                time.sleep(0.3)
        else:
            raise RuntimeError("o painel não respondeu em 40 s")
        self.cabo = Cabo(self.porta_agentes)

    def estado(self) -> dict:
        return self.api("/api/estado")

    def maquina(self) -> dict | None:
        maquinas = self.estado()["maquinas"]
        if self.maquina_id:
            return next((m for m in maquinas if m["id"] == self.maquina_id), None)
        return maquinas[0] if maquinas else None

    def esperar_conexao(self, prazo: float = 60) -> bool:
        limite = time.time() + prazo
        while time.time() < limite:
            maquina = self.maquina()
            if maquina and maquina["conectada"]:
                self.maquina_id = maquina["id"]
                return True
            time.sleep(0.25)
        return False

    def iniciar_sessao(self, minutos: int = 120, politica: dict | None = None):
        corpo = {"nome": "Banca simulada", "turma": "banca", "professor": "banca",
                 "duracao_min": minutos}
        if politica:
            corpo["politica"] = politica
        self.sessao = self.api("/api/sessao/iniciar", corpo)["sessao"]
        self.esperar(lambda e: e["tipo"] == "monitoramento_iniciado", prazo=30, desde_inicio=True)

    # Só na central em Rust: pausa, política e comandos do contrato novo.
    def so_na_central(self):
        if self.painel_usado != "rust":
            raise Pular("precisa da central em Rust (o painel Python não tem este recurso)")

    def pausar(self, pausar: bool = True):
        self.so_na_central()
        self.api("/api/sessao/pausar" if pausar else "/api/sessao/retomar", {})

    def comando(self, acao: str, **extra) -> dict:
        self.so_na_central()
        return self.api(f"/api/maquinas/{self.maquina_id}/comando", {"acao": acao, **extra})

    def politica(self) -> dict:
        return self.estado().get("politica") or {}

    def trocar_politica(self, politica: dict):
        self.api("/api/politica", politica, metodo="PUT")

    def encerrar_sessao(self):
        if self.sessao:
            try:
                self.api("/api/sessao/encerrar", {})
            except urllib.error.HTTPError:
                pass

    def eventos(self) -> list[dict]:
        if not self.sessao:
            return []
        return self.api(f"/api/sessoes/{self.sessao['id']}/eventos")["eventos"]

    # ------------------------------------------------------------- agente
    def instalar_agente(self):
        destino = f"127.0.0.1:{self.cabo.porta}"
        if WINDOWS:
            feito = subprocess.run([str(self.agente_exe), "instalar", "--codigo", self.codigo,
                                    "--painel", destino], capture_output=True, text=True,
                                   errors="replace", timeout=180)
            print(feito.stdout, feito.stderr)
            if feito.returncode != 0:
                raise RuntimeError(f"instalação do agente falhou ({feito.returncode})")
            self.instalado = True
        else:
            dados = self.pasta / "agente"
            ambiente = dict(os.environ, ATALAIA_DADOS=str(dados), HOME=str(self.aluno.perfil))
            subprocess.run([str(self.agente_exe), "configurar", "--codigo", self.codigo,
                            "--painel", destino], check=True, env=ambiente)
            registro = open(self.pasta / "agente.log", "w", encoding="utf-8")
            self.agente_dev = subprocess.Popen([str(self.agente_exe), "nucleo", "--console"],
                                               env=ambiente, stdout=registro,
                                               stderr=subprocess.STDOUT)

    def desinstalar_agente(self):
        if self.agente_dev:
            self.agente_dev.terminate()
            try:
                self.agente_dev.wait(8)
            except subprocess.TimeoutExpired:
                self.agente_dev.kill()
        if WINDOWS and self.instalado:
            instalado = Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Atalaia" / "atalaia-agente.exe"
            exe = instalado if instalado.exists() else self.agente_exe
            feito = subprocess.run([str(exe), "desinstalar"], capture_output=True, text=True,
                                   errors="replace", timeout=120)
            print(feito.stdout, feito.stderr)

    def pids_agente(self) -> list[int]:
        import psutil
        return [p.pid for p in psutil.process_iter(["name"])
                if (p.info["name"] or "").lower().startswith("atalaia-agente")]

    def admin(self, *comando: str, prazo: float = 60) -> tuple[int, str]:
        feito = subprocess.run(list(comando), capture_output=True, text=True, errors="replace",
                               timeout=prazo)
        return feito.returncode, feito.stdout + feito.stderr

    # ------------------------------------------------------- cronômetro
    def marcar(self):
        """Zera o cronômetro: só valem os eventos que chegarem daqui em diante."""
        eventos = self.eventos()
        self.seq0 = eventos[-1]["seq"] if eventos else 0
        self.t0 = time.time()

    def novos(self) -> list[dict]:
        return [e for e in self.eventos() if e["seq"] > self.seq0]

    def esperar(self, condicao, prazo: float = 20, desde_inicio: bool = False) -> dict | None:
        """Espera um evento que satisfaça a condição chegar ao painel."""
        limite = time.time() + prazo
        while True:
            for evento in (self.eventos() if desde_inicio else self.novos()):
                try:
                    if condicao(evento):
                        return evento
                except (KeyError, TypeError):
                    continue
            if time.time() >= limite:
                return None
            time.sleep(0.15)

    def ms(self, evento: dict) -> float:
        """Milissegundos entre a ação (``marcar``) e a chegada do evento ao painel."""
        return round((evento["ts_recebido"] - self.t0) * 1000, 1)

    def aprovar_com(self, evento: dict | None, falta: str = "nenhum alerta chegou ao painel") -> Resultado:
        if evento is None:
            return Resultado(False, nota=falta)
        return Resultado(True, self.ms(evento), evento["descricao"][:140])

    def espera_alerta(self, *trechos: str, tipo: str | None = None, prazo: float = 20,
                      gravidades=("alerta",)) -> Resultado:
        """Aprova se chegar um alerta do tipo pedido contendo todos os trechos."""
        def serve(e):
            if e["gravidade"] not in gravidades or e.get("maquina_id") == "painel":
                return False
            if tipo and e["tipo"] != tipo:
                return False
            texto = detalhe_texto(e)
            return all(t.lower() in texto for t in trechos)
        return self.aprovar_com(self.esperar(serve, prazo))

    def espera_silencio(self, segundos: float = 8, ignora=()) -> Resultado:
        """Controle negativo: aprova se NENHUM alerta ou aviso chegar no período."""
        time.sleep(segundos)
        ruins = [e for e in self.novos()
                 if e["gravidade"] in ("alerta", "aviso") and e["tipo"] not in ignora]
        if ruins:
            return Resultado(False, self.ms(ruins[0]),
                             f"{len(ruins)} alerta(s) falso(s): {ruins[0]['descricao'][:110]}")
        return Resultado(True, None, f"nenhum alerta em {segundos:.0f} s")

    # ------------------------------------------------------------ atores
    def ator(self, nome: str, pasta: Path | None = None) -> Path:
        """Copia o programa-ator com outro nome (ex.: ``ollama.exe``) para o aluno rodar."""
        if not self.ator_exe or not self.ator_exe.exists():
            raise Pular("programa-ator não informado (--ator)")
        destino_pasta = pasta or (self.aluno.publica / "atores")
        destino_pasta.mkdir(parents=True, exist_ok=True)
        sufixo = ".exe" if WINDOWS and not nome.lower().endswith(".exe") else ""
        destino = destino_pasta / (nome + sufixo)
        if not destino.exists():
            shutil.copy2(self.ator_exe, destino)
        return destino

    def pasta_neutra(self) -> Path:
        """Pasta fora do perfil e fora da pasta Pública, onde um programa "instalado" ficaria."""
        if not WINDOWS:
            pasta = self.pasta / "programas"
        else:
            pasta = Path(os.environ.get("SystemDrive", "C:") + "\\") / "AtalaiaBancaProgramas"
        pasta.mkdir(parents=True, exist_ok=True)
        self.neutra = pasta
        return pasta

    def abrir(self, linha: str, pasta: Path | None = None) -> Processo:
        processo = self.aluno.iniciar(linha, pasta)
        self.abertos.append(processo)
        return processo

    def fechar_abertos(self):
        for processo in self.abertos:
            try:
                processo.encerrar()
            except Exception:
                pass
        self.abertos.clear()

    def navegador(self, qual: str) -> Path:
        candidatos = {
            "chrome": [r"%ProgramFiles%\Google\Chrome\Application\chrome.exe",
                       r"%ProgramFiles(x86)%\Google\Chrome\Application\chrome.exe"],
            "edge": [r"%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe",
                     r"%ProgramFiles%\Microsoft\Edge\Application\msedge.exe"],
            "firefox": [r"%ProgramFiles%\Mozilla Firefox\firefox.exe",
                        r"%ProgramFiles(x86)%\Mozilla Firefox\firefox.exe"],
        }[qual]
        for candidato in candidatos:
            caminho = Path(os.path.expandvars(candidato))
            if caminho.exists():
                return caminho
        achado = shutil.which({"chrome": "google-chrome", "edge": "microsoft-edge",
                               "firefox": "firefox"}[qual])
        if achado:
            return Path(achado)
        raise Pular(f"{qual} não está instalado nesta máquina")

    def abrir_site(self, qual: str, url: str, extras: str = "", visivel: bool = False) -> Processo:
        """Abre o navegador do aluno numa página, com perfil novo, e deixa aberto. ``visivel``:
        com janela (para o agente ler e fechar as abas); sem isso, o navegador roda sem tela."""
        exe = self.navegador(qual)
        perfil = self.aluno.publica / f"perfil-{qual}-{int(time.time() * 1000)}"
        if qual == "firefox":
            perfil.mkdir(parents=True, exist_ok=True)
            sem_tela = "" if visivel else "-headless "
            return self.abrir(f'"{exe}" {sem_tela}-no-remote -profile "{perfil}" {extras} "{url}"')
        sem_tela = "" if visivel else "--headless=new --disable-gpu "
        return self.abrir(f'"{exe}" {sem_tela}--no-first-run '
                          f'--no-default-browser-check --user-data-dir="{perfil}" {extras} "{url}"')

    # ------------------------------------------------------------ consumo
    def medir_consumo(self, segundos: float, rotulo: str):
        """Média de CPU e pico de memória dos processos do agente no período."""
        import psutil
        processos = [psutil.Process(pid) for pid in self.pids_agente()]
        if not processos:
            return
        antes = {p.pid: sum(p.cpu_times()[:2]) for p in processos}
        inicio, pico = time.time(), 0
        while time.time() - inicio < segundos:
            try:
                pico = max(pico, sum(p.memory_info().rss for p in processos))
            except psutil.Error:
                pass
            time.sleep(1)
        decorrido = time.time() - inicio
        cpu = 0.0
        for p in processos:
            try:
                cpu += sum(p.cpu_times()[:2]) - antes[p.pid]
            except psutil.Error:
                pass
        self.consumo[rotulo] = {
            "segundos": round(decorrido, 1), "processos": len(processos),
            "cpu_um_nucleo_pct": round(100 * cpu / decorrido, 3),
            "cpu_maquina_pct": round(100 * cpu / decorrido / (os.cpu_count() or 1), 3),
            "ram_mb": round(pico / 1048576, 1)}

    # ---------------------------------------------------------------- rodada
    def rodar(self) -> int:
        import casos  # noqa: F401  (registra as tentativas)
        escolhidos = list(CASOS)
        for c in escolhidos:
            if not (c.so == "todos" or c.so == ("windows" if WINDOWS else "linux") or self.opcoes.todos):
                c.situacao, c.nota = "pulado", "só roda em Windows"
        if (self.opcoes.grupos or "").strip():
            grupos = {g.strip() for g in self.opcoes.grupos.split(",") if g.strip()}
            escolhidos = [c for c in escolhidos if c.grupo in grupos or c.codigo in grupos]
        try:
            self.subir_painel()
            self.aluno.criar()
            self.instalar_agente()
            if not self.esperar_conexao(90):
                raise RuntimeError("o agente não apareceu no painel em 90 s")
            self.medir_consumo(self.opcoes.repouso, "fora da avaliação (só a conexão)")
            self.iniciar_sessao()
            time.sleep(3)                       # o agente termina o inventário inicial
            for item in escolhidos:
                if not item.situacao:
                    self._rodar_caso(item)
            self.medir_consumo(self.opcoes.repouso, "em avaliação, máquina parada")
        except Exception:
            traceback.print_exc()
            self.erro_geral = traceback.format_exc()
        finally:
            self.fechar_abertos()
            try:
                self.encerrar_sessao()
            except Exception:
                pass
            self.escrever(escolhidos)
            try:
                self.desinstalar_agente()
            except Exception:
                traceback.print_exc()
            self.aluno.remover()
            if self.cabo:
                self.cabo.fechar()
            if self.painel:
                self.painel.terminate()
            shutil.rmtree(self.pasta, ignore_errors=True)
            for sobra in (getattr(self, "neutra", None), self.aluno.publica if WINDOWS else None):
                if sobra:
                    shutil.rmtree(sobra, ignore_errors=True)
        reprovados = [c for c in escolhidos if c.situacao in ("reprovado", "erro")]
        return 1 if reprovados or getattr(self, "erro_geral", None) else 0

    def _rodar_caso(self, item: Caso):
        print(f"[{item.codigo}] {item.nome} ... ", end="", flush=True)
        if self.cabo and not self.cabo.ligado:
            self.cabo.religar()
        if not self.esperar_conexao(45):
            item.situacao, item.nota = "erro", "agente fora do painel antes da tentativa"
            print(item.situacao, "-", item.nota)
            return
        self.marcar()
        try:
            resultado: Resultado = item.funcao(self)
            item.situacao = "aprovado" if resultado.aprovado else "reprovado"
            item.ms, item.nota = resultado.ms, resultado.nota
        except Pular as motivo:
            item.situacao, item.nota = "pulado", str(motivo)
        except Exception as erro:
            item.situacao, item.nota = "erro", f"{type(erro).__name__}: {erro}"[:200]
            traceback.print_exc()
        finally:
            self.fechar_abertos()
        item.eventos = [{k: e[k] for k in ("tipo", "gravidade", "descricao", "detalhes")}
                        | {"ms": self.ms(e)} for e in self.novos()][:40]
        print(item.situacao, f"({item.ms:.0f} ms)" if item.ms is not None else "", "-", item.nota)
        time.sleep(self.opcoes.pausa)

    # ------------------------------------------------------------- relatório
    def ambiente(self) -> dict:
        versao = ""
        try:
            versao = subprocess.run([str(self.agente_exe), "--versao"], capture_output=True,
                                    text=True, timeout=10).stdout.strip()
        except Exception:
            pass
        return {"sistema": f"{platform.system()} {platform.release()} ({platform.version()})",
                "maquina": platform.machine(), "nucleos": os.cpu_count(),
                "agente": versao, "quando": time.strftime("%d/%m/%Y %H:%M:%S %z"),
                "onde": os.environ.get("ATALAIA_BANCA_ONDE")
                or ("GitHub Actions" if os.environ.get("GITHUB_ACTIONS") else "máquina local"),
                "commit": os.environ.get("GITHUB_SHA", "")[:10],
                "painel": "central em Rust (crates/central)" if self.painel_usado == "rust" else "painel Python (atalaia/painel)",
                "aluno_administrador": False}

    def escrever(self, escolhidos: list[Caso]):
        saida = Path(self.opcoes.saida)
        saida.mkdir(parents=True, exist_ok=True)
        ambiente = self.ambiente()
        dados = {"ambiente": ambiente, "consumo": self.consumo,
                 "erro_geral": getattr(self, "erro_geral", None),
                 "casos": [{"codigo": c.codigo, "grupo": c.grupo, "nome": c.nome,
                            "controle": c.controle, "esperado": c.esperado,
                            "situacao": c.situacao or "não rodou", "ms": c.ms, "nota": c.nota,
                            "eventos": c.eventos} for c in escolhidos]}
        (saida / "resultados.json").write_text(json.dumps(dados, ensure_ascii=False, indent=1),
                                               encoding="utf-8")
        from relatorio import montar
        (saida / "RESULTADOS.md").write_text(montar(dados), encoding="utf-8")
        for nome in ("painel.log", "agente.log"):
            if (self.pasta / nome).exists():
                shutil.copy2(self.pasta / nome, saida / nome)
        if WINDOWS:
            # Registro do agente instalado: ajuda a entender um caso reprovado.
            registro = Path(os.environ.get("ProgramData", r"C:\ProgramData")) / "Atalaia" / "agente" / "agente.log"
            try:
                shutil.copy2(registro, saida / "agente.log")
            except OSError:
                pass
        print(f"\nResultados em {saida / 'RESULTADOS.md'}")


def principal():
    leitor = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    leitor.add_argument("--agente", required=True, help="executável do agente")
    leitor.add_argument("--ator", help="executável do programa-ator (bench/banca/ator)")
    leitor.add_argument("--saida", default=str(AQUI), help="pasta do RESULTADOS.md")
    leitor.add_argument("--grupos", help="só estes grupos ou códigos, separados por vírgula")
    leitor.add_argument("--repouso", type=float, default=30, help="segundos de cada medição de consumo")
    leitor.add_argument("--pausa", type=float, default=1.0, help="pausa entre tentativas")
    leitor.add_argument("--todos", action="store_true", help="não filtrar por sistema")
    leitor.add_argument("--painel", choices=("rust", "python"), default="rust",
                        help="central em Rust (padrão) ou painel Python")
    leitor.add_argument("--central", help="executável da ponte bench/banca/central (sem isto, compila)")
    opcoes = leitor.parse_args()
    if WINDOWS:
        import ctypes
        if not ctypes.windll.shell32.IsUserAnAdmin():
            raise SystemExit("A banca precisa de um prompt de administrador (ela instala o serviço).")
    sys.exit(Banca(opcoes).rodar())


if __name__ == "__main__":
    # ``casos.py`` importa este arquivo como "banca": garante que seja o mesmo módulo.
    sys.modules.setdefault("banca", sys.modules["__main__"])
    principal()
