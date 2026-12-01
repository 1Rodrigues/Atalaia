#!/bin/sh
# Remove o agente do Atalaia por completo (Ubuntu). Rode como root.
#
# O próprio agente desfaz o que a instalação fez: serviços, programa, dados, a política dos
# navegadores (se ficou de uma avaliação interrompida) e o GDM como estava. Com o pacote .deb,
# use "sudo apt remove atalaia-agente", que faz o mesmo.
set -eu
[ "$(id -u)" -eq 0 ] || { echo "rode como root (sudo)" >&2; exit 1; }
if [ -x /opt/atalaia/atalaia-agente ]; then
  exec /opt/atalaia/atalaia-agente desinstalar
fi
echo "O agente não está instalado em /opt/atalaia."
