#!/bin/sh
# Liga este computador (Ubuntu) ao laboratório sem o pacote .deb: com os executáveis numa pasta.
# Rode como root, na pasta onde estão atalaia-agente e atalaia-aluno.
#
#   sudo ./instalar-agente.sh --codigo "ATL1-..." [--painel 10.0.0.5] [--laboratorio LAB3 --pc 12] [--manter-wayland]
#
# Quem instala é o próprio agente (`atalaia-agente instalar`): copia o agente e o app do aluno para
# /opt/atalaia, cria os serviços atalaia-agente e atalaia-vigia (systemd) e liga a sessão X11 no
# GDM. O caminho mais simples é o pacote atalaia-agente_*.deb com o "Instalador do Atalaia".
set -eu
[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }
AQUI="$(cd "$(dirname "$0")" && pwd)"
[ -x "$AQUI/atalaia-agente" ] || { echo "atalaia-agente não está nesta pasta" >&2; exit 1; }
exec "$AQUI/atalaia-agente" instalar "$@"
