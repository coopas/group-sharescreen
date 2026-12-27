//! A conversa com o servidor: registrar, entrar na sala e voltar sozinho quando a rede cai.

use crate::proto::*;
use anyhow::Result;
use futures_util::{SinkExt, StreamExt, future::BoxFuture};
use rand::Rng;
use std::{sync::Arc, time::Duration};
use tokio::{
    net::TcpStream,
    sync::{mpsc, oneshot},
    time::{Instant, interval_at, sleep, timeout},
};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Error, Message, client::IntoClientRequest},
};

/// Outra conexão com a mesma identidade tomou o lugar desta.
const FECHOU_OUTRA_CONEXAO: u16 = 4000;
const FECHOU_BANIDO: u16 = 4003;

pub type Captcha = Arc<dyn Fn() -> BoxFuture<'static, Result<String>> + Send + Sync>;

#[derive(Clone)]
pub struct Config {
    pub url: String,
    pub nome: String,
    pub sala: String,
    /// Abre a página oficial e devolve o token. Só é chamado quando o servidor precisa de um.
    pub captcha: Captcha,
    pub tempos: Tempos,
    /// Sessão da conta do Go Live. Sem ela, entra como convidado.
    pub conta: Option<String>,
    /// A pessoa já disse que quer entrar mesmo estando na sala em outro aparelho.
    pub confirmar: bool,
}

#[derive(Copy, Clone, Debug)]
pub struct Tempos {
    /// Sem resposta ao `register`, desiste da conexão.
    pub registro: Duration,
    pub espera_min: Duration,
    pub espera_max: Duration,
    /// Prazo para uma conexão de mídia ligar.
    pub conectar: Duration,
    pub repetir_qualidade: Duration,
    /// Intervalo do ping. Dois sem ouvir nada e a conexão é dada como morta.
    pub vivo: Duration,
}

impl Default for Tempos {
    fn default() -> Self {
        let s = Duration::from_secs;
        Self {
            registro: s(10),
            espera_min: s(1),
            espera_max: s(10),
            conectar: s(15),
            repetir_qualidade: s(20),
            vivo: s(10),
        }
    }
}

/// Entrega os mesmos eventos a mais de um interessado, como quem envia e quem recebe.
pub fn repartir(mut de: mpsc::Receiver<Evento>, partes: usize) -> Vec<mpsc::Receiver<Evento>> {
    let (mut para, saidas): (Vec<_>, Vec<_>) = (0..partes).map(|_| mpsc::channel(256)).unzip();
    tokio::spawn(async move {
        while let Some(e) = de.recv().await {
            for i in (0..para.len()).rev() {
                if para[i].send(e.clone()).await.is_err() {
                    para.remove(i);
                }
            }
            if para.is_empty() {
                return;
            }
        }
    });
    saidas
}

#[derive(Debug, Clone, PartialEq)]
pub enum Evento {
    Entrou {
        eu: String,
        pessoas: Vec<Pessoa>,
    },
    Chegou(Pessoa),
    Saiu(String),
    Midia {
        de: String,
        dado: Midia,
    },
    /// O que já tinha sido dito antes de entrar.
    Conversa(Vec<Mensagem>),
    Mensagem(Mensagem),
    MensagemApagada(String),
    /// O servidor não aceitou a mensagem, e por quê.
    MensagemRecusada(String),
    Mic {
        id: String,
        mic: bool,
    },
    Mostra {
        id: String,
        ligado: Ligado,
        anuncio: bool,
    },
    Nome {
        id: String,
        nome: String,
        foto: Option<String>,
    },
    /// O servidor não aceitou o nome novo.
    NomeRecusado(String),
    /// Pausa de anúncio: a imagem que enviamos para até o servidor liberar.
    Anuncio(bool),
    /// O servidor mandou parar: acabou o tempo de convidado.
    PararVideo(String),
    /// A administração da sala não permite isto.
    Negado(String),
    /// A conexão caiu; a sessão já está tentando de novo.
    Caiu,
    /// Não conseguiu conectar; tenta de novo depois da espera.
    Esperando {
        motivo: String,
        espera: Duration,
    },
    /// Fim: não adianta tentar de novo sozinho.
    Recusado(String),
}

