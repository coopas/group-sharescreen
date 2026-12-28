// Uma tela de rua em 2077: amarelo de alerta, ciano de sistema, cantos cortados e a cidade ao fundo.

const AMARELO = "#fcee0a";
const CIANO = "#00f0ff";
const VERMELHO = "#ff003c";
const TITULO = "Placa Neon";

fn desenhar_fundo(g) {
    caixa(#{ altura: "100%" }, [
        imagem("cidade.svg", #{ topo: 0, baixo: 0, esquerda: 0, direita: 0, opacidade: if g.pagina == "chamada" { 0.35 } else { 0.8 } }),
        imagem("linhas.png", #{ topo: 0, baixo: 0, esquerda: 0, direita: 0, ajuste: "esticar", opacidade: 0.55 }),
    ])
}

fn desenhar_moldura(g) {
    linha(#{ altura: 34, dentro: [0, 10, 0, 18], folga: 4 }, [
        texto("SESSÃO SEGURA // CANAL ABERTO", #{ tamanho: 11, cor: "#00f0ff/70", cresce: true, arrasta: true, corta: true }),
        janela("minimizar", "minimizar"), janela("maximizar", "maximizar"), janela("fechar", "fechar_janela"),
    ])
}

fn janela(desenho, faz) {
    linha(#{ largura: 30, altura: 24, distribui: "centro", clique: faz, passa: #{ fundo: global::VERMELHO } }, [ icone(desenho, #{ lado: 14, cor: "suave" }) ])
}

fn desenhar_tela(g) {
    coluna(#{ altura: "100%", dentro: [if g.moldura { 2 } else { 14 }, 18, 0, 18], folga: 12 }, [
        cabecalho(g),
        caixa(#{ cresce: true }, [
            if g.pagina == "chamada" { sala(g) } else if g.pagina == "ajustes" { sistema(g) } else { rede(g) },
        ]),
    ])
}

