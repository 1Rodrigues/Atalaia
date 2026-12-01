#!/bin/sh
# Instala o painel do professor (Linux). Rode como root; o painel em si roda como usuário comum.
#
#   sudo ./instalar-painel.sh
#
# Na pasta: o painel em Rust (atalaia, da compilação; ou atalaia-painel). Com o pacote
# atalaia-painel_*.deb não é preciso este script.
#
# Cria: /opt/atalaia/atalaia-painel, um atalho no menu e, se houver ufw ativo, as duas
# regras de entrada (8443/tcp para os agentes e 48555/udp para a descoberta).
set -eu
[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }
AQUI="$(cd "$(dirname "$0")" && pwd)"
PAINEL="$AQUI/atalaia-painel"
[ -f "$PAINEL" ] || PAINEL="$AQUI/atalaia"
[ -f "$PAINEL" ] || { echo "o painel (atalaia ou atalaia-painel) não está nesta pasta" >&2; exit 1; }

install -d -m 755 /opt/atalaia
install -m 755 "$PAINEL" /opt/atalaia/atalaia-painel
cat > /usr/share/applications/atalaia-painel.desktop <<'ATALHO'
[Desktop Entry]
Type=Application
Name=Atalaia - Painel do Professor
Comment=Monitoramento do laboratório durante avaliações
Exec=/opt/atalaia/atalaia-painel
Terminal=false
Categories=Education;
ATALHO
if command -v ufw >/dev/null 2>&1 && ufw status | grep -q "Status: active"; then
  ufw allow 8443/tcp comment "Atalaia painel (agentes)"
  ufw allow 48555/udp comment "Atalaia painel (descoberta)"
fi
echo "Painel instalado. Abra 'Atalaia - Painel do Professor' no menu, ou rode /opt/atalaia/atalaia-painel"