enum Comando {
    Enviar { para: String, dado: Midia },
    Mostrar { canal: String, sim: bool },
    Dizer(ParaServidor),
    Registrar { nome: String, conta: Option<String> },
    Sair(oneshot::Sender<()>),
}

#[derive(Clone)]
pub struct Sessao(mpsc::UnboundedSender<Comando>);

impl Sessao {
    pub async fn abrir(c: Config) -> Result<(Sessao, mpsc::Receiver<Evento>)> {
        c.url.as_str().into_client_request()?;
        let (manda, comandos) = mpsc::unbounded_channel();
        let (avisa, eventos) = mpsc::channel(256);
        let ator = Ator {
            nome: c.nome.clone(),
            c,
            comandos,
            avisa,
            id: None,
            convidado: None,
            passe: None,
            token: None,
            captcha: None,
            ligado: None,
            mic: None,
            tentativas: 0,
        };
        tokio::spawn(ator.rodar());
        Ok((Sessao(manda), eventos))
    }

    pub fn enviar(&self, para: &str, dado: Midia) {
        let _ = self.0.send(Comando::Enviar {
            para: para.into(),
            dado,
        });
    }

    /// Fora da sala, a mensagem se perde.
    pub fn dizer(&self, m: ParaServidor) {
        let _ = self.0.send(Comando::Dizer(m));
    }

    /// Outro nome ou outra conta, sem sair da sala.
    pub fn registrar(&self, nome: String, conta: Option<String>) {
        let _ = self.0.send(Comando::Registrar { nome, conta });
    }

    /// Diz à sala que este canal começou ou parou. É refeito sozinho depois de uma queda.
    pub fn mostrar(&self, canal: &str, sim: bool) {
        let _ = self.0.send(Comando::Mostrar {
            canal: canal.into(),
            sim,
        });
    }

    /// Avisa a sala antes de fechar, para ninguém ficar como fantasma.
    pub async fn sair(self) {
        let (pronto, espera) = oneshot::channel();
        if self.0.send(Comando::Sair(pronto)).is_ok() {
            let _ = timeout(Duration::from_secs(2), espera).await;
        }
    }
}

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Mais que isto a pessoa já desistiu, e um valor absurdo estouraria a conta.
const PEDIDA_MAX: Duration = Duration::from_secs(600);

enum Fim {
    Reconectar,
    /// Nem chegou a conectar. A espera é a que o servidor pediu.
    SemConexao {
        motivo: String,
        espera: Duration,
    },
    Recusado(String),
    Saiu,
}

/// Com o que esta conexão pediu para entrar.
#[derive(PartialEq)]
enum Pedido {
    Nenhum,
    ComPasse,
    ComToken,
}

struct Ator {
    c: Config,
    comandos: mpsc::UnboundedReceiver<Comando>,
    avisa: mpsc::Sender<Evento>,
    nome: String,
    id: Option<String>,
    convidado: Option<String>,
    passe: Option<(String, Instant)>,
    /// Token pronto e ainda não usado. Cada um vale para uma entrada só.
    token: Option<String>,
    /// Fica aqui, e não na conexão, para uma queda não abrir uma segunda janela.
    captcha: Option<BoxFuture<'static, Result<String>>>,
    ligado: Option<Ligado>,
    mic: Option<bool>,
    tentativas: u32,
}

