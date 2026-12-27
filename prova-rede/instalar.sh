#!/bin/bash
# Instala a versão de teste só para esta pessoa, sem sudo. `instalar.sh --remover` desfaz.
set -euo pipefail
cd "$(dirname "$(realpath "$0")")"
lib=$HOME/.local/lib/golive-nativo bin=$HOME/.local/bin/golive-nativo
dados=${XDG_DATA_HOME:-$HOME/.local/share}
atalho=$dados/applications/golive-nativo.desktop icone=$dados/icons/hicolor/256x256/apps/golive-nativo.png
if [ "${1:-}" = --remover ]; then
  rm -f "$lib/prova" "$lib/golive-captcha" "$bin" "$atalho" "$icone"; rmdir "$lib" 2>/dev/null || true
  echo "removido"; exit
fi
command -v kdialog > /dev/null || { echo "falta o kdialog"; exit 1; }
cargo build --release -p prova --bin prova -p golive-captcha
for e in webrtcbin rtpgccbwe rtpav1pay vah264enc vapostproc pipewiresrc opusenc; do
  gst-inspect-1.0 --exists $e || { echo "falta o componente $e do GStreamer"; exit 1; }
done
install -Dm755 -s -t "$lib" target/release/prova target/release/golive-captcha
install -Dm755 instalar/golive-nativo "$bin"
install -Dm644 ../public/icon.png "$icone"
mkdir -p "${atalho%/*}"
cat > "$atalho" <<FIM
[Desktop Entry]
Type=Application
Name=Go Live nativo (teste)
Comment=Modificação não oficial do Go Live
Exec=$bin
Icon=golive-nativo
Terminal=false
Categories=Network;AudioVideo;
FIM
update-desktop-database "${atalho%/*}" 2>/dev/null || true
echo "instalado: procure por \"Go Live nativo\" no menu"
