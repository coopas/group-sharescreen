#!/bin/sh
# Instala o Go Live Rust só para esta pessoa, sem senha. "./instalar.sh remover" desfaz.
set -eu
aqui=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
dados=${XDG_DATA_HOME:-$HOME/.local/share}
lib=$HOME/.local/lib/golive-rust
bin=$HOME/.local/bin
rm -rf "$lib"
rm -f "$bin/golive-rust" "$dados/applications/golive-rust.desktop" "$dados/icons/hicolor/256x256/apps/golive-rust.png"
if [ "${1:-}" = remover ]; then
    echo "Go Live Rust removido. Suas preferências continuam em ${XDG_CONFIG_HOME:-$HOME/.config}/golive-rust."
    exit 0
fi
mkdir -p "$lib" "$bin" "$dados/applications" "$dados/icons/hicolor/256x256/apps"
cp -R "$aqui/golive-rust/." "$lib/"
ln -s "$lib/bin/golive-rust" "$bin/golive-rust"
cp "$aqui/golive-rust.png" "$dados/icons/hicolor/256x256/apps/"
sed "s|^Exec=.*|Exec=\"$lib/bin/golive-rust\" %u|" "$aqui/golive-rust.desktop" > "$dados/applications/golive-rust.desktop"
echo "Pronto. Procure por \"Go Live Rust\" no menu de aplicativos."
