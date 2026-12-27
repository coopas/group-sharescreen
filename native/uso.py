#!/usr/bin/env python3
"""Quanto um app já aberto gasta, somando todos os processos dele. Só lê.
Uso: uso.py nosso|oficial [segundos]"""
import glob, os, re, sys, time

quem, seg = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 30
qual = {"nosso": r"^\S*/(prova|golive-rust|golive-captcha|pw-dump)( |$)", "oficial": r"\.mount_Go|Go-Live-[\d.]+AppImage|^/proc/self/exe .*sharescreen|(^|/)sharescreen(\.bin)?( |$)"}[quem]
hz = os.sysconf("SC_CLK_TCK")


def ler(f):
    with open(f) as a:
        return a.read()


def processos():
    v = []
    for d in glob.glob("/proc/[0-9]*"):
        try:
            if re.search(qual, ler(d + "/cmdline").replace("\0", " ").strip()) and int(d[6:]) != os.getpid():
                v.append(d)
        except OSError:
            pass
    return v


def foto():
    cpu, mem, placa = {}, 0, {}
    for d in processos():
        try:
            s = ler(d + "/stat").rsplit(")", 1)[1].split()
            cpu[d] = (int(s[11]) + int(s[12])) / hz
            mem += next(int(l.split()[1]) for l in ler(d + "/smaps_rollup").splitlines() if l.startswith("Pss:")) / 1024
            for f in glob.glob(d + "/fdinfo/*"):
                k = dict(l.split(":", 1) for l in ler(f).splitlines() if ":" in l)
                if "drm-client-id" in k:
                    for n, x in k.items():
                        if n.startswith("drm-engine-"):
                            placa[k["drm-client-id"], n[11:]] = int(x.split()[0])
                        elif n == "drm-total-vram":
                            placa[k["drm-client-id"], "vram"] = int(x.split()[0])
        except (OSError, StopIteration, IndexError):
            pass
    return time.time(), cpu, mem, placa


t0, c0, _, p0 = foto()
if not c0:
    sys.exit(f"{quem}: não está aberto")
mems = []
while time.time() < t0 + seg:
    time.sleep(3)
    f = foto()
    mems.append(f[2])
t1, c1, _, p1 = f
passou = t1 - t0
motores = {}
for (cliente, n), x in p1.items():
    motores[n] = motores.get(n, 0) + (x if n == "vram" else max(0, x - p0.get((cliente, n), x)) / 1e7 / passou)
print(f"{quem}: {len(c1)} processos em {passou:.0f} s")
print(f"  processador  {100 * sum(max(0, x - c0.get(d, x)) for d, x in c1.items()) / passou:.1f}% de um núcleo")
print(f"  memória      {sum(mems) / len(mems):.0f} MB")
print(f"  mem. de vídeo {motores.pop('vram', 0) / 1024:.0f} MB")
for n, x in sorted(motores.items()):
    if x >= 0.05:
        print(f"  placa {n:8} {x:.1f}%")
