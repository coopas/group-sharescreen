// Prepara para o navegador os arquivos do site que decidem a qualidade do envio, sem tocar neles.
// Uso: node site.mjs <raiz do repositório> <pasta de saída>
import fs from "node:fs";
import path from "node:path";
import { stripTypeScriptTypes } from "node:module";

const [raiz, saida] = process.argv.slice(2);
const feitos = new Set();
function preparar(nome) {
  if (feitos.has(nome)) return;
  feitos.add(nome);
  const js = stripTypeScriptTypes(fs.readFileSync(path.join(raiz, "lib", `${nome}.ts`), "utf8"), { mode: "transform" });
  const pronto = js.replace(/(\bfrom\s+")\.\/([\w-]+)"/g, (_, de, dep) => (preparar(dep), `${de}./${dep}.js"`));
  fs.writeFileSync(path.join(saida, `${nome}.js`), pronto);
}
fs.mkdirSync(saida, { recursive: true });
preparar("peerQualityController");
