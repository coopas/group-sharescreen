//! O estado da janela e o que cada ação faz. O desenho fica em `telas`.

use crate::{
    atualizar::Versao,
    bandeja::{self, Bandeja, Toque},
    campo::{Campo, Enviou},
    cores::{self, Cores},
    editor::Editor,
    guardado::{self, Conta, Envio, Guardado, SomDaTela},
    sala::{Aviso, Conexao, EU, Entrada, PAUSA, Pausa, Pedido, Quadros, Tela},
    sons::{self, Som},
    temas::{self, Tema},
};
use flume::{Receiver, Sender};
use gpui::{AppContext, AsyncApp, ClipboardItem, Context, Entity, FocusHandle, Focusable, Image, ImageFormat, RenderImage, SharedString, Subscription, WeakEntity, Window, WindowAppearance, ScrollHandle, px};
use motor::{
    api::{Api, Parceiro, Perfil, Sala},
    atualiza::{self, Jeito},
    diario::Queda,
    links,
    proto::{Mensagem, Pessoa},
    receptor::Imagem,
    saude::Saude,
};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const ATUALIZAR_SALAS: Duration = Duration::from_secs(30);
const RECADO: Duration = Duration::from_secs(5);
/// Quanto o cartão do parceiro fica à vista.
const PARCEIRO: Duration = Duration::from_secs(12);
const RENOVAR_CONTA: Duration = Duration::from_secs(12 * 3600);
pub const SITE: &str = "https://golive.nemtudo.me";
/// O endereço da marca d'água original (components/ForkWatermark.tsx). Não mude.
pub const ORIGINAL: &str =
    "https://golive.nemtudo.me/?utm_source=golive_fork&utm_medium=fork&utm_campaign=golive_fork";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pagina {
    Inicio,
    Ajustes,
    Chamada,
}

pub enum Dialogo {
    /// O nome vem antes da primeira sala; depois dele, entra na que estava pedida.
    Nome { depois: Option<String> },
    NaoExiste(String),
    /// O nome escolhido para uma sala pública já é de outra, com gente dentro.
    JaExiste(String),
    Conta { /// Enquanto existir, a janela de login fica aberta.
        esperando: Option<crate::captcha::Fio>, erro: Option<String> },
    Mostrar,
    OutroAparelho(String),
    /// O app caiu da outra vez.
    Queda {
        relato: String,
        sala: Option<String>,
    },
    Aviso { titulo: String, texto: String },
    Volume(String),
    ApagarTema { id: String, nome: String },
    /// Vazio enquanto o perfil não chega.
    Perfil(Option<crate::perfil::Editando>),
}

pub enum Salas {
    Buscando,
    Prontas(Vec<Sala>),
    SemConexao,
}

