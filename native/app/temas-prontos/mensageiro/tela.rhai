// Um mensageiro como os de antigamente: contatos à esquerda, conversa à direita e o céu azul em cima.

const AZUL = "#00a2df";
const VERDE = "#6fae00";
const VERMELHO = "#d8391f";

fn desenhar_fundo(g) { caixa(#{ altura: "100%", fundo: ["#dff2fc", "#ffffff"] }) }

fn desenhar_moldura(g) {
    linha(#{ altura: 32, dentro: [0, 6, 0, 14], fundo: ["#0093cc", "#00a2df"], cor: "#fff" }, [
        texto("Go Live Rust" + if g.eu.nome != "" { " - " + g.eu.nome } else { "" }, #{ cresce: true, arrasta: true, tamanho: 13, corta: true }),
        janela("minimizar", "minimizar"), janela("maximizar", "maximizar"), janela("fechar", "fechar_janela"),
    ])
}

fn janela(desenho, faz) {
    linha(#{ largura: 36, altura: 26, distribui: "centro", cantos: 3, clique: faz, passa: #{ fundo: "#ffffff/30" } }, [ icone(desenho, #{ lado: 14, cor: "#fff" }) ])
}

fn desenhar_tela(g) {
    linha(#{ altura: "100%", alinha: "estica", fundo: "#ffffff" }, [
        contatos(g),
        coluna(#{ cresce: true }, [
            if g.pagina == "chamada" { ligacao(g) } else if g.pagina == "ajustes" { ajustes(g) } else { ola(g) },
        ]),
    ])
}

fn contatos(g) {
    let aba = g.memoria.aba ?? "salas";
    coluna(#{ largura: if g.largura > 980 { 300 } else { 250 }, fundo: "#f3f9fd", borda: "#c5dbe8", borda_largura: [0, 1, 0, 0] }, [
        linha(#{ dentro: [12, 14], folga: 12, clique: acao("ir", "ajustes"), passa: #{ fundo: "#d6effb" } }, [
            caixa(#{}, [
                foto("eu", #{ lado: 44, cantos: 22 }),
                caixa(#{ baixo: 0, direita: 0, largura: 14, altura: 14, cantos: 7, fundo: global::VERDE, borda: "#fff", borda_largura: 2 }),
            ]),
            coluna(#{ cresce: true }, [
                texto(if g.eu.nome == "" { "Escolha um nome" } else { g.eu.nome }, #{ peso: 600, tamanho: 16, corta: true }),
                texto(if g.chamada != () { "Em uma ligação" } else { "Disponível" }, #{ tamanho: 13, cor: "fraca" }),
            ]),
        ]),
        linha(#{ dentro: [4, 12, 10, 12], folga: 6 }, [
            campo("busca", #{ cresce: true, altura: 34, cantos: 17 }),
            linha(#{ largura: 34, altura: 34, distribui: "centro", cantos: 17, fundo: global::AZUL, dica: "Entrar na sala", clique: "entrar_digitado", passa: #{ fundo: "#0078a8" } }, [ icone("busca", #{ cor: "#fff", lado: 16 }) ]),
        ]),
        linha(#{ borda: "#c5dbe8", borda_largura: [0, 0, 1, 0], alinha: "estica" }, [ aba("salas", "Salas", aba), aba("recentes", "Recentes", aba), aba("favoritas", "Favoritas", aba) ]),
        if g.chamada != () {
            linha(#{ dentro: [10, 14], folga: 10, fundo: "#e4f3d0", clique: acao("ir", "chamada") }, [
                icone("telefone", #{ cor: global::VERDE }), texto(g.chamada.nome, #{ cresce: true, peso: 600, corta: true }), texto(g.chamada.pessoas.len(), #{ cor: "fraca" }),
            ])
        },
        coluna(#{ cresce: true, rola: "y" }, lista(g, aba)),
        if g.atualizacao != () { linha(#{ dentro: [10, 14], folga: 10, fundo: "#d6effb", clique: "atualizar" }, [ icone("baixar", #{ cor: "#005f87" }), coluna([ texto("Versão " + g.atualizacao.versao, #{ peso: 600 }), texto(g.atualizacao.acao, #{ tamanho: 12 }) ]) ]) },
        linha(#{ dentro: 10, folga: 6, borda: "#c5dbe8", borda_largura: [1, 0, 0, 0] }, [
            rodape("inicio", "Início", acao("ir", "inicio")), rodape("ajustes", "Opções", acao("ir", "ajustes")), rodape("pro", "Pro", "pro"),
        ]),
    ])
}

fn aba(id, nome, aberta) {
    let aqui = id == aberta;
    linha(#{ cresce: true, altura: 34, distribui: "centro", tamanho: 13, peso: if aqui { 600 } else { 400 }, cor: if aqui { "#005f87" } else { "fraca" }, borda: if aqui { global::AZUL } else { "nada" }, borda_largura: [0, 0, 3, 0], clique: acao("guardar", "aba", id), passa: #{ cor: "#005f87" } }, [ nome ])
}

fn rodape(desenho, nome, faz) {
    coluna(#{ cresce: true, alinha: "centro", folga: 2, dentro: 4, cantos: 4, tamanho: 12, cor: "suave", clique: faz, passa: #{ fundo: "#d6effb" } }, [ icone(desenho, #{ cor: "#0078a8", lado: 17 }), nome ])
}

fn lista(g, aba) {
    if aba == "favoritas" {
        if g.favoritas.is_empty() { return [ vazio("Marque uma sala com a estrela para ela ficar aqui.") ]; }
        return g.favoritas.map(|s| contato(s, "Favorita", true));
    }
    if aba == "recentes" {
        if g.recentes.is_empty() { return [ vazio("As salas em que você entrar aparecem aqui.") ]; }
        return g.recentes.map(|s| contato(s, s.quando, false));
    }
    if g.salas.is_empty() {
        return [ vazio(if g.salas_estado == "buscando" { "Procurando salas..." } else if g.salas_estado == "sem_conexao" { "Sem conexão. Tento de novo sozinho." } else { "Nenhuma sala pública aberta agora." }) ];
    }
    let procura = g.busca.to_lower();
    g.salas.filter(|s| s.codigo.contains(procura) || s.descricao.to_lower().contains(procura))
        .map(|s| contato(s, (if s.pessoas == 1 { "1 pessoa" } else { `${s.pessoas} pessoas` }) + if s.telas > 0 { ", mostrando a tela" } else { "" }, s.favorita))
}

fn vazio(t) { texto(t, #{ dentro: 18, cor: "fraca", texto: "centro" }) }

fn contato(s, que, estrela) {
    linha(#{ dentro: [7, 14], folga: 10, encolhe: false, clique: acao("entrar", s.codigo), passa: #{ fundo: "#d6effb" } }, [
        bicho(s.codigo, #{ lado: 36, cantos: 18 }),
        coluna(#{ cresce: true }, [ texto(s.nome, #{ corta: true, tamanho: 15 }), texto(que, #{ tamanho: 12, cor: "fraca", corta: true }) ]),
        linha(#{ dentro: 4, dica: "Favorita", clique: acao("favoritar", s.codigo) }, [ icone(if estrela { "estrela-cheia" } else { "estrela" }, #{ lado: 15, cor: if estrela { "#c98a00" } else { "#9db4c2" } }) ]),
    ])
}

// O céu com nuvens de quem chega.
fn ola(g) {
    coluna(#{ altura: "100%", rola: "y" }, [
        coluna(#{ altura: 190, encolhe: false, esconde: true, fundo: ["#0093cc", "#4cc6f2"], distribui: "centro", dentro: [0, 36], folga: 4, cor: "#fff" }, [
            icone("nuvem", #{ topo: 10, direita: 60, lado: 150, cor: "#ffffff/30" }),
            icone("nuvem", #{ baixo: -40, direita: 230, lado: 120, cor: "#ffffff/22" }),
            texto(if g.eu.nome == "" { "Olá!" } else { "Olá, " + curto(g.eu.nome, 22) }, #{ tamanho: 34, peso: 300 }),
            texto("Chame os amigos e mostre a sua tela.", #{ tamanho: 16 }),
        ]),
        coluna(#{ dentro: [26, 36], folga: 24, encolhe: false }, [
            linha(#{ folga: 12, quebra: true }, [
                grande("tela", "Mostrar minha tela", "mostrar_minha_tela", global::VERDE),
                grande("telefone", "Ligação rápida", "sala_rapida", "#0078a8"),
            ]),
            coluna(#{ folga: 10 }, [
                texto("Criar uma sala", #{ tamanho: 20, peso: 300, cor: "#0078a8" }),
                linha(#{ folga: 10 }, [ campo("sala", #{ cresce: true, altura: 42 }), botao("Criar", "criar_sala", #{ cheio: true, altura: 42 }) ]),
                linha(#{ folga: 18, quebra: true }, [
                    marcar("Privada, só com o link", !g.nova.publica, "sala_privada"),
                    marcar("Pública, aparece na lista", g.nova.publica, "sala_publica"),
                ]),
                texto("golive.nemtudo.me/watch/" + g.nova.codigo, #{ tamanho: 13, cor: "fraca", corta: true }),
            ]),
            marcar("Entrar com o microfone ligado", g.mic_ao_entrar, "mic_ao_entrar"),
        ]),
    ])
}

fn grande(desenho, nome, faz, cor) {
    linha(#{ altura: 48, dentro: [0, 24], folga: 12, cantos: 24, fundo: cor, cor: "#fff", tamanho: 16, peso: 600, clique: faz, passa: #{ opacidade: 0.88 } }, [ icone(desenho, #{ cor: "#fff" }), nome ])
}

fn marcar(nome, sim, faz) {
    linha(#{ folga: 8, clique: faz }, [
        linha(#{ largura: 18, altura: 18, distribui: "centro", cantos: 9, borda: if sim { global::AZUL } else { "#9db4c2" }, borda_largura: 2 }, [ if sim { caixa(#{ largura: 8, altura: 8, cantos: 4, fundo: global::AZUL }) } ]),
        nome,
    ])
}

fn ajustes(g) {
    coluna(#{ altura: "100%" }, [ topo("Opções"), caixa(#{ cresce: true, esconde: true }, [ peca("ajustes", #{ altura: "100%" }) ]) ])
}

fn topo(nome) {
    linha(#{ altura: 54, dentro: [0, 24], fundo: ["#0093cc", "#00a2df"], cor: "#fff" }, [ texto(nome, #{ tamanho: 22, peso: 300 }) ])
}

fn ligacao(g) {
    let ch = g.chamada;
    coluna(#{ altura: "100%" }, [
        linha(#{ altura: 54, dentro: [0, 16, 0, 24], folga: 12, fundo: ["#0093cc", "#00a2df"], cor: "#fff" }, [
            texto(ch.nome, #{ tamanho: 22, peso: 300, corta: true }),
            texto(if !ch.entrou { "Chamando..." } else if ch.voltando { "Reconectando..." } else if ch.pessoas.len() == 1 { "Só você" } else { `${ch.pessoas.len()} na ligação` }, #{ tamanho: 14 }),
            espaco(),
            no_topo("copiar", "Copiar o link", "copiar_link"),
            no_topo("grade", "Grade ou destaque", "grade"),
            no_topo("so-telas", "Só quem mostra algo", "so_telas"),
            no_topo("cheia", "Tela cheia", "tela_cheia"),
        ]),
        coluna(#{ cresce: if ch.conversa_aberta { 3 } else { 1 }, dentro: 12, folga: 10, fundo: ["#e4f5fd", "#b9e2f5"] }, [
            peca("palco", #{ cresce: true }),
            peca("fechadas"),
            linha(#{ distribui: "centro", folga: 12 }, [
                bola(if ch.mic { "mic" } else { "mic-mudo" }, if ch.mic { "Microfone ligado" } else { "Microfone desligado" }, "mic", if ch.mic { "#0078a8" } else { global::VERMELHO }),
                bola(if ch.vozes { "som" } else { "surdo" }, if ch.vozes { "Ouvindo as vozes" } else { "Vozes caladas" }, "vozes", if ch.vozes { "#0078a8" } else { global::VERMELHO }),
                bola(if ch.tela { "parar-tela" } else { "tela" }, if ch.tela { "Parar de mostrar a tela" } else { "Mostrar a tela" }, "tela", if ch.tela { global::VERDE } else { "#0078a8" }),
                if ch.tela { bola("trocar", "Trocar de tela", "trocar_tela", "#0078a8") },
                if ch.tela { bola("ajustes", "Ajustar a transmissão", "ajustar_tela", "#0078a8") },
                bola("conversa", if ch.nao_lidas > 0 { `${ch.nao_lidas} mensagens novas` } else { "Conversa" }, "conversa", if ch.nao_lidas > 0 { "#c98a00" } else { "#0078a8" }),
                linha(#{ largura: 76, altura: 48, distribui: "centro", cantos: 24, fundo: global::VERMELHO, dica: "Desligar", clique: "sair", passa: #{ fundo: "#b32a18" } }, [ icone("desligar", #{ cor: "#fff", lado: 24 }) ]),
            ]),
        ]),
        if ch.conversa_aberta { mensagens(ch) },
    ])
}

fn no_topo(desenho, dica, faz) {
    linha(#{ largura: 34, altura: 34, distribui: "centro", cantos: 17, dica: dica, clique: faz, passa: #{ fundo: "#ffffff/28" } }, [ icone(desenho, #{ cor: "#fff", lado: 17 }) ])
}

fn bola(desenho, dica, faz, cor) {
    linha(#{ largura: 48, altura: 48, distribui: "centro", cantos: 24, fundo: cor, dica: dica, clique: faz, passa: #{ opacidade: 0.85 }, aperta: #{ opacidade: 0.7 } }, [ icone(desenho, #{ cor: "#fff", lado: 21 }) ])
}

fn mensagens(ch) {
    coluna(#{ cresce: 2, fundo: "#ffffff" }, [
        coluna(#{ cresce: true, rola: "y", no_fim: true, dentro: [10, 20], folga: 4 }, ch.mensagens.map(|m| {
            linha(#{ distribui: if m.eu { "fim" } else { "inicio" }, encolhe: false }, [
                coluna(#{ largura_max: "75%", folga: 1 }, [
                    if !m.junto { texto((if m.eu { "Você" } else { m.nome }) + ", " + m.hora, #{ tamanho: 11, cor: "fraca", fora: [6, 0, 0, 0] }) },
                    coluna(#{ dentro: [7, 12], cantos: 10, fundo: if m.eu { "#d6effb" } else { "#e9eff3" } }, [
                        if m.texto != "" { m.texto },
                        if m.anexos > 0 { texto(`${m.anexos} anexo(s), veja no site`, #{ tamanho: 12, cor: "fraca" }) },
                    ]),
                ]),
            ])
        })),
        linha(#{ dentro: [8, 16], folga: 8, borda: "#c5dbe8", borda_largura: [1, 0, 0, 0] }, [
            campo("mensagem", #{ cresce: true, cantos: 20 }),
            linha(#{ largura: 40, altura: 40, distribui: "centro", cantos: 20, fundo: global::AZUL, dica: "Enviar", clique: "enviar", passa: #{ fundo: "#0078a8" } }, [ icone("enviar", #{ cor: "#fff" }) ]),
        ]),
    ])
}

fn desenhar_recado(g) {
    linha(#{ dentro: [12, 20], cantos: 6, folga: 10, fundo: "#ffffff", borda: global::AZUL, cor: "#1d2b36", largura_max: 560, sombra: #{ cor: "#0a3a52/35", y: 6, desfoque: 20 }, anima: "desce" }, [ icone("conversa", #{ cor: global::AZUL }), texto(g.recado, #{ cresce: true }) ])
}
