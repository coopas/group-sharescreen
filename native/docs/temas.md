# Temas do Go Live Rust

Este guia serve para pessoas e para IAs. Com ele dá para criar um tema completo sem ver o código do app.

## Para a pessoa

Em **Ajustes > Aparência > Seus temas**:

- **Criar tema** abre o editor. A janela inteira muda enquanto você mexe, e nada é guardado até tocar em **Salvar**.
- **Copiar guia para IA** copia este texto. Cole em uma IA, diga como quer o tema ("um tema claro, cor de menta, cantos retos"), copie a resposta e toque em **Colar tema**.
- **Copiar**, em cada tema, copia o texto dele para mandar a alguém. A pessoa usa **Colar tema**.
- **Abrir pasta** mostra os arquivos. Uma IA que edita arquivos pode trabalhar direto ali: o app percebe a mudança em até 2 segundos.

A pasta é `~/.config/golive-rust/temas` no Linux e `%APPDATA%\golive-rust\temas` no Windows. Cada tema é um arquivo `.json`.

## Para a IA: regras

1. Responda com **um** objeto JSON, em um bloco de código. Sem comentários dentro do JSON e sem vírgula sobrando.
2. Preencha **todas** as chaves de `cores`. O que faltar vem da paleta de fábrica da `base` e pode não combinar.
3. Cores são `#rrggbb`, ou `#rrggbbaa` com transparência (`ff` é opaco, `00` é invisível). `rgb()`, `hsl()` e nomes não funcionam.
4. Não invente chaves: o app avisa e ignora.
5. `base` é `"claro"` ou `"escuro"`, conforme a cor de `folha_1`.
6. Se estiver editando arquivos, grave em `<pasta de temas>/<nome-sem-acento>.json`. Não mexa nos outros arquivos do app.

### Contraste

O app calcula e avisa quando um texto fica difícil de ler. Busque pelo menos **4,5:1** em cada par, e 7:1 para `tinta`:

- `tinta` e `fraca` sobre `folha_2` e sobre `cartao`
- `tinta` sobre `painel_2` e sobre `campo`
- `no_destaque` sobre `destaque`
- `destaque_texto` sobre `destaque_leve`, que por sua vez fica sobre `folha_2`

### O que costuma dar certo

- Os pares `_1` e `_2` são as pontas de um degradê: use tons próximos. Iguais, viram cor lisa.
- Do fundo para a frente, em tema escuro cada camada é um pouco mais clara: `fundo`, `folha`, `cartao`. Em tema claro, `folha` e `cartao` são quase brancos e `fundo` é mais escuro.
- `ficha`, `linha` e `destaque_leve` ficam melhores com transparência, porque aparecem em cima de várias cores.
- Para uma imagem de fundo aparecer por trás dos painéis, dê transparência a `painel_1`, `painel_2`, `folha_1` e `folha_2` (por exemplo, `d9` no fim). Os diálogos continuam opacos, para dar para ler por cima de um vídeo.
- `perigo` continua sendo lido como perigo, e `ok` como tudo certo.

## O arquivo

| Chave | O que é |
|---|---|
| `formato` | Sempre `1`. |
| `nome` | O nome do tema, com até 40 letras. |
| `autor` | Quem fez. Pode ficar vazio. |
| `base` | `"claro"` ou `"escuro"`. |
| `cores` | As cores abaixo. |
| `estilo` | As medidas, a fonte e a imagem, mais abaixo. |

## Cores

### Fundos

| Chave | No editor | Para que serve |
|---|---|---|
| `fundo_1` | Janela, em cima | O fundo da janela inteira, onde o degradê começa. |
| `fundo_2` | Janela, embaixo | Onde o degradê da janela termina. |
| `painel_1` | Barra lateral | A barra da esquerda, onde o degradê começa. |
| `painel_2` | Barra lateral, fim | Onde o degradê da barra termina. |
| `folha_1` | Página | A página do meio e os diálogos, onde o degradê começa. |
| `folha_2` | Página, fim | Onde o degradê da página termina. |
| `cartao` | Cartões | Blocos dos ajustes, botões claros e a conversa. |
| `ficha` | Fichas | Fundo discreto de itens e do que está sob o mouse. Costuma ser quase transparente. |
| `campo` | Campos | Onde se escreve. |

### Textos e linhas

| Chave | No editor | Para que serve |
|---|---|---|
| `tinta` | Texto | O texto principal. |
| `suave` | Texto suave | Ícones e textos de apoio. |
| `fraca` | Texto fraco | Explicações e detalhes. Ainda precisa ser lido. |
| `linha` | Linhas | Os traços que separam itens de uma lista. |
| `borda` | Bordas | O contorno de cartões, campos e botões. |

### Destaque

