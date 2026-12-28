# Temas com código

Com código, um tema muda **tudo** no Go Live Rust: onde fica cada coisa, os ícones, as fontes, os botões, os menus. Dá para refazer a interface inteira. Este guia serve para pessoas e para IAs, e basta ele para escrever um tema completo.

Só duas coisas ficam como estão: os diálogos do app (escolher a tela, entrar na conta, volumes), que seguem as cores do tema, e a faixa com o link para o Go Live original, que faz parte da licença do projeto.

## Para a pessoa

Em **Ajustes > Aparência > Temas com código**:

- **Usar** um dos prontos copia o tema para a sua pasta. Mexa à vontade: a cópia é sua.
- **Começar um tema** cria uma pasta com um modelo comentado, já funcionando.
- **Copiar guia para IA** copia este texto. Cole em uma IA, diga como quer o app, copie a resposta inteira e toque em **Colar tema**.
- **Copiar**, em cada tema, copia o tema inteiro como texto, com ícones e fontes, para mandar a alguém. Se for grande demais, mande a pasta.

**Ctrl+Shift+T** tira o tema a qualquer momento, mesmo se ele deixar a janela sem botões.

O código de um tema não abre arquivos, não usa a internet e não roda sozinho: só diz o que desenhar. Mas é ele que decide o que está escrito em cada botão, então use temas de quem você confia.

## A pasta

```
temas/
  meu-tema/
    tema.json      as cores, a fonte e as medidas (o mesmo formato do LEIA-ME.md)
    tela.rhai      o código
    icones/        *.svg
    imagens/       *.png *.jpg *.webp *.svg
    fontes/        *.ttf *.otf
    erros.txt      escrito pelo app: o que deu errado, com a linha
```

A pasta `temas` fica em `~/.config/golive-rust` no Linux e em `%APPDATA%\golive-rust` no Windows. O app percebe cada mudança em até 2 segundos. **Se você é uma IA que edita arquivos, leia `erros.txt` depois de cada mudança.**

## Para a IA: regras

1. Responda com os arquivos em um texto só, cada um começando com uma linha `=== nome ===`. O app lê exatamente isso:

   ```
   === tema.json ===
   { ... }
   === tela.rhai ===
   fn desenhar_tela(g) { ... }
   === icones/mic.svg ===
   <svg ...>...</svg>
   ```

2. `tema.json` e `tela.rhai` são obrigatórios. Preencha todas as cores do `tema.json`: os diálogos e as peças prontas usam elas.
3. A linguagem é **Rhai**, não JavaScript. Mapas são `#{ chave: valor }`. A última linha de uma função, sem `;`, é o que ela devolve. Não há `null` (é `()`), nem `===`, nem `=>`, nem `?:`. Use `if a { b } else { c }`.
4. Uma função não enxerga variáveis de fora. Constantes do topo do arquivo sim, com `global::NOME`.
   Para percorrer uma lista de `g` com uma função que também usa `g`, guarde a lista antes: `let salas = g.salas; salas.filter(|s| s.nome.contains(g.busca))`. Escrito direto, `g.salas.filter(|s| ... g.busca ...)` dá erro.
5. Só existem as funções, os estilos e as ações deste guia. O que não existir vira erro em `erros.txt`.
6. Não crie funções com os nomes das prontas (`caixa`, `linha`, `texto`, `botao`...).
7. Toda parte que você refizer precisa continuar dando acesso a tudo: entrar em uma sala, criar uma, abrir os ajustes, e, na chamada, microfone, vozes, tela, conversa e sair.
8. A janela muda de tamanho. Use `cresce` e `rola`, e olhe `g.largura` para esconder o que não couber. O menor tamanho é por volta de 760 x 520.
9. Mostre sempre o estado verdadeiro do microfone e da tela: quem usa precisa saber se está sendo ouvido.

## Como funciona

O app chama as suas funções quando algo muda, com o estado inteiro em `g`. Cada uma devolve uma descrição do que desenhar. O que você não definir continua como no app.

