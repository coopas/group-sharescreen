#!/bin/bash
# Prova que um pacote recebe a tela de um KWin de verdade, na memória da placa de vídeo, que é como o KDE entrega.
#   dbus-run-session ./provar-captura.sh <pasta com lib/ e share/ | sistema>
# O KWin sobe sem janela, com uma tela vazia só dele: nada da sua área de trabalho é lido.
# Precisa de kwin, wayland-scanner, gcc, plasma-wayland-protocols e gst-launch-1.0.
set -euo pipefail
# O protocolo vem do pacote plasma-wayland-protocols, ou de outro lugar em ZKDE_XML.
xml=$(realpath "${ZKDE_XML:-/usr/share/plasma-wayland-protocols/zkde-screencast-unstable-v1.xml}")
G=$1; [ "$G" = sistema ] || G=$(realpath "$G")
t=$(mktemp -d); filhos=()
trap 'kill "${filhos[@]}" 2>/dev/null; rm -rf "$t"' EXIT
cd "$t"
wayland-scanner client-header "$xml" sc.h
wayland-scanner private-code "$xml" sc.c
cat > pede.c <<'C'
#include <stdio.h>
#include <string.h>
#include <wayland-client.h>
#include "sc.h"
static struct zkde_screencast_unstable_v1 *sc;
static struct wl_output *tela;
static void achou(void *d, struct wl_registry *r, uint32_t n, const char *i, uint32_t v) {
    if (!strcmp(i, "zkde_screencast_unstable_v1")) sc = wl_registry_bind(r, n, &zkde_screencast_unstable_v1_interface, 1);
    if (!strcmp(i, "wl_output") && !tela) tela = wl_registry_bind(r, n, &wl_output_interface, 1);
}
static void sumiu(void *d, struct wl_registry *r, uint32_t n) {}
static void fechou(void *d, struct zkde_screencast_stream_unstable_v1 *s) {}
static void criou(void *d, struct zkde_screencast_stream_unstable_v1 *s, uint32_t no) { printf("%u\n", no); fflush(stdout); }
static void falhou(void *d, struct zkde_screencast_stream_unstable_v1 *s, const char *e) { fprintf(stderr, "KWin: %s\n", e); }
int main(void) {
    struct wl_display *d = wl_display_connect(0);
    if (!d) return 1;
    static const struct wl_registry_listener ouve = {achou, sumiu};
    static const struct zkde_screencast_stream_unstable_v1_listener eventos = {.closed = fechou, .created = criou, .failed = falhou};
    wl_registry_add_listener(wl_display_get_registry(d), &ouve, 0);
    wl_display_roundtrip(d);
    if (!sc || !tela) return 2;
    zkde_screencast_stream_unstable_v1_add_listener(zkde_screencast_unstable_v1_stream_output(sc, tela, 2), &eventos, 0);
    while (wl_display_dispatch(d) >= 0);
}
C
gcc pede.c sc.c -o pede -lwayland-client

unset DISPLAY
soquete=golive-prova-$$
QT_LOGGING_RULES="*=false" KWIN_WAYLAND_NO_PERMISSION_CHECKS=1 kwin_wayland --virtual --width 1280 --height 720 \
    --no-lockscreen --no-global-shortcuts -s $soquete >kwin.log 2>&1 & filhos+=($!)
for _ in $(seq 50); do [ -S "$XDG_RUNTIME_DIR/$soquete" ] && break; sleep .1; done; sleep 1
WAYLAND_DISPLAY=$soquete ./pede >no & filhos+=($!)
for _ in $(seq 50); do [ -s no ] && break; sleep .1; done
[ -s no ] || { cat kwin.log; echo "FALHOU: o KWin não entregou a tela"; exit 1; }

ambiente=()
[ "$G" = sistema ] || ambiente=(LD_LIBRARY_PATH="$G/lib" GST_PLUGIN_SYSTEM_PATH_1_0="$G/lib/gstreamer-1.0"
    GST_PLUGIN_SCANNER_1_0="$G/libexec/gstreamer-1.0/gst-plugin-scanner" GST_REGISTRY_1_0="$t/registro.bin"
    SPA_PLUGIN_DIR="$G/lib/spa-0.2" PIPEWIRE_MODULE_DIR="$G/lib/pipewire-0.3" PIPEWIRE_CONFIG_DIR="$G/share/pipewire")
# A tela parada só manda o primeiro quadro; keepalive-time repete até completar.
env LC_ALL=C "${ambiente[@]}" timeout 15 gst-launch-1.0 -v pipewiresrc path="$(head -1 no)" num-buffers=10 keepalive-time=200 \
    ! vapostproc ! fakesink >captura.log 2>&1 || true
grep -m1 -oE 'pipewiresrc0.GstPad:src: caps = .*' captura.log | cut -c1-200 || true
if grep -q 'Got EOS' captura.log; then echo "ok: a tela chegou"; else tail -5 captura.log; echo "FALHOU: captura"; exit 1; fi
