"""Simulador de laboratório: várias máquinas de mentira falando com o painel.

Para que serve: desenvolver e demonstrar o PAINEL num computador só, e
medir como ele se comporta com a sala cheia (ex.: 40 máquinas). Cada
máquina simulada usa o mesmo protocolo dos agentes reais (TLS com
certificado conferido, pareamento, sinais, eventos com confirmação).

NÃO substitui o agente: as ocorrências aqui são inventadas a partir de um
roteiro. Os nomes das máquinas começam com "SIM-" para ficar evidente.

Uso:
    python ferramentas/simulador.py --codigo ATL1-... --maquinas 24
    python ferramentas/simulador.py --codigo ATL1-... --maquinas 40 --ritmo 3
"""

from __future__ import annotations

import argparse
import asyncio
import base64
import hashlib
import io
import json
import random
import sys
import time
from pathlib import Path

import aiohttp

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from atalaia.comum import pareamento, protocolo as P  # noqa: E402

NOMES = ["Ana Beatriz Lima", "Bruno Carvalho", "Camila Duarte", "Daniel Fernandes", "Eduarda Gomes",
         "Felipe Holanda", "Gabriela Inácio", "Henrique Jales", "Isabela Lopes", "João Medeiros",
         "Karla Nogueira", "Lucas Oliveira", "Mariana Pinheiro", "Natan Queiroz", "Olívia Rêgo",
         "Pedro Sales", "Quésia Tavares", "Rafael Uchoa", "Sofia Viana", "Tiago Xavier"]

# (peso, tipo, gravidade, descrição)
ROTEIRO = [
    (5, "dominio_bloqueado", P.ALERTA, "Tentou acessar serviço de IA: chatgpt.com pelo programa firefox"),
    (3, "dominio_bloqueado", P.ALERTA, "Tentou acessar serviço de IA: gemini.google.com pelo programa chrome"),
    (4, "processo_bloqueado", P.ALERTA, "Abriu navegador: firefox"),
    (2, "processo_bloqueado", P.ALERTA, "Abriu aplicativo de mensagem: telegram"),
    (2, "processo_bloqueado", P.ALERTA, "Abriu assistente de IA: ollama"),
    (2, "extensao_ia", P.ALERTA, "Extensão de IA instalada durante a avaliação no VS Code: GitHub Copilot (usuário aluno)"),
    (2, "agente_interrompido", P.ALERTA, "Núcleo do agente foi encerrado à força — reiniciado automaticamente"),
    (2, "armazenamento", P.ALERTA, "Armazenamento removível conectado: E:\\ — E:\\ (FAT32)"),
    (1, "janela_suspeita", P.ALERTA, "Janela em foco com \"chatgpt\" no título: ChatGPT - Mozilla Firefox"),
    (6, "acesso_internet", P.AVISO, "Acesso à internet: stackoverflow.com pelo programa firefox"),
    (3, "usb", P.AVISO, "Dispositivo USB conectado: Samsung Galaxy A15"),
    (2, "interface_nova", P.AVISO, "Nova interface de rede ativa: usb0 (192.168.42.17) — possível celular compartilhando internet, hotspot ou VPN"),
    (6, "processo_fechado", P.INFO, "Fechou firefox"),
]
PROGRAMAS = ["code", "python3", "explorer", "node", "git", "bash", "java", "mysql-workbench"]


def tela_de_mentira(nome: str) -> str:
    """Imagem gerada na hora, com o aviso de que é simulação."""
    from PIL import Image, ImageDraw
    imagem = Image.new("RGB", (1280, 720), (30, 34, 42))
    desenho = ImageDraw.Draw(imagem)
    desenho.rectangle((0, 0, 1280, 28), fill=(52, 58, 70))
    desenho.rectangle((0, 28, 230, 720), fill=(38, 43, 53))
    for linha in range(18):
        largura = 180 + (hash((nome, linha)) % 520)
        desenho.rectangle((260, 60 + linha * 32, 260 + largura, 74 + linha * 32),
                          fill=(86, 156, 214) if linha % 4 == 0 else (120, 128, 142))
    desenho.text((12, 8), f"{nome} - prova.py - editor", fill=(220, 224, 230))
    desenho.text((880, 690), "TELA SIMULADA (ferramentas/simulador.py)", fill=(255, 190, 90))
    saida = io.BytesIO()
    imagem.save(saida, "JPEG", quality=60)
    return base64.b64encode(saida.getvalue()).decode()