```rhai
const NEON = "#00f0ff";

fn desenhar_tela(g) {
    linha(#{ altura: "100%", alinha: "estica" }, [
        menu(g),
        caixa(#{ cresce: true, esconde: true }, [ peca(g.pagina) ]),
    ])
}

fn menu(g) {
    coluna(#{ largura: 200, dentro: 16, folga: 8, fundo: "#0b0b14" }, [
        texto("GO LIVE", #{ tamanho: 22, peso: 700, cor: global::NEON }),
        item("inicio", "Salas", g),
        item("ajustes", "Ajustes", g),
        espaco(),
        texto(g.hora),
    ])
}

fn item(pagina, nome, g) {
    let aqui = g.pagina == pagina;
    linha(#{
        folga: 10, dentro: [8, 12], cantos: 6,
        fundo: if aqui { "destaque/20" },
        cor: if aqui { global::NEON } else { "suave" },
        passa: #{ fundo: "ficha" },
        clique: acao("ir", pagina),
    }, [ icone(pagina, #{ cor: if aqui { global::NEON } else { "suave" } }), nome ])
}
```

`peca("nome")` coloca um pedaço pronto do app. Dentro de `desenhar_lateral`, `peca("lateral")` é a barra original, então dá para só enfeitar o que já existe.

### Partes que o código pode refazer

Cada uma é uma função `fn desenhar_<nome>(g)`. Todas são opcionais.

| Nome | O que é |
|---|---|
| `tela` | Tudo: a barra lateral e a página. É por aqui que se refaz a interface inteira. O pé da janela, com a faixa da licença, já fica fora. |
| `fundo` | Atrás de tudo, na janela inteira. |
| `moldura` | A barra do título, quando `g.moldura` é verdadeiro. Precisa de `arrasta: true` e das ações `minimizar`, `maximizar` e `fechar_janela`. |
| `lateral` | A barra da esquerda. |
| `inicio` | A página de entrar em uma sala. |
| `ajustes` | A página de ajustes. Coloque `peca("ajustes")` em algum lugar dela. |
| `chamada` | A página da chamada. |
| `topo` | O nome da sala e os botões de cima, na chamada. |
| `palco` | Os quadros de telas, câmeras e pessoas. |
| `quadro` | Um quadro só. Recebe também `q`: `fn desenhar_quadro(g, q)`, com `q` igual a um item de `g.chamada.quadros`. |
| `controles` | Os botões de baixo, na chamada. |
| `conversa` | As mensagens. |
| `recado` | O aviso curto que aparece em cima. O texto está em `g.recado`. |

Todos esses nomes também valem em `peca(...)`, menos `tela`, `fundo` e `quadro`. E há mais estas peças:

| Nome | O que é |
|---|---|
| `entrada` | O cartão de entrar e de criar uma sala. |
| `salas` | A lista de salas públicas. |
| `ultimas` | As últimas chamadas e os botões rápidos. |
| `pessoa` | O cartão com a foto e o nome da pessoa. |
| `versao` | O aviso de versão nova. Some quando não há nenhuma. |
| `fechadas` | As transmissões que a pessoa fechou, para abrir de novo. |
| `ouvintes` | Uma linha com quem não mostra nada. |

## O que se desenha

O estilo é sempre um mapa e vem por último; nos que têm filhos, vem antes da lista. Ele pode faltar.

| Função | O que faz |
|---|---|
| `caixa(estilo, [filhos])` | Uma caixa. Os filhos ficam um embaixo do outro. |
| `linha(estilo, [filhos])` | Filhos lado a lado, centralizados na altura. |
| `coluna(estilo, [filhos])` | Filhos um embaixo do outro, com `folga` e `cresce`. |
| `espaco()` | Ocupa o que sobrar, empurrando o resto. |
| `texto("oi", estilo)` | Um texto. Um texto solto na lista de filhos também serve. |
| `icone("mic", estilo)` | Um ícone, na cor de `cor` e do tamanho de `lado`. |
| `imagem("fundo.png", estilo)` | Uma imagem da pasta `imagens`. Dê `largura` e `altura`. |
| `foto(p.id, estilo)` | A foto de uma pessoa da sala, ou `foto("eu")`. |
| `bicho(s.codigo, estilo)` | O bicho que o app dá a cada sala. |
| `botao("Entrar", acao, estilo)` | Um botão do app. Com `cheio: true` é o principal. |
| `campo("busca", estilo)` | Um lugar de escrever. |
| `quadro(q.id, q.canal, estilo)` | Um quadro completo, com nome e botões. |
| `video(q.id, q.canal, estilo)` | Só a imagem, sem nada em cima. |
| `peca("salas", estilo)` | Um pedaço pronto do app. |
| `acao("nome", a, b)` | O que um clique faz. |
| `curto(texto, 20)` | O texto com até 20 letras, com reticências. |

Um filho `()` ou `false` não aparece, então `if g.chamada != () { menu() }` funciona dentro da lista. Uma lista dentro da lista entra em ordem: `[titulo, g.salas.map(|s| cartao(s))]`.

