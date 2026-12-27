"""As duas cenas da régua, com o número do quadro pintado no topo. Uso: cenas.py <repositório> <saída>"""
import glob, os, subprocess, sys

raiz, saida = sys.argv[1:]
FPS, SEGUNDOS = 60, 40
LADO, BITS = 64, 11


def faixa(n):
    # Cada bit aparece direito e invertido: leitura estragada não passa por outro número.
    v = [(n >> b) & 1 for b in range(BITS + 1)]
    linha = b"".join(bytes([235 if x else 16]) * LADO for x in v + [1 - x for x in v])
    return linha.ljust(1920, b"\x10") * LADO


def fazer(nome, entradas, filtro):
    p = subprocess.Popen(
        ["ffmpeg", "-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", "gray", "-s", f"1920x{LADO}", "-r", str(FPS), "-i", "-"]
        + entradas
        + ["-filter_complex", f"[0]format=yuv420p,setsar=1[f];{filtro},format=yuv420p,setsar=1[c];[f][c]vstack=shortest=1"]
        + ["-t", str(SEGUNDOS), "-c:v", "libx264", "-preset", "veryfast", "-crf", "17", "-bf", "0", "-g", "60"]
        + ["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"]
        + ["-f", "h264", f"{saida}/{nome}.h264"],
        stdin=subprocess.PIPE,
    )
    for n in range(FPS * SEGUNDOS):
        p.stdin.write(faixa(n))
    p.stdin.close()
    assert p.wait() == 0
    subprocess.run(["ffmpeg", "-y", "-v", "error", "-r", str(FPS), "-i", f"{saida}/{nome}.h264", "-c", "copy", "-movflags", "+faststart", f"{saida}/{nome}.mp4"], check=True)


fotos = sorted(glob.glob(f"{raiz}/docs/mockups/art/fotos/*.jpg"))[:15]
entradas = [x for f in fotos for x in ("-loop", "1", "-r", str(FPS), "-i", f)]
lugares = "|".join(f"{i % 5 * 512}_{i // 5 * 512}" for i in range(15))
fazer(
    "video",
    entradas,
    "".join(f"[{i + 1}]" for i in range(15))
    + f"xstack=inputs=15:layout={lugares},crop=1920:{1080 - LADO}:x='(iw-ow)/2*(1+sin(t*0.9))':y='(ih-oh)/2*(1+cos(t*0.7))',noise=alls=3:allf=t",
)
texto = f"{raiz}/docs/superpowers/plans/2026-12-26-fase-0-prova-de-rede.md"
fonte = "/usr/share/fonts/TTF/DejaVuSans.ttf"
fazer(
    "texto",
    ["-f", "lavfi", "-i", f"color=c=white:s=1920x{1080 - LADO}:r={FPS}"],
    f"[1]drawtext=fontfile={fonte}:textfile={texto}:expansion=none:fontsize=15:line_spacing=4:fontcolor=0x202020:x=24:y=20-120*t",
)
