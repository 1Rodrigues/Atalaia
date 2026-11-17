#!/bin/sh
# Remove o painel do professor. Os registros das avaliações ficam em
# ~/.local/share/atalaia-painel do professor; use --apagar-dados para removê-los também.
set -eu
[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }
rm -f /opt/atalaia/atalaia-painel /usr/share/applications/atalaia-painel.desktop
rmdir /opt/atalaia 2>/dev/null || true
if command -v ufw >/dev/null 2>&1; then
  ufw delete allow 8443/tcp 2>/dev/null || true
  ufw delete allow 48555/udp 2>/dev/null || true
fi
if [ "${1:-}" = "--apagar-dados" ] && [ -n "${SUDO_USER:-}" ]; then
  rm -rf "$(getent passwd "$SUDO_USER" | cut -d: -f6)/.local/share/atalaia-painel"
  echo "Registros das avaliações apagados."
fi
echo "Painel removido."