Os campos de escrever:

| Nome | O que é |
|---|---|
| `busca` | O link, o código ou o nome da sala. Enter entra. O texto está em `g.busca`. |
| `sala` | O nome da sala nova. Enter cria. O texto está em `g.nova.nome`. |
| `mensagem` | A mensagem da conversa. Enter manda. |
| `nome` | Como a pessoa aparece. Enter guarda. |

### Ícones

Estes já vêm no app: `tela` `parar-tela` `trocar` `inicio` `pro` `mais` `menos` `busca` `elo` `mic` `mic-mudo` `som` `surdo` `conversa` `sair` `estrela` `estrela-cheia` `gente` `ajustes` `lua` `sol` `fechar` `copiar` `grade` `cheia` `enviar` `certo` `lateral-fecha` `lateral-abre` `minimizar` `maximizar` `cadeado` `globo` `baixar` `so-telas` `imagem` `lapis` `pessoa`.

Um SVG em `icones/` com um desses nomes troca o ícone **no app inteiro**, até nas peças prontas. Com outro nome, é um ícone novo. Desenhe em preto, com `viewBox="0 0 20 20"`: a cor vem do estilo. Um SVG com várias cores vai em `imagens/` e se usa com `imagem("nome.svg")`.

## Estilos

Medidas são números em pontos, `"50%"` ou `"auto"`. Uma opção com valor `()` é ignorada.

**Cores**: `"#rrggbb"`, `"#rrggbbaa"`, `"nada"`, ou o nome de uma cor do `tema.json`: `"destaque"`, `"tinta"`. Com `/`, vem a opacidade: `"destaque/30"`, `"#ff0000/50"`.

### Tamanho e posição

| Nome | O que faz |
|---|---|
| `largura` | |
| `altura` | |
| `largura_min` | |
| `largura_max` | |
| `altura_min` | |
| `altura_max` | |
| `cresce` | `true` ocupa o espaço que sobrar. Um número divide a sobra: 2 fica com o dobro de 1. |
| `encolhe` | `false` não deixa encolher quando falta espaço. |
| `proporcao` | Largura dividida pela altura: `16.0/9.0`. |
| `direcao` | `"linha"`, `"coluna"`, `"linha_ao_contrario"` ou `"coluna_ao_contrario"`. |
| `alinha` | No outro sentido da caixa: `"inicio"`, `"centro"`, `"fim"`, `"estica"` ou `"base"`. |
| `alinha_eu` | O mesmo, só para este filho. |
| `distribui` | No sentido da caixa: `"inicio"`, `"centro"`, `"fim"`, `"entre"`, `"volta"` ou `"igual"`. |
| `quebra` | `true` passa para a linha de baixo o que não couber. |
| `folga` | O espaço entre os filhos. |
| `folga_x` | |
| `folga_y` | |
| `dentro` | O espaço entre a borda e os filhos: `8`, `[vertical, horizontal]` ou `[cima, direita, baixo, esquerda]`. |
| `fora` | O espaço em volta, igual a `dentro`. |
| `colunas` | Arruma os filhos em uma grade com tantas colunas. |
| `ocupa` | Quantas colunas da grade este filho ocupa. |
| `topo` | Solta a caixa: ela fica por cima, a esta distância do topo de quem a contém. Quem vem depois fica na frente. |
| `baixo` | O mesmo, a partir de baixo. |
| `esquerda` | O mesmo, a partir da esquerda. |
| `direita` | O mesmo, a partir da direita. |
| `rola` | `"y"`, `"x"` ou `"xy"`. Precisa de um tamanho: use com `cresce` ou `altura`. |
| `no_fim` | `true` na lista de mensagens: ela acompanha a mensagem mais nova. |
| `esconde` | `true` corta o que passar da caixa. |

### Aparência

