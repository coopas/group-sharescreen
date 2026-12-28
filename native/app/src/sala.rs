//! O centro da chamada. A janela manda `Pedido` e desenha o que chega em `Aviso`; mídia, sessão e
//! regras do servidor ficam aqui, longe da linha que desenha.

use flume::{Receiver, Sender};
use motor::{
    anuncio::{Anuncio, ESPERA, Situacao},
    api::{Api, Parceiro},
    captura::{Alvo, Lembranca},
    computador::Escolha,
    conexao::Ice,
    encoder::{Fonte, FonteAudio, Previa},
    niveis::{Codec, Nivel, por_nome},
    proto::{Mensagem, ParaServidor, Pessoa},
    receptor::{Imagem, Numeros, Plateia},
    saida::{Destino, Saida},
    saude::{self, Saude},
    sessao::{Captcha, Config, Evento, Sessao, Tempos},
    transmissao::{Opcoes, Transmissao},
};
use std::{
    path::PathBuf,
    collections::{BTreeSet, HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;

/// Convidado não tem direito ao TURN do Go Live; só descobre o próprio endereço.
const STUN: &str = "stun://stun.l.google.com:19302";
const PASSO: Duration = Duration::from_millis(100);
/// Quem não passou para a tela nova até aqui está com a rede ruim, e a antiga já não ajuda.
const TROCA_MAX: Duration = Duration::from_secs(8);
/// Quanto cada parceiro fica, como no site.
const TROCA_PARCEIRO: Duration = Duration::from_secs(180);
const PRIMEIRO_PARCEIRO: Duration = Duration::from_secs(20);
/// De quanto em quanto tempo se olha como a imagem chega, e quantas vezes seguidas contam juntas.
const EXAME: Duration = Duration::from_secs(2);
const EXAMES: usize = 6;
/// Um resumo no diário, para entender depois o que alguém contar.
const RESUMO: Duration = Duration::from_secs(60);
/// Nome da imagem do anúncio da pausa entre os quadros.
pub const PAUSA: &str = "pausa";
/// E o da própria tela. O número que o servidor nos dá muda quando a conexão volta; este não.
pub const EU: &str = "eu";

pub enum Pedido {
    Entrar(Entrada),
    Sair,
    Mic(bool),
    /// Não ouvir a voz de ninguém. As telas continuam com som: cada uma tem o seu botão.
    Surdo(bool),
    Mostrar(Tela),
    PararTela,
    /// O app vai fechar: sai da sala e responde.
    Fechar(Sender<()>),
    /// Troca de quais programas o som da tela vai, sem parar de mostrar. Vazio cala na hora.
    SomDaTela(Option<Escolha>),
    Dizer(String),
    Volume { id: String, canal: &'static str, v: f64 },
    /// Outro nome ou outra foto, sem sair da sala.
    Registrar { nome: String, conta: Option<String> },
    /// O tamanho do quadro na janela. Zero: está fora da vista.
    Cabe { id: String, canal: &'static str, largura: u32, altura: u32 },
    /// A pessoa viu a pausa até onde precisava e apertou Continuar.
    PausaVista,
    ParceiroVisto(String),
    ParceiroClicado { id: String, onde: &'static str },
}

pub struct Entrada {
    pub sala: String,
    pub nome: String,
    pub conta: Option<String>,
    pub confirmar: bool,
    pub mic: bool,
    /// Nunca conectar direto: tudo passa pelo servidor do Go Live. Só para a conta que tem direito.
    pub pelo_servidor: bool,
}

/// O volume que vale agora. "Sem vozes" cala só o microfone dos outros.
fn volume_de(canal: &str, v: f64, surdo: bool) -> f64 {
    if surdo && canal == "mic" { 0.0 } else { v }
}

/// Sem servidor de passagem não há como obrigar o caminho: ninguém se conectaria.
fn obrigar_servidor(ice: &mut Ice, pedido: bool) -> bool {
    ice.so_turn = pedido && !ice.turn.is_empty();
    ice.so_turn == pedido
}

pub struct Tela {
    /// Vazio no Linux: quem mostra a lista é o sistema.
    pub alvo: Option<Alvo>,
    /// Continuar com a tela que já está no ar, só com outros ajustes.
    pub mesma: bool,
    pub nivel: String,
    /// O máximo para cada pessoa. Vazio usa o do nível.
    pub kbps: Option<u32>,
    pub texto: bool,
    pub cursor: bool,
    /// De quais programas o som vai. Vazio: tela sem som.
    pub som: Option<Escolha>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Aviso {
    Entrou { eu: String },
    Pessoas(Vec<Pessoa>),
    Falando(BTreeSet<String>),
    /// Como cada imagem à vista está chegando.
    Saude(HashMap<(String, &'static str), Saude>),
    /// Segunda tela, outra câmera, arquivo tocando: pessoa e canal.
    Extras(BTreeSet<(String, &'static str)>),
    Conversa(Vec<Mensagem>),
    Mensagem(Mensagem),
    Apagada(String),
    Mic(bool),
    Tela(bool),
    Conexao(Conexao),
    Pausa(Option<Pausa>),
    Parceiro(Parceiro, Option<Vec<u8>>),
    /// Uma frase para a pessoa. A chamada continua.
    Recado(String),
    /// Fim da chamada, com o motivo do servidor.
    Fora(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Conexao {
    Boa,
    Voltando,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pausa {
    pub parceiro: Option<Parceiro>,
    pub faltam: u64,
    pub pode: bool,
    /// Já apertou Continuar; falta o servidor soltar.
    pub voltando: bool,
}

/// O último quadro de cada imagem, esperando a janela desenhar.
#[derive(Clone)]
pub struct Quadros {
    novos: Arc<Mutex<HashMap<(String, String), Imagem>>>,
    toque: Sender<()>,
}

impl Quadros {
    pub fn novo() -> (Self, Receiver<()>) {
        let (toque, chegou) = flume::bounded(1);
        (Self { novos: Default::default(), toque }, chegou)
    }

    fn por(&self, id: &str, canal: &str, i: Imagem) {
        self.novos.lock().unwrap().insert((id.into(), canal.into()), i);
        let _ = self.toque.try_send(());
    }

    pub fn tirar(&self) -> HashMap<(String, String), Imagem> {
        std::mem::take(&mut self.novos.lock().unwrap())
    }
}

/// O que muda entre o app e o teste.
pub struct Meios {
    pub ws: String,
    pub captcha: Captcha,
    pub mudo: bool,
    pub teste: bool,
    /// O que aparece como tela no modo de teste, em vez das barras: um H.264 puro.
    pub video: Option<PathBuf>,
}

enum Interno {
    /// O número diz a qual pedido responde: parar, sair ou escolher de novo invalida os anteriores.
    Tela(u64, Result<Alvo, String>, Tela),
    /// A pessoa parou pelo sistema.
    Fechou(u64),
    Pausa(Option<Parceiro>),
    Parceiro(Parceiro, Option<Vec<u8>>),
}

struct Gate {
    desde: Instant,
    parceiro: Option<Parceiro>,
    video: Option<Anuncio>,
    /// Já sabemos se há anúncio.
    sabemos: bool,
    ate_o_fim: bool,
    pode: bool,
    voltando: bool,
}

struct Chamada {
    _atento: motor::atento::Atento,
    s: Sessao,
    eventos: mpsc::Receiver<Evento>,
    ramos: Vec<mpsc::Sender<Evento>>,
    plateia: Plateia,
    _saida: Option<Arc<Saida>>,
    ice: Ice,
    eu: String,
    pessoas: Vec<Pessoa>,
    mic: Option<Transmissao>,
    mic_ligado: bool,
    tela: Option<Transmissao>,
    /// A tela que a de cima substituiu, no ar até todos passarem para a nova.
    saindo: Option<(Transmissao, Instant)>,
    /// O som escolhido enquanto a tela nova não chega: vale mais que o do pedido dela.
    som_novo: Option<Option<Escolha>>,
    /// O que está no ar, para recomeçar sem perguntar.
    alvo: Option<Lembranca>,
    surdo: bool,
    volumes: HashMap<(String, &'static str), f64>,
    cabem: HashMap<(String, &'static str), (u32, u32)>,
    previa: Previa,
    energias: HashMap<String, f64>,
    exames: HashMap<(String, &'static str), VecDeque<(Instant, Numeros)>>,
    proximo_exame: Instant,
    proximo_resumo: Instant,
    falando: BTreeSet<String>,
    extras: BTreeSet<(String, &'static str)>,
    anuncio: bool,
    gate: Option<Gate>,
    parceiros: bool,
    parceiro: Option<String>,
    proximo_parceiro: Instant,
}

pub struct Centro {
    meios: Meios,
    api: Api,
    avisos: Sender<Aviso>,
    quadros: Quadros,
    manda: mpsc::UnboundedSender<Interno>,
    internos: mpsc::UnboundedReceiver<Interno>,
    c: Option<Chamada>,
    vez_da_tela: u64,
}

impl Centro {
    pub fn novo(meios: Meios, avisos: Sender<Aviso>, quadros: Quadros) -> Self {
        let (manda, internos) = mpsc::unbounded_channel();
        Self { api: Api::nova(&meios.ws), meios, avisos, quadros, manda, internos, c: None, vez_da_tela: 0 }
    }

    /// Roda até a janela fechar.
    pub async fn rodar(mut self, pedidos: Receiver<Pedido>) {
        let mut passo = tokio::time::interval(PASSO);
        passo.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            let em_sala = self.c.is_some();
            tokio::select! {
                p = pedidos.recv_async() => match p {
                    Ok(p) => self.pedido(p).await,
                    Err(_) => return self.sair().await,
                },
                Some(i) = self.internos.recv() => self.interno(i).await,
                e = async { self.c.as_mut().expect("em sala").eventos.recv().await }, if em_sala => match e {
                    Some(e) => self.evento(e).await,
                    None => self.fora("a sessão acabou".into()).await,
                },
                _ = passo.tick(), if em_sala => self.passo().await,
            }
        }
    }

    fn avisar(&self, a: Aviso) {
        let _ = self.avisos.send(a);
    }

    fn recado(&self, r: impl Into<String>) {
        self.avisar(Aviso::Recado(r.into()));
    }

    async fn sair(&mut self) {
        self.vez_da_tela += 1;
        let Some(mut c) = self.c.take() else { return };
        // As transmissões avisam cada pessoa ao fechar; a sessão só sai depois delas, e para de sair se
        // ninguém mais ouvir o que ela conta.
        let s = c.s.clone();
        let mut eventos = std::mem::replace(&mut c.eventos, mpsc::channel(1).1);
        drop(c);
        let ouvir = async {
            while eventos.recv().await.is_some() {}
            std::future::pending::<()>().await
        };
        tokio::select! {
            _ = s.sair() => {}
            _ = ouvir => {}
        }
        self.quadros.tirar();
    }

    async fn fora(&mut self, motivo: String) {
        self.sair().await;
        self.avisar(Aviso::Fora(motivo));
    }

    async fn pedido(&mut self, p: Pedido) {
        match p {
            Pedido::Entrar(e) => {
                self.sair().await;
                if let Err(e) = self.entrar(e).await {
                    self.avisar(Aviso::Fora(format!("{e:#}")));
                }
                return;
            }
            Pedido::Sair => return self.sair().await,
            Pedido::Fechar(pronto) => {
                self.sair().await;
                let _ = pronto.send(());
                return;
            }
            Pedido::PararTela => self.vez_da_tela += 1,
            _ => {}
        }
        let Some(c) = &mut self.c else { return };
        match p {
            Pedido::Mic(sim) => {
                c.mic_ligado = sim;
                self.microfone().await;
            }
            Pedido::Surdo(sim) => {
                c.surdo = sim;
                c.acertar();
            }
            Pedido::Volume { id, canal, v } => {
                c.volumes.insert((id, canal), v);
                c.acertar();
            }
            Pedido::Cabe { id, canal, largura, altura } => {
                c.cabem.insert((id, canal), (largura, altura));
                c.acertar();
            }
            Pedido::Registrar { nome, conta } => c.s.registrar(nome, conta),
            Pedido::Dizer(texto) => c.s.dizer(ParaServidor::Chat { texto }),
            Pedido::Mostrar(t) => self.escolher(t),
            Pedido::PararTela => {
                c.largar_tela();
                self.avisar(Aviso::Tela(false));
                self.avisar(Aviso::Pausa(None));
            }
            Pedido::SomDaTela(e) => {
                // Vale também para a que está saindo e para a que ainda vai entrar no lugar dela.
                for t in c.tela.iter().chain(c.saindo.as_ref().map(|(t, _)| t)) {
                    t.escolher_som(e.clone());
                }
                c.som_novo = Some(e);
            }
            Pedido::PausaVista => {
                if let Some(g) = c.gate.as_mut().filter(|g| g.pode && !g.voltando) {
                    g.voltando = true;
                    g.video = None;
                    c.s.dizer(match &g.parceiro {
                        Some(p) => ParaServidor::AnuncioVisto { id: p.id.clone(), ate_o_fim: g.ate_o_fim },
                        None => ParaServidor::SemAnuncio,
                    });
                }
            }
            Pedido::ParceiroVisto(id) => c.s.dizer(ParaServidor::ParceiroVisto { id }),
            Pedido::ParceiroClicado { id, onde } => c.s.dizer(ParaServidor::ParceiroClicado { id, onde }),
            Pedido::Entrar(_) | Pedido::Sair | Pedido::Fechar(_) => {}
        }
    }

    async fn entrar(&mut self, e: Entrada) -> anyhow::Result<()> {
        let mut ice = Ice { stun: (!self.meios.teste).then(|| STUN.into()), ..Default::default() };
        let mut parceiros = true;
        if let Some(conta) = e.conta.clone() {
            let api = self.api.clone();
            let busca = tokio::task::spawn_blocking(move || (api.turn(Some(&conta)), api.quer_parceiros(&conta)));
            // Sem resposta rápida, entra assim mesmo: na maioria das redes o caminho direto basta.
            if let Ok(Ok((turn, quer))) = tokio::time::timeout(Duration::from_secs(4), busca).await {
                ice.turn = turn.unwrap_or_default();
                parceiros = quer.unwrap_or(true);
            }
        }
        if !obrigar_servidor(&mut ice, e.pelo_servidor) {
            self.recado("O servidor do Go Live não está disponível agora. A chamada vai por conexão direta.");
        }
        // Antes do microfone, que procura nela o que foi tocado.
        let destino = if self.meios.mudo { Destino::Nenhum } else { Destino::Alto };
        let saida = match Saida::nova(destino) {
            Ok(s) => Some(Arc::new(s)),
            Err(e) => {
                self.recado(format!("Não consegui abrir a caixa de som: {e:#}"));
                None
            }
        };
        let (s, eventos) = Sessao::abrir(Config {
            url: self.meios.ws.clone(),
            nome: e.nome,
            sala: e.sala,
            captcha: self.meios.captcha.clone(),
            tempos: Tempos::default(),
            conta: e.conta.clone(),
            confirmar: e.confirmar,
        })
        .await?;
        let (ramo, recebe) = mpsc::channel(256);
        let plateia = Plateia::abrir(s.clone(), recebe, ice.clone(), Tempos::default());
        if let Some(s) = &saida {
            plateia.tocar_em(s.clone());
        }
        let quadros = self.quadros.clone();
        plateia.mostrar_em(Arc::new(move |id, canal, i| quadros.por(id, canal, i)));
        let quadros = self.quadros.clone();
        self.c = Some(Chamada {
            _atento: motor::atento::Atento::novo(),
            s,
            eventos,
            ramos: vec![ramo],
            plateia,
            _saida: saida,
            ice,
            eu: String::new(),
            pessoas: vec![],
            mic: None,
            mic_ligado: e.mic,
            tela: None,
            saindo: None,
            som_novo: None,
            alvo: None,
            surdo: false,
            volumes: HashMap::new(),
            cabem: HashMap::new(),
            previa: Arc::new(move |i| quadros.por(EU, "screen", i)),
            energias: HashMap::new(),
            exames: HashMap::new(),
            proximo_exame: Instant::now() + EXAME,
            proximo_resumo: Instant::now() + RESUMO,
            falando: BTreeSet::new(),
            extras: BTreeSet::new(),
            anuncio: false,
            gate: None,
            parceiros,
            parceiro: None,
            proximo_parceiro: Instant::now() + PRIMEIRO_PARCEIRO,
        });
        Ok(())
    }

    async fn microfone(&mut self) {
        let teste = self.meios.teste;
        let Some(c) = &mut self.c else { return };
        if c.eu.is_empty() {
            return;
        }
        let mut erro = None;
        match (&c.mic, c.mic_ligado) {
            (Some(m), sim) => m.calar(!sim),
            (None, true) => {
                let som = if teste { FonteAudio::TesteVoz } else { FonteAudio::Microfone { eco: true } };
                match c.transmitir("mic", None, Some(som), por_nome("720p30").expect("nível"), false, None).await {
                    Ok(t) => c.mic = Some(t),
                    Err(e) => {
                        c.mic_ligado = false;
                        erro = Some(format!("Não consegui abrir o microfone: {e:#}"));
                    }
                }
            }
            (None, false) => {}
        }
        let ligado = c.mic_ligado;
        self.avisar(Aviso::Mic(ligado));
        if let Some(e) = erro {
            self.recado(e);
        }
    }

    /// Pergunta o que mostrar sem parar a chamada enquanto a pessoa escolhe.
    fn escolher(&mut self, mut t: Tela) {
        if let Some(c) = &mut self.c {
            c.som_novo = None;
        }
        self.vez_da_tela += 1;
        let vez = self.vez_da_tela;
        let (manda, teste) = (self.manda.clone(), self.meios.teste);
        let atual = self.c.as_ref().and_then(|c| c.alvo.clone()).filter(|_| t.mesma);
        tokio::spawn(async move {
            let alvo = match t.alvo.take() {
                Some(a) => Ok(a),
                None if atual.is_some() => atual.expect("acabou de ser vista").abrir().await.map_err(|e| format!("{e:#}")),
                None if teste => Err("teste".into()),
                None => motor::captura::escolher(t.cursor).await.map_err(|e| format!("{e:#}")),
            };
            let _ = manda.send(Interno::Tela(vez, alvo, t));
        });
    }

    async fn interno(&mut self, i: Interno) {
        let teste = self.meios.teste;
        let Some(c) = &mut self.c else { return };
        match i {
            Interno::Tela(vez, ..) | Interno::Fechou(vez) if vez != self.vez_da_tela => {}
            Interno::Fechou(_) => {
                c.largar_tela();
                self.avisar(Aviso::Tela(false));
                self.avisar(Aviso::Pausa(None));
            }
            Interno::Tela(vez, alvo, t) => {
                let no_ar = c.tela.is_some();
                let guardar = alvo.as_ref().ok().map(Alvo::lembrar);
                let fonte = match alvo {
                    Ok(alvo) => Fonte::Tela { alvo, cursor: t.cursor },
                    Err(_) if teste => self.meios.video.clone().map_or(Fonte::Teste, Fonte::Arquivo),
                    // Fechar a janela do sistema é desistir, não um erro: o que estava no ar continua.
                    Err(_) => return self.avisar(Aviso::Tela(no_ar)),
                };
                let nivel = por_nome(&t.nivel).unwrap_or(por_nome("1080p60").expect("nível"));
                let novo = c.som_novo.take().filter(|_| t.som.is_some());
                let som = match &novo {
                    Some(e) => Some(e.clone().unwrap_or(Escolha::Nada)),
                    None => t.som,
                };
                let som = som.map(|e| if teste { FonteAudio::Teste } else { FonteAudio::Sistema(e) });
                // A nova começa antes de a antiga sair, para ninguém ver a tela sumir.
                match c.transmitir("screen", Some(fonte), som, nivel, t.texto, t.kbps).await {
                    Ok(t) => {
                        if novo == Some(None) {
                            t.escolher_som(None);
                        }
                        if let Some(velha) = c.tela.replace(t) {
                            velha.dar_lugar();
                            c.saindo = Some((velha, Instant::now()));
                        }
                        if let Some(g) = guardar.clone() {
                            let manda = self.manda.clone();
                            tokio::spawn(async move {
                                g.fechar().await;
                                let _ = manda.send(Interno::Fechou(vez));
                            });
                        }
                        c.alvo = guardar;
                        let pausada = c.anuncio;
                        self.avisar(Aviso::Tela(true));
                        if pausada {
                            self.abrir_gate();
                        }
                    }
                    Err(e) => {
                        self.avisar(Aviso::Tela(no_ar));
                        self.recado(format!("Não consegui mostrar a tela: {e:#}"));
                    }
                }
            }
            Interno::Pausa(p) => {
                let mudo = self.meios.mudo;
                let quadros = self.quadros.clone();
                let Some(g) = c.gate.as_mut().filter(|g| !g.sabemos) else { return };
                g.sabemos = true;
                g.video = p.as_ref().and_then(|p| p.video.as_ref()).and_then(|url| {
                    Anuncio::tocar(url, mudo, move |i| quadros.por(PAUSA, PAUSA, i)).ok()
                });
                if g.video.is_some() {
                    g.parceiro = p;
                    g.desde = Instant::now();
                    if let Some(p) = &g.parceiro {
                        c.s.dizer(ParaServidor::AnuncioNaPausa { id: p.id.clone() });
                    }
                }
            }
            Interno::Parceiro(p, imagem) => {
                if c.gate.is_none() {
                    c.parceiro = Some(p.id.clone());
                    self.avisar(Aviso::Parceiro(p, imagem));
                }
            }
        }
    }

    fn abrir_gate(&mut self) {
        let Some(c) = &mut self.c else { return };
        // O servidor repetiu o pedido: o que dissemos antes se perdeu, e a pessoa precisa poder dizer de novo.
        if let Some(g) = &mut c.gate {
            g.voltando = false;
            return;
        }
        if c.tela.is_none() {
            return;
        }
        c.gate = Some(Gate {
            desde: Instant::now(),
            parceiro: None,
            video: None,
            sabemos: false,
            ate_o_fim: false,
            pode: false,
            voltando: false,
        });
        let (api, manda) = (self.api.clone(), self.manda.clone());
        tokio::task::spawn_blocking(move || {
            let _ = manda.send(Interno::Pausa(api.anuncio_da_pausa().ok().flatten()));
        });
        self.avisar(Aviso::Pausa(Some(Pausa { faltam: ESPERA.as_secs(), ..Default::default() })));
    }

    async fn evento(&mut self, e: Evento) {
        let Some(c) = &mut self.c else { return };
        c.repassar(&e).await;
        let mut mudou = true;
        match e {
            Evento::Entrou { eu, pessoas } => {
                if let Some(g) = &mut c.gate {
                    g.voltando = false;
                }
                c.eu = eu.clone();
                c.pessoas = pessoas;
                let primeira = c.mic.is_none();
                self.avisar(Aviso::Entrou { eu });
                self.avisar(Aviso::Conexao(Conexao::Boa));
                if primeira {
                    self.microfone().await;
                }
            }
            Evento::Chegou(p) => {
                c.pessoas.retain(|x| x.id != p.id);
                c.pessoas.push(p);
            }
            Evento::Saiu(id) => {
                c.pessoas.retain(|p| p.id != id);
                c.energias.remove(&id);
                c.volumes.retain(|(de, _), _| *de != id);
                c.cabem.retain(|(de, _), _| *de != id);
            }
            Evento::Mic { id, mic } => c.quem(&id, |p| p.mic = mic),
            Evento::Mostra { id, ligado, .. } => c.quem(&id, |p| {
                p.screen = ligado.screen;
                p.camera = ligado.camera;
            }),
            Evento::Nome { id, nome, foto } => c.quem(&id, |p| (p.name, p.foto) = (nome, foto)),
            outro => {
                mudou = false;
                match outro {
                    Evento::Conversa(m) => self.avisar(Aviso::Conversa(m)),
                    Evento::Mensagem(m) => self.avisar(Aviso::Mensagem(m)),
                    Evento::MensagemApagada(id) => self.avisar(Aviso::Apagada(id)),
                    Evento::NomeRecusado(m) => self.recado(format!("A sala não aceitou o nome novo: {m}")),
                    Evento::MensagemRecusada(m) => self.recado(format!("Mensagem não enviada: {m}")),
                    Evento::Caiu | Evento::Esperando { .. } => self.avisar(Aviso::Conexao(Conexao::Voltando)),
                    Evento::PararVideo(m) => self.recado(por_que_parou(&m)),
                    // Tela e microfone param e avisam por conta própria.
                    Evento::Negado(p) if ["mic", "screen", "videoSource"].contains(&p.as_str()) => {}
                    Evento::Negado(p) if p == "chat" => self.recado("A conversa está desligada nesta sala."),
                    Evento::Negado(_) => self.recado("A administração da sala não permite isso."),
                    Evento::Anuncio(true) => {
                        c.anuncio = true;
                        self.abrir_gate();
                    }
                    Evento::Anuncio(false) => {
                        c.anuncio = false;
                        c.gate = None;
                        self.avisar(Aviso::Pausa(None));
                    }
                    Evento::Recusado(m) => return self.fora(m).await,
                    _ => {}
                }
            }
        }
        if mudou && let Some(c) = &self.c {
            self.avisar(Aviso::Pessoas(c.pessoas.iter().filter(|p| p.aparece()).cloned().collect()));
        }
    }

    async fn passo(&mut self) {
        let Some(c) = &mut self.c else { return };
        c.acertar();
        let mut avisos = vec![];
        let nova = c.tela.as_ref().map_or(0, |t| t.ligados());
        c.saindo.take_if(|(velha, desde)| nova >= velha.ligados() || desde.elapsed() > TROCA_MAX || c.anuncio);
        if let Some(m) = c.tela.as_ref().and_then(|t| t.acabou()) {
            self.vez_da_tela += 1;
            c.largar_tela();
            avisos.extend([Aviso::Tela(false), Aviso::Pausa(None)]);
            avisos.push(Aviso::Recado(por_que_parou(&m)));
        }
        if let Some(m) = c.mic.as_ref().and_then(|t| t.acabou()) {
            c.mic = None;
            c.mic_ligado = false;
            avisos.push(Aviso::Mic(false));
            avisos.push(Aviso::Recado(match m.as_str() {
                "permissao:mic" => "A administração da sala desligou os microfones.".into(),
                m => format!("O microfone parou: {m}"),
            }));
        }
        let extras = c.plateia.extras();
        if extras != c.extras {
            c.extras.clone_from(&extras);
            avisos.push(Aviso::Extras(extras));
        }
        let falando = c.ouvir();
        if falando != c.falando {
            c.falando = falando.clone();
            avisos.push(Aviso::Falando(falando));
        }
        if Instant::now() >= c.proximo_exame {
            c.proximo_exame = Instant::now() + EXAME;
            avisos.push(Aviso::Saude(c.examinar()));
        }
        if let Some(g) = &mut c.gate {
            let mut passou = g.desde.elapsed();
            if let Some(v) = &g.video {
                match v.situacao() {
                    // Vídeo que emperra não pode prender a pessoa na pausa.
                    Situacao::Tocando { visto } if passou > visto + ESPERA => {
                        (g.video, g.parceiro, g.desde) = (None, None, Instant::now());
                        passou = Duration::ZERO;
                    }
                    Situacao::Tocando { visto } => passou = visto,
                    Situacao::Acabou => (g.ate_o_fim, g.pode, g.video) = (true, true, None),
                    // Quem não viu anúncio nenhum não pode contar como visto.
                    Situacao::Falhou => (g.video, g.parceiro, g.desde) = (None, None, Instant::now()),
                }
            }
            g.pode |= passou >= ESPERA;
            let faltam = if g.pode { 0 } else { (ESPERA - passou.min(ESPERA)).as_secs_f64().ceil() as u64 };
            avisos.push(Aviso::Pausa(Some(Pausa {
                parceiro: g.parceiro.clone(),
                faltam,
                pode: g.pode,
                voltando: g.voltando,
            })));
        } else if c.parceiros && !c.eu.is_empty() && Instant::now() >= c.proximo_parceiro {
            c.proximo_parceiro = Instant::now() + TROCA_PARCEIRO;
            let (api, manda, atual) = (self.api.clone(), self.manda.clone(), c.parceiro.clone());
            tokio::task::spawn_blocking(move || {
                if let Ok(Some(p)) = api.parceiro(atual.as_deref()) {
                    let imagem = p.imagem.as_ref().and_then(|u| api.baixar(u).ok());
                    let _ = manda.send(Interno::Parceiro(p, imagem));
                }
            });
        }
        avisos.into_iter().for_each(|a| self.avisar(a));
    }
}

fn por_que_parou(m: &str) -> String {
    match m {
        "limite-de-convidado" => {
            "Acabou o tempo de transmissão de convidado. Entre com sua conta para continuar.".into()
        }
        "permissao:screen" | "permissao:videoSource" => "A administração da sala não permite mostrar a tela.".into(),
        "a captura terminou" => "Sua tela parou: a janela foi fechada.".into(),
        m => format!("Sua tela parou: {m}"),
    }
}

impl Chamada {
    fn largar_tela(&mut self) {
        (self.tela, self.saindo, self.alvo, self.gate) = (None, None, None, None);
    }

    /// Entrega o evento a quem recebe e a quem envia.
    async fn repassar(&mut self, e: &Evento) {
        for i in (0..self.ramos.len()).rev() {
            if self.ramos[i].send(e.clone()).await.is_err() {
                self.ramos.remove(i);
            }
        }
    }

    /// Começa a enviar com a chamada em andamento: conta primeiro quem já está na sala.
    async fn transmitir(
        &mut self,
        canal: &str,
        fonte: Option<Fonte>,
        som: Option<FonteAudio>,
        escolhido: Nivel,
        texto: bool,
        teto_kbps: Option<u32>,
    ) -> anyhow::Result<Transmissao> {
        let (ramo, recebe) = mpsc::channel(256);
        let _ = ramo.send(Evento::Entrou { eu: self.eu.clone(), pessoas: self.pessoas.clone() }).await;
        if self.anuncio {
            let _ = ramo.send(Evento::Anuncio(true)).await;
        }
        let parados = self.tela.as_ref().filter(|_| canal == "screen").map(|t| t.parados()).unwrap_or_default();
        let o = Opcoes {
            canal: canal.into(),
            fonte,
            som,
            escolhido,
            teto_kbps,
            texto,
            codec: Codec::H264,
            ice: self.ice.clone(),
            tempos: Tempos::default(),
            parados,
        };
        let t = Transmissao::abrir(self.s.clone(), recebe, o)?;
        self.ramos.push(ramo);
        Ok(t)
    }

    fn quem(&mut self, id: &str, f: impl FnOnce(&mut Pessoa)) {
        if let Some(p) = self.pessoas.iter_mut().find(|p| p.id == id) {
            f(p);
        }
    }

    /// Volume e tamanho valem também para a conexão que ainda vai abrir, por isso são repetidos.
    fn acertar(&self) {
        let anunciados = self.pessoas.iter().flat_map(|p| ["mic", "screen", "camera"].map(|c| (p.id.clone(), c)));
        for chave in anunciados.chain(self.extras.iter().cloned()) {
            let v = self.volumes.get(&chave).copied().unwrap_or(1.0);
            self.plateia.volume(&chave.0, chave.1, volume_de(chave.1, v, self.surdo));
        }
        if let Some(t) = &self.tela {
            t.previa(self.cabem.get(&(EU.into(), "screen")).copied().unwrap_or_default(), &self.previa);
        }
        if let Some((velha, _)) = &self.saindo {
            velha.previa((0, 0), &self.previa);
        }
        for ((id, canal), (l, a)) in self.cabem.iter().filter(|((id, _), _)| id != EU) {
            let visivel = *l > 0 && *a > 0;
            if visivel {
                self.plateia.tamanho(id, canal, *l, *a);
            }
            self.plateia.qualidade(id, canal, nivel_para(*a), !visivel);
        }
    }

    /// Compara o que chegou de cada imagem à vista nos últimos segundos.
    fn examinar(&mut self) -> HashMap<(String, &'static str), Saude> {
        let agora = Instant::now();
        let resumir = agora >= self.proximo_resumo;
        if resumir {
            self.proximo_resumo = agora + RESUMO;
        }
        let mut saude = HashMap::new();
        let vistas = self.cabem.iter().filter(|((id, _), (_, a))| *a > 0 && id != EU);
        let mut exames = HashMap::new();
        for (chave, (_, altura)) in vistas {
            let Some(n) = self.plateia.numeros(&chave.0, chave.1) else { continue };
            let mut l = self.exames.remove(chave).unwrap_or_default();
            // Conexão refeita recomeça a conta.
            if l.back().is_some_and(|(_, v)| v.pacotes > n.pacotes) {
                l.clear();
            }
            l.push_back((agora, n));
            if l.len() > EXAMES {
                l.pop_front();
            }
            let (de, antes) = &l[0];
            if let Some(s) = saude::comparar(antes, &l[l.len() - 1].1, agora - *de, *altura) {
                if resumir {
                    motor::anota!(
                        "{}: {}p, {:.0} quadros/s, {:.1} Mbps, {} faltas, {}, {:?}",
                        chave.1, s.altura, s.quadros, s.mbps, s.faltas, s.decodificador, s.lado
                    );
                }
                saude.insert(chave.clone(), s);
            }
            exames.insert(chave.clone(), l);
        }
        self.exames = exames;
        saude
    }

    fn ouvir(&mut self) -> BTreeSet<String> {
        /// Média de amostra (0 a 1) a partir da qual é voz, e não ruído de fundo.
        const VOZ: f64 = 0.008;
        let amostras = 48_000.0 * PASSO.as_secs_f64();
        let mut fala = BTreeSet::new();
        for p in self.pessoas.iter().filter(|p| p.mic) {
            let Some(n) = self.plateia.numeros(&p.id, "mic") else { continue };
            let antes = self.energias.insert(p.id.clone(), n.energia_audio).unwrap_or(n.energia_audio);
            if ((n.energia_audio - antes).max(0.0) / amostras).sqrt() > VOZ {
                fala.insert(p.id.clone());
            }
        }
        fala
    }
}

/// A qualidade que vale pedir para um quadro desta altura.
fn nivel_para(altura: u32) -> Nivel {
    let nome = match altura {
        1200.. => "1440p60",
        620.. => "1080p60",
        330.. => "720p60",
        _ => "576p30",
    };
    por_nome(nome).expect("nível da tabela")
}

#[cfg(test)]
#[path = "../../motor/tests/comum/servidor.rs"]
mod servidor;

#[cfg(test)]
mod testes {
    use super::{servidor::Servidor, *};
    use serde_json::json;

    struct Janela {
        pede: Sender<Pedido>,
        ouve: Receiver<Aviso>,
        quadros: Quadros,
    }

    async fn janela(serv: &Servidor, nome: &str, mic: bool) -> Janela {
        janela_com(serv, "sala", nome, mic, None).await
    }

    async fn janela_com(serv: &Servidor, sala: &str, nome: &str, mic: bool, video: Option<PathBuf>) -> Janela {
        let (pede, pedidos) = flume::unbounded();
        let (avisos, ouve) = flume::unbounded();
        let (quadros, _) = Quadros::novo();
        let meios = Meios {
            ws: serv.url(),
            captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
            mudo: true,
            teste: true,
            video,
        };
        tokio::spawn(Centro::novo(meios, avisos, quadros.clone()).rodar(pedidos));
        let j = Janela { pede, ouve, quadros };
        j.pede(Pedido::Entrar(Entrada {
            sala: sala.into(),
            nome: nome.into(),
            conta: None,
            confirmar: false,
            mic,
            pelo_servidor: false,
        }));
        j.ate(|a| matches!(a, Aviso::Entrou { .. })).await;
        j
    }

    impl Janela {
        fn pede(&self, p: Pedido) {
            assert!(self.pede.send(p).is_ok(), "centro de pé");
        }

        async fn ate(&self, f: impl Fn(&Aviso) -> bool) -> Aviso {
            let mut vistos = vec![];
            let espera = async {
                loop {
                    let a = self.ouve.recv_async().await.expect("centro de pé");
                    if f(&a) {
                        return a;
                    }
                    vistos.push(a);
                }
            };
            match tokio::time::timeout(Duration::from_secs(15), espera).await {
                Ok(a) => a,
                Err(_) => panic!("não veio; antes: {vistos:?}"),
            }
        }

        async fn pessoa(&self, f: impl Fn(&Pessoa) -> bool) -> Pessoa {
            let Aviso::Pessoas(p) = self.ate(|a| matches!(a, Aviso::Pessoas(p) if p.iter().any(&f))).await else {
                unreachable!()
            };
            p.into_iter().find(f).unwrap()
        }
    }

    #[test]
    fn sem_ouvir_cala_so_as_vozes() {
        assert_eq!(volume_de("mic", 0.7, true), 0.0);
        for canal in ["screen", "camera", "file1", "screen2"] {
            assert_eq!(volume_de(canal, 0.7, true), 0.7, "{canal}");
        }
        assert_eq!(volume_de("mic", 0.7, false), 0.7);
    }

    #[test]
    fn so_obriga_o_servidor_quando_ha_um() {
        let com = || Ice { turn: vec!["turn://a:b@c:1".into()], ..Default::default() };
        let mut i = com();
        assert!(obrigar_servidor(&mut i, true) && i.so_turn);
        let mut i = com();
        assert!(obrigar_servidor(&mut i, false) && !i.so_turn, "quem não pediu tenta o direto antes");
        let mut i = Ice::default();
        assert!(!obrigar_servidor(&mut i, true) && !i.so_turn, "sem servidor, avisa e vai direto");
    }

    fn tela(som: bool) -> Pedido {
        Pedido::Mostrar(Tela { alvo: None, mesma: false, nivel: "720p30".into(), kbps: None, texto: false, cursor: true, som: som.then(Escolha::default) })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn dois_apps_conversam_de_ponta_a_ponta() {
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let ana = janela(&serv, "Ana", true).await;
        let bia = janela(&serv, "Bia", false).await;
        let quem = bia.pessoa(|p| p.name == "Ana" && p.mic).await;
        bia.ate(|a| matches!(a, Aviso::Falando(f) if f.contains(&quem.id))).await;

        ana.pede(Pedido::Mic(false));
        bia.pessoa(|p| p.name == "Ana" && !p.mic).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        bia.ouve.drain().for_each(drop);
        tokio::time::sleep(Duration::from_secs(2)).await;
        let falou = bia.ouve.drain().any(|a| matches!(a, Aviso::Falando(f) if !f.is_empty()));
        assert!(!falou, "no mudo ninguém aparece falando");
        ana.pede(Pedido::Mic(true));
        bia.ate(|a| matches!(a, Aviso::Falando(f) if f.contains(&quem.id))).await;

        // A tela começa com as duas já na sala.
        bia.pede(Pedido::Cabe { id: quem.id.clone(), canal: "screen", largura: 640, altura: 360 });
        ana.pede(tela(true));
        ana.ate(|a| *a == Aviso::Tela(true)).await;
        bia.pessoa(|p| p.name == "Ana" && p.screen).await;
        let chave = (quem.id.clone(), "screen".to_owned());
        let mut tamanho = (0, 0);
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if let Some(i) = bia.quadros.tirar().get(&chave) {
                tamanho = (i.largura, i.altura);
                if tamanho == (640, 360) {
                    break;
                }
            }
        }
        assert_eq!(tamanho, (640, 360), "a imagem chega no tamanho do quadro");

        // Quem mostra também vê, só enquanto o quadro está na janela.
        let minha = (EU.to_owned(), "screen".to_owned());
        assert!(!ana.quadros.tirar().contains_key(&minha), "ninguém pediu para ver");
        ana.pede(Pedido::Cabe { id: EU.into(), canal: "screen", largura: 320, altura: 320 });
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(ana.quadros.tirar().get(&minha).map(|i| (i.largura, i.altura)), Some((320, 180)));

        // Trocar no meio: a sala nunca vê a tela parar, e a imagem nova chega no lugar da antiga.
        bia.ouve.drain().for_each(drop);
        ana.pede(tela(false));
        ana.ate(|a| *a == Aviso::Tela(true)).await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        bia.quadros.tirar();
        ana.quadros.tirar();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(bia.quadros.tirar().contains_key(&chave), "a imagem continua chegando");
        let parou = bia.ouve.drain().any(|a| matches!(a, Aviso::Pessoas(p) if p.iter().any(|p| !p.screen)));
        assert!(!parou, "a troca não aparece como parada");
        assert!(ana.quadros.tirar().contains_key(&minha), "a tela nova também aparece para quem mostra");
        ana.pede(Pedido::Cabe { id: EU.into(), canal: "screen", largura: 0, altura: 0 });
        tokio::time::sleep(Duration::from_millis(500)).await;
        ana.quadros.tirar();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!ana.quadros.tirar().contains_key(&minha), "fora da vista ela para");

        bia.pede(Pedido::Dizer("oi".into()));
        ana.ate(|a| matches!(a, Aviso::Mensagem(m) if m.texto == "oi" && m.nome == "Bia")).await;
        ana.pede(Pedido::PararTela);
        bia.pessoa(|p| p.name == "Ana" && !p.screen).await;
        ana.pede(Pedido::Sair);
        bia.ate(|a| matches!(a, Aviso::Pessoas(p) if p.is_empty())).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pausa_sem_anuncio_espera_e_so_volta_com_o_servidor() {
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        serv.modo(|m| drop(m.rotas.insert("/partner/ad-gate".into(), json!({"partner":null}))));
        let ana = janela(&serv, "Ana", false).await;
        serv.mandar("Ana", json!({"type":"broadcast-ad-gate","totalSeconds":60}));
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(!ana.ouve.drain().any(|a| matches!(a, Aviso::Pausa(Some(_)))), "sem tela não há pausa");

        ana.pede(tela(false));
        ana.ate(|a| matches!(a, Aviso::Pausa(Some(p)) if !p.pode && p.faltam > 25)).await;
        ana.pede(Pedido::PausaVista);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(serv.recebidas("ad-gate-no-ad").is_empty(), "não dá para pular");
        tokio::time::sleep(Duration::from_secs(20)).await;
        ana.ate(|a| matches!(a, Aviso::Pausa(Some(p)) if p.pode)).await;
        ana.pede(Pedido::PausaVista);
        ana.ate(|a| matches!(a, Aviso::Pausa(Some(p)) if p.voltando)).await;
        assert_eq!(serv.recebidas("ad-gate-no-ad").len(), 1);
        assert!(serv.recebidas("ad-gate-cleared").is_empty(), "não conta o que não foi visto");
        serv.mandar("Ana", json!({"type":"broadcast-ad-gate-cleared"}));
        ana.ate(|a| *a == Aviso::Pausa(None)).await;
    }

    /// Alguém que mostra `canal`, como o site faz com a segunda tela.
    async fn passa(serv: &Servidor, sala: &str, nome: &str, canais: &[&str], fonte: impl Fn() -> Fonte) -> Vec<Transmissao> {
        let c = Config {
            conta: None,
            confirmar: false,
            url: serv.url(),
            nome: nome.into(),
            sala: sala.into(),
            captcha: Arc::new(|| Box::pin(async { Ok("t".to_owned()) })),
            tempos: Tempos::default(),
        };
        let (s, mut eventos) = Sessao::abrir(c).await.unwrap();
        let mut ramos = vec![];
        let mut t = vec![];
        for canal in canais {
            let (ramo, recebe) = mpsc::channel(256);
            ramos.push(ramo);
            let o = Opcoes {
                canal: (*canal).into(),
                fonte: Some(fonte()),
                som: Some(FonteAudio::Teste),
                escolhido: por_nome("720p30").unwrap(),
                teto_kbps: None,
                texto: false,
                codec: Codec::H264,
                ice: Ice::default(),
                tempos: Tempos::default(),
                parados: Default::default(),
            };
            t.push(Transmissao::abrir(s.clone(), recebe, o).unwrap());
        }
        tokio::spawn(async move {
            while let Some(e) = eventos.recv().await {
                for r in &ramos {
                    let _ = r.send(e.clone()).await;
                }
            }
        });
        t
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn segunda_tela_e_arquivo_aparecem() {
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let ana = janela(&serv, "Ana", false).await;
        let t = passa(&serv, "sala", "Caio", &["screen", "screen2", "file1"], || Fonte::Teste).await;
        let caio = ana.pessoa(|p| p.name == "Caio").await;
        let todos = |e: &BTreeSet<(String, &'static str)>| e.iter().map(|(_, c)| *c).eq(["file1", "screen2"]);
        ana.ate(|a| matches!(a, Aviso::Extras(e) if todos(e))).await;
        ana.pede(Pedido::Cabe { id: caio.id.clone(), canal: "screen2", largura: 640, altura: 360 });
        let chave = (caio.id.clone(), "screen2".to_owned());
        let mut veio = false;
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            veio |= ana.quadros.tirar().contains_key(&chave);
        }
        assert!(veio, "a imagem da segunda tela chega");
        drop(t);
        ana.ate(|a| matches!(a, Aviso::Extras(e) if e.is_empty())).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn nome_novo_vale_sem_sair_da_sala() {
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let ana = janela(&serv, "Ana", false).await;
        let bia = janela(&serv, "Bia", false).await;
        let antes = bia.pessoa(|p| p.name == "Ana").await;
        ana.pede(Pedido::Registrar { nome: "Ana Clara".into(), conta: Some("sessao".into()) });
        let depois = bia.pessoa(|p| p.name == "Ana Clara").await;
        assert_eq!((depois.id, depois.foto.as_deref()), (antes.id, Some("/nova.png")));
        assert_eq!(serv.recebidas("join").len(), 2, "não entrou de novo");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn recusa_do_servidor_chega_com_o_motivo() {
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        serv.modo(|m| m.recusar_join = Some("full".into()));
        let (pede, pedidos) = flume::unbounded();
        let (avisos, ouve) = flume::unbounded();
        let meios = Meios {
            ws: serv.url(),
            captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
            mudo: true,
            teste: true,
            video: None,
        };
        tokio::spawn(Centro::novo(meios, avisos, Quadros::novo().0).rodar(pedidos));
        let e = Entrada { sala: "s".into(), nome: "Ana".into(), conta: None, confirmar: false, mic: false, pelo_servidor: false };
        pede.send(Pedido::Entrar(e)).ok().unwrap();
        let espera = async { while ouve.recv_async().await.unwrap() != Aviso::Fora("full".into()) {} };
        tokio::time::timeout(Duration::from_secs(20), espera).await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn so_para_o_que_foi_recusado_e_parar_vale_com_a_escolha_aberta() {
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let ana = janela(&serv, "Ana", true).await;
        ana.ate(|a| *a == Aviso::Mic(true)).await;
        ana.pede(tela(false));
        ana.ate(|a| *a == Aviso::Tela(true)).await;

        let negar = |p: &str| serv.mandar("Ana", json!({"type":"room-permission-denied","permission":p,"message":"não"}));
        negar("chat");
        ana.ate(|a| matches!(a, Aviso::Recado(_))).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let parou = ana.ouve.drain().any(|a| matches!(a, Aviso::Tela(false) | Aviso::Mic(false)));
        assert!(!parou, "a conversa recusada não derruba nada");
        negar("mic");
        ana.ate(|a| *a == Aviso::Mic(false)).await;
        negar("screen");
        ana.ate(|a| *a == Aviso::Tela(false)).await;

        ana.pede(tela(false));
        ana.pede(Pedido::PararTela);
        tokio::time::sleep(Duration::from_secs(1)).await;
        let fim = ana.ouve.drain().filter(|a| matches!(a, Aviso::Tela(_))).last();
        assert_eq!(fim, Some(Aviso::Tela(false)), "a escolha que chega depois de parar não vale");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn sair_avisa_a_sala_mesmo_com_ela_agitada() {
        let serv = Arc::new(Servidor::abrir("127.0.0.1", 0).await.unwrap());
        let ana = janela(&serv, "Ana", true).await;
        let (agita, para) = (serv.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let ate = para.clone();
        std::thread::spawn(move || {
            while !ate.load(std::sync::atomic::Ordering::Relaxed) {
                agita.mandar("Ana", json!({"type":"chat-rejected","message":"x"}));
                std::thread::sleep(Duration::from_millis(1));
            }
        });
        let (pronto, saiu) = flume::bounded(1);
        ana.pede(Pedido::Fechar(pronto));
        tokio::time::timeout(Duration::from_secs(3), saiu.recv_async()).await.unwrap().unwrap();
        para.store(true, std::sync::atomic::Ordering::Relaxed);
        // Com a máquina ocupada, o servidor de teste demora a ler o que já foi enviado.
        for _ in 0..50 {
            if !serv.recebidas("leave").is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(serv.recebidas("leave").len(), 1);
    }

    /// Uma sala com gente de mentira para ver e fotografar a janela:
    /// `GOLIVE_DEMO=7100 cargo test -p golive-rust demonstracao -- --ignored`, com a pasta dos vídeos em `GOLIVE_VIDEOS`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "fica de pé até ser encerrada"]
    async fn demonstracao() {
        let porta = std::env::var("GOLIVE_DEMO").ok().and_then(|p| p.parse().ok()).unwrap_or(7100);
        let videos = std::env::var_os("GOLIVE_VIDEOS").map(PathBuf::from);
        let serv = Servidor::abrir("127.0.0.1", porta).await.unwrap();
        serv.modo(|m| {
            let s = |n: &str, d: &str, p, t| json!({"handle":n,"description":d,"peopleCount":p,"screenCount":t});
            let rotas = [
                ("/rooms", json!({"rooms":[
                    s("noite-de-jogos", "Só partidas rápidas, pode chegar", 7, 2),
                    s("estudo-rust", "Programando juntos, microfone aberto", 5, 1),
                    s("cinema-da-turma", "", 4, 1),
                    s("desenho-ao-vivo", "Aquarela e café", 3, 1),
                    s("musica-boa", "Peça a próxima no chat", 2, 0),
                ]})),
                ("/rooms/estudo-rust/exists", json!({"exists":true})),
                ("/auth/me", json!({"account":{"username":"nina","displayName":"Nina Prado","bio":"Desenho e café","avatarUrl":"/arquivo/02.png"}})),
                ("/auth/session/refresh", json!({"token":"demonstracao"})),
                ("/account/avatars", json!({"defaults":["/arquivo/01.png","/arquivo/02.png"],"gallery":[],"canUpload":std::env::var_os("GOLIVE_PRO").is_some()})),
                ("/account/profile", json!({"account":{"username":"nina","displayName":"Nina Prado"}})),
                ("/partner/ad-gate", json!({"partner":null})),
                ("/partner", json!({"partner":std::env::var_os("GOLIVE_PAUSA").map(|_| json!({
                    "id":"p1","title":"Café da Vila","description":"Grãos torrados na hora, entregues em casa.",
                    "buttonLabel":"Conhecer","buttonUrl":"http://127.0.0.1/"
                }))})),
            ];
            m.contas = [("Marina", "/arquivo/01.png"), ("Téo", "/arquivo/02.png"), ("Lia", "")].map(|(n, f)| (n.into(), f.into())).into();
            m.pasta = std::env::var_os("GOLIVE_FOTOS").map(Into::into);
            m.rotas.extend(rotas.map(|(r, v)| (r.to_owned(), v)));
        });
        let mut todos = vec![];
        for (nome, video) in [("Marina", Some("editor.h264")), ("Téo", None), ("Lia", Some("painel.h264")), ("Caio", None)] {
            let j = janela_com(&serv, "estudo-rust", nome, true, video.zip(videos.as_ref()).map(|(v, p)| p.join(v))).await;
            if video.is_some() {
                j.pede(Pedido::Mostrar(Tela { alvo: None, mesma: false, nivel: "1080p30".into(), kbps: None, texto: true, cursor: true, som: None }));
            }
            todos.push(j);
        }
        let _segunda = match (&videos, std::env::var_os("GOLIVE_SEGUNDA")) {
            (Some(v), Some(_)) => passa(&serv, "estudo-rust", "Bento", &["screen2"], || Fonte::Arquivo(v.join("painel.h264"))).await,
            _ => vec![],
        };
        for (i, t) in ["Oi, gente!", "Abri o editor aí, dá para ler?", "Lendo tudo, ficou nítido"].iter().enumerate() {
            todos[i].pede(Pedido::Dizer((*t).into()));
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
        if std::env::var_os("GOLIVE_PAUSA").is_some() {
            tokio::time::sleep(Duration::from_secs(50)).await;
            serv.mandar("Nina", json!({"type":"broadcast-ad-gate","totalSeconds":60}));
        }
        todos[2].pede(Pedido::Mic(false));
        todos[3].pede(Pedido::Mic(false));
        loop {
            todos.iter().for_each(|j| j.ouve.drain().for_each(drop));
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
}