async def maquina(indice: int, dados: dict, host: str, ritmo: float, semente: int, quedas: bool = True):
    sorte = random.Random(semente * 1000 + indice)
    nome = f"SIM-LAB-{indice:02d}"
    maquina_id = hashlib.sha256(f"simulador|{nome}".encode()).hexdigest()[:32]
    aluno = NOMES[(indice - 1) % len(NOMES)] + " (simulado)"
    matricula = f"2024109404{indice:04d}"
    comportado = sorte.random() < 0.6                # a maioria da turma não gera alerta
    impressao = aiohttp.Fingerprint(bytes.fromhex(dados["impressao_digital"]))
    while True:
        try:
            async with aiohttp.ClientSession(trust_env=False) as http:
                async with http.ws_connect(f"wss://{host}:{dados['porta']}/agente", ssl=impressao) as ws:
                    desafio = await ws.receive_json()
                    await ws.send_json({
                        "t": "ola", "v": P.VERSAO_PROTOCOLO, "maquina_id": maquina_id, "hostname": nome,
                        "so": sorte.choice(["Windows 11", "Ubuntu 24.04"]), "versao": "simulado",
                        "usuario": f"aluno{indice:02d}",
                        "assinatura": pareamento.assinar(dados["token"], f"{desafio['nonce']}|{maquina_id}")})
                    bemvindo = await ws.receive_json()
                    sessao = bemvindo.get("sessao")
                    identificado = None
                    proximo = time.monotonic() + sorte.uniform(4, 25) * ritmo
                    cair_em = time.monotonic() + sorte.uniform(40, 400) * ritmo if quedas and sorte.random() < 0.2 else None

                    async def ler():
                        nonlocal sessao
                        async for mensagem in ws:
                            if mensagem.type != aiohttp.WSMsgType.TEXT:
                                continue
                            m = json.loads(mensagem.data)
                            if m.get("t") == "sessao":
                                sessao = m.get("sessao") if m.get("estado") == "iniciada" else None
                            elif m.get("t") == "comando":
                                resposta = {"t": "resposta", "id": m["id"], "ok": True}
                                if m["acao"] == "captura":
                                    resposta["imagem"] = await asyncio.to_thread(tela_de_mentira, nome)
                                else:
                                    resposta["processos"] = [{"nome": p, "n": sorte.randint(1, 4)}
                                                             for p in sorted(sorte.sample(PROGRAMAS, 5))]
                                await ws.send_json(resposta)

                    leitor = asyncio.ensure_future(ler())
                    try:
                        while not leitor.done():
                            await ws.send_json({"t": "sinal", "ts": time.time(),
                                                "resumo": {"usuario": f"aluno{indice:02d}", "em_sessao": bool(sessao),
                                                           "auxiliar": True, "farejador": "simulado"}})
                            agora = time.monotonic()
                            if sessao and identificado != sessao["id"]:
                                identificado = sessao["id"]
                                await asyncio.sleep(sorte.uniform(0.2, 3))
                                await ws.send_json({"t": "identificacao", "matricula": matricula, "nome": aluno})
                                proximo = agora + sorte.uniform(6, 40) * ritmo
                            if sessao and agora >= proximo:
                                proximo = agora + sorte.uniform(15, 90) * ritmo
                                opcoes = [r for r in ROTEIRO if not (comportado and r[2] == P.ALERTA)]
                                _, tipo, gravidade, descricao = sorte.choices(opcoes, [r[0] for r in opcoes])[0]
                                evento = P.novo_evento(tipo, gravidade, descricao, {"simulado": True}, sessao["id"])
                                await ws.send_json({"t": "eventos", "lote": [evento]})
                            if sessao and cair_em and agora >= cair_em:
                                break                           # "cabo puxado": some sem se despedir
                            await asyncio.sleep(P.INTERVALO_SINAL)
                    finally:
                        leitor.cancel()
            await asyncio.sleep(sorte.uniform(8, 20) * ritmo)   # tempo fora do ar antes de voltar
        except (aiohttp.ClientError, OSError, asyncio.TimeoutError):
            await asyncio.sleep(3)


async def principal():
    leitor = argparse.ArgumentParser(description="Simula máquinas de laboratório para testar o painel.")
    leitor.add_argument("--codigo", required=True, help="código de pareamento do painel")
    leitor.add_argument("--painel", default="127.0.0.1")
    leitor.add_argument("--maquinas", type=int, default=24)
    leitor.add_argument("--ritmo", type=float, default=1.0, help="menor = mais ocorrências por minuto")
    leitor.add_argument("--semente", type=int, default=7)
    leitor.add_argument("--sem-quedas", action="store_true", help="mantém todas as máquinas conectadas durante ensaios de carga")
    opcoes = leitor.parse_args()
    dados = pareamento.abrir_codigo(opcoes.codigo)
    print(f"Simulando {opcoes.maquinas} máquinas contra {opcoes.painel}:{dados['porta']} (Ctrl+C para parar)")
    await asyncio.gather(*(maquina(i, dados, opcoes.painel, opcoes.ritmo, opcoes.semente, not opcoes.sem_quedas)
                           for i in range(1, opcoes.maquinas + 1)))


if __name__ == "__main__":
    try:
        asyncio.run(principal())
    except KeyboardInterrupt:
        pass