| Nome | O que faz |
|---|---|
| `fundo` | Uma cor, ou um degradê: `["#111", "#333"]` ou `["#111", "#333", 90]`, com o ângulo. |
| `borda` | A cor da borda. |
| `borda_largura` | Um número ou os quatro lados: `[0, 0, 2, 0]`. |
| `borda_tracejada` | `true` |
| `cantos` | O raio dos cantos: um número, ou `[cima_esquerda, cima_direita, baixo_direita, baixo_esquerda]`. |
| `corte` | Corta os cantos em diagonal, na mesma ordem de `cantos`: `[0, 12, 0, 12]`. |
| `forma` | Um polígono, com pontos em porcentagem da caixa: `[[0,0],[100,0],[92,100],[8,100]]`. |
| `sombra` | `#{ cor: "#000", x: 0, y: 8, desfoque: 24, espalha: 0, dentro: false }`, ou uma lista delas. |
| `brilho` | Uma cor: um halo em volta, como neon. |
| `opacidade` | De 0 a 1. |
| `cor` | A cor do texto e do ícone. Os textos dentro da caixa também seguem. |
| `tamanho` | O tamanho da letra. |
| `peso` | De 100 a 900. 400 é normal, 700 é negrito. |
| `fonte` | O nome de uma fonte da pasta `fontes` ou do computador. É o nome da família, não o do arquivo. Em fonte variável, só o peso padrão funciona: prefira um arquivo por peso. |
| `italico` | `true` |
| `sublinhado` | `true` |
| `riscado` | `true` |
| `espaco_linha` | Quantas vezes o tamanho da letra: `1.4`. |
| `texto` | `"esquerda"`, `"centro"` ou `"direita"`. |
| `corta` | `true` deixa em uma linha, com reticências. |
| `linhas` | O máximo de linhas do texto. |
| `lado` | O tamanho de `icone`, `foto` e `bicho`. |
| `ajuste` | Como a imagem ocupa a caixa: `"cobrir"`, `"caber"` ou `"esticar"`. |
| `cheio` | Em `botao`: `true` é o botão principal. |

`corte` e `forma` valem para o fundo e a borda; o que está dentro não é cortado. `sombra` e `brilho` seguem o retângulo.

### Mouse e movimento

| Nome | O que faz |
|---|---|
| `clique` | Uma ação: `"mic"`, `acao("ir", "inicio")`, ou várias: `[acao("ir", "chamada"), acao("mic")]`. |
| `clique_duplo` | |
| `clique_direito` | |
| `dica` | O texto que aparece ao parar o mouse. |
| `cursor` | `"mao"` ou `"seta"`. |
| `passa` | A aparência com o mouse em cima: `#{ fundo: "ficha" }`. |
| `aperta` | A aparência enquanto se aperta. |
| `grupo` | `true` avisa os de dentro quando o mouse está em cima desta caixa. |
| `passa_grupo` | A aparência deste quando o mouse está no `grupo` que o contém. |
| `arrasta` | `true` move a janela, para barras de título. |
| `anima` | O nome de um movimento, ou `#{ tipo: "pulsa", dura: 900 }`, em milésimos de segundo. |
| `id` | Um nome fixo. Use em listas que mudam de ordem, para a rolagem e a animação ficarem com o item certo. |

| Movimento | O que faz |
|---|---|
| `aparece` | Surge aos poucos, uma vez. |
| `sobe` | Surge vindo de baixo. |
| `desce` | Surge vindo de cima. |
| `da_esquerda` | |
| `da_direita` | |
| `pulsa` | A opacidade vai e volta, sem parar. |
| `pisca` | Some e aparece. |
| `treme` | Quase sempre parado, com um tranco de vez em quando. |
| `gira` | Só em `icone`. |

Os que não param gastam a placa de vídeo: use em um ou dois lugares pequenos. Eles param sozinhos quando a janela não está em uso.

## Ações

