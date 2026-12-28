// Um fim de tarde na fronteira: menu de letras grandes sobre o deserto e as salas em cartazes de procurado.

const CREME = "#f3e8d0";
const SANGUE = "#a3201c";
const TINTA = "#2a1a10";
const LETRA = "Rye";

fn desenhar_fundo(g) {
    caixa(#{ altura: "100%", fundo: "#0c0a09" }, [
        imagem("noite.jpg", #{ topo: 0, baixo: 0, esquerda: 0, direita: 0, opacidade: if g.pagina == "inicio" { 1.0 } else { 0.4 } }),
        caixa(#{ topo: 0, baixo: 0, esquerda: 0, largura: "55%", fundo: ["#0c0a09/92", "#0c0a09/0", 90] }),
    ])
}

fn desenhar_moldura(g) {
    linha(#{ altura: 34, dentro: [0, 10, 0, 22] }, [
        caixa(#{ cresce: true, altura: "100%", arrasta: true }),
        janela("minimizar", "minimizar"), janela("maximizar", "maximizar"), janela("fechar", "fechar_janela"),
    ])
}

fn janela(desenho, faz) {
    linha(#{ largura: 32, altura: 26, distribui: "centro", clique: faz, passa: #{ fundo: global::SANGUE } }, [ icone(desenho, #{ lado: 14, cor: "suave" }) ])
}

fn desenhar_tela(g) {
    linha(#{ altura: "100%", alinha: "estica", dentro: [if g.moldura { 0 } else { 18 }, 24, 0, 24], folga: 24 }, [
        menu(g),
        caixa(#{ cresce: true }, [
            if g.pagina == "chamada" { acampamento(g) } else if g.pagina == "ajustes" { ajustes(g) } else { mural(g) },
        ]),
    ])
}

