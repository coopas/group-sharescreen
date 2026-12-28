// Um tema com código, para você mudar. O guia inteiro está em LEIA-ME-CODIGO.md, na pasta de temas.
// Salve o arquivo e olhe o app: ele muda em até 2 segundos. O que deu errado aparece em erros.txt, aqui do lado.
//
// Apague qualquer função e o app volta a desenhar aquela parte do jeito dele.

const RAIO = 14;

// A janela inteira, menos o pé: um menu em cima e a página embaixo.
fn desenhar_tela(g) {
    coluna(#{ altura: "100%", dentro: [if g.moldura { 0 } else { 14 }, 16, 0, 16], folga: 12 }, [
        menu(g),
        caixa(#{ cresce: true, esconde: true, cantos: global::RAIO, fundo: ["folha_1", "folha_2"], borda: "borda" }, [
            peca(g.pagina, #{ altura: "100%" }),
        ]),
    ])
}

fn menu(g) {
    linha(#{ altura: 56, dentro: [0, 14], folga: 6, cantos: global::RAIO, fundo: "painel_1", borda: "borda" }, [
        texto("Go Live", #{ tamanho: 19, peso: 700, fora: [0, 14, 0, 0] }),
        aba(g, "inicio", "inicio", "Salas"),
        if g.chamada != () { aba(g, "chamada", "gente", curto(g.chamada.nome, 16)) },
        aba(g, "ajustes", "ajustes", "Ajustes"),
        espaco(),
        if g.atualizacao != () { botao(g.atualizacao.acao, "atualizar", #{ cheio: true }) },
        texto(g.hora, #{ cor: "fraca" }),
        linha(#{ folga: 8, dentro: 6, cantos: 10, clique: acao("ir", "ajustes"), passa: #{ fundo: "ficha" } }, [
            foto("eu", #{ lado: 30, cantos: 15 }),
            if g.largura > 900 { curto(g.eu.nome, 18) },
        ]),
    ])
}

fn aba(g, pagina, desenho, nome) {
    let aqui = g.pagina == pagina;
    let cor = if aqui { "destaque_texto" } else { "suave" };
    linha(#{
        folga: 8, dentro: [8, 12], cantos: 10, cor: cor,
        fundo: if aqui { "destaque_leve" },
        passa: #{ fundo: "ficha" },
        clique: acao("ir", pagina),
    }, [ icone(desenho, #{ cor: cor }), nome ])
}

// Os botões da chamada, em uma cápsula.
fn desenhar_controles(g) {
    let ch = g.chamada;
    linha(#{ distribui: "centro" }, [
        linha(#{ folga: 6, dentro: 6, cantos: 32, fundo: "cartao", borda: "borda" }, [
            redondo(if ch.mic { "mic" } else { "mic-mudo" }, "mic", !ch.mic, if ch.mic { "Microfone ligado" } else { "Microfone desligado" }),
            redondo(if ch.vozes { "som" } else { "surdo" }, "vozes", !ch.vozes, if ch.vozes { "Calar as vozes" } else { "Voltar a ouvir as vozes" }),
            redondo(if ch.tela { "parar-tela" } else { "tela" }, "tela", ch.tela, if ch.tela { "Parar de mostrar a tela" } else { "Mostrar a tela" }),
            if ch.tela { redondo("trocar", "trocar_tela", false, "Trocar de tela") },
            if ch.tela { redondo("ajustes", "ajustar_tela", false, "Ajustar a transmissão") },
            redondo("grade", "grade", ch.grade, "Grade ou destaque"),
            redondo("so-telas", "so_telas", ch.so_telas, "Só telas"),
            redondo("conversa", "conversa", ch.conversa_aberta, if ch.nao_lidas > 0 { `Conversa: ${ch.nao_lidas} novas` } else { "Conversa" }),
            redondo("sair", "sair", true, "Sair da chamada"),
        ]),
    ])
}

fn redondo(desenho, faz, aceso, dica) {
    linha(#{
        largura: 44, altura: 44, distribui: "centro", cantos: 22, dica: dica, clique: faz,
        fundo: if aceso { "destaque_leve" },
        passa: #{ fundo: "destaque/40" }, aperta: #{ opacidade: 0.6 },
    }, [ icone(desenho, #{ cor: if desenho == "sair" { "perigo" } else if aceso { "destaque_texto" } else { "suave" } }) ])
}
