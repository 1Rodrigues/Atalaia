"""Rodar comandos como o aluno: uma conta comum, sem administrador.

No Windows a banca cria um usuário local (grupo Usuários) e abre os programas dele com
``CreateProcessWithLogonW`` — o mesmo caminho do "Executar como outro usuário". No Linux (modo de
desenvolvimento) o "aluno" é o próprio usuário que chamou a banca.
"""

from __future__ import annotations

import ctypes
import os
import secrets
import string
import subprocess
import sys
import time
from pathlib import Path

WINDOWS = sys.platform.startswith("win")

if WINDOWS:
    from ctypes import wintypes as wt

    class STARTUPINFOW(ctypes.Structure):
        _fields_ = [("cb", wt.DWORD), ("lpReserved", wt.LPWSTR), ("lpDesktop", wt.LPWSTR),
                    ("lpTitle", wt.LPWSTR), ("dwX", wt.DWORD), ("dwY", wt.DWORD),
                    ("dwXSize", wt.DWORD), ("dwYSize", wt.DWORD), ("dwXCountChars", wt.DWORD),
                    ("dwYCountChars", wt.DWORD), ("dwFillAttribute", wt.DWORD),
                    ("dwFlags", wt.DWORD), ("wShowWindow", wt.WORD), ("cbReserved2", wt.WORD),
                    ("lpReserved2", ctypes.c_void_p), ("hStdInput", wt.HANDLE),
                    ("hStdOutput", wt.HANDLE), ("hStdError", wt.HANDLE)]

    class PROCESS_INFORMATION(ctypes.Structure):
        _fields_ = [("hProcess", wt.HANDLE), ("hThread", wt.HANDLE),
                    ("dwProcessId", wt.DWORD), ("dwThreadId", wt.DWORD)]

    _advapi = ctypes.WinDLL("advapi32", use_last_error=True)
    _kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    _advapi.CreateProcessWithLogonW.argtypes = [
        wt.LPCWSTR, wt.LPCWSTR, wt.LPCWSTR, wt.DWORD, wt.LPCWSTR, wt.LPWSTR, wt.DWORD,
        ctypes.c_void_p, wt.LPCWSTR, ctypes.POINTER(STARTUPINFOW),
        ctypes.POINTER(PROCESS_INFORMATION)]
    _advapi.CreateProcessWithLogonW.restype = wt.BOOL
    _kernel.WaitForSingleObject.argtypes = [wt.HANDLE, wt.DWORD]
    _kernel.GetExitCodeProcess.argtypes = [wt.HANDLE, ctypes.POINTER(wt.DWORD)]
    _kernel.TerminateProcess.argtypes = [wt.HANDLE, wt.UINT]
    _kernel.CloseHandle.argtypes = [wt.HANDLE]

LOGON_WITH_PROFILE = 0x1
CREATE_NO_WINDOW = 0x08000000
CREATE_NEW_PROCESS_GROUP = 0x00000200


class Processo:
    """Um programa aberto pelo aluno, para esperar ou encerrar depois."""

    def __init__(self, pid: int, alca=None, popen: subprocess.Popen | None = None):
        self.pid, self._alca, self._popen = pid, alca, popen

    def esperar(self, prazo: float) -> int | None:
        if self._popen is not None:
            try:
                return self._popen.wait(prazo)
            except subprocess.TimeoutExpired:
                return None
        if _kernel.WaitForSingleObject(self._alca, int(prazo * 1000)) != 0:
            return None
        codigo = wt.DWORD()
        _kernel.GetExitCodeProcess(self._alca, ctypes.byref(codigo))
        return codigo.value

    def encerrar(self):
        """Encerra o programa e os filhos dele."""
        if self._popen is not None:
            self._popen.kill()
            return
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(self.pid)],
                       capture_output=True, check=False)
        _kernel.TerminateProcess(self._alca, 1)
        _kernel.CloseHandle(self._alca)


