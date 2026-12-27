#!/bin/bash
# Régua de imagem: a prova contra um Chrome com o controle de qualidade do próprio site, na mesma rede
# limitada e com a mesma cena. Tudo local, mudo e sem internet.
# Uso: comparar.sh [ritmos] [quem] [cenas]
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
ritmos=${1:-10mbit 3mbit 1500kbit} quem=${2:-prova prova-av1 classico novo} cenas=${3:-video texto}
p=$PWD/target/regua; mkdir -p "$p"
[ -f "$p/texto.mp4" ] || python3 -I motor/web/cenas.py "$PWD/.." "$p"
node --no-warnings motor/web/site.mjs "$PWD/.." "$p/site"
printf '%-6s %-9s %-9s %6s %6s %7s %7s  %s\n' cena rede quem q/s kbps PSNR pior larguras
for cena in $cenas; do for r in $ritmos; do for q in $quem; do
  rm -rf "$p/quadros"; mkdir "$p/quadros"
  if ! TESTE=comparar RITMO=$r PASTA=$p CENA=$cena QUEM=$q PERFIL=--release motor/tests/rede-ruim.sh > "$p/log" 2>&1; then
    echo "$cena $r $q falhou:"; grep -A3 panicked "$p/log" | head -5 | cut -c1-600; continue
  fi
  read -r _ qs kbps larg dec _ <<< "$(grep -o 'MEDIDA .*' "$p/log")"
  read -r media pior n <<< "$(python3 -I motor/web/psnr.py "$p/$cena.h264" "$p/quadros")"
  printf '%-6s %-9s %-9s %6s %6s %7s %7s  %s %s (%s fotos)\n' "$cena" "$r" "$q" "$qs" "$kbps" "$media" "$pior" "$larg" "$dec" "$n"
done; done; done