| Nome | O que faz |
|---|---|
| `ir` | `acao("ir", "inicio")`, `"ajustes"` ou `"chamada"`. |
| `entrar` | Entra em uma sala: `acao("entrar", s.codigo)`. Só vale para salas que estão em `g`. |
| `entrar_digitado` | Entra na sala escrita no campo `busca`. |
| `criar_sala` | Cria a sala com o nome do campo `sala`. |
| `sala_rapida` | Cria uma sala privada na hora. |
| `mostrar_minha_tela` | Cria uma sala e já abre a escolha da tela. |
| `sala_publica` | A próxima sala criada será pública. |
| `sala_privada` | A próxima sala criada será privada. |
| `mic_ao_entrar` | Liga ou desliga entrar com o microfone aberto. |
| `favoritar` | Põe ou tira dos favoritos: `acao("favoritar", s.codigo)`. |
| `esquecer` | Tira uma sala das recentes: `acao("esquecer", s.codigo)`. Sem o código, tira todas. |
| `copiar_link` | Copia o link da sala em que se está. |
| `mic` | Liga ou desliga o microfone. |
| `vozes` | Cala ou volta a ouvir as vozes. |
| `tela` | Mostra a tela ou para de mostrar. |
| `trocar_tela` | Escolhe outra tela sem parar. |
| `ajustar_tela` | Abre os ajustes da tela que está no ar. |
| `previa` | Mostra ou esconde a própria tela na chamada. |
| `conversa` | Abre ou fecha a conversa. |
| `enviar` | Manda o que está no campo `mensagem`. |
| `grade` | Alterna entre grade e um quadro grande. |
| `so_telas` | Mostra só telas e câmeras, ou todo mundo. |
| `tela_cheia` | Entra e sai da tela cheia. |
| `sair` | Sai da chamada. |
| `focar` | Põe um quadro em destaque: `acao("focar", q.id, q.canal)`. |
| `fechar_quadro` | Deixa de ver uma transmissão, ou volta a ver: `acao("fechar_quadro", q.id, q.canal)`. |
| `mudo` | Cala ou volta a ouvir um quadro: `acao("mudo", q.id, q.canal)`. |
| `volume` | Abre os volumes de uma pessoa: `acao("volume", q.id)`. |
| `encolher_lateral` | Encolhe ou abre a barra lateral padrão. |
| `claro_escuro` | Volta às cores de fábrica, trocando entre claro e escuro. |
| `tema_padrao` | Deixa de usar este tema. |
| `perfil` | Abre o perfil da conta. |
| `pro` | Abre a página do Go Live Pro. |
| `atualizar` | Instala a versão nova. |
| `guardar` | Guarda um valor em `g.memoria`: `acao("guardar", "aba", "salas")`. |
| `alternar` | Troca um valor de `g.memoria` entre verdadeiro e falso: `acao("alternar", "menu")`. |
| `minimizar` | Minimiza a janela. |
| `maximizar` | Maximiza a janela ou volta ao tamanho de antes. |
| `fechar_janela` | Fecha a janela. |

`g.memoria` é do seu tema: serve para abas, menus que abrem e o que mais precisar lembrar enquanto o app está aberto. Um valor que ainda não existe é `()`, então comece assim: `let aba = g.memoria.aba ?? "salas";`.

## O estado: `g`

Um exemplo completo, com alguém na sala. Fora de uma chamada, `g.chamada` é `()`. `g.recado` e `g.atualizacao` são `()` quando não há nenhum.

```json
{
  "versao": "0.4.0",
  "pagina": "chamada",
  "largura": 1230,
  "altura": 770,
  "moldura": true,
  "escuro": true,
  "hora": "21:47",
  "lateral_curta": false,
  "eu": { "nome": "Ana", "conta": true },
  "busca": "",
  "nova": { "nome": "", "publica": false, "codigo": "priv-sala-000000" },
  "mic_ao_entrar": false,
  "salas": [
    { "codigo": "noite-de-filme", "nome": "noite-de-filme", "descricao": "Sessão das dez", "pessoas": 4, "telas": 1, "favorita": true },
    { "codigo": "estudos", "nome": "estudos", "descricao": "", "pessoas": 1, "telas": 0, "favorita": false }
  ],
  "salas_estado": "prontas",
  "favoritas": [ { "codigo": "noite-de-filme", "nome": "noite-de-filme" } ],
  "recentes": [ { "codigo": "priv-turma-123456", "nome": "turma", "quando": "Há 2 h" } ],
  "recado": "Link copiado.",
  "atualizacao": { "versao": "0.5.0", "acao": "Atualizar agora" },
  "memoria": {},
  "chamada": {
    "sala": "priv-turma-123456",
    "nome": "turma",
    "entrou": true,
    "voltando": false,
    "favorita": false,
    "mic": true,
    "vozes": true,
    "tela": false,
    "escolhendo": false,
    "previa": true,
    "grade": false,
    "so_telas": false,
    "conversa_aberta": true,
    "nao_lidas": 0,
    "escrevendo": "",
    "pessoas": [
      { "id": "eu", "nome": "Ana", "eu": true, "mic": true, "fala": false, "tela": false, "camera": false },
      { "id": "p1", "nome": "Bia", "eu": false, "mic": true, "fala": true, "tela": true, "camera": false }
    ],
    "quadros": [
      { "id": "p1", "canal": "screen", "nome": "Bia", "rotulo": "Tela de Bia", "eu": false, "imagem": true, "mic": true, "fala": false, "mudo": false, "volume": 100, "grande": true },
      { "id": "p1", "canal": "mic", "nome": "Bia", "rotulo": "Bia", "eu": false, "imagem": false, "mic": true, "fala": true, "mudo": false, "volume": 100, "grande": false },
      { "id": "p0", "canal": "mic", "nome": "Ana", "rotulo": "Você", "eu": true, "imagem": false, "mic": true, "fala": false, "mudo": false, "volume": null, "grande": false }
    ],
    "fechadas": [ { "id": "p1", "canal": "file1", "rotulo": "Arquivo de Bia" } ],
    "mensagens": [
      { "nome": "Bia", "eu": false, "texto": "Já começou?", "anexos": 0, "hora": "21:45", "junto": false },
      { "nome": "Ana", "eu": true, "texto": "Agora!", "anexos": 0, "hora": "21:46", "junto": false }
    ]
  }
}
```