impl Ator {
    async fn rodar(mut self) {
        loop {
            let mut falha = None;
            match self.conectar().await {
                Fim::Reconectar => {}
                Fim::SemConexao { motivo, espera } => falha = Some((motivo, espera)),
                Fim::Recusado(motivo) => {
                    let _ = self.avisa.send(Evento::Recusado(motivo)).await;
                    return;
                }
                Fim::Saiu => return,
            }
            let teto = self
                .c
                .tempos
                .espera_min
                .saturating_mul(1 << self.tentativas.min(16))
                .min(self.c.tempos.espera_max);
            self.tentativas += 1;
            let mut espera = teto.mul_f64(rand::rng().random_range(0.5..=1.0));
            if let Some((motivo, pedida)) = falha {
                espera += pedida.min(PEDIDA_MAX);
                if self
                    .avisa
                    .send(Evento::Esperando { motivo, espera })
                    .await
                    .is_err()
                {
                    return;
                }
            }
            let espera = sleep(espera);
            tokio::pin!(espera);
            loop {
                tokio::select! {
                    _ = &mut espera => break,
                    c = self.comandos.recv() => match c {
                        Some(Comando::Mostrar { canal, sim }) => drop(self.mostrar(&canal, sim)),
                        // Sinal de mídia antigo não serve depois de reconectar.
                        Some(Comando::Enviar { .. } | Comando::Dizer(_)) => {}
                        Some(Comando::Registrar { nome, conta }) => self.trocar_nome(nome, conta),
                        Some(Comando::Sair(pronto)) => {
                            let _ = pronto.send(());
                            return;
                        }
                        None => return,
                    },
                }
            }
        }
    }

