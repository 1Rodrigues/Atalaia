#!/bin/sh
# Remove o agente do Atalaia por completo, sem deixar resíduos. Rode como root.
set -eu
[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }

# 1) Avisa o agente que é manutenção: assim ele sai sem tentar se reerguer.
[ -d /var/lib/atalaia-agente ] && touch /var/lib/atalaia-agente/manutencao && sleep 3
# 2) Para e remove os serviços.
systemctl disable --now atalaia-vigia atalaia-agente 2>/dev/null || true
rm -f /etc/systemd/system/atalaia-agente.service /etc/systemd/system/atalaia-vigia.service
systemctl daemon-reload
# 3) Encerra o auxiliar de quem estiver logado e remove o atalho de início.
rm -f /etc/xdg/autostart/atalaia-auxiliar.desktop
pkill -f "atalaia-agente auxiliar" 2>/dev/null || true
# 4) Apaga programa e dados.
rm -rf /opt/atalaia/atalaia-agente /var/lib/atalaia-agente
rmdir /opt/atalaia 2>/dev/null || true
echo "Agente removido. Nenhuma configuração do sistema foi alterada."