- `pagina` é `inicio`, `ajustes` ou `chamada`. Dá para estar em uma chamada (`g.chamada != ()`) olhando outra página.
- `salas_estado` é `buscando`, `prontas` ou `sem_conexao`.
- `chamada.entrou` é falso enquanto a sala não responde. Mostre algo como "Entrando" e um botão com a ação `sair`.
- `canal` diz o que o quadro mostra: `mic` é só a pessoa, `camera` a câmera, `screen` a tela, e há `screen2`, `camera2`, `file1`...
- `imagem` é verdadeiro quando há vídeo. `rotulo` é o nome já pronto para mostrar.
- `grande` marca o quadro em destaque. Nenhum fica marcado quando `chamada.grade` é verdadeiro.
- `junto` diz que a mensagem é da mesma pessoa que a anterior.
- Vêm até 100 mensagens e 300 salas.

## A chamada, do zero

O jeito mais simples é usar `peca("palco")` e refazer o resto. Para refazer também os quadros:

```rhai
fn desenhar_chamada(g) {
    let ch = g.chamada;
    let grande = ch.quadros.filter(|q| q.grande);
    let outros = ch.quadros.filter(|q| !q.grande);
    coluna(#{ altura: "100%", dentro: 12, folga: 12 }, [
        linha(#{ cresce: true, folga: 12, alinha: "estica" }, [
            coluna(#{ cresce: 3, folga: 12 }, grande.map(|q| caixa(#{ cresce: true }, [ quadro(q.id, q.canal, #{ altura: "100%" }) ]))),
            coluna(#{ cresce: 1, folga: 8, rola: "y" }, outros.map(|q| quadro(q.id, q.canal, #{ altura: 120 }))),
        ]),
        linha(#{ distribui: "centro", folga: 10 }, [
            botao(if ch.mic { "Microfone ligado" } else { "Mudo" }, "mic", #{ cheio: ch.mic }),
            botao(if ch.vozes { "Vozes" } else { "Sem vozes" }, "vozes"),
            botao(if ch.tela { "Parar tela" } else { "Mostrar tela" }, "tela"),
            botao("Conversa", "conversa"),
            botao("Sair", "sair", #{ cor: "perigo" }),
        ]),
        if ch.conversa_aberta { peca("conversa", #{ altura: 220 }) },
    ])
}

fn desenhar_quadro(g, q) {
    caixa(#{ altura: "100%", fundo: "video", cantos: 10, esconde: true, clique: acao("focar", q.id, q.canal), clique_direito: if !q.eu { acao("volume", q.id) } }, [
        if q.imagem {
            video(q.id, q.canal, #{ altura: "100%", largura: "100%" })
        } else {
            coluna(#{ altura: "100%", alinha: "centro", distribui: "centro" }, [ foto(if q.eu { "eu" } else { q.id }, #{ lado: 72, cantos: 36 }) ])
        },
        linha(#{ baixo: 8, esquerda: 8, folga: 6, dentro: [4, 8], cantos: 6, fundo: "sobre_video", cor: "texto_video" }, [
            icone(if q.mic { "mic" } else { "mic-mudo" }, #{ lado: 14, cor: "texto_video" }),
            curto(q.rotulo, 24),
        ]),
        if q.fala { caixa(#{ topo: 0, baixo: 0, esquerda: 0, direita: 0, borda: "fala", borda_largura: 2, cantos: 10 }) },
    ])
}
```

Só chega pela rede a imagem que está na tela, no tamanho em que aparece: um `quadro` ou `video` pequeno gasta pouco.

## Limites

O código tem 0,15 segundo para desenhar cada parte, 4000 caixas por parte e 32 caixas uma dentro da outra. Um tema pode ter até 40 MB. SVGs não podem ter outras imagens dentro. Uma fonte não pode ter o nome `Outfit`, que é a do app. Se uma parte falhar, o app usa a dele e mostra o erro em cima da janela.