    async fn conectar(&mut self) -> Fim {
        let sem = |motivo: &str, espera| Fim::SemConexao {
            motivo: motivo.into(),
            espera,
        };
        let mut ws = match timeout(self.c.tempos.conectar, connect_async(self.c.url.as_str())).await
        {
            Ok(Ok((ws, _))) => ws,
            Ok(Err(Error::Http(r))) => {
                let motivo = format!("HTTP {}", r.status().as_u16());
                if matches!(r.status().as_u16(), 401 | 403) {
                    return Fim::Recusado(motivo);
                }
                let pedida = r
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok()?.parse().ok())
                    .unwrap_or(0);
                return Fim::SemConexao {
                    motivo,
                    espera: Duration::from_secs(pedida),
                };
            }
            Ok(Err(_)) => return sem("sem rede", Duration::ZERO),
            Err(_) => return sem("demorou demais", Duration::ZERO),
        };
        let mut dentro = false;
        let fim = self.conversar(&mut ws, &mut dentro).await;
        match fim {
            Fim::Reconectar if dentro => {
                if self.avisa.send(Evento::Caiu).await.is_err() {
                    return Fim::Saiu;
                }
            }
            Fim::Reconectar => {}
            _ => {
                let _ = timeout(Duration::from_secs(1), ws.close(None)).await;
            }
        }
        fim
    }

    async fn conversar(&mut self, ws: &mut Ws, dentro: &mut bool) -> Fim {
        macro_rules! manda {
            ($m:expr) => {
                if ws.send(Message::text(escrever(&$m))).await.is_err() {
                    return Fim::Reconectar;
                }
            };
        }
        macro_rules! avisa {
            ($e:expr) => {
                if self.avisa.send($e).await.is_err() {
                    return Fim::Saiu;
                }
            };
        }
        macro_rules! entrar {
            ($pedido:ident) => {
                if let Some(e) = self.preparar_entrada() {
                    $pedido = if e.captcha_pass.is_some() {
                        Pedido::ComPasse
                    } else {
                        Pedido::ComToken
                    };
                    manda!(ParaServidor::Join(e));
                }
            };
        }

        manda!(self.registro());
        let mut registrado = false;
        let mut pedido = Pedido::Nenhum;
        let prazo = sleep(self.c.tempos.registro);
        tokio::pin!(prazo);
        let vivo = self.c.tempos.vivo;
        let mut pulso = interval_at(Instant::now() + vivo, vivo);
        let mut ouvido = true;

        loop {
            tokio::select! {
                _ = &mut prazo, if !registrado => return Fim::Reconectar,
                _ = pulso.tick() => {
                    if !std::mem::take(&mut ouvido) || ws.send(Message::Ping(Default::default())).await.is_err() {
                        return Fim::Reconectar;
                    }
                }
                r = async { self.captcha.as_mut().expect("só com captcha aberto").await }, if self.captcha.is_some() => {
                    self.captcha = None;
                    match r {
                        Ok(t) => self.token = Some(t),
                        Err(_) => return Fim::Recusado("captcha".into()),
                    }
                    if registrado {
                        entrar!(pedido);
                    }
                }
                c = self.comandos.recv() => match c {
                    Some(Comando::Enviar { para, dado }) => {
                        if *dentro {
                            manda!(ParaServidor::Signal { to: para, data: dado });
                        }
                    }
                    Some(Comando::Dizer(m)) => {
                        if *dentro {
                            manda!(m);
                        }
                    }
                    Some(Comando::Registrar { nome, conta }) => {
                        self.trocar_nome(nome, conta);
                        manda!(self.registro());
                    }
                    Some(Comando::Mostrar { canal, sim }) => {
                        let aviso = self.mostrar(&canal, sim);
                        if *dentro {
                            manda!(aviso);
                        }
                    }
                    Some(Comando::Sair(pronto)) => {
                        if *dentro {
                            let _ = ws.send(Message::text(escrever(&ParaServidor::Leave))).await;
                        }
                        // Cortar com mensagens ainda chegando pode derrubar a conexão antes de o servidor ler o
                        // `leave`, e a pessoa ficaria na sala como fantasma. Quem fecha por último é ele.
                        let _ = timeout(Duration::from_secs(1), async {
                            ws.close(None).await?;
                            while ws.next().await.is_some_and(|m| m.is_ok()) {}
                            Ok::<_, Error>(())
                        })
                        .await;
                        let _ = pronto.send(());
                        return Fim::Saiu;
                    }
                    None => return Fim::Saiu,
                },
                m = ws.next() => {
                    ouvido = true;
                    let texto = match m {
                        Some(Ok(Message::Text(t))) => t,
                        Some(Ok(Message::Close(f))) => return match f.map(|f| u16::from(f.code)) {
                            Some(FECHOU_OUTRA_CONEXAO) => Fim::Recusado("outra-conexao".into()),
                            Some(FECHOU_BANIDO) => Fim::Recusado("banido".into()),
                            _ => Fim::Reconectar,
                        },
                        Some(Ok(_)) => continue,
                        Some(Err(_)) | None => return Fim::Reconectar,
                    };
                    let Some(m) = ler(&texto) else { continue };
                    match m {
                        DoServidor::Registered { id, name, guest_token, passe } => {
                            self.id = Some(id);
                            self.nome = name;
                            self.guardar(passe);
                            self.tentativas = 0;
                            let primeira = !std::mem::replace(&mut registrado, true);
                            if let Some(t) = guest_token {
                                self.convidado = Some(t);
                                manda!(self.registro());
                            }
                            // O segundo `registered` é só o eco do token: entrar de novo gastaria outro captcha.
                            if primeira {
                                entrar!(pedido);
                            }
                        }
                        DoServidor::RoomState { self_id, peers, conversa, passe } => {
                            self.guardar(passe);
                            *dentro = true;
                            if let Some(l) = self.ligado {
                                manda!(ParaServidor::Sharing(l));
                            }
                            if let Some(mic) = self.mic {
                                manda!(ParaServidor::Mic { mic });
                            }
                            avisa!(Evento::Entrou { eu: self_id, pessoas: peers });
                            if !conversa.is_empty() {
                                avisa!(Evento::Conversa(conversa));
                            }
                        }
                        DoServidor::CaptchaRequired => {
                            self.passe = None;
                            if pedido == Pedido::ComToken {
                                return Fim::Recusado("captcha".into());
                            }
                            entrar!(pedido);
                        }
                        // O nome novo não serviu; a pessoa continua na sala com o antigo.
                        DoServidor::RegisterError { message, .. } if *dentro => avisa!(Evento::NomeRecusado(message)),
                        DoServidor::RegisterError { retryable: true, .. } => return Fim::Reconectar,
                        DoServidor::RegisterError { .. } => return Fim::Recusado("nome".into()),
                        DoServidor::JoinError { reason } => return Fim::Recusado(reason),
                        DoServidor::Outra(t) if t == "banned" => return Fim::Recusado("banido".into()),
                        DoServidor::PeerJoined(p) => avisa!(Evento::Chegou(p)),
                        DoServidor::PeerLeft { id } => avisa!(Evento::Saiu(id)),
                        DoServidor::Signal { from, data } => avisa!(Evento::Midia { de: from, dado: data }),
                        DoServidor::PeerSharing { id, ligado, anuncio } => avisa!(Evento::Mostra { id, ligado, anuncio }),
                        DoServidor::PeerMic { id, mic } => avisa!(Evento::Mic { id, mic }),
                        DoServidor::PeerNome { id, nome, foto } => avisa!(Evento::Nome { id, nome, foto }),
                        DoServidor::Chat(m) => avisa!(Evento::Mensagem(m)),
                        DoServidor::ChatApagada { id } => avisa!(Evento::MensagemApagada(id)),
                        DoServidor::ChatRecusada { motivo } => avisa!(Evento::MensagemRecusada(motivo)),
                        DoServidor::Removido { banido } => {
                            return Fim::Recusado(if banido { "banido" } else { "removido" }.into());
                        }
                        DoServidor::AdGate => avisa!(Evento::Anuncio(true)),
                        DoServidor::AdGateLivre => avisa!(Evento::Anuncio(false)),
                        DoServidor::GuestLimit => avisa!(Evento::PararVideo("limite-de-convidado".into())),
                        DoServidor::PermissionDenied { permission } => {
                            avisa!(Evento::Negado(permission))
                        }
                        DoServidor::Welcome { .. } | DoServidor::Outra(_) => {}
                    }
                }
            }
        }
    }

    fn trocar_nome(&mut self, nome: String, conta: Option<String>) {
        self.nome.clone_from(&nome);
        (self.c.nome, self.c.conta) = (nome, conta);
    }

    fn mostrar(&mut self, canal: &str, sim: bool) -> ParaServidor {
        if canal == "mic" {
            self.mic = Some(sim);
            return ParaServidor::Mic { mic: sim };
        }
        let l = self.ligado.get_or_insert_default();
        *(if canal == "camera" {
            &mut l.camera
        } else {
            &mut l.screen
        }) = sim;
        ParaServidor::Sharing(*l)
    }

    fn registro(&self) -> ParaServidor {
        ParaServidor::Register(Registro {
            name: self.nome.clone(),
            client_id: self.id.clone(),
            token: self.c.conta.clone().or_else(|| self.convidado.clone()),
            install_id: None,
            device_id: None,
            version: VERSAO.into(),
            announces_leave: true,
            background: false,
            idle_ms: 0,
        })
    }

    fn guardar(&mut self, passe: Option<Passe>) {
        if let Some(p) = passe {
            self.passe = Some((p.valor, Instant::now() + Duration::from_millis(p.ttl_ms)));
        }
    }

    /// `None` enquanto falta o captcha; a janela já fica aberta e a entrada segue quando ele chegar.
    fn preparar_entrada(&mut self) -> Option<Entrada> {
        let passe = self
            .passe
            .as_ref()
            .filter(|(_, ate)| Instant::now() < *ate)
            .map(|(p, _)| p.clone());
        let token = if passe.is_none() {
            self.token.take()
        } else {
            None
        };
        if passe.is_none() && token.is_none() {
            if self.captcha.is_none() {
                self.captcha = Some((self.c.captcha)());
            }
            return None;
        }
        Some(Entrada {
            room: self.c.sala.clone(),
            turnstile_token: token,
            captcha_pass: passe,
            confirm_device: self.c.confirmar,
            streamer_mode: false,
        })
    }
}
