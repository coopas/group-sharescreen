"""Servidor de versões de mentira para provar a atualização: atualizacao.py <porta> <pacote>...

Anuncia a versão 9.9.9 com os pacotes dados, que são os que acabaram de ser feitos. O app já aberto tem de baixar,
conferir, trocar os arquivos e voltar sozinho. Use com GOLIVE_TESTE=1 e GOLIVE_ATUALIZA=http://127.0.0.1:<porta>.
"""
import hashlib, json, pathlib, re, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

porta, pacotes = int(sys.argv[1]), {}
for p in map(pathlib.Path, sys.argv[2:]):
    pacotes[re.sub(r"\d+\.\d+\.\d+", "9.9.9", p.name, count=1)] = p.read_bytes()
base = f"http://127.0.0.1:{porta}"
versao = json.dumps({"tag_name": "rust-v9.9.9", "assets": [
    {"name": n, "size": len(b), "digest": "sha256:" + hashlib.sha256(b).hexdigest(), "browser_download_url": f"{base}/{n}"}
    for n, b in pacotes.items()]}).encode()


class Pedido(BaseHTTPRequestHandler):
    def do_GET(self):
        corpo = versao if self.path == "/releases/latest" else pacotes.get(self.path[1:])
        self.send_response(200 if corpo else 404)
        self.send_header("Content-Length", str(len(corpo or b"")))
        self.end_headers()
        self.wfile.write(corpo or b"")


ThreadingHTTPServer(("127.0.0.1", porta), Pedido).serve_forever()