fn cabecalho(g) {
    linha(#{ altura: 54, folga: 10, alinha: "estica" }, [
        linha(#{ dentro: [0, 26, 0, 16], folga: 10, corte: [0, 0, 18, 0], fundo: global::AMARELO, cor: "#000" }, [
            icone("alvo", #{ cor: "#000", lado: 22 }),
            texto("GO LIVE", #{ fonte: global::TITULO, tamanho: 20, peso: 900 }),
        ]),
        aba(g, "inicio", "REDE"),
        if g.chamada != () { aba(g, "chamada", "SALA: " + curto(g.chamada.nome, 14).to_upper()) },
        aba(g, "ajustes", "SISTEMA"),
        espaco(),
        if g.atualizacao != () {
            linha(#{ dentro: [0, 16], corte: [10, 0, 10, 0], fundo: global::VERMELHO, cor: "#fff", peso: 700, dica: g.atualizacao.acao, clique: "atualizar" }, [ "VERSÃO " + g.atualizacao.versao ])
        },
        linha(#{ dentro: [0, 14, 0, 20], folga: 12, corte: [0, 0, 0, 18], fundo: "#0c0f18/90", borda: "#00f0ff/40", clique: acao("ir", "ajustes") }, [
            if g.largura > 980 {
                coluna(#{ alinha: "fim" }, [
                    texto(curto(g.eu.nome, 18).to_upper(), #{ peso: 700, tamanho: 15 }),
                    texto(if g.eu.conta { "ID VERIFICADO" } else { "SEM REGISTRO" }, #{ tamanho: 11, cor: if g.eu.conta { global::CIANO } else { "fraca" } }),
                ])
            },
            foto("eu", #{ lado: 34, cantos: 0 }),
            texto(g.hora, #{ fonte: global::TITULO, tamanho: 16, cor: global::AMARELO }),
        ]),
    ])
}

fn aba(g, pagina, nome) {
    let aqui = g.pagina == pagina;
    linha(#{
        dentro: [0, 20], corte: [0, 12, 0, 12], peso: 700, tamanho: 15,
        cor: if aqui { "#00161a" } else { global::CIANO },
        fundo: if aqui { global::CIANO } else { "#0c0f18/85" }, borda: "#00f0ff/60",
        passa: #{ fundo: if aqui { global::CIANO } else { "#00f0ff/25" } },
        clique: acao("ir", pagina),
    }, [ nome ])
}

// Uma placa com o canto cortado e o título na borda.
fn placa(nome, cor, estilo, filhos) {
    coluna(#{ corte: [0, 22, 0, 22], fundo: "#0a0c14/92", borda: cor + "/55", dentro: [14, 18, 18, 18], folga: 12 } + estilo, [
        linha(#{ folga: 10 }, [
            caixa(#{ largura: 22, altura: 4, fundo: cor }),
            texto(nome, #{ fonte: global::TITULO, peso: 700, tamanho: 13, cor: cor }),
            caixa(#{ cresce: true, altura: 1, fundo: cor + "/30" }),
        ]),
        filhos,
    ])
}

fn acionar(nome, faz, cor, tinta) {
    linha(#{
        altura: 46, dentro: [0, 24], distribui: "centro", corte: [0, 0, 14, 0], peso: 700, tamanho: 16,
        fundo: cor, cor: tinta, clique: faz, passa: #{ fundo: "#ffffff" }, aperta: #{ opacidade: 0.7 },
    }, [ nome ])
}

fn rede(g) {
    let largo = g.largura > 980;
    linha(#{ altura: "100%", alinha: "estica", folga: 14 }, [
        coluna(#{ largura: if largo { 380 } else { 320 }, folga: 14, rola: "y" }, [
            placa("CONEXÃO DIRETA", global::AMARELO, #{}, [
                campo("busca", #{ altura: 46, fundo: "#06070c", borda: "#fcee0a/50" }),
                acionar("CONECTAR", "entrar_digitado", global::AMARELO, "#000"),
            ]),
            placa("ABRIR CANAL", global::CIANO, #{}, [
                campo("sala", #{ altura: 46, fundo: "#06070c", borda: "#00f0ff/50" }),
                linha(#{ folga: 8 }, [ modo("PRIVADO", "sala_privada", !g.nova.publica), modo("PÚBLICO", "sala_publica", g.nova.publica) ]),
                texto("golive.nemtudo.me/watch/" + g.nova.codigo, #{ tamanho: 12, cor: "fraca", corta: true }),
                acionar("CRIAR SALA", "criar_sala", global::CIANO, "#00161a"),
            ]),
            placa("ATALHOS", global::VERMELHO, #{}, [
                linha_de_atalho("tela", "Transmitir minha tela", "mostrar_minha_tela"),
                linha_de_atalho("mais", "Sala rápida", "sala_rapida"),
                linha_de_atalho(if g.mic_ao_entrar { "mic" } else { "mic-mudo" }, if g.mic_ao_entrar { "Entrar falando: ligado" } else { "Entrar falando: desligado" }, "mic_ao_entrar"),
            ]),
        ]),
        placa(`SINAIS NA REDE [${g.salas.len()}]`, global::CIANO, #{ cresce: true }, [ sinais(g) ]),
        if largo { placa("MEMÓRIA", global::AMARELO, #{ largura: 250 }, [ memoria(g) ]) },
    ])
}

fn modo(nome, faz, aqui) {
    linha(#{ cresce: true, altura: 32, distribui: "centro", tamanho: 13, peso: 700, borda: "#00f0ff/50", fundo: if aqui { "#00f0ff/30" }, cor: if aqui { "#fff" } else { "fraca" }, clique: faz }, [ nome ])
}

fn linha_de_atalho(desenho, nome, faz) {
    linha(#{ altura: 36, folga: 12, dentro: [0, 10], borda_largura: [0, 0, 0, 3], borda: "#ff003c/70", clique: faz, passa: #{ fundo: "#ff003c/25" } }, [ icone(desenho, #{ cor: global::VERMELHO, lado: 18 }), nome ])
}

fn sinais(g) {
    if g.salas.is_empty() {
        let que = if g.salas_estado == "buscando" { "VARRENDO A REDE" } else if g.salas_estado == "sem_conexao" { "SINAL PERDIDO" } else { "NENHUM SINAL PÚBLICO" };
        return coluna(#{ cresce: true, alinha: "centro", distribui: "centro", folga: 14 }, [
            icone("alvo", #{ lado: 64, cor: global::CIANO }),
            texto(que, #{ fonte: global::TITULO, tamanho: 18, cor: global::CIANO }),
        ]);
    }
    let procura = g.busca.to_lower();
    let achados = g.salas.filter(|s| s.codigo.contains(procura) || s.descricao.to_lower().contains(procura));
    coluna(#{ cresce: true, rola: "y", folga: 8 }, achados.map(|s| sinal(s)))
}

fn sinal(s) {
    linha(#{
        folga: 14, dentro: [10, 14], altura_min: 62, encolhe: false, corte: [0, 0, 14, 0], fundo: "#00f0ff/8", borda: "#00f0ff/22", clique: acao("entrar", s.codigo),
        passa: #{ fundo: "#00f0ff/22", borda: global::CIANO },
    }, [
        bicho(s.codigo, #{ lado: 42, cantos: 0 }),
        coluna(#{ cresce: true }, [
            texto(s.nome.to_upper(), #{ peso: 700, tamanho: 17, corta: true }),
            texto(if s.descricao == "" { "sem descrição" } else { s.descricao }, #{ tamanho: 13, cor: "fraca", corta: true }),
        ]),
        contador("gente", s.pessoas, global::CIANO),
        if s.telas > 0 { contador("tela", s.telas, global::AMARELO) },
        linha(#{ dentro: 6, dica: "Guardar nos favoritos", clique: acao("favoritar", s.codigo) }, [ icone(if s.favorita { "estrela-cheia" } else { "estrela" }, #{ cor: if s.favorita { global::AMARELO } else { "fraca" } }) ]),
    ])
}

fn contador(desenho, n, cor) {
    linha(#{ folga: 6, cor: cor, peso: 700, tamanho: 17 }, [ icone(desenho, #{ lado: 16, cor: cor }), n ])
}

fn memoria(g) {
    let l = [];
    for s in g.favoritas { l.push(lembranca(s, "favorita", global::AMARELO)); }
    let ja = g.favoritas.map(|s| s.codigo);
    for s in g.recentes { if !(s.codigo in ja) { l.push(lembranca(s, s.quando, "suave")); } }
    if l.is_empty() { l.push(texto("Vazia. As salas em que você entrar ficam aqui.", #{ cor: "fraca" })); }
    coluna(#{ cresce: true, rola: "y", folga: 4 }, l)
}

fn lembranca(s, que, cor) {
    coluna(#{ dentro: [6, 10], encolhe: false, borda_largura: [0, 0, 0, 2], borda: cor, clique: acao("entrar", s.codigo), passa: #{ fundo: "#fcee0a/16" } }, [
        texto(s.nome, #{ peso: 700, corta: true }),
        texto(que, #{ tamanho: 12, cor: "fraca" }),
    ])
}

fn sistema(g) {
    placa("SISTEMA", global::AMARELO, #{ altura: "100%" }, [ caixa(#{ cresce: true, esconde: true }, [ peca("ajustes", #{ altura: "100%" }) ]) ])
}

fn sala(g) {
    let ch = g.chamada;
    if !ch.entrou {
        return coluna(#{ altura: "100%", alinha: "centro", distribui: "centro", folga: 18 }, [
            icone("alvo", #{ lado: 80, cor: global::AMARELO, anima: "gira" }),
            texto("INVADINDO O CANAL", #{ fonte: global::TITULO, tamanho: 26, peso: 900, cor: global::AMARELO }),
            texto("Se abrir uma verificação do Go Live, conclua nela.", #{ cor: "fraca" }),
            acionar("ABORTAR", "sair", global::VERMELHO, "#fff"),
        ]);
    }
    coluna(#{ altura: "100%", folga: 12 }, [
        linha(#{ cresce: true, folga: 12, alinha: "estica" }, [
            coluna(#{ cresce: true, folga: 10 }, [
                linha(#{ folga: 12 }, [
                    texto(ch.nome.to_upper(), #{ fonte: global::TITULO, tamanho: 18, peso: 700, cor: global::AMARELO, corta: true }),
                    linha(#{ folga: 6, tamanho: 13, cor: if ch.voltando { global::VERMELHO } else { "ok" } }, [
                        caixa(#{ largura: 8, altura: 8, fundo: if ch.voltando { global::VERMELHO } else { "ok" } }),
                        if ch.voltando { "RECONECTANDO" } else { "NO AR" },
                    ]),
                    espaco(),
                    linha(#{ dica: "Copiar o link da sala", folga: 6, clique: "copiar_link", cor: global::CIANO, passa: #{ cor: "#fff" } }, [ icone("copiar", #{ cor: global::CIANO, lado: 16 }), "LINK" ]),
                    linha(#{ dica: "Tela cheia", clique: "tela_cheia" }, [ icone("cheia", #{ cor: global::CIANO, lado: 16 }) ]),
                ]),
                peca("palco", #{ cresce: true }),
                peca("fechadas"),
            ]),
            if ch.conversa_aberta { mensagens(g) },
        ]),
        painel(ch),
    ])
}

fn mensagens(g) {
    placa("CONVERSA", global::CIANO, #{ largura: 290 }, [
        coluna(#{ cresce: true, rola: "y", no_fim: true, folga: 8 }, g.chamada.mensagens.map(|m| {
            coluna(#{ encolhe: false, dentro: [4, 10], borda_largura: [0, 0, 0, 2], borda: if m.eu { global::AMARELO } else { global::CIANO } }, [
                if !m.junto { texto((if m.eu { "VOCÊ" } else { m.nome.to_upper() }) + "  " + m.hora, #{ tamanho: 12, peso: 700, cor: if m.eu { global::AMARELO } else { global::CIANO } }) },
                if m.texto != "" { m.texto },
                if m.anexos > 0 { texto(`${m.anexos} anexo(s), veja no site`, #{ tamanho: 12, cor: "fraca" }) },
            ])
        })),
        linha(#{ folga: 8 }, [ campo("mensagem", #{ cresce: true, fundo: "#06070c", borda: "#00f0ff/50" }), linha(#{ dentro: 8, clique: "enviar", dica: "Enviar" }, [ icone("enviar", #{ cor: global::CIANO }) ]) ]),
    ])
}

fn painel(ch) {
    linha(#{ distribui: "centro", folga: 8 }, [
        tecla(if ch.mic { "mic" } else { "mic-mudo" }, if ch.mic { "MIC ABERTO" } else { "MUDO" }, "mic", if ch.mic { global::CIANO } else { global::VERMELHO }),
        tecla(if ch.vozes { "som" } else { "surdo" }, if ch.vozes { "VOZES" } else { "SEM VOZES" }, "vozes", if ch.vozes { global::CIANO } else { global::VERMELHO }),
        linha(#{ altura: 58, dentro: [0, 26], folga: 12, corte: [16, 0, 16, 0], fundo: if ch.tela { global::VERMELHO } else { global::AMARELO }, cor: if ch.tela { "#fff" } else { "#000" }, clique: "tela", passa: #{ fundo: "#ffffff" } }, [
            icone(if ch.tela { "parar-tela" } else { "tela" }, #{ lado: 22, cor: if ch.tela { "#fff" } else { "#000" } }),
            texto(if ch.tela { "CORTAR SINAL" } else if ch.escolhendo { "ESCOLHENDO" } else { "TRANSMITIR" }, #{ fonte: global::TITULO, peso: 900, tamanho: 15 }),
        ]),
        if ch.tela { tecla("trocar", "TROCAR", "trocar_tela", global::CIANO) },
        if ch.tela { tecla("ajustes", "AJUSTAR", "ajustar_tela", global::CIANO) },
        tecla("grade", if ch.grade { "DESTACAR" } else { "GRADE" }, "grade", global::CIANO),
        tecla("so-telas", if ch.so_telas { "TODOS" } else { "SÓ TELAS" }, "so_telas", global::CIANO),
        tecla("conversa", if ch.nao_lidas > 0 { `CONVERSA [${ch.nao_lidas}]` } else { "CONVERSA" }, "conversa", if ch.nao_lidas > 0 { global::AMARELO } else { global::CIANO }),
        tecla("sair", "DESCONECTAR", "sair", global::VERMELHO),
    ])
}

fn tecla(desenho, nome, faz, cor) {
    coluna(#{ altura: 58, largura: 98, encolhe: true, alinha: "centro", distribui: "centro", folga: 3, corte: [0, 10, 0, 10], fundo: "#0a0c14/92", borda: cor + "/45", clique: faz, passa: #{ fundo: cor + "/28", borda: cor }, aperta: #{ opacidade: 0.7 } }, [
        icone(desenho, #{ cor: cor }),
        texto(nome, #{ tamanho: 11, peso: 700, cor: cor, corta: true }),
    ])
}

fn desenhar_quadro(g, q) {
    let cor = if q.fala { global::AMARELO } else { "#00f0ff/35" };
    caixa(#{ altura: "100%", esconde: true, fundo: if q.imagem { "#000" } else { ["#0d1422", "#0a0c14"] }, grupo: true, clique: acao("focar", q.id, q.canal), clique_duplo: if q.imagem { [acao("focar", q.id, q.canal), acao("tela_cheia")] }, clique_direito: if !q.eu { acao("volume", q.id) } }, [
        if q.imagem {
            video(q.id, q.canal, #{ altura: "100%", largura: "100%" })
        } else {
            linha(#{ altura: "100%", distribui: "centro" }, [ caixa(#{ borda: cor, borda_largura: 2, dentro: 4 }, [ foto(if q.eu { "eu" } else { q.id }, #{ lado: if q.grande { 140 } else { 76 }, cantos: 0 }) ]) ])
        },
        caixa(#{ topo: 0, baixo: 0, esquerda: 0, direita: 0, borda: cor, borda_largura: if q.fala { 2 } else { 1 } }),
        linha(#{ baixo: 0, esquerda: 0, folga: 8, dentro: [4, 18, 4, 10], corte: [0, 12, 0, 0], fundo: if q.fala { global::AMARELO } else { "#05060c/88" }, cor: if q.fala { "#000" } else { "#fff" }, peso: 700, tamanho: 14 }, [
            icone(if q.mic { "mic" } else { "mic-mudo" }, #{ lado: 14, cor: if q.fala { "#000" } else if q.mic { global::CIANO } else { global::VERMELHO } }),
            curto(q.rotulo, 26),
        ]),
        if !q.eu {
            linha(#{ topo: 6, direita: 6, folga: 6 }, [
                linha(#{ dentro: 6, fundo: if q.mudo { global::VERMELHO } else { "#05060c/88" }, dica: if q.mudo { "Voltar a ouvir" } else { "Calar para mim" }, clique: acao("mudo", q.id, q.canal) }, [ icone(if q.mudo { "surdo" } else { "som" }, #{ lado: 15, cor: "#fff" }) ]),
                if q.imagem { linha(#{ dentro: 6, fundo: "#05060c/88", dica: "Fechar esta transmissão", clique: acao("fechar_quadro", q.id, q.canal), passa: #{ fundo: global::VERMELHO } }, [ icone("fechar", #{ lado: 15, cor: "#fff" }) ]) },
            ])
        },
        if q.eu && q.imagem { linha(#{ topo: 6, direita: 6, dentro: [3, 10], tamanho: 13, fundo: "#05060c/88", clique: "previa" }, [ "ESCONDER" ]) },
    ])
}

fn desenhar_recado(g) {
    linha(#{ dentro: [12, 26], corte: [0, 16, 0, 16], fundo: global::AMARELO, cor: "#000", peso: 700, tamanho: 16, largura_max: 620, anima: "desce" }, [ g.recado ])
}
