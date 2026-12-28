"""Junta o app, os plugins do GStreamer que ele usa e as bibliotecas de que eles precisam."""
import os
import pathlib
import re
import shutil
import subprocess
import sys

import pefile

PLUGINS = """app audiobuffersplit audioconvert audiomixer audioparsers audioresample audiotestsrc autodetect
amfcodec coreelements d3d11 d3d12 debug dtls isomp4 level matroska mediafoundation nice nvcodec openh264 opus opusparse pbtypes
playback qsv reqwest rsrtp rtp rtpmanager sctp srtp typefindfunctions videoconvertscale videoparsersbad videorate
videotestsrc volume vpx wasapi2 webrtc webrtcdsp""".split()

gst, feitos, saida = map(pathlib.Path, sys.argv[1:4])
bin_, plug = saida / "bin", saida / "lib/gstreamer-1.0"
scan = saida / "libexec/gstreamer-1.0"
for p in (bin_, plug, scan):
    p.mkdir(parents=True, exist_ok=True)

fila = [shutil.copy2(feitos / n, bin_) for n in ("golive-rust.exe", "golive-captcha.exe")]
fila.append(shutil.copy2(gst / "libexec/gstreamer-1.0/gst-plugin-scanner.exe", scan))
faltam = []
for nome in PLUGINS:
    achado = [p for p in (gst / "lib/gstreamer-1.0").glob("*.dll") if p.stem.removeprefix("lib") == f"gst{nome}"]
    if achado:
        fila.append(shutil.copy2(achado[0], plug))
    else:
        faltam.append(nome)

nossas = {p.name.lower(): p for p in (gst / "bin").glob("*.dll")}
vistas, fora = set(), set()
while fila:
    pe = pefile.PE(str(fila.pop()), fast_load=True)
    pe.parse_data_directories([pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_IMPORT"],
                               pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT"]])
    for i in getattr(pe, "DIRECTORY_ENTRY_IMPORT", []) + getattr(pe, "DIRECTORY_ENTRY_DELAY_IMPORT", []):
        nome = i.dll.decode().lower()
        if nome in vistas:
            continue
        vistas.add(nome)
        if nome in nossas:
            fila.append(shutil.copy2(nossas[nome], bin_))
        else:
            fora.add(nome)
    pe.close()

# O Visual C++ nem sempre está instalado; a Microsoft permite levar estas junto do programa.
for nome in sorted(fora):
    if re.match(r"(vcruntime|msvcp|concrt)\d+(_\w+)?\.dll$", nome):
        shutil.copy2(pathlib.Path(os.environ["SystemRoot"]) / "System32" / nome, bin_)
        fora.discard(nome)
        print("da Microsoft:", nome)
licencas = saida / "share/licencas"
licencas.mkdir(parents=True, exist_ok=True)
raiz = pathlib.Path(__file__).resolve().parents[3]
shutil.copy2(raiz / "LICENSE", licencas / "golive-rust.txt")
shutil.copy2(raiz / "native/app/arte/OFL.txt", licencas / "outfit.txt")
shutil.copy2(raiz / "native/pacotes/LICENCAS.md", licencas / "LEIA-ME.md")
subprocess.run([sys.executable, raiz / "native/pacotes/licencas.py", "x86_64-pc-windows-msvc", licencas / "rust.txt"], check=True)
for pasta in (gst / "share/licenses").glob("*"):
    for f in filter(pathlib.Path.is_file, pasta.rglob("*")):
        (licencas / pasta.name).mkdir(exist_ok=True)
        shutil.copy2(f, licencas / pasta.name / f.name)
print("do sistema:", *sorted(fora))
print("plugins que não vieram:", *faltam)
print(f"{sum(p.stat().st_size for p in saida.rglob('*') if p.is_file()) / 1e6:.0f} MB")
sys.exit(bool(faltam))
