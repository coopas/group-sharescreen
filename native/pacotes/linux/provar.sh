#!/bin/bash
# Prova um pacote dentro de um container limpo: provar.sh <deb|rpm-dnf|rpm-zypper|arch|tar|appimage>
# /saida tem os pacotes, /prova o teste já compilado e o lugar das fotos.
set -uo pipefail
exec 2>&1
nome=$1
case $nome in
deb) export DEBIAN_FRONTEND=noninteractive; apt-get -qq update && apt-get -qq install -y /saida/*.deb xvfb imagemagick xdotool >/tmp/i.log 2>&1 ;;
rpm-dnf) dnf -yq install /saida/*.rpm xorg-x11-server-Xvfb ImageMagick xdotool mesa-vulkan-drivers >/tmp/i.log 2>&1 ;;
rpm-zypper) zypper -nq --no-gpg-checks install --allow-unsigned-rpm /saida/*.rpm xorg-x11-server-Xvfb ImageMagick xdotool libvulkan_lvp >/tmp/i.log 2>&1 ;;
arch) pacman -Syu --noconfirm --needed xorg-server-xvfb imagemagick xdotool vulkan-swrast >/tmp/i.log 2>&1 && pacman -U --noconfirm /saida/*.pkg.tar.zst >>/tmp/i.log 2>&1 ;;
esac || { tail -25 /tmp/i.log; echo "FALHOU: instalar"; exit 1; }
raiz=/usr/lib/golive-rust
[ -d $raiz ] || { echo "FALHOU: não está em $raiz"; exit 1; }
. /etc/os-release; echo "== $PRETTY_NAME"

for f in $raiz/bin/* $raiz/lib/*.so* $raiz/lib/*/*.so $raiz/lib/spa-0.2/*/*.so $raiz/libexec/*/*; do
    ldd "$f" 2>/dev/null | grep 'not found' | sed "s|^|falta para $(basename "$f"): |"
done | sort -u | head
$raiz/bin/golive-captcha --errado >/dev/null 2>&1; [ $? = 64 ] && echo "ok: verificação abre" || echo "FALHOU: verificação"

export XDG_RUNTIME_DIR=/tmp/rt HOME=/tmp/casa GOLIVE_MUDO=1; mkdir -p -m700 $XDG_RUNTIME_DIR $HOME
(
    export LD_LIBRARY_PATH=$raiz/lib GST_PLUGIN_SYSTEM_PATH_1_0=$raiz/lib/gstreamer-1.0 GST_REGISTRY_1_0=/tmp/r.bin
    export GST_PLUGIN_SCANNER_1_0=$raiz/libexec/gstreamer-1.0/gst-plugin-scanner SPA_PLUGIN_DIR=$raiz/lib/spa-0.2
    /prova/chamada sala:: --test-threads 1 >/tmp/t.log 2>&1
)
grep -E '^test result' /tmp/t.log || { tail -30 /tmp/t.log; echo "FALHOU: chamada"; }
grep -E 'FAILED|panicked' /tmp/t.log | head

export DISPLAY=:9
Xvfb :9 -screen 0 1230x770x24 >/dev/null 2>&1 & sleep 2
GOLIVE_TESTE=1 GOLIVE_URL=ws://127.0.0.1:9/ws golive-rust >/tmp/app.log 2>&1 & app=$!
sleep 8
if kill -0 $app 2>/dev/null; then
    echo "ok: app aberto, $(awk '/^Pss:/{print int($2/1024)}' /proc/$app/smaps_rollup) MB"
    import -window root "/prova/$ID-$VERSION_ID.png" 2>/dev/null
    chmod 666 /prova/*.png
else
    cat /tmp/app.log; echo "FALHOU: o app fechou"
fi

# Um tema com código que não deixa botão nenhum: Ctrl+Shift+T tem de tirar.
kill $app 2>/dev/null; wait $app 2>/dev/null
c=$HOME/.config/golive-rust; t=$c/temas/prova; mkdir -p $t
echo '{"nome":"Prova","base":"escuro","cores":{}}' >$t/tema.json
echo 'fn desenhar_tela(g) { texto("sem botões " + g.versao, #{ tamanho: 40 }) }' >$t/tela.rhai
echo '{"nome":"Prova","tema":"prova/tema","sons":false}' >$c/preferencias.json
GOLIVE_TESTE=1 GOLIVE_URL=ws://127.0.0.1:9/ws golive-rust >/tmp/app.log 2>&1 & app=$!
sleep 8
grep -qx 'Tudo certo.' $t/erros.txt && echo "ok: tema com código" || { echo "FALHOU: tema com código"; cat $t/erros.txt; }
import -window root "/prova/$ID-$VERSION_ID-tema.png" 2>/dev/null; chmod 666 /prova/*.png
xdotool mousemove 600 300 click 1; sleep .5; xdotool key ctrl+shift+t; sleep 2
grep -q 'prova/tema' $c/preferencias.json && echo "FALHOU: Ctrl+Shift+T" || { grep -q '"tema"' $c/preferencias.json && echo "ok: Ctrl+Shift+T"; }
