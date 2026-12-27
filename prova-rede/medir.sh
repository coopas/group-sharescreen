#!/bin/bash
# Mede a tabela de metas da spec: 3 vezes cada linha, fica com a do meio. Não toca som nem abre microfone.
# Uso: medir.sh [segundos] [vezes]
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
seg=${1:-60} vezes=${2:-3}
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT
cargo build -q --release -p prova --bins
# Movimento e granulado, para o codificador trabalhar como em um vídeo de verdade.
faz() { ffmpeg -v error -f lavfi -i "testsrc2=s=$1:r=$2:d=4,noise=alls=12:allf=t" -pix_fmt yuv420p -c:v libx264 -preset fast -bf 0 -g "$2" -b:v "$3" -f h264 "$4"; }
faz 1920x1080 60 8M "$d/tela.h264"
faz 1280x720 30 2M "$d/camera.h264"
falhou=0
printf '%-10s %8s %8s %8s   %s\n' linha cpu% memMB placa% 'meta e o que passou'
while read -r caso cpu mem; do
  for _ in $(seq "$vezes"); do target/release/medir "$caso" "$seg" "$d/tela.h264" "$d/camera.h264"; done > "$d/r" 2> "$d/erro" || { cat "$d/erro"; echo "$caso não rodou"; falhou=1; continue; }
  meio() { cut -d' ' -f"$1" "$d/r" | sort -n | sed -n "$(((vezes + 1) / 2))p"; }
  c=$(meio 2) m=$(meio 3) g=$(meio 4)
  nota="meta $cpu% e $mem MB"
  awk "BEGIN{exit !($c > $cpu || $m > $mem)}" && { nota="PASSOU DA $nota"; falhou=1; }
  printf '%-10s %8s %8s %8s   %s | %s\n' "$caso" "$c" "$m" "$g" "$nota" "$(tail -1 "$d/r" | cut -d' ' -f5-)"
done <<'FIM'
fonte 100 999
um 20 180
seis 35 200
assistir 30 200
quatro 60 250
FIM
exit $falhou
