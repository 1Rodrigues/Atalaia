#!/bin/sh
# Monta os pacotes .deb do Atalaia para o Ubuntu (22.04 ou mais novo, amd64).
#
#   instalacao/linux/deb/montar-deb.sh VERSAO PASTA_DOS_EXECUTAVEIS PASTA_DE_SAIDA
#
# Na pasta dos executáveis: atalaia-agente, atalaia-aluno, atalaia-instalador e atalaia (o painel).
# Saem dois pacotes:
#   atalaia-agente_VERSAO_amd64.deb  computador do aluno: agente, app do aluno e o instalador
#   atalaia-painel_VERSAO_amd64.deb  computador do professor: o painel
#
# O pacote do agente só põe os arquivos no lugar. Quem liga o agente ao laboratório é o
# "Instalador do Atalaia" (menu), que acha a chave no pendrive, ou:
#   sudo atalaia-agente instalar --codigo ATL1-... --laboratorio LAB3 --pc 12
# Remover o pacote (apt remove) desfaz tudo: serviços, dados, política dos navegadores e GDM.
#
# Usa o dpkg-deb quando existe; sem ele (montando fora do Debian/Ubuntu), monta com ar e tar.
#
# Os pacotes prometem rodar do Ubuntu 22.04 em diante (glibc 2.35). Executável compilado numa
# distribuição mais nova costuma exigir um glibc mais novo (o painel e o app do aluno compilados
# no Arch pedem o 2.43, só pelas funções de matemática) e não abre no Ubuntu: a montagem para.
# ATALAIA_DEB_SO_CONFERIR=1 monta assim mesmo, só para conferir o conteúdo do pacote.
set -eu
VERSAO="$1"; BIN="$2"; SAIDA="$3"
AQUI="$(cd "$(dirname "$0")" && pwd)"
TRABALHO="$(mktemp -d)"
trap 'rm -rf "$TRABALHO"' EXIT
mkdir -p "$SAIDA"

GLIBC_MAXIMO=2.35
glibc_exigido() {   # maior versão do glibc exigida (as marcadas como WEAK são opcionais)
  LC_ALL=C readelf -V "$1" | sed -n '/.gnu.version_r/,$p' | grep 'GLIBC_' | grep -v WEAK \
    | sed 's/.*GLIBC_\([0-9.]*\).*/\1/' | sort -t. -k1,1n -k2,2n | tail -1
}
if command -v readelf >/dev/null 2>&1; then
  for exe in atalaia-agente atalaia-aluno atalaia-instalador atalaia; do
    exigido="$(glibc_exigido "$BIN/$exe")"
    maior="$(printf '%s\n%s\n' "$exigido" "$GLIBC_MAXIMO" | sort -t. -k1,1n -k2,2n | tail -1)"
    if [ -n "$exigido" ] && [ "$maior" != "$GLIBC_MAXIMO" ]; then
      echo "$exe exige o glibc $exigido; o Ubuntu 22.04 tem o $GLIBC_MAXIMO. Monte no Ubuntu 22.04 (integração contínua)." >&2
      [ "${ATALAIA_DEB_SO_CONFERIR:-}" = 1 ] || exit 1
    fi
  done
else
  echo "aviso: sem o readelf, a versão do glibc exigida pelos executáveis não foi conferida" >&2
fi

empacotar() {   # pasta nome
  pasta="$1"; nome="$2"
  find "$pasta" -type d -exec chmod 755 {} +
  if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb --root-owner-group --build "$pasta" "$SAIDA/$nome" >/dev/null
  else
    ( cd "$pasta" && tar --owner=0 --group=0 --numeric-owner -czf "$TRABALHO/control.tar.gz" -C DEBIAN . \
      && tar --owner=0 --group=0 --numeric-owner --exclude=./DEBIAN -czf "$TRABALHO/data.tar.gz" . )
    printf '2.0\n' > "$TRABALHO/debian-binary"
    rm -f "$SAIDA/$nome"
    ( cd "$TRABALHO" && ar rc "$SAIDA/$nome" debian-binary control.tar.gz data.tar.gz )
    rm -f "$TRABALHO/control.tar.gz" "$TRABALHO/data.tar.gz" "$TRABALHO/debian-binary"
  fi
  echo "$SAIDA/$nome"
}

# ---------------------------------------------------------------- computador do aluno
A="$TRABALHO/agente"
install -d "$A/DEBIAN" "$A/opt/atalaia" "$A/usr/bin" "$A/usr/share/applications" "$A/usr/share/doc/atalaia-agente"
install -m 755 "$BIN/atalaia-agente" "$BIN/atalaia-aluno" "$BIN/atalaia-instalador" "$A/opt/atalaia/"
# Página "Este site é bloqueado pelo Atalaia", liberada na política dos navegadores (file:///opt/atalaia/).
install -m 644 "$AQUI/../../../crates/aluno/web/bloqueado.html" "$A/opt/atalaia/"
ln -s /opt/atalaia/atalaia-agente "$A/usr/bin/atalaia-agente"
ln -s /opt/atalaia/atalaia-instalador "$A/usr/bin/atalaia-instalador"
install -m 644 "$AQUI/atalaia-instalador.desktop" "$A/usr/share/applications/"
install -m 644 "$AQUI/LEIA-ME-agente.txt" "$A/usr/share/doc/atalaia-agente/LEIA-ME.txt"
sed "s/@VERSAO@/$VERSAO/" "$AQUI/control-agente" > "$A/DEBIAN/control"
install -m 755 "$AQUI/postinst-agente" "$A/DEBIAN/postinst"
install -m 755 "$AQUI/prerm-agente" "$A/DEBIAN/prerm"
empacotar "$A" "atalaia-agente_${VERSAO}_amd64.deb"

# ---------------------------------------------------------------- computador do professor
P="$TRABALHO/painel"
install -d "$P/DEBIAN" "$P/opt/atalaia" "$P/usr/bin" "$P/usr/share/applications"
install -m 755 "$BIN/atalaia" "$P/opt/atalaia/atalaia-painel"
ln -s /opt/atalaia/atalaia-painel "$P/usr/bin/atalaia-painel"
install -m 644 "$AQUI/atalaia-painel.desktop" "$P/usr/share/applications/"
sed "s/@VERSAO@/$VERSAO/" "$AQUI/control-painel" > "$P/DEBIAN/control"
install -m 755 "$AQUI/postinst-painel" "$P/DEBIAN/postinst"
empacotar "$P" "atalaia-painel_${VERSAO}_amd64.deb"