| Chave | No editor | Para que serve |
|---|---|---|
| `destaque` | Destaque | O botão principal, chaves ligadas e réguas. |
| `no_destaque` | Texto no destaque | O que se escreve em cima do destaque. |
| `destaque_leve` | Destaque leve | O item escolhido e botões secundários. |
| `destaque_texto` | Texto de destaque | Links, ícones ativos e o texto sobre o destaque leve. |
| `mata` | Segunda cor | Fundo de parte dos retratos e quadros de pessoas. |
| `noite` | Terceira cor | Fundo de outra parte dos retratos e quadros. |

### Avisos

| Chave | No editor | Para que serve |
|---|---|---|
| `ok` | Tudo certo | O ponto de conectado. |
| `perigo` | Perigo | Sair, mudo e erros. |
| `fala` | Quem fala | A borda de quem está falando. |

### Vídeos

| Chave | No editor | Para que serve |
|---|---|---|
| `video` | Atrás do vídeo | O que sobra em volta da imagem. |
| `sobre_video` | Etiquetas | O fundo dos nomes e botões em cima dos vídeos. |
| `texto_video` | Texto das etiquetas | Nomes e ícones em cima dos vídeos. |
| `alerta_video` | Alerta no vídeo | O botão de mudo e o de fechar em cima dos vídeos. |

### Profundidade

| Chave | No editor | Para que serve |
|---|---|---|
| `sombra` | Sombra | A sombra dos painéis e cartões. |
| `veu` | Véu | Cobre a janela atrás de um diálogo. |

## Estilo

| Chave | Valores | O que muda |
|---|---|---|
| `fonte` | texto | O nome de uma fonte instalada no computador. A do app é `Outfit`. Se a fonte não existir, o sistema usa outra. |
| `cantos` | 0 a 2 | 0 deixa tudo reto; 1 é o normal; 2 é bem redondo. |
| `texto` | 0.85 a 1.3 | 1 é o normal. |
| `sombra` | 0 a 2 | 0 tira a sombra; 1 é o normal. |
| `movimento` | 0 a 2 | Quanto duram as animações. 0 desliga. |
| `angulo_fundo` | 0 a 360 | A direção do degradê, em graus. |
| `angulo_painel` | 0 a 360 | A direção do degradê, em graus. |
| `angulo_folha` | 0 a 360 | A direção do degradê, em graus. |
| `imagem_opacidade` | 0 a 1 | Quanto a imagem de fundo aparece. |
| `imagem_desfoque` | 0 a 40 | 0 é nítida. |
| `imagem` | texto ou `null` | O nome de um arquivo PNG, JPG ou WebP que esteja na pasta de temas, sem caminho nem endereço da internet. Uma IA que só responde texto deve deixar `null`: a pessoa escolhe a imagem no editor. |

Copiar um tema copia só o texto. A imagem de fundo precisa ser mandada à parte.

## O que o tema não muda

Um tema deste formato não muda a posição das coisas nem os ícones. Para isso há os **temas com código**, que refazem a interface inteira: veja `LEIA-ME-CODIGO.md`. A faixa com o link para o Go Live original faz parte da licença do projeto e fica como está em qualquer tema.

## Exemplo completo

```json
{
  "formato": 1,
  "nome": "Noite no cais",
  "autor": "Go Live Rust",
  "base": "escuro",
  "cores": {
    "fundo_1": "#0d1b2a",
    "fundo_2": "#060d16",
    "painel_1": "#13263a",
    "painel_2": "#0f1e2f",
    "folha_1": "#12202f",
    "folha_2": "#0d1824",
    "cartao": "#1a2d40",
    "ficha": "#ffffff12",
    "campo": "#0b1620",
    "tinta": "#f1f7fc",
    "suave": "#d2e0ec",
    "fraca": "#a3b8ca",
    "linha": "#ffffff16",
    "borda": "#2c4459",
    "destaque": "#ffb454",
    "no_destaque": "#2b1800",
    "destaque_leve": "#ffb45429",
    "destaque_texto": "#ffcb8a",
    "mata": "#3fa7a0",
    "noite": "#8f8bf0",
    "ok": "#4cc483",
    "perigo": "#ff7a6e",
    "fala": "#4fe0a0",
    "video": "#000000",
    "sobre_video": "#060d16b8",
    "texto_video": "#ffffff",
    "alerta_video": "#bc2f1b",
    "sombra": "#000000a6",
    "veu": "#02060a8c"
  },
  "estilo": {
    "fonte": "Outfit",
    "cantos": 0.8,
    "texto": 1,
    "sombra": 1,
    "movimento": 1,
    "angulo_fundo": 160,
    "angulo_painel": 155,
    "angulo_folha": 135,
    "imagem": null,
    "imagem_opacidade": 0.5,
    "imagem_desfoque": 0
  }
}
```
