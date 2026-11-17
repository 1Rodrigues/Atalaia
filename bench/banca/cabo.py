"""O "cabo de rede" da banca: um repetidor TCP entre o agente e o painel.

O agente é instalado apontando para a porta do repetidor. Enquanto o cabo está ligado, os bytes
passam nos dois sentidos. "Puxar o cabo" faz o repetidor engolir tudo em silêncio, sem fechar
nenhuma conexão — exatamente o que os dois lados enxergam quando o cabo de verdade sai da placa.
"Religar" derruba as conexões antigas (como a rede faz depois de uma queda longa) e volta a aceitar.
"""

from __future__ import annotations

import socket
import threading


class Cabo:
    def __init__(self, porta_painel: int, host_painel: str = "127.0.0.1"):
        self.destino = (host_painel, porta_painel)
        self.ligado = True
        self._pares: list[tuple[socket.socket, socket.socket]] = []
        self._trava = threading.Lock()
        self._escuta = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
        self._escuta.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
        self._escuta.bind(("127.0.0.1", 0))
        self._escuta.listen(16)
        self.porta = self._escuta.getsockname()[1]
        self.conexoes = 0                      # quantas vezes o agente conectou
        threading.Thread(target=self._aceitar, daemon=True).start()

    def _aceitar(self):
        while True:
            try:
                cliente, _ = self._escuta.accept()
            except OSError:
                return
            if not self.ligado:
                # Cabo fora: quem tenta conectar fica sem resposta (a conexão nunca completa
                # do ponto de vista do protocolo: nada é lido nem escrito).
                with self._trava:
                    self._pares.append((cliente, cliente))
                continue
            try:
                servidor = socket.create_connection(self.destino, timeout=5)
            except OSError:
                cliente.close()
                continue
            for s in (cliente, servidor):
                s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                s.settimeout(None)
            self.conexoes += 1
            with self._trava:
                self._pares.append((cliente, servidor))
            threading.Thread(target=self._repassar, args=(cliente, servidor), daemon=True).start()
            threading.Thread(target=self._repassar, args=(servidor, cliente), daemon=True).start()

    def _repassar(self, origem: socket.socket, destino: socket.socket):
        try:
            while True:
                dados = origem.recv(65536)
                if not dados:
                    break
                if self.ligado:
                    destino.sendall(dados)
                # desligado: os bytes somem, como num cabo solto
        except OSError:
            pass
        if self.ligado:                        # fim normal: fecha o outro lado também
            for s in (origem, destino):
                try:
                    s.close()
                except OSError:
                    pass

    def puxar(self):
        self.ligado = False

    def religar(self):
        with self._trava:
            pares, self._pares = self._pares, []
        for a, b in pares:
            for s in (a, b):
                try:
                    s.close()
                except OSError:
                    pass
        self.ligado = True

    def fechar(self):
        self._escuta.close()
        self.religar()
