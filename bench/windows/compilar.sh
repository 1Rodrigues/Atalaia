#!/bin/sh
# Compila os executáveis do kit para Windows a partir de qualquer sistema com Go.
set -e
cd "$(dirname "$0")"
(cd go && GOOS=windows GOARCH=amd64 CGO_ENABLED=0 go build -trimpath -ldflags "-s -w" -o ../detector-go.exe .)
(cd dorme && GOOS=windows GOARCH=amd64 CGO_ENABLED=0 go build -trimpath -ldflags "-s -w" -o ../dorme.exe .)
echo "ok: detector-go.exe e dorme.exe"
