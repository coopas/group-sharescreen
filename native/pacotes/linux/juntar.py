"""Monta <saida>/{bin,lib,libexec,share} com o app e tudo o que as distros não garantem."""
import pathlib
import re
import shutil
import subprocess
import sys

PLUGINS = """app audiobuffersplit audioconvert audiomixer audioparsers audioresample audiotestsrc autodetect coreelements
debug dtls isomp4 level libav matroska nice nvcodec openh264 opus opusparse pbtypes pipewire playback pulseaudio reqwest
rsrtp rtp rtpmanager sctp srtp typefindfunctions va videoconvertscale videoparsersbad videorate videotestsrc volume webrtc
webrtcdsp""".split()
MODULOS = "adapter client-device client-node metadata protocol-native rt session-manager".split()
SPA = "audioconvert audiomixer control support videoconvert".split()

# Ficam de fora: o que conversa com o vídeo e a tela de cada máquina (uma cópia nossa quebraria o driver dela) e o que
# toda área de trabalho tem.
DO_SISTEMA = re.compile(
    r"^(ld-linux.*|lib(c|m|dl|rt|pthread|resolv|util|anl|gcc_s|stdc\+\+|drm|drm_.*|gbm|EGL|GL|GLX|GLdispatch|OpenGL|vulkan"
    r"|va|va-drm|va-x11|va-wayland|X11|X11-xcb|xcb|Xau|Xdmcp|Xext|wayland-.*|udev|systemd|fontconfig|freetype|expat"
    r"|glib-2\.0|gobject-2\.0|gio-2\.0|gmodule-2\.0|gthread-2\.0|z|asound))\.so.*$"
)

prefixo, feitos, saida = map(pathlib.Path, sys.argv[1:4])
shutil.rmtree(saida, ignore_errors=True)


def por(origem, destino):
    d = saida / destino
    d.mkdir(parents=True, exist_ok=True)
    return pathlib.Path(shutil.copy2(origem, d))


lib = prefixo / "lib"
arquivos = [por(feitos / "golive-rust", "bin"), por(prefixo / "bin/pw-dump", "bin")]
# Usa o WebKit do sistema, então não pode misturar as nossas bibliotecas com as dele.
verificacao = por(feitos / "golive-captcha", "bin")
arquivos.append(por(prefixo / "libexec/gstreamer-1.0/gst-plugin-scanner", "libexec/gstreamer-1.0"))
arquivos += [por(lib / f"gstreamer-1.0/libgst{n}.so", "lib/gstreamer-1.0") for n in PLUGINS]
arquivos += [por(lib / f"pipewire-0.3/libpipewire-module-{n}.so", "lib/pipewire-0.3") for n in MODULOS]
for n in SPA:
    arquivos += [por(p, f"lib/spa-0.2/{n}") for p in (lib / "spa-0.2" / n).glob("*.so")]
por(prefixo / "share/pipewire/client.conf", "share/pipewire")
shutil.copytree(prefixo / "licencas", saida / "share/licencas")


def precisa(p):
    r = subprocess.run(["readelf", "-d", p], capture_output=True, text=True, check=True).stdout
    return re.findall(r"\(NEEDED\).*\[(.*)\]", r)


onde = {}
for linha in subprocess.run(["ldconfig", "-p"], capture_output=True, text=True, check=True).stdout.splitlines():
    if m := re.match(r"\s+(\S+) \(.*x86-64.*\) => (\S+)", linha):
        onde.setdefault(m[1], pathlib.Path(m[2]))
for p in pathlib.Path("/usr/lib/x86_64-linux-gnu/pulseaudio").glob("*.so"):
    onde.setdefault(p.name, p)
onde |= {p.name: p for p in lib.glob("*.so*")}



def licenca(p):
    """Biblioteca do Ubuntu leva junto o aviso do pacote de onde veio."""
    # O dpkg guarda alguns caminhos sem o /usr.
    for nome in (str(p), str(p).removeprefix("/usr")):
        r = subprocess.run(["dpkg", "-S", nome], capture_output=True, text=True)
        if r.returncode == 0:
            pacote = r.stdout.split(":")[0]
            aviso = pathlib.Path("/usr/share/doc") / pacote / "copyright"
            shutil.copyfile(aviso, saida / f"share/licencas/{pacote}.txt")
            return
    if not p.is_relative_to(prefixo):
        raise SystemExit(f"sem licença conhecida: {p}")


# Alguns módulos do PipeWire precisam uns dos outros: esses já estão no lugar.
prontos = {a.name for a in arquivos}
fila, vistas, sistema = list(arquivos), set(), set()
while fila:
    for n in precisa(fila.pop()):
        if DO_SISTEMA.match(n):
            sistema.add(n)
        elif n not in vistas and n not in prontos:
            vistas.add(n)
            licenca(onde[n].resolve())
            novo = por(onde[n].resolve(), "lib")
            novo = novo.rename(novo.with_name(n))
            arquivos.append(novo)
            fila.append(novo)

for a in arquivos:
    a.chmod(0o755)
    acima = "/".join([".."] * (len(a.relative_to(saida).parts) - 1))
    subprocess.run(["strip", "--strip-unneeded", a], check=True)
    subprocess.run(["patchelf", "--set-rpath", f"$ORIGIN:$ORIGIN/{acima}/lib", a], check=True)
subprocess.run(["strip", "--strip-unneeded", verificacao], check=True)

print("do sistema:", *sorted(sistema))
print("da verificação:", *sorted(precisa(verificacao)))
print("juntas:", *sorted(vistas))
print(f"{sum(p.stat().st_size for p in saida.rglob('*') if p.is_file()) / 1e6:.0f} MB")
