#!/usr/bin/env python3
"""Junta os avisos de licença de tudo em Rust que entra no app: licencas.py <alvo> <arquivo de saída>"""
import json
import pathlib
import subprocess
import sys

alvo, saida = sys.argv[1:]
raiz = pathlib.Path(__file__).resolve().parents[1]
m = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", alvo],
    cwd=raiz, stderr=subprocess.DEVNULL))
nos = {n["id"]: n for n in m["resolve"]["nodes"]}
fila, vistos = [i for i in m["workspace_members"]], set()
while fila:
    i = fila.pop()
    if i not in vistos:
        vistos.add(i)
        # Só o que vai no programa: nada de teste ou de compilação.
        fila += [d["pkg"] for d in nos[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
textos = {}
for p in m["packages"]:
    if p["id"] not in vistos or p["source"] is None:
        continue
    nome = f'{p["name"]} {p["version"]} — {p["license"] or "ver arquivo"} — {p["repository"] or "https://crates.io/crates/" + p["name"]}'
    pasta = pathlib.Path(p["manifest_path"]).parent
    avisos = [f for f in sorted(pasta.iterdir()) if f.is_file() and f.name.lower().startswith(("license", "licence", "copying", "notice", "unlicense"))]
    for f in avisos:
        textos.setdefault(f.read_text("utf-8", "replace").strip(), []).append(nome)
    if not avisos:
        textos.setdefault("(sem arquivo de licença no pacote; vale a licença indicada ao lado do nome)", []).append(nome)
with open(saida, "w", encoding="utf-8") as s:
    for texto, nomes in sorted(textos.items(), key=lambda x: x[1][0].lower()):
        s.write("=" * 78 + "\n" + "\n".join(sorted(set(nomes))) + "\n" + "-" * 78 + "\n" + texto + "\n\n")
print(f"licenças: {sum(map(len, textos.values()))} avisos em {len(textos)} textos")
