#!/bin/sh
# Fila da noite: espera a sequência anterior terminar e roda o resto, um de cada vez.
cd "$(dirname "$0")/../.."
while pgrep -f "for ag in rust python" >/dev/null || pgrep -f "bench/burlas/(rodar|ataques).py" >/dev/null; do sleep 10; done
L=bench/burlas/logs
.venv/bin/python bench/burlas/ataques.py --agente rust > $L/ataques-rust.log 2>&1
for ag in rust2 python2; do
  .venv/bin/python bench/burlas/rodar.py --agente $ag > $L/bateria-$ag.log 2>&1
  .venv/bin/python bench/burlas/ataques.py --agente $ag > $L/ataques-$ag.log 2>&1
done
.venv/bin/python bench/burlas/longo.py --minutos 20 --agentes rust2,python2 > $L/longo.log 2>&1
echo fila-pronta