pub struct Chamada {
    pub sala: String,
    pub eu: String,
    pub pessoas: Vec<Pessoa>,
    pub falando: BTreeSet<String>,
    pub conversa: Vec<Mensagem>,
    pub nao_lidas: usize,
    pub conversa_aberta: bool,
    pub rolagem: ScrollHandle,
    pub mic: bool,
    pub surdo: bool,
    pub tela: bool,
    /// Os ajustes da tela que está no ar, e os que foram pedidos agora.
    pub no_ar: Option<Envio>,
    pedido: Option<Envio>,
    /// A pessoa está escolhendo o que mostrar.
    pub escolhendo: bool,
    pub conexao: Option<Conexao>,
    /// O quadro grande. Vazio: a primeira tela, ou a grade.
    pub foco: Option<(String, &'static str)>,
    pub grade: bool,
    /// O som de quem não tem identidade fixa: vale só nesta chamada.
    sons: HashMap<(String, &'static str), guardado::Som>,
    pub extras: BTreeSet<(String, &'static str)>,
    pub saude: HashMap<(String, &'static str), Saude>,
    /// O que a pessoa escolheu não ver: nem imagem nem som chegam até ela abrir de novo.
    pub fechadas: BTreeSet<(String, &'static str)>,
    pub pausa: Option<Pausa>,
    entrada: Option<SystemTime>,
}

/// Só o que foi pintado ocupa a placa e precisa ser devolvido. Com a janela escondida nada é pintado, e guardar
/// cada quadro encheria a memória em um minuto.
struct Troca<T> {
    atual: Option<T>,
    pintado: bool,
    velhos: Vec<T>,
}

impl<T: Clone> Troca<T> {
    fn nova() -> Self {
        Self { atual: None, pintado: false, velhos: vec![] }
    }

    fn por(&mut self, novo: T) {
        let antigo = self.atual.replace(novo);
        if std::mem::take(&mut self.pintado) {
            self.velhos.extend(antigo);
        }
    }

    fn pintar(&mut self) -> Option<T> {
        self.pintado = self.atual.is_some();
        self.atual.clone()
    }
}

/// Mensagens guardadas; as mais antigas continuam no site.
const CONVERSA_MAX: usize = 500;

/// A imagem de alguém. Fica à parte para um quadro novo não redesenhar a conversa inteira.
pub struct Video {
    quadro: Troca<Arc<RenderImage>>,
    pub medida: (u32, u32),
}

impl Video {
    fn chegou(&mut self, i: Imagem, cx: &mut Context<Self>) {
        let Some(q) = image::RgbaImage::from_raw(i.largura, i.altura, i.bgra) else { return };
        self.quadro.por(Arc::new(RenderImage::new(vec![image::Frame::new(q)])));
        cx.notify();
    }

    /// O quadro de agora, devolvendo à placa a memória dos anteriores.
    pub fn atual(&mut self, window: &mut Window) -> Option<Arc<RenderImage>> {
        for v in self.quadro.velhos.drain(..) {
            let _ = window.drop_image(v);
        }
        self.quadro.pintar()
    }
}

pub struct Campos {
    pub busca: Entity<Campo>,
    pub nome: Entity<Campo>,
    pub sala: Entity<Campo>,
    pub mensagem: Entity<Campo>,
    pub apelido: Entity<Campo>,
    pub usuario: Entity<Campo>,
    pub bio: Entity<Campo>,
    pub tema: Entity<Campo>,
    pub cor: Entity<Campo>,
    pub fonte: Entity<Campo>,
}

impl Campos {
    fn todos(&self) -> [&Entity<Campo>; 10] {
        [&self.busca, &self.nome, &self.sala, &self.mensagem, &self.apelido, &self.usuario, &self.bio, &self.tema, &self.cor, &self.fonte]
    }
}

pub struct Janela {
    pub g: Guardado,
    pub conta: Option<Conta>,
    pub cores: Cores,
    pub escuro: bool,
    /// Os temas da pessoa: arquivo e conteúdo.
    pub temas: Vec<(String, Tema)>,
    pub imagem_do_tema: Option<Arc<RenderImage>>,
    /// De qual arquivo veio a imagem, e com que desfoque.
    pub imagem_de: Option<(String, u32)>,
    pub editor: Option<Editor>,
    pub pagina: Pagina,
    pub salas: Salas,
    pub dialogo: Option<Dialogo>,
    pub ch: Option<Chamada>,
    pub recado: Option<SharedString>,
    pub parceiro: Option<(Parceiro, Option<Arc<Image>>, bool)>,
    pub campos: Campos,
    pub videos: HashMap<(String, String), Entity<Video>>,
    /// Pelo endereço. Vazia: pedida e ainda sem resposta.
    pub fotos: HashMap<String, Option<Arc<RenderImage>>>,
    pub perfil: Option<Perfil>,
    /// Como este app se atualiza. Vazio quando foi compilado da fonte.
    pub jeito: Option<Jeito>,
    pub versao: Versao,
    pub foco: FocusHandle,
    pub cheia: bool,
    /// Os ajustes técnicos do envio estão abertos.
    pub tecnico: bool,
    /// Programas com som aberto agora.
    pub apps: Vec<String>,
    /// Quem codifica a tela neste computador, e se é lento.
    pub codificador: Option<(&'static str, bool)>,
    /// Os que funcionam aqui: nome para a pessoa e nome no GStreamer.
    pub codificadores: Vec<(&'static str, &'static str)>,
    /// Abrir a escolha da tela assim que entrar: veio do botão "Mostrar minha tela".
    mostrar_ao_entrar: bool,
    vistos: HashSet<(String, &'static str)>,
    /// O que este desenho da janela está mostrando.
    pub mostrando: HashSet<(String, &'static str)>,
    pub do_tema: crate::no_tema::DoTema,
    pede: Sender<Pedido>,
    pub api: Api,
    pub pasta: PathBuf,
    /// Cada recado e cada cartão somem no seu tempo; o número diz de qual relógio é.
    vez: usize,
    /// Qual janela de login ainda vale.
    vez_da_conta: usize,
    #[cfg(windows)]
    pub alvos: Vec<(String, motor::captura::Alvo)>,
    #[cfg(windows)]
    pub alvo: usize,
    _ouvintes: Vec<Subscription>,
    _da_janela: Vec<Subscription>,
    /// Há janela na tela.
    pub aberta: bool,
    /// Onde a janela estava, para voltar igual.
    pub medida: Option<gpui::WindowBounds>,
    parceiro_guardado: Option<(Parceiro, Option<Vec<u8>>)>,
    bandeja: Bandeja,
    /// O app abre com o computador.
    pub partida: bool,
}

/// O que a janela recebe pronto ao abrir.
pub struct Ligacoes {
    pub pede: Sender<Pedido>,
    pub avisos: Receiver<Aviso>,
    pub quadros: Quadros,
    pub toque: Receiver<()>,
    pub api: Api,
    pub pasta: PathBuf,
    /// Sala do link com que o app foi aberto.
    pub sala: Option<String>,
    /// A abertura anterior terminou mal.
    pub queda: Option<Queda>,
    pub toca: Sender<Toque>,
}

impl Focusable for Janela {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.foco.clone()
    }
}

impl Janela {
    /// Mostra o que ficou anotado da queda. Quem decide mandar para alguém é a pessoa.
    fn contar_queda(&mut self, q: Queda, cx: &mut Context<Self>) {
        let sala = self.g.ultima.take().filter(|_| q.na_sala);
        self.dialogo = Some(Dialogo::Queda { relato: q.relato, sala });
        #[cfg(windows)]
        {
            let desde = q.desde;
            let busca = cx.background_spawn(async move { motor::diario::do_windows(desde) });
            cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
                let Some(mais) = busca.await else { return };
                let _ = j.update(cx, |j, cx| {
                    motor::anota!("da outra vez: {mais}");
                    if let Some(Dialogo::Queda { relato, .. }) = &mut j.dialogo {
                        *relato += &format!("\n{mais}");
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    pub fn copiar_queda(&mut self, cx: &mut Context<Self>) {
        if let Some(Dialogo::Queda { relato, .. }) = &self.dialogo {
            cx.write_to_clipboard(ClipboardItem::new_string(relato.clone()));
            self.recado("Relatório copiado.", cx);
        }
    }

    /// Vive sem janela nenhuma: quem abre chama [`Self::ligar`].
    pub fn nova(l: Ligacoes, cx: &mut Context<Self>) -> Self {
        let g: Guardado = guardado::ler(&l.pasta, "preferencias.json").unwrap_or_default();
        let conta: Option<Conta> = guardado::ler(&l.pasta, "conta.json");
        let escuro = g.escuro.unwrap_or_else(|| sistema_escuro(cx.window_appearance()));
        let cores = cores::paleta(escuro, if escuro { g.escura } else { g.clara });
        let (temas, erros) = temas::todos(&l.pasta);
        erros.iter().for_each(|e| motor::anota!("tema {e}"));
        let campo = |dica: &str, limite, cx: &mut Context<Self>| cx.new(|cx| Campo::novo(dica, limite, cores, cx));
        let campos = Campos {
            busca: campo("Link, código ou nome da sala", 300, cx),
            nome: campo("Como você quer aparecer", 40, cx),
            sala: campo("Dê um nome à sua sala", 32, cx),
            mensagem: campo("Mensagem para a sala", 2000, cx),
            apelido: campo("Seu nome", crate::perfil::NOME_MAX, cx),
            usuario: campo("usuario", crate::perfil::USUARIO_MAX, cx),
            bio: campo("Uma frase sobre você", crate::perfil::BIO_MAX, cx),
            tema: campo("Nome do tema", temas::NOME_MAX, cx),
            cor: campo("#rrggbb", 9, cx),
            fonte: campo("Fonte do computador", 60, cx),
        };
        campos.nome.update(cx, |c, cx| c.por(&g.nome, cx));
        let ouvintes = vec![
            cx.observe(&campos.busca, |_, _, cx| cx.notify()),
            cx.subscribe(&campos.nome, |j, _, _: &Enviou, cx| j.confirmar_nome(cx)),
            cx.observe(&campos.sala, |_, _, cx| cx.notify()),
            cx.observe(&campos.cor, |j, _, cx| j.cor_escrita(cx)),
            cx.observe(&campos.fonte, |j, _, cx| j.fonte_escrita(cx)),
            cx.subscribe(&campos.mensagem, |j, _, _: &Enviou, cx| j.dizer(cx)),
            cx.observe_self(|j, _| {
                let e = j.na_bandeja();
                j.bandeja.mostrar(e);
            }),
        ];
        let partida = motor::partida::ligada();
        let mut j = Self {
            conta,
            cores,
            escuro,
            temas,
            imagem_do_tema: None,
            imagem_de: None,
            editor: None,
            pagina: Pagina::Inicio,
            salas: Salas::Buscando,
            dialogo: None,
            ch: None,
            recado: None,
            parceiro: None,
            campos,
            videos: HashMap::new(),
            fotos: HashMap::new(),
            perfil: None,
            jeito: atualiza::jeito(),
            versao: Versao::Atual,
            foco: cx.focus_handle(),
            cheia: false,
            tecnico: false,
            apps: vec![],
            codificador: None,
            codificadores: vec![],
            mostrar_ao_entrar: false,
            vistos: HashSet::new(),
            mostrando: HashSet::new(),
            do_tema: Default::default(),
            pede: l.pede,
            api: l.api,
            pasta: l.pasta,
            vez: 0,
            vez_da_conta: 0,
            #[cfg(windows)]
            alvos: vec![],
            #[cfg(windows)]
            alvo: 0,
            _ouvintes: ouvintes,
            _da_janela: vec![],
            aberta: false,
            medida: None,
            parceiro_guardado: None,
            bandeja: Bandeja::nova(l.toca, bandeja::Estado { fundo: g.fundo, partida, ..Default::default() }),
            partida,
            g,
        };
        j.ouvir(l.avisos, l.quadros, l.toque, cx);
        j.acompanhar_salas(cx);
        j.renovar_conta(cx);
        j.acompanhar_versoes(cx);
        j.acompanhar_temas(cx);
        if j.g.tema.is_some() {
            j.pintar(cx);
        }
        let esta = env!("CARGO_PKG_VERSION");
        if j.g.versao != esta {
            if !std::mem::replace(&mut j.g.versao, esta.into()).is_empty() {
                j.recado(format!("Go Live Rust atualizado para a versão {esta}."), cx);
            }
            j.gravar();
        }
        motor::placa::preferir(j.g.codificador.clone());
        if let Some(q) = l.queda.filter(Queda::importa) {
            // A queda de uma versão antiga, contada na primeira abertura da nova, não diz nada sobre o caminho de agora.
            let video = motor::placa::foi_o_video(&q.relato) && q.relato.starts_with(&format!("Go Live Rust {esta},"));
            // Quem fecha o app à força também deixa a marca, e o tema não tem culpa disso.
            let defeito = q.relato.contains("PÂNICO") || q.relato.contains("QUEDA");
            j.contar_queda(q, cx);
            if video {
                j.g.sem_placa = esta.into();
                j.gravar();
                j.recado("O driver de vídeo derrubou o app. Agora as telas chegam pelo processador, para não cair de novo.", cx);
            } else if defeito && j.largar_codigo(cx) {
                j.recado("O tema com código ficou de fora porque o app caiu. Ele continua em Ajustes.", cx);
            }
        }
        if j.g.sem_placa == esta {
            motor::anota!("recebendo pelo processador: o driver de vídeo já caiu nesta versão");
            motor::placa::receber_sem_placa();
        }
        // A prova leva um instante: feita agora, a primeira tela da chamada não espera por ela.
        std::thread::spawn(|| motor::placa::leitura());
        // Só serve para voltar de uma queda: em outro fim, ninguém precisa saber onde a pessoa estava.
        if j.g.ultima.take().is_some() {
            j.gravar();
        }
        if let Some(sala) = l.sala {
            cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
                let _ = j.update(cx, |j, cx| j.entrar_por(&sala, cx));
            })
            .detach();
        }
        j
    }

    /// O que só existe enquanto há janela.
    pub fn ligar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._da_janela = vec![
            // A saída de um tema que deixou a janela sem botões: vale com qualquer coisa em foco, e até sem nada.
            cx.observe_keystrokes(|j, e, _, cx| {
                let k = &e.keystroke;
                if k.key == "t" && k.modifiers.secondary(cx) && k.modifiers.shift {
                    j.tema_padrao(cx);
                }
            }),
            cx.subscribe_in(&self.campos.busca, window, |j, _, _: &Enviou, w, cx| j.entrar_do_campo(w, cx)),
            cx.subscribe_in(&self.campos.sala, window, |j, _, _: &Enviou, w, cx| j.criar_sala(w, cx)),
            cx.observe_window_bounds(window, |j, w, _| {
                if !w.is_fullscreen() {
                    j.medida = Some(w.window_bounds());
                }
            }),
            cx.observe_window_appearance(window, |j, w, cx| j.seguir_o_sistema(w.appearance(), cx)),
        ];
        self.seguir_o_sistema(window.appearance(), cx);
        self.aberta = true;
        if let Some((p, imagem)) = self.parceiro_guardado.take() {
            self.mostrar_parceiro(p, imagem, cx);
        }
    }

    /// A janela fechou e o app continua: nada de vídeo chega nem fica na memória até ela voltar.
    pub fn desligar(&mut self, cx: &mut Context<Self>) {
        self.a_vista(HashSet::new(), cx);
        self.videos.clear();
        self._da_janela.clear();
        (self.aberta, self.cheia) = (false, false);
        if !std::mem::replace(&mut self.g.contou_fundo, true) {
            self.gravar();
            crate::vida::avisar(
                "O Go Live Rust continua aberto",
                "Ele está no ícone perto do relógio. Clique com o botão direito nele para fechar de vez.".into(),
                cx,
            );
        }
    }

    fn seguir_o_sistema(&mut self, a: WindowAppearance, cx: &mut Context<Self>) {
        if self.g.escuro.is_none() && !self.com_tema() && self.escuro != sistema_escuro(a) {
            self.escuro = !self.escuro;
            self.pintar(cx);
        }
    }

    fn na_bandeja(&self) -> bandeja::Estado {
        let ch = self.ch.as_ref();
        bandeja::Estado {
            na_sala: ch.is_some(),
            mic: ch.is_some_and(|c| c.mic),
            surdo: ch.is_some_and(|c| c.surdo),
            fundo: self.g.fundo,
            partida: self.partida,
        }
    }

    pub fn trocar_fundo(&mut self, cx: &mut Context<Self>) {
        self.g.fundo = !self.g.fundo;
        self.gravar();
        cx.notify();
    }

    pub fn trocar_partida(&mut self, cx: &mut Context<Self>) {
        match motor::partida::mudar(!self.partida) {
            Ok(()) => self.partida = !self.partida,
            Err(e) => {
                motor::anota!("abrir com o computador: {e:#}");
                self.recado("Não consegui mudar o que abre com o computador.", cx);
            }
        }
        cx.notify();
    }

    fn ouvir(&self, avisos: Receiver<Aviso>, quadros: Quadros, toque: Receiver<()>, cx: &mut Context<Self>) {
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            while let Ok(a) = avisos.recv_async().await {
                if j.update(cx, |j, cx| j.aviso(a, cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            while toque.recv_async().await.is_ok() {
                if j.update(cx, |j, cx| j.quadros(quadros.tirar(), cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn acompanhar_salas(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                // Em chamada ninguém está vendo a lista.
                let Ok(api) = j.update(cx, |j, _| (j.pagina == Pagina::Inicio).then(|| j.api.clone())) else { return };
                if let Some(api) = api {
                    let r = cx.background_spawn(async move { api.salas() }).await;
                    let certo = j.update(cx, |j, cx| {
                        match r {
                            Ok(s) => j.salas = Salas::Prontas(s),
                            Err(_) if matches!(j.salas, Salas::Prontas(_)) => {}
                            Err(_) => j.salas = Salas::SemConexao,
                        }
                        cx.notify();
                    });
                    if certo.is_err() {
                        return;
                    }
                }
                cx.background_executor().timer(ATUALIZAR_SALAS).await;
            }
        })
        .detach();
    }

    /// Só o Go Live encerra a conta aqui; ficar sem internet não desconecta ninguém.
    fn renovar_conta(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok((api, conta)) = j.update(cx, |j, _| (j.api.clone(), j.conta.clone())) else { return };
                if let Some(c) = conta {
                    let velho = c.token.clone();
                    let r = cx.background_spawn(async move { api.renovar(&c.token) }).await;
                    let _ = j.update(cx, |j, cx| match r {
                        Ok(novo) if j.conta.as_ref().is_some_and(|c| c.token == velho) => match novo {
                            Some(token) => {
                                let nome = j.conta.take().map(|c| c.nome).unwrap_or_default();
                                j.guardar_conta(Some(Conta { nome, token }), cx);
                                j.buscar_perfil(cx);
                            }
                            None => {
                                j.guardar_conta(None, cx);
                                j.recado("Sua conta saiu. Entre de novo quando quiser.", cx);
                            }
                        },
                        _ => j.buscar_perfil(cx),
                    });
                }
                cx.background_executor().timer(RENOVAR_CONTA).await;
            }
        })
        .detach();
    }

    /// Nome, foto e plano de quem está na conta.
    pub fn buscar_perfil(&self, cx: &mut Context<Self>) {
        let Some(token) = self.conta.as_ref().map(|c| c.token.clone()) else { return };
        let (api, t) = (self.api.clone(), token.clone());
        let vai = cx.background_spawn(async move { api.perfil(&t) });
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(p) = vai.await else { return };
            let _ = j.update(cx, |j, cx| {
                if j.conta.as_ref().is_some_and(|c| c.token == token) {
                    j.chegou_perfil(p, cx);
                }
            });
        })
        .detach();
    }

    fn aviso(&mut self, a: Aviso, cx: &mut Context<Self>) {
        if let Aviso::Saude(s) = a {
            // Só aparece no volume de uma pessoa: fora dali não vale redesenhar.
            if matches!(self.dialogo, Some(Dialogo::Volume(_))) {
                cx.notify();
            }
            if let Some(ch) = &mut self.ch {
                ch.saude = s;
            }
            return;
        }
        cx.notify();
        if let Aviso::Recado(r) = a {
            return self.recado(r, cx);
        }
        let Some(ch) = &mut self.ch else { return };
        match a {
            Aviso::Entrou { eu } => {
                let primeira = ch.eu.is_empty();
                ch.eu = eu;
                ch.entrada.get_or_insert(SystemTime::now());
                if primeira {
                    self.g.visitou(&ch.sala, agora());
                    motor::diario::sala(true);
                    self.som(Som::Entrou);
                    self.gravar();
                    if std::mem::take(&mut self.mostrar_ao_entrar) {
                        self.abrir_mostrar(cx);
                    }
                }
            }
            Aviso::Pessoas(p) => {
                let antes = ch.pessoas.len();
                let ids: HashSet<_> = p.iter().map(|p| p.id.clone()).collect();
                let (chegou, saiu) = (p.len() > antes && antes > 0, p.len() < antes);
                let velhas = std::mem::replace(&mut ch.pessoas, p);
                let novas: Vec<Pessoa> =
                    ch.pessoas.iter().filter(|p| velhas.iter().all(|v| v.id != p.id)).cloned().collect();
                let fotos: Vec<String> = ch.pessoas.iter().filter_map(|p| p.foto.clone()).collect();
                if ch.foco.as_ref().is_some_and(|(id, _)| id != EU && !ids.contains(id)) {
                    ch.foco = None;
                }
                self.podar_videos();
                for p in &novas {
                    self.lembrar_sons(p);
                }
                self.buscar_fotos(fotos, cx);
                if chegou {
                    self.som(Som::Entrou);
                } else if saiu {
                    self.som(Som::Saiu);
                }
            }
            Aviso::Falando(f) => ch.falando = f,
            Aviso::Extras(e) => {
                ch.extras = e;
                self.podar_videos();
            }
            Aviso::Conversa(m) => {
                ch.conversa = m;
                ch.rolagem.scroll_to_bottom();
            }
            Aviso::Mensagem(m) => {
                let minha = m.de == ch.eu;
                // Quem está lendo o que passou continua onde está.
                if minha || ch.rolagem.offset().y <= px(40.) - ch.rolagem.max_offset().y {
                    ch.rolagem.scroll_to_bottom();
                }
                ch.conversa.push(m);
                let sobra = ch.conversa.len().saturating_sub(CONVERSA_MAX);
                ch.conversa.drain(..sobra);
                if !ch.conversa_aberta && !minha {
                    ch.nao_lidas += 1;
                    self.som(Som::Mensagem);
                }
            }
            Aviso::Apagada(id) => ch.conversa.retain(|m| m.id != id),
            Aviso::Mic(sim) => ch.mic = sim,
            Aviso::Tela(sim) => {
                let antes = ch.tela;
                let como = ch.pedido.as_ref().map(Envio::nivel).unwrap_or_default();
                motor::anota!("tela: {}", if sim { format!("no ar {como}") } else { "parou".into() });
                (ch.tela, ch.escolhendo) = (sim, false);
                let pedido = ch.pedido.take();
                ch.no_ar = if sim { pedido.or(ch.no_ar.take()) } else { None };
                if !sim {
                    ch.foco.take_if(|(id, _)| id == EU);
                    self.videos.remove(&(EU.into(), "screen".into()));
                }
                if antes != sim {
                    self.som(if sim { Som::Liga } else { Som::Desliga });
                }
            }
            Aviso::Conexao(c) => ch.conexao = Some(c),
            Aviso::Pausa(p) => {
                if p.is_some() {
                    self.dialogo = None;
                    self.parceiro = None;
                    if !self.aberta {
                        // A tela só continua quando a pessoa disser.
                        cx.defer(crate::vida::mostrar);
                    }
                } else {
                    self.videos.remove(&(PAUSA.into(), PAUSA.into()));
                }
                ch.pausa = p;
            }
            Aviso::Parceiro(p, imagem) => self.mostrar_parceiro(p, imagem, cx),
            Aviso::Fora(motivo) => self.fora(&motivo, cx),
            Aviso::Recado(_) | Aviso::Saude(_) => {}
        }
    }

    /// Solta a imagem de quem parou de mostrar.
    fn podar_videos(&mut self) {
        let Some(ch) = &mut self.ch else { return };
        let mostra = |id: &String, canal: &str| match canal {
            "screen" => ch.pessoas.iter().any(|p| p.id == *id && p.screen),
            "camera" => ch.pessoas.iter().any(|p| p.id == *id && p.camera),
            c => ch.extras.iter().any(|(de, e)| de == id && *e == c),
        };
        self.videos.retain(|(id, canal), _| id == PAUSA || id == EU || mostra(id, canal));
        // Parou e começou outra: é uma transmissão nova, e aparece.
        ch.fechadas.retain(|(id, canal)| mostra(id, canal));
        if ch.foco.as_ref().is_some_and(|(id, canal)| id != EU && *canal != "mic" && !mostra(id, canal)) {
            ch.foco = None;
        }
    }

    fn quadros(&mut self, novos: HashMap<(String, String), Imagem>, cx: &mut Context<Self>) {
        for (chave, i) in novos {
            // Um quadro atrasado de quem já saiu não volta a ocupar memória.
            let conhecida = self.ch.as_ref().is_some_and(|c| {
                if c.fechadas.iter().any(|(id, canal)| *id == chave.0 && *canal == chave.1) {
                    return false;
                }
                chave.0 == PAUSA && c.pausa.is_some()
                    || chave.0 == EU && c.tela && self.g.previa
                    || matches!(chave.1.as_str(), "screen" | "camera") && c.pessoas.iter().any(|p| p.id == chave.0)
                    || c.extras.iter().any(|(id, canal)| *id == chave.0 && *canal == chave.1)
            });
            if !conhecida {
                continue;
            }
            let novo = !self.videos.contains_key(&chave);
            let v = self
                .videos
                .entry(chave)
                .or_insert_with(|| cx.new(|_| Video { quadro: Troca::nova(), medida: (0, 0) }));
            v.update(cx, |v, cx| v.chegou(i, cx));
            if novo {
                cx.notify();
            }
        }
    }

    /// A imagem que saiu da vista para de chegar; a que apareceu volta.
    pub fn a_vista(&mut self, agora: HashSet<(String, &'static str)>, cx: &mut Context<Self>) {
        for (id, canal) in self.vistos.difference(&agora) {
            let _ = self.pede.send(Pedido::Cabe { id: id.clone(), canal, largura: 0, altura: 0 });
            if let Some(v) = self.videos.get(&(id.clone(), (*canal).to_owned())) {
                v.update(cx, |v, _| v.medida = (0, 0));
            }
        }
        self.vistos = agora;
    }

    pub fn pedir(&self, p: Pedido) {
        let _ = self.pede.send(p);
    }

    pub fn canal(&self) -> Sender<Pedido> {
        self.pede.clone()
    }

    pub fn som(&self, s: Som) {
        if self.g.sons {
            sons::tocar(s);
        }
    }

    pub fn gravar(&mut self) {
        if let Err(e) = guardado::gravar(&self.pasta, "preferencias.json", &self.g) {
            motor::anota!("não consegui guardar as preferências: {e}");
        }
    }

    /// Falso quando a conta que saiu continua no disco.
    pub fn guardar_conta(&mut self, c: Option<Conta>, cx: &mut Context<Self>) -> bool {
        let mut ficou = false;
        match &c {
            Some(c) => {
                if let Err(e) = guardado::gravar(&self.pasta, "conta.json", c) {
                    motor::anota!("não consegui guardar a conta: {e}");
                }
            }
            None => {
                if let Err(e) = guardado::apagar(&self.pasta, "conta.json") {
                    motor::anota!("não consegui apagar a conta: {e}");
                    ficou = true;
                }
            }
        }
        if c.is_none() {
            self.perfil = None;
        }
        self.conta = c;
        cx.notify();
        !ficou
    }

    pub fn recado(&mut self, r: impl Into<SharedString>, cx: &mut Context<Self>) {
        let r = r.into();
        if !self.aberta {
            crate::vida::avisar("Go Live Rust", r.to_string(), cx);
        }
        self.recado = Some(r);
        self.vez += 1;
        let vez = self.vez;
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(RECADO).await;
            let _ = j.update(cx, |j, cx| {
                if j.vez == vez {
                    j.recado = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn mostrar_parceiro(&mut self, p: Parceiro, imagem: Option<Vec<u8>>, cx: &mut Context<Self>) {
        // Só conta como visto o que apareceu.
        if !self.aberta {
            self.parceiro_guardado = Some((p, imagem));
            return;
        }
        self.pedir(Pedido::ParceiroVisto(p.id.clone()));
        let imagem = imagem.and_then(|b| {
            let f = match image::guess_format(&b).ok()? {
                image::ImageFormat::Png => ImageFormat::Png,
                image::ImageFormat::Jpeg => ImageFormat::Jpeg,
                image::ImageFormat::WebP => ImageFormat::Webp,
                image::ImageFormat::Gif => ImageFormat::Gif,
                _ => return None,
            };
            Some(Arc::new(Image::from_bytes(f, b)))
        });
        let id = p.id.clone();
        self.parceiro = Some((p, imagem, false));
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(PARCEIRO).await;
            let _ = j.update(cx, |j, cx| {
                if j.parceiro.as_ref().is_some_and(|(p, ..)| p.id == id) {
                    j.fechar_parceiro(cx);
                }
            });
        })
        .detach();
    }

    /// Sai deslizando e só depois some.
    pub fn fechar_parceiro(&mut self, cx: &mut Context<Self>) {
        let Some((_, _, saindo)) = self.parceiro.as_mut().filter(|p| !p.2) else { return };
        *saindo = true;
        cx.notify();
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_millis(260)).await;
            let _ = j.update(cx, |j, cx| {
                j.parceiro.take_if(|p| p.2);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn ir(&mut self, p: Pagina, cx: &mut Context<Self>) {
        self.pagina = p;
        self.cheia = false;
        cx.notify();
    }

    pub fn pintar(&mut self, cx: &mut Context<Self>) {
        let tema = self.tema_em_uso().cloned();
        let e = tema.as_ref().map(|t| t.estilo.clone()).unwrap_or_default();
        self.cores = match &tema {
            Some(t) => t.cores,
            None => cores::paleta(self.escuro, if self.escuro { self.g.escura } else { self.g.clara }),
        };
        if let Some(t) = tema {
            self.escuro = t.escuro;
        }
        self.vestir_codigo(cx);
        self.buscar_imagem_do_tema(&e, cx);
        temas::vestir(e);
        let c = self.cores;
        for campo in self.campos.todos() {
            campo.update(cx, |x, cx| {
                x.pintar(c);
                cx.notify();
            });
        }
        cx.notify();
    }

    pub fn trocar_tema(&mut self, escuro: bool, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            return self.recado("Salve ou descarte o tema antes de trocar.", cx);
        }
        self.escuro = escuro;
        self.g.escuro = Some(escuro);
        self.g.tema = None;
        self.gravar();
        self.pintar(cx);
    }

    pub fn trocar_paleta(&mut self, escuro: bool, i: usize, cx: &mut Context<Self>) {
        if escuro { self.g.escura = i } else { self.g.clara = i }
        self.trocar_tema(escuro, cx);
    }

    pub fn favoritar(&mut self, sala: &str, cx: &mut Context<Self>) {
        self.g.favoritar(sala);
        self.gravar();
        cx.notify();
    }

    // --- entrar e sair ---

    pub fn entrar_do_campo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let colado = self.campos.busca.read(cx).texto();
        if colado.is_empty() {
            let f = self.campos.busca.focus_handle(cx);
            window.focus(&f, cx);
            return self.recado("Cole no campo o link ou o código da sala. Para abrir a sua, dê um nome logo abaixo.", cx);
        }
        self.entrar_por(&colado, cx);
    }

    /// Um link ou código que a pessoa trouxe. Um dígito errado criaria outra sala, então confere antes.
    pub fn entrar_por(&mut self, colado: &str, cx: &mut Context<Self>) {
        let sala = links::sala_de(colado);
        if !links::codigo_valido(&sala) {
            return self.recado("Isso não parece um link nem um código do Go Live.", cx);
        }
        let (api, s) = (self.api.clone(), sala.clone());
        let busca = cx.background_spawn(async move { api.existe(&s) });
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = busca.await;
            let _ = j.update(cx, |j, cx| match r {
                // Um segundo clique, com a resposta do primeiro já dada.
                _ if j.ch.as_ref().is_some_and(|c| c.sala == sala) => {}
                Ok(true) => {
                    j.campos.busca.update(cx, |c, cx| c.por("", cx));
                    j.entrar(sala, false, cx);
                }
                Ok(false) => {
                    j.dialogo = Some(Dialogo::NaoExiste(sala));
                    cx.notify();
                }
                Err(e) => j.recado(format!("Não consegui procurar a sala: {e:#}"), cx),
            });
        })
        .detach();
    }

    pub fn entrar(&mut self, sala: String, confirmar: bool, cx: &mut Context<Self>) {
        if self.nome().is_empty() {
            self.dialogo = Some(Dialogo::Nome { depois: Some(sala) });
            return cx.notify();
        }
        self.dialogo = None;
        self.parceiro = None;
        self.videos.clear();
        self.vistos.clear();
        self.pedir(Pedido::Entrar(Entrada {
            sala: sala.clone(),
            nome: self.nome(),
            conta: self.conta.as_ref().map(|c| c.token.clone()),
            confirmar,
            mic: self.g.mic_ao_entrar,
            // Com o perfil ainda por chegar, vale o que a pessoa escolheu: o servidor só atende quem tem direito.
            pelo_servidor: self.g.pelo_servidor
                && self.conta.is_some()
                && (self.perfil.is_none() || self.tem(guardado::PRO_SERVIDOR)),
        }));
        self.ch = Some(Chamada {
            sala,
            eu: String::new(),
            pessoas: vec![],
            falando: BTreeSet::new(),
            conversa: vec![],
            nao_lidas: 0,
            conversa_aberta: false,
            rolagem: ScrollHandle::new(),
            mic: false,
            surdo: false,
            tela: false,
            no_ar: None,
            pedido: None,
            escolhendo: false,
            conexao: None,
            foco: None,
            grade: false,
            sons: HashMap::new(),
            extras: BTreeSet::new(),
            saude: HashMap::new(),
            fechadas: BTreeSet::new(),
            pausa: None,
            entrada: None,
        });
        self.ir(Pagina::Chamada, cx);
    }

    /// Quem tem conta aparece com o nome dela.
    pub fn nome(&self) -> String {
        self.conta.as_ref().map_or_else(|| self.g.nome.clone(), |c| c.nome.clone())
    }

    pub fn sair(&mut self, cx: &mut Context<Self>) {
        self.pedir(Pedido::Sair);
        self.som(Som::Saiu);
        self.fim_da_chamada(cx);
    }

    fn fim_da_chamada(&mut self, cx: &mut Context<Self>) {
        motor::diario::sala(false);
        self.g.ultima = None;
        self.gravar();
        self.ch = None;
        self.parceiro = None;
        self.mostrar_ao_entrar = false;
        self.videos.clear();
        self.vistos.clear();
        self.ir(Pagina::Inicio, cx);
    }

    fn fora(&mut self, motivo: &str, cx: &mut Context<Self>) {
        let sala = self.ch.as_ref().map(|c| c.sala.clone()).unwrap_or_default();
        self.fim_da_chamada(cx);
        self.dialogo = Some(if motivo == "other-device" {
            Dialogo::OutroAparelho(sala)
        } else if motivo == "name-taken" && self.conta.is_none() {
            self.recado("Já tem alguém com esse nome na sala. Escolha outro.", cx);
            Dialogo::Nome { depois: Some(sala) }
        } else {
            let (titulo, texto) = explicar(motivo);
            Dialogo::Aviso { titulo, texto }
        });
    }

    pub fn confirmar_nome(&mut self, cx: &mut Context<Self>) {
        let nome = self.campos.nome.read(cx).texto();
        if nome.is_empty() {
            return;
        }
        self.g.nome = nome;
        self.gravar();
        if let Some(Dialogo::Nome { depois }) = self.dialogo.take()
            && let Some(sala) = depois
        {
            self.entrar(sala, false, cx);
        }
        cx.notify();
    }

    /// Uma sala privada na hora, sem escolher nome.
    pub fn nova_sala(&mut self, mostrar: bool, cx: &mut Context<Self>) {
        self.mostrar_ao_entrar = mostrar;
        self.entrar(links::sala_nova(if mostrar { "tela" } else { "" }), false, cx);
    }

    pub fn criar_sala(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nome = self.campos.sala.read(cx).texto();
        self.mostrar_ao_entrar = false;
        if !self.g.publica {
            self.campos.sala.update(cx, |c, cx| c.por("", cx));
            return self.entrar(links::sala_nova(&nome), false, cx);
        }
        let sala = links::sala_publica(&nome);
        if sala.is_empty() {
            let f = self.campos.sala.focus_handle(cx);
            window.focus(&f, cx);
            return self.recado("Uma sala pública precisa de um nome, com letras ou números.", cx);
        }
        // Começar uma sala não pode jogar a pessoa no meio da conversa de outras sem avisar.
        let (api, s) = (self.api.clone(), sala.clone());
        let busca = cx.background_spawn(async move { api.existe(&s) });
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = busca.await;
            let _ = j.update(cx, |j, cx| match r {
                _ if j.ch.as_ref().is_some_and(|c| c.sala == sala) => {}
                Ok(true) => {
                    j.dialogo = Some(Dialogo::JaExiste(sala));
                    cx.notify();
                }
                Ok(false) => {
                    j.campos.sala.update(cx, |c, cx| c.por("", cx));
                    j.entrar(sala, false, cx);
                }
                Err(e) => j.recado(format!("Não consegui conferir o nome: {e:#}"), cx),
            });
        })
        .detach();
    }

    pub fn trocar_tipo(&mut self, publica: bool, cx: &mut Context<Self>) {
        if self.g.publica != publica {
            self.g.publica = publica;
            self.som(Som::Toque);
            self.gravar();
            cx.notify();
        }
    }

    pub fn copiar_link(&mut self, sala: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(links::link(sala)));
        self.recado("Link copiado. Mande para quem você quer na sala.", cx);
    }

    // --- na chamada ---

    pub fn trocar_mic(&mut self, cx: &mut Context<Self>) {
        let Some(ch) = &mut self.ch else { return };
        if ch.eu.is_empty() {
            return;
        }
        ch.mic = !ch.mic;
        let liga = ch.mic;
        self.pedir(Pedido::Mic(liga));
        self.som(if liga { Som::Liga } else { Som::Desliga });
        cx.notify();
    }

    pub fn trocar_surdo(&mut self, cx: &mut Context<Self>) {
        let Some(ch) = &mut self.ch else { return };
        ch.surdo = !ch.surdo;
        let s = ch.surdo;
        self.pedir(Pedido::Surdo(s));
        cx.notify();
    }

    pub fn trocar_conversa(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ch) = &mut self.ch else { return };
        ch.conversa_aberta = !ch.conversa_aberta;
        ch.rolagem.scroll_to_bottom();
        ch.nao_lidas = 0;
        let alvo = if ch.conversa_aberta { self.campos.mensagem.focus_handle(cx) } else { self.foco.clone() };
        window.focus(&alvo, cx);
        cx.notify();
    }

    pub fn dizer(&mut self, cx: &mut Context<Self>) {
        let texto = self.campos.mensagem.read(cx).texto();
        if texto.is_empty() || self.ch.as_ref().is_none_or(|c| c.eu.is_empty()) {
            return;
        }
        self.pedir(Pedido::Dizer(texto));
        self.campos.mensagem.update(cx, |c, cx| c.por("", cx));
    }

    pub fn abrir_mostrar(&mut self, cx: &mut Context<Self>) {
        #[cfg(windows)]
        {
            self.alvos = motor::captura::opcoes();
            self.alvo = 0;
        }
        self.dialogo = Some(Dialogo::Mostrar);
        self.acompanhar_apps(cx);
        self.conhecer_placa(cx);
        cx.notify();
    }

    /// O que está no ar já é o que está marcado? A lista de apps não conta: ela muda na hora.
    pub fn em_dia(&self) -> bool {
        let agora = &self.g.envio.no_plano(|r| self.tem(r));
        self.ch.as_ref().and_then(|c| c.no_ar.as_ref()).is_some_and(|n| {
            // Calar vale na hora; só pôr som em uma tela que começou sem ele precisa da troca.
            (n.som != SomDaTela::Nenhum || agora.som == SomDaTela::Nenhum)
                && Envio { som: n.som, fora: n.fora.clone(), ..agora.clone() } == *n
        })
    }

    /// Descobre quem codifica, e com o que mais dá para codificar.
    pub fn conhecer_placa(&mut self, cx: &mut Context<Self>) {
        if self.codificador.is_some() {
            return;
        }
        let placa = cx.background_spawn(async {
            (motor::placa::placa().ok().map(|p| (p.nome, p.lenta)), motor::placa::opcoes())
        });
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let (p, opcoes) = placa.await;
            let _ = j.update(cx, |j, cx| {
                (j.codificador, j.codificadores) = (p, opcoes);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn usar_codificador(&mut self, qual: Option<String>, cx: &mut Context<Self>) {
        self.g.codificador.clone_from(&qual);
        self.gravar();
        motor::placa::preferir(qual);
        self.codificador = None;
        self.conhecer_placa(cx);
        cx.notify();
    }

    /// Mantém a lista de programas em dia enquanto a pessoa escolhe.
    fn acompanhar_apps(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let lista = cx.background_spawn(async { motor::computador::programas() }).await;
                let aberto = j.update(cx, |j, cx| {
                    if j.apps != lista {
                        j.apps = lista;
                        cx.notify();
                    }
                    matches!(j.dialogo, Some(Dialogo::Mostrar))
                });
                if !matches!(aberto, Ok(true)) {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(2)).await;
            }
        })
        .detach();
    }

    /// Muda o envio, guarda e, com a tela no ar, já aplica o som.
    pub fn envio(&mut self, f: impl FnOnce(&mut Envio), cx: &mut Context<Self>) {
        f(&mut self.g.envio);
        self.gravar();
        if self.tela_tem_som() {
            self.pedir(Pedido::SomDaTela(self.g.envio.escolha()));
        }
        cx.notify();
    }

    /// A tela no ar, ou a que está entrando, começou com som: trocar e calar valem na hora.
    fn tela_tem_som(&self) -> bool {
        let com = |e: &Option<Envio>| e.as_ref().is_some_and(|e| e.som != SomDaTela::Nenhum);
        self.ch.as_ref().is_some_and(|c| com(&c.no_ar) || com(&c.pedido))
    }

    /// O que a sala ouve do computador agora. Vazio sem tela no ar.
    pub fn som_no_ar(&self) -> Option<String> {
        let no_ar = self.ch.as_ref()?.no_ar.as_ref()?;
        let e = &self.g.envio;
        Some(match e.som {
            _ if no_ar.som == SomDaTela::Nenhum => "nenhum".into(),
            SomDaTela::Nenhum => "nenhum".into(),
            SomDaTela::Tudo if e.fora.is_empty() => "todo o computador".into(),
            SomDaTela::Tudo => format!("tudo, menos {}", e.fora.iter().cloned().collect::<Vec<_>>().join(", ")),
        })
    }

    /// Tira uma sala da lista, ou todas.
    pub fn esquecer(&mut self, sala: Option<&str>, cx: &mut Context<Self>) {
        self.g.recentes.retain(|r| sala.is_some_and(|s| s != r.sala));
        self.gravar();
        cx.notify();
    }

    pub fn trocar_lembrar(&mut self, cx: &mut Context<Self>) {
        self.g.lembrar_salas = !self.g.lembrar_salas;
        if !self.g.lembrar_salas {
            self.g.recentes.clear();
        }
        self.gravar();
        cx.notify();
    }

    pub fn trocar_pelo_servidor(&mut self, cx: &mut Context<Self>) {
        self.g.pelo_servidor = !self.g.pelo_servidor;
        self.gravar();
        if self.ch.is_some() {
            self.recado("Vale a partir da próxima chamada.", cx);
        }
        cx.notify();
    }

    pub fn trocar_mic_ao_entrar(&mut self, cx: &mut Context<Self>) {
        self.g.mic_ao_entrar = !self.g.mic_ao_entrar;
        self.gravar();
        cx.notify();
    }

    pub fn trocar_lateral(&mut self, cx: &mut Context<Self>) {
        self.g.lateral_curta = !self.g.lateral_curta;
        self.gravar();
        cx.notify();
    }

    pub fn e_do_pro(&mut self, cx: &mut Context<Self>) {
        self.recado("Isso faz parte do Go Live Pro. Dá para assinar no site do Go Live.", cx);
    }

    pub fn botao_tela(&mut self, cx: &mut Context<Self>) {
        let Some(ch) = &self.ch else { return };
        if ch.eu.is_empty() {
        } else if ch.tela || ch.escolhendo {
            // Também desiste da escolha aberta: parar é parar.
            self.pedir(Pedido::PararTela);
        } else {
            self.abrir_mostrar(cx);
        }
    }

    /// Abre a lista de telas com os ajustes de agora: com uma no ar, a nova entra no lugar dela.
    pub fn trocar_tela(&mut self, cx: &mut Context<Self>) {
        if self.ch.as_ref().is_none_or(|c| c.escolhendo) {
            return;
        }
        if cfg!(windows) { self.abrir_mostrar(cx) } else { self.mostrar(false, cx) }
    }

    /// `mesma` mantém a tela que está no ar e só aplica os ajustes.
    pub fn mostrar(&mut self, mesma: bool, cx: &mut Context<Self>) {
        #[cfg(windows)]
        let alvo = self.alvos.get(self.alvo).map(|(_, a)| *a).filter(|_| !mesma);
        #[cfg(not(windows))]
        let alvo = None;
        self.dialogo = None;
        self.gravar();
        let e = self.g.envio.no_plano(|r| self.tem(r));
        self.pedir(Pedido::Mostrar(Tela {
            alvo,
            mesma,
            nivel: e.nivel(),
            kbps: e.kbps,
            texto: e.texto,
            cursor: e.cursor,
            som: e.escolha(),
        }));
        if let Some(ch) = &mut self.ch {
            ch.escolhendo = true;
            ch.pedido = Some(e);
        }
        cx.notify();
    }

    pub fn focar(&mut self, id: String, canal: &'static str, cx: &mut Context<Self>) {
        let Some(ch) = &mut self.ch else { return };
        let este = Some((id, canal));
        // Tocar de novo no quadro grande volta para a grade.
        (ch.foco, ch.grade) = if ch.foco == este { (None, true) } else { (este, false) };
        cx.notify();
    }

    /// Ver ou não a própria tela na chamada.
    pub fn ver_previa(&mut self, sim: bool, cx: &mut Context<Self>) {
        self.g.previa = sim;
        self.gravar();
        if !sim {
            if let Some(ch) = &mut self.ch {
                ch.foco.take_if(|(id, _)| id == EU);
            }
            self.videos.remove(&(EU.into(), "screen".into()));
        }
        cx.notify();
    }

    /// Como a pessoa quer ouvir uma transmissão: a voz, a tela e cada arquivo têm o seu som.
    pub fn som_de(&self, id: &str, canal: &'static str) -> guardado::Som {
        let Some(ch) = &self.ch else { return Default::default() };
        match ch.pessoas.iter().find(|p| p.id == id).and_then(|p| p.conta.as_deref()) {
            Some(conta) => self.g.som_de(conta, canal),
            None => ch.sons.get(&(id.to_owned(), canal)).copied().unwrap_or_default(),
        }
    }

    pub fn mudar_som(&mut self, id: &str, canal: &'static str, s: guardado::Som, cx: &mut Context<Self>) {
        let Some(ch) = &mut self.ch else { return };
        let conta = ch.pessoas.iter().find(|p| p.id == id).and_then(|p| p.conta.clone());
        // A mesma pessoa em dois aparelhos é uma só.
        let ids: Vec<String> = match &conta {
            Some(c) => ch.pessoas.iter().filter(|p| p.conta.as_ref() == Some(c)).map(|p| p.id.clone()).collect(),
            None => vec![id.into()],
        };
        match conta {
            Some(c) => self.g.lembrar_som(&c, canal, s),
            None => drop(ch.sons.insert((id.into(), canal), s)),
        }
        for id in ids {
            if !self.fechada(&id, canal) {
                self.pedir(Pedido::Volume { id, canal, v: s.vale() });
            }
        }
        cx.notify();
    }

    pub fn fechada(&self, id: &str, canal: &'static str) -> bool {
        self.ch.as_ref().is_some_and(|c| c.fechadas.contains(&(id.to_owned(), canal)))
    }

    /// Fecha ou volta a ver uma transmissão. Fechada, a imagem para de vir pela rede e o som fica mudo.
    pub fn trocar_transmissao(&mut self, id: &str, canal: &'static str, cx: &mut Context<Self>) {
        let Some(ch) = &mut self.ch else { return };
        let qual = (id.to_owned(), canal);
        let fecha = !ch.fechadas.remove(&qual);
        if fecha {
            ch.foco.take_if(|f| *f == qual);
            self.videos.remove(&(qual.0.clone(), canal.to_owned()));
            ch.fechadas.insert(qual);
        }
        // O som da câmera é a voz, que continua.
        if !canal.starts_with("camera") {
            let v = if fecha { 0. } else { self.som_de(id, canal).vale() };
            self.pedir(Pedido::Volume { id: id.into(), canal, v });
        }
        cx.notify();
    }

    pub fn trocar_mudo(&mut self, id: &str, canal: &'static str, cx: &mut Context<Self>) {
        let s = self.som_de(id, canal);
        // Quem baixou até zero e toca para ouvir espera ouvir.
        let s = match s {
            guardado::Som { volume, mudo: false } if volume > 0. => guardado::Som { volume, mudo: true },
            guardado::Som { volume, .. } => guardado::Som { volume: if volume > 0. { volume } else { 1. }, mudo: false },
        };
        self.mudar_som(id, canal, s, cx);
        self.gravar();
    }

    /// Quem chega já entra no volume que a pessoa escolheu da outra vez.
    fn lembrar_sons(&self, p: &Pessoa) {
        let Some(conta) = &p.conta else { return };
        for v in self.g.volumes.iter().filter(|v| v.de == *conta) {
            if let Some(canal) = motor::receptor::canal(&v.canal) {
                self.pedir(Pedido::Volume { id: p.id.clone(), canal, v: v.som.vale() });
            }
        }
    }

    pub fn trocar_so_transmissoes(&mut self, cx: &mut Context<Self>) {
        self.g.so_transmissoes = !self.g.so_transmissoes;
        self.gravar();
        if self.g.so_transmissoes
            && let Some(ch) = &mut self.ch
        {
            // Quem pede só as transmissões quer ver todas.
            (ch.foco, ch.grade) = (None, true);
        }
        cx.notify();
    }

    // --- conta ---

    /// Abre a página de login do próprio Go Live. A senha, o Discord e a conta nova são com ela.
    pub fn abrir_conta(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let janela = match crate::captcha::login() {
            Ok((fio, janela)) => {
                self.dialogo = Some(Dialogo::Conta { esperando: Some(fio), erro: None });
                janela
            }
            Err(e) => {
                self.dialogo = Some(Dialogo::Conta { esperando: None, erro: Some(format!("{e:#}")) });
                return;
            }
        };
        let api = self.api.clone();
        let vai = cx.background_spawn(async move {
            let token = janela.esperar()?;
            anyhow::Ok((api.perfil(&token)?, token))
        });
        self.vez_da_conta += 1;
        let vez = self.vez_da_conta;
        cx.spawn(async move |j: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = vai.await;
            let _ = j.update(cx, |j, cx| match r {
                // Fechar o diálogo é desistir, mesmo com a resposta a caminho.
                _ if j.vez_da_conta != vez || !matches!(j.dialogo, Some(Dialogo::Conta { esperando: Some(_), .. })) => {}
                Ok((p, token)) => {
                    j.recado(format!("Você entrou como {}.", p.nome), cx);
                    j.guardar_conta(Some(Conta { nome: p.nome.clone(), token }), cx);
                    j.chegou_perfil(p, cx);
                    j.dialogo = None;
                }
                Err(e) => {
                    j.dialogo = Some(Dialogo::Conta { esperando: None, erro: Some(format!("{e:#}")) });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn sair_da_conta(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.conta.clone() {
            let api = self.api.clone();
            // Sem internet a saída vale aqui do mesmo jeito.
            cx.background_spawn(async move {
                if let Err(e) = api.encerrar(&c.token) {
                    motor::anota!("a sessão não foi encerrada no Go Live: {e:#}");
                }
            })
            .detach();
        }
        if self.guardar_conta(None, cx) {
            self.recado("Você saiu da conta neste computador.", cx);
        } else {
            let onde = self.pasta.join("conta.json");
            self.recado(format!("Você saiu, mas o arquivo da conta não pôde ser apagado e ela pode voltar. Apague {}", onde.display()), cx);
        }
    }

    pub fn fechar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A pausa de anúncio não fecha com Esc.
        if self.dialogo.take().is_some() {
            self.mostrar_ao_entrar = false;
        } else if self.cheia {
            self.tela_cheia(window, cx);
        }
        let f = self.foco.clone();
        window.focus(&f, cx);
        cx.notify();
    }

    pub fn tela_cheia(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cheia = !self.cheia && self.pagina == Pagina::Chamada;
        if window.is_fullscreen() != self.cheia {
            window.toggle_fullscreen();
        }
        cx.notify();
    }
}

fn sistema_escuro(a: WindowAppearance) -> bool {
    matches!(a, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

pub fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Os motivos do servidor, para quem está usando.
fn explicar(motivo: &str) -> (String, String) {
    let (t, x) = match motivo {
        "full" => ("A sala está cheia", "Tente de novo quando alguém sair."),
        "banned" | "banido" => ("Você não pode entrar nesta sala", "Quem cuida dela bloqueou sua entrada."),
        "removido" => ("Você foi tirado da sala", "Quem cuida dela encerrou sua participação."),
        "name-taken" | "nome" => ("Esse nome já está em uso", "Troque seu nome e entre de novo."),
        "device-limit" => ("Aparelhos demais", "Sua conta já está nesta sala no máximo de aparelhos."),
        "rate-limited" => ("Calma um pouco", "Foram muitas entradas seguidas. Espere um minuto e tente de novo."),
        "app-only" => (
            "Sala protegida",
            "Esta sala só abre no aplicativo oficial do Go Live, que impede gravações. Este app respeita essa escolha.",
        ),
        "captcha" => ("A verificação não terminou", "Entre de novo e conclua a verificação do Go Live."),
        "outra-conexao" => ("Você entrou em outro lugar", "Esta conexão foi trocada por outra mais nova."),
        m if m.starts_with("HTTP") => ("O Go Live não aceitou a conexão", m),
        m => ("Não deu para continuar na sala", m),
    };
    (t.into(), x.into())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn janela_escondida_nao_acumula_quadros() {
        let mut t = Troca::nova();
        t.por(0);
        t.pintar();
        (1..1000).for_each(|n| t.por(n));
        assert_eq!(t.velhos, [0], "só o que foi pintado espera para sair da placa");
        assert_eq!(t.pintar(), Some(999));
    }
}
