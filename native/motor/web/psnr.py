"""PSNR do brilho entre os quadros recebidos e os mesmos quadros do original.
Uso: psnr.py <cena.h264> <pasta com NNNN.png>"""
import glob, os, subprocess, sys
import numpy as np

cena, pasta = sys.argv[1:]
L, A, TOPO = 1920, 1080, 64
nums = sorted(int(os.path.basename(f)[:-4]) for f in glob.glob(f"{pasta}/*.png"))
if not nums:
    sys.exit("nenhum quadro recebido")


def brilho(args):
    r = subprocess.run(["ffmpeg", "-v", "error", *args, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True, check=True).stdout
    q = np.frombuffer(r, np.uint8).reshape(-1, A, L, 3)[:, TOPO:]
    return np.stack([x @ np.array([0.2126, 0.7152, 0.0722], np.float32) for x in q])


certo = brilho(["-i", cena, "-vf", "select='" + "+".join(f"eq(n,{n})" for n in nums) + "',scale=in_color_matrix=bt709:in_range=tv", "-fps_mode", "passthrough"])
v = []
for n, c in zip(nums, certo, strict=True):
    v.append(10 * np.log10(255**2 / np.mean((c - brilho(["-i", f"{pasta}/{n}.png"])[0]) ** 2)))
print(f"{np.mean(v):.2f} {np.min(v):.2f} {len(v)}")
