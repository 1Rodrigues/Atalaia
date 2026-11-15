#!/bin/sh
# Instala o agente do Atalaia neste computador (Linux com systemd). Rode como root.
#
#   sudo ./instalar-agente.sh --codigo "ATL1-..." [--painel 10.0.0.5]
#
# O que é criado (e nada além disso — o desinstalador remove tudo):
#   /opt/atalaia/atalaia-agente                      o programa
#   /var/lib/atalaia-agente/                         dados (só o root lê)
#   /etc/systemd/system/atalaia-{agente,vigia}.service
#   /etc/xdg/autostart/atalaia-auxiliar.desktop      aviso na tela + matrícula + captura
set -eu

CODIGO=""; PAINEL=""
while [ $# -gt 0 ]; do
  case "$1" in
    --codigo) CODIGO="$2"; shift 2 ;;
    --painel) PAINEL="$2"; shift 2 ;;
    *) echo "opção desconhecida: $1" >&2; exit 2 ;;
  esac
done
[ -n "$CODIGO" ] || { echo "uso: $0 --codigo \"ATL1-...\" [--painel IP]" >&2; exit 2; }
[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }
AQUI="$(cd "$(dirname "$0")" && pwd)"
[ -f "$AQUI/atalaia-agente" ] || { echo "atalaia-agente não está nesta pasta" >&2; exit 1; }

# Se já havia uma instalação, para os serviços antes de trocar o programa.
systemctl stop atalaia-vigia atalaia-agente 2>/dev/null || true
install -d -m 755 /opt/atalaia
install -m 755 "$AQUI/atalaia-agente" /opt/atalaia/atalaia-agente
install -d -m 700 /var/lib/atalaia-agente
rm -f /var/lib/atalaia-agente/manutencao

if [ -n "$PAINEL" ]; then
  /opt/atalaia/atalaia-agente configurar --servico --codigo "$CODIGO" --painel "$PAINEL"
else
  /opt/atalaia/atalaia-agente configurar --servico --codigo "$CODIGO"
fi

for PAPEL in agente:nucleo vigia:vigia; do
  NOME="${PAPEL%%:*}"; COMANDO="${PAPEL##*:}"
  cat > "/etc/systemd/system/atalaia-$NOME.service" <<UNIDADE
[Unit]
Description=Atalaia - agente de monitoramento de avaliacoes ($COMANDO)
After=network.target

[Service]
ExecStart=/opt/atalaia/atalaia-agente $COMANDO
Restart=always
RestartSec=2
User=root

[Install]
WantedBy=multi-user.target
UNIDADE
done

cat > /etc/xdg/autostart/atalaia-auxiliar.desktop <<'ATALHO'
[Desktop Entry]
Type=Application
Name=Atalaia - auxiliar de avaliação
Comment=Avisa na tela quando o computador está sendo monitorado em uma avaliação
Exec=sh -c 'while true; do /opt/atalaia/atalaia-agente auxiliar; sleep 2; done'
NoDisplay=true
X-GNOME-Autostart-enabled=true
ATALHO

systemctl daemon-reload
systemctl enable --now atalaia-agente atalaia-vigia
sleep 2
/opt/atalaia/atalaia-agente estado
echo "Agente instalado. Ele aparece no painel do professor em alguns segundos."
echo "O aviso na tela passa a valer no próximo login dos usuários."