class Aluno:
    """A conta comum usada nas tentativas."""

    def __init__(self, nome: str = "aluno.banca", pasta_publica: Path | None = None):
        self.nome = nome
        self.senha = ""
        self.perfil: Path = Path.home()
        self.publica = pasta_publica or Path(os.environ.get("PUBLIC", "/tmp")) / "atalaia-banca"
        self.publica.mkdir(parents=True, exist_ok=True)
        self._n = 0

    # ------------------------------------------------------------------ conta
    def criar(self):
        if not WINDOWS:
            return
        letras = string.ascii_letters + string.digits
        self.senha = "Bn!" + "".join(secrets.choice(letras) for _ in range(20)) + "9z"
        existe = subprocess.run(["net", "user", self.nome], capture_output=True).returncode == 0
        comando = ["net", "user", self.nome, self.senha] + ([] if existe else ["/add"])
        subprocess.run(comando + ["/y"], capture_output=True, check=True)
        subprocess.run(["icacls", str(self.publica), "/grant", "*S-1-5-32-545:(OI)(CI)M"],
                       capture_output=True, check=False)
        # Primeiro logon cria o perfil; o próprio aluno diz onde ele fica.
        codigo, saida = self.rodar("echo %USERPROFILE%", prazo=120)
        if codigo != 0 or not saida.strip():
            raise RuntimeError(f"não consegui abrir sessão como {self.nome}: {saida!r}")
        self.perfil = Path(saida.strip().splitlines()[-1])
        membros = subprocess.run(["net", "localgroup", "Administradores"], capture_output=True,
                                 text=True, errors="replace").stdout
        membros += subprocess.run(["net", "localgroup", "Administrators"], capture_output=True,
                                  text=True, errors="replace").stdout
        if self.nome.lower() in membros.lower():
            raise RuntimeError("a conta do aluno não pode ser administradora")

    def remover(self):
        if WINDOWS and self.senha:
            subprocess.run(["net", "user", self.nome, "/delete"], capture_output=True, check=False)

    # --------------------------------------------------------------- execução
    def iniciar(self, linha: str, pasta: Path | None = None) -> Processo:
        """Abre um programa como o aluno e devolve na hora (não espera terminar)."""
        if not WINDOWS:
            return Processo(0, popen=_popen_linux(linha, pasta or self.publica))
        inicio = STARTUPINFOW()
        inicio.cb = ctypes.sizeof(inicio)
        info = PROCESS_INFORMATION()
        buffer = ctypes.create_unicode_buffer(linha, max(len(linha) + 1, 1024))
        ok = _advapi.CreateProcessWithLogonW(
            self.nome, ".", self.senha, LOGON_WITH_PROFILE, None, buffer,
            CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP, None, str(pasta or self.publica),
            ctypes.byref(inicio), ctypes.byref(info))
        if not ok:
            raise ctypes.WinError(ctypes.get_last_error())
        _kernel.CloseHandle(info.hThread)
        return Processo(info.dwProcessId, info.hProcess)

    def rodar(self, linha: str, prazo: float = 60, pasta: Path | None = None) -> tuple[int | None, str]:
        """Roda uma linha do ``cmd`` como o aluno; devolve (código de saída, texto)."""
        if not WINDOWS:
            feito = subprocess.run(linha, shell=True, capture_output=True, text=True,
                                   timeout=prazo, cwd=pasta or self.publica)
            return feito.returncode, feito.stdout + feito.stderr
        self._n += 1
        saida = self.publica / f"saida-{os.getpid()}-{self._n}.txt"
        processo = self.iniciar(f'cmd.exe /d /s /c "{linha} > "{saida}" 2>&1"', pasta)
        codigo = processo.esperar(prazo)
        if codigo is None:
            processo.encerrar()
        time.sleep(0.05)
        try:
            texto = saida.read_bytes().decode("mbcs", errors="replace")
            saida.unlink()
        except OSError:
            texto = ""
        return codigo, texto

    def powershell(self, script: str, prazo: float = 60) -> tuple[int | None, str]:
        """Roda um trecho de PowerShell como o aluno."""
        if not WINDOWS:
            raise RuntimeError("PowerShell só no Windows")
        self._n += 1
        arquivo = self.publica / f"passo-{os.getpid()}-{self._n}.ps1"
        arquivo.write_text(script, encoding="utf-8-sig")
        try:
            return self.rodar(f'powershell -NoProfile -ExecutionPolicy Bypass -File "{arquivo}"', prazo)
        finally:
            try:
                arquivo.unlink()
            except OSError:
                pass


def _popen_linux(linha: str, pasta: Path) -> subprocess.Popen:
    return subprocess.Popen(linha, shell=True, cwd=pasta, stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL, start_new_session=True)
