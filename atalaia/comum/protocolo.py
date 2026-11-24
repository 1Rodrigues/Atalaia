"""Vocabulário compartilhado entre agente e painel.

Pense neste arquivo como o "dicionário" que os dois lados consultam para
falar a mesma língua: nomes das mensagens, níveis de gravidade e os
intervalos de tempo combinados. Se um lado mudasse uma palavra sem o
outro saber, a conversa quebraria — por isso tudo fica num lugar só.
"""

from __future__ import annotations

import time
import uuid

# Versão do protocolo. O painel recusa agentes que falam outra versão,
# do mesmo jeito que uma tomada de três pinos recusa um plugue de dois.
VERSAO_PROTOCOLO = 1

# --- Portas (os "ramais" de cada serviço) -------------------------------
PORTA_AGENTES = 8443      # painel escuta os agentes aqui (TLS, rede local)
PORTA_PAINEL = 8080       # interface do professor (somente 127.0.0.1)
PORTA_DESCOBERTA = 48555  # farol UDP: o painel anuncia onde está
PORTA_AUXILIAR = 48556    # conversa local entre o núcleo e o auxiliar de tela

# --- Tempos (em segundos) -----------------------------------------------
INTERVALO_SINAL = 2.0     # de quanto em quanto tempo o agente diz "estou vivo"
LIMITE_SEM_SINAL = 7.0    # silêncio maior que isso = máquina desconectada
INTERVALO_FAROL = 2.0     # de quanto em quanto tempo o painel se anuncia
TOLERANCIA_FIM = 120.0    # folga aceita na HORA de um evento além do fim da sessão
PRAZO_ENTREGA_POS_FIM = 30 * 60.0   # até quando, após o fim, aceitar a ENTREGA (agente sem rede)

# --- Gravidade de um evento ---------------------------------------------
# info   → anotação de contexto (ex.: "fechou o navegador")
# aviso  → merece atenção (ex.: pendrive conectado)
# alerta → indício direto de burla (ex.: abriu o ChatGPT)
INFO = "info"
AVISO = "aviso"
ALERTA = "alerta"
GRAVIDADES = (INFO, AVISO, ALERTA)
PESO_GRAVIDADE = {INFO: 0, AVISO: 1, ALERTA: 2}

# --- Situação de uma máquina no painel (exatamente as três do edital) ---
NORMAL = "normal"
EM_ALERTA = "alerta"
DESCONECTADA = "desconectada"


def novo_evento(tipo: str, gravidade: str, descricao: str,
                detalhes: dict | None = None, sessao_id: str | None = None,
                quando: float | None = None) -> dict:
    """Monta um evento no formato que trafega e é gravado.

    É como preencher uma ficha de ocorrência: cada ficha recebe um número
    único (``id``) para que, se for entregue duas vezes por causa de uma
    queda de rede, o painel perceba que é a mesma e não duplique.
    """
    if gravidade not in GRAVIDADES:
        raise ValueError(f"gravidade inválida: {gravidade}")
    return {
        "id": uuid.uuid4().hex,          # número único da ficha
        "sessao_id": sessao_id,          # a qual avaliação pertence
        "ts": quando if quando is not None else time.time(),  # quando ocorreu
        "tipo": tipo,                    # código curto, ex.: "processo_bloqueado"
        "gravidade": gravidade,
        "descricao": descricao,          # frase legível para o professor
        "detalhes": detalhes or {},      # dados extras (pid, domínio, etc.)
    }