fn menu(g) {
    coluna(#{ largura: if g.largura > 1000 { 270 } else { 210 }, folga: 4, dentro: [10, 0, 6, 0] }, [
        texto("Go Live", #{ fonte: global::LETRA, tamanho: 40, cor: global::CREME, espaco_linha: 1.1 }),
        linha(#{ folga: 8, fora: [2, 0, 18, 2] }, [ risco(), icone("ferradura", #{ lado: 16, cor: global::SANGUE }), risco() ]),
        item(g, "inicio", "Mural", acao("ir", "inicio")),
        if g.chamada != () { item(g, "chamada", "Acampamento", acao("ir", "chamada")) },
        item(g, "ajustes", "Alforje", acao("ir", "ajustes")),
        if g.atualizacao != () { texto(g.atualizacao.acao + " (" + g.atualizacao.versao + ")", #{ cor: "#f0b79a", dentro: [8, 14], sublinhado: true, clique: "atualizar" }) },
        espaco(),
        coluna(#{ rola: "y", altura_max: 190, folga: 2 }, trilhas(g)),
        linha(#{ folga: 12, dentro: [10, 4], borda: "#f0e3c4/30", borda_largura: [1, 0, 0, 0], clique: acao("ir", "ajustes") }, [
            foto("eu", #{ lado: 44, cantos: 22 }),
            coluna(#{ cresce: true }, [
                texto(if g.eu.nome == "" { "Forasteiro" } else { g.eu.nome }, #{ peso: 600, tamanho: 18, corta: true }),
                texto(if g.eu.conta { "Conhecido na região" } else { "De passagem" }, #{ tamanho: 13, italico: true, cor: "fraca" }),
            ]),
            texto(g.hora, #{ cor: "fraca" }),
        ]),
    ])
}

fn risco() { caixa(#{ cresce: true, altura: 1, fundo: "#f0e3c4/40" }) }

fn item(g, pagina, nome, faz) {
    let aqui = g.pagina == pagina;
    caixa(#{ altura: 50, clique: faz, grupo: true }, [
        if aqui { imagem("traco.svg", #{ topo: 0, baixo: 0, esquerda: -10, direita: 0, ajuste: "esticar", anima: "da_esquerda" }) },
        linha(#{ altura: 50, dentro: [0, 14] }, [ texto(nome, #{ fonte: global::LETRA, tamanho: 24, cor: if aqui { "#fff5e4" } else { "#dccfb4" }, passa_grupo: #{ cor: "#ffffff" } }) ]),
    ])
}

fn trilhas(g) {
    let l = [];
    for s in g.favoritas { l.push(trilha(s, "estrela-cheia")); }
    let ja = g.favoritas.map(|s| s.codigo);
    for s in g.recentes { if l.len() < 14 && !(s.codigo in ja) { l.push(trilha(s, "ferradura")); } }
    if !l.is_empty() { l.insert(0, texto("Trilhas conhecidas", #{ italico: true, cor: "fraca", tamanho: 14, dentro: [0, 4, 4, 4] })); }
    l
}

fn trilha(s, desenho) {
    linha(#{ folga: 10, dentro: [4, 6], encolhe: false, clique: acao("entrar", s.codigo), passa: #{ fundo: "#f0e3c4/16" } }, [
        icone(desenho, #{ lado: 14, cor: "#c89b4a" }), texto(s.nome, #{ cresce: true, corta: true }),
    ])
}

// Uma folha de papel velho.
fn papel(estilo, filhos) {
    caixa(#{ cor: global::TINTA, sombra: #{ cor: "#000/70", y: 10, desfoque: 24 } } + estilo, [
        imagem("papel.jpg", #{ topo: 0, baixo: 0, esquerda: 0, direita: 0, ajuste: "esticar" }),
        filhos,
    ])
}

fn carimbo(nome, faz, cheio) {
    linha(#{
        altura: 42, dentro: [0, 20], distribui: "centro", fonte: global::LETRA, tamanho: 16, clique: faz,
        fundo: if cheio { global::SANGUE }, cor: if cheio { "#fff5e4" } else { global::TINTA }, borda: if cheio { "#5e0f0c" } else { "#2a1a10/70" }, borda_largura: 2,
        passa: #{ fundo: if cheio { "#7d1613" } else { "#2a1a10/15" } }, aperta: #{ opacidade: 0.7 },
    }, [ nome ])
}

fn mural(g) {
    coluna(#{ altura: "100%", folga: 18, rola: "y" }, [
        papel(#{ encolhe: false }, [
            coluna(#{ dentro: [20, 28, 24, 28], folga: 12 }, [
                linha(#{ folga: 16, quebra: true }, [
                    coluna(#{ cresce: true, largura_min: 250, folga: 8 }, [
                        texto("Seguir uma trilha", #{ fonte: global::LETRA, tamanho: 20 }),
                        linha(#{ folga: 8 }, [ campo("busca", #{ cresce: true, altura: 42 }), carimbo("Entrar", "entrar_digitado", true) ]),
                    ]),
                    coluna(#{ cresce: true, largura_min: 250, folga: 8 }, [
                        texto("Armar acampamento", #{ fonte: global::LETRA, tamanho: 20 }),
                        linha(#{ folga: 8 }, [ campo("sala", #{ cresce: true, altura: 42 }), carimbo("Armar", "criar_sala", true) ]),
                    ]),
                ]),
                linha(#{ folga: 18, quebra: true, tamanho: 15 }, [
                    opcao("Privado", !g.nova.publica, "sala_privada"), opcao("Público", g.nova.publica, "sala_publica"),
                    opcao("Chegar com o microfone ligado", g.mic_ao_entrar, "mic_ao_entrar"),
                    espaco(),
                    texto("Mostrar minha tela", #{ sublinhado: true, clique: "mostrar_minha_tela", passa: #{ cor: global::SANGUE } }),
                    texto("Acampamento rápido", #{ sublinhado: true, clique: "sala_rapida", passa: #{ cor: global::SANGUE } }),
                ]),
            ]),
        ]),
        cartazes(g),
    ])
}

fn opcao(nome, sim, faz) {
    linha(#{ folga: 8, clique: faz }, [
        linha(#{ largura: 18, altura: 18, distribui: "centro", borda: global::TINTA, borda_largura: 2 }, [ if sim { icone("fechar", #{ lado: 14, cor: global::SANGUE }) } ]),
        nome,
    ])
}

fn cartazes(g) {
    if g.salas.is_empty() {
        return coluna(#{ cresce: true, alinha: "centro", distribui: "centro", folga: 8 }, [
            icone("ferradura", #{ lado: 60, cor: "#f0e3c4/60" }),
            texto(if g.salas_estado == "buscando" { "Procurando rastros..." } else if g.salas_estado == "sem_conexao" { "O telégrafo está mudo" } else { "Ninguém no mural hoje" }, #{ fonte: global::LETRA, tamanho: 24, cor: global::CREME }),
        ]);
    }
    let procura = g.busca.to_lower();
    let l = g.salas.filter(|s| s.codigo.contains(procura) || s.descricao.to_lower().contains(procura));
    caixa(#{ colunas: if g.largura > 1240 { 4 } else if g.largura > 940 { 3 } else { 2 }, folga: 18, encolhe: false, dentro: [0, 6, 16, 0] }, l.map(|s| cartaz(s)))
}

fn cartaz(s) {
    papel(#{ clique: acao("entrar", s.codigo), passa: #{ opacidade: 0.9 } }, [
        coluna(#{ dentro: [16, 16, 14, 16], alinha: "centro", folga: 5 }, [
            texto("PROCURA-SE", #{ fonte: global::LETRA, tamanho: 23 }),
            texto("companhia para", #{ italico: true, tamanho: 14 }),
            bicho(s.codigo, #{ lado: 78, cantos: 0, fora: [4, 0] }),
            texto(s.nome, #{ fonte: global::LETRA, tamanho: 16, corta: true, largura: "100%", texto: "centro" }),
            texto(if s.descricao == "" { "Sem mais notícias" } else { s.descricao }, #{ tamanho: 14, corta: true, largura: "100%", texto: "centro" }),
            caixa(#{ largura: "80%", altura: 1, fundo: "#2a1a10/60" }),
            texto((if s.pessoas == 1 { "1 cabeça" } else { `${s.pessoas} cabeças` }) + if s.telas > 0 { `, ${s.telas} na tela` } else { "" }, #{ peso: 600, tamanho: 16 }),
        ]),
        linha(#{ topo: 10, direita: 8, dentro: 4, dica: "Favorita", clique: acao("favoritar", s.codigo) }, [ icone(if s.favorita { "estrela-cheia" } else { "estrela" }, #{ lado: 18, cor: global::SANGUE }) ]),
    ])
}

fn ajustes(g) {
    coluna(#{ altura: "100%", folga: 10 }, [
        texto("Alforje", #{ fonte: global::LETRA, tamanho: 30, cor: global::CREME }),
        caixa(#{ cresce: true, esconde: true, fundo: "#120e0c/88", borda: "#f0e3c4/25" }, [ peca("ajustes", #{ altura: "100%" }) ]),
    ])
}

fn acampamento(g) {
    let ch = g.chamada;
    if !ch.entrou {
        return coluna(#{ altura: "100%", alinha: "centro", distribui: "centro", folga: 16 }, [
            icone("ferradura", #{ lado: 70, cor: global::CREME, anima: "pulsa" }),
            texto("Cavalgando até lá", #{ fonte: global::LETRA, tamanho: 30, cor: global::CREME }),
            texto("Se abrir uma verificação do Go Live, conclua nela.", #{ italico: true, cor: "fraca" }),
            texto("Dar meia-volta", #{ sublinhado: true, clique: "sair", cor: "#f0b79a" }),
        ]);
    }
    coluna(#{ altura: "100%", folga: 12 }, [
        linha(#{ folga: 16 }, [
            texto(ch.nome, #{ fonte: global::LETRA, tamanho: 26, cor: global::CREME, corta: true }),
            texto(if ch.voltando { "Perdemos o rastro, voltando" } else if ch.pessoas.len() == 1 { "Só você junto ao fogo" } else { `${ch.pessoas.len()} junto ao fogo` }, #{ italico: true, cor: if ch.voltando { "perigo" } else { "fraca" } }),
            espaco(),
            linha(#{ dica: "Copiar o link", folga: 6, clique: "copiar_link", passa: #{ cor: "#fff" } }, [ icone("copiar", #{ lado: 16 }), "Chamar o bando" ]),
            linha(#{ dica: "Tela cheia", clique: "tela_cheia" }, [ icone("cheia", #{ lado: 17 }) ]),
        ]),
        linha(#{ cresce: true, folga: 14, alinha: "estica" }, [
            coluna(#{ cresce: true, folga: 8 }, [ peca("palco", #{ cresce: true }), peca("fechadas") ]),
            if ch.conversa_aberta { cartas(ch) },
        ]),
        linha(#{ distribui: "centro", folga: 6, dentro: [8, 0, 4, 0], borda: "#f0e3c4/30", borda_largura: [1, 0, 0, 0] }, [
            gesto(if ch.mic { "mic" } else { "mic-mudo" }, if ch.mic { "Falando" } else { "Calado" }, "mic", !ch.mic),
            gesto(if ch.vozes { "som" } else { "surdo" }, if ch.vozes { "Vozes" } else { "Sem vozes" }, "vozes", !ch.vozes),
            gesto(if ch.tela { "parar-tela" } else { "tela" }, if ch.tela { "Parar tela" } else if ch.escolhendo { "Escolhendo" } else { "Mostrar tela" }, "tela", ch.tela),
            if ch.tela { gesto("trocar", "Trocar", "trocar_tela", false) },
            if ch.tela { gesto("ajustes", "Ajustar", "ajustar_tela", false) },
            gesto("grade", if ch.grade { "Destacar" } else { "Grade" }, "grade", false),
            gesto("so-telas", if ch.so_telas { "Todos" } else { "Só telas" }, "so_telas", false),
            gesto("conversa", if ch.nao_lidas > 0 { `Cartas (${ch.nao_lidas})` } else { "Cartas" }, "conversa", ch.nao_lidas > 0),
            gesto("sair", "Partir", "sair", true),
        ]),
    ])
}

fn gesto(desenho, nome, faz, forte) {
    let cor = if forte { "#f0b79a" } else { "suave" };
    coluna(#{ largura: 98, encolhe: true, altura: 54, alinha: "centro", distribui: "centro", folga: 2, clique: faz, passa: #{ fundo: "#a3201c/60" }, aperta: #{ opacidade: 0.7 } }, [
        icone(desenho, #{ cor: cor, lado: 20 }), texto(nome, #{ tamanho: 14, cor: cor, corta: true }),
    ])
}

fn cartas(ch) {
    papel(#{ largura: 290 }, [
        coluna(#{ altura: "100%", dentro: 16, folga: 8 }, [
            texto("Cartas", #{ fonte: global::LETRA, tamanho: 20 }),
            coluna(#{ cresce: true, rola: "y", no_fim: true, folga: 4 }, ch.mensagens.map(|m| {
                coluna(#{ encolhe: false, fora: [if m.junto { 0 } else { 6 }, 0, 0, 0] }, [
                    if !m.junto { texto((if m.eu { "Você" } else { m.nome }) + ", " + m.hora, #{ peso: 600, tamanho: 14, cor: if m.eu { "#7d1613" } else { global::TINTA } }) },
                    if m.texto != "" { m.texto },
                    if m.anexos > 0 { texto(`${m.anexos} anexo(s), veja no site`, #{ tamanho: 13, italico: true }) },
                ])
            })),
            linha(#{ folga: 6 }, [ campo("mensagem", #{ cresce: true }), linha(#{ dentro: 8, clique: "enviar", dica: "Enviar" }, [ icone("enviar", #{ cor: global::SANGUE }) ]) ]),
        ]),
    ])
}

fn desenhar_quadro(g, q) {
    let borda = if q.fala { "#e2b04a" } else { "#5b4a3a" };
    caixa(#{ altura: "100%", dentro: 5, fundo: ["#3a2a1d", "#1f1510"], borda: borda, borda_largura: 2, clique: acao("focar", q.id, q.canal), clique_duplo: if q.imagem { [acao("focar", q.id, q.canal), acao("tela_cheia")] }, clique_direito: if !q.eu { acao("volume", q.id) } }, [
        caixa(#{ altura: "100%", esconde: true, fundo: if q.imagem { "#000" } else { "#120e0c" } }, [
            if q.imagem {
                video(q.id, q.canal, #{ altura: "100%", largura: "100%" })
            } else {
                linha(#{ altura: "100%", distribui: "centro" }, [ foto(if q.eu { "eu" } else { q.id }, #{ lado: if q.grande { 150 } else { 80 }, cantos: 75 }) ])
            },
            linha(#{ baixo: 0, esquerda: 0, folga: 6, dentro: [3, 12, 3, 8], fundo: "#0c0a09/85", cor: "#fff5e4", tamanho: 15 }, [
                icone(if q.mic { "mic" } else { "mic-mudo" }, #{ lado: 14, cor: if q.mic { "#e2b04a" } else { "#ff7b66" } }), curto(q.rotulo, 26),
            ]),
            if !q.eu {
                linha(#{ topo: 4, direita: 4, folga: 4 }, [
                    linha(#{ dentro: 5, fundo: if q.mudo { global::SANGUE } else { "#0c0a09/85" }, dica: if q.mudo { "Voltar a ouvir" } else { "Calar para mim" }, clique: acao("mudo", q.id, q.canal) }, [ icone(if q.mudo { "surdo" } else { "som" }, #{ lado: 15, cor: "#fff5e4" }) ]),
                    if q.imagem { linha(#{ dentro: 5, fundo: "#0c0a09/85", dica: "Fechar esta transmissão", clique: acao("fechar_quadro", q.id, q.canal), passa: #{ fundo: global::SANGUE } }, [ icone("fechar", #{ lado: 15, cor: "#fff5e4" }) ]) },
                ])
            },
            if q.eu && q.imagem { linha(#{ topo: 4, direita: 4, dentro: [2, 10], tamanho: 14, fundo: "#0c0a09/85", clique: "previa" }, [ "Esconder" ]) },
        ]),
    ])
}

fn desenhar_recado(g) {
    papel(#{ largura_max: 600, anima: "desce" }, [ texto(g.recado, #{ dentro: [14, 30], tamanho: 18, peso: 600 }) ])
}
