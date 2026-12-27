//! Recebe tela, câmera e microfone de quem está na sala.

use crate::{
    conexao::{Conexao, Estado, Ice},
    niveis::{Nivel, por_nome},
    proto::{Candidato, Midia, Papel, Pessoa, Sdp, Tipo},
    rede::Rede,
    sessao::{Evento, Sessao, Tempos},
};
use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_webrtc as gst_webrtc;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{Instant, interval},
};

/// Espera por pacotes fora de ordem ou reenviados, em ms.
const ESPERA: u32 = 60;
const PEDIR_MAX: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Default)]
pub struct Numeros {
    pub quadros: u64,
    pub largura: u32,
    pub energia_audio: f64,
    pub canais: u32,
    pub decodificador: String,
}

struct Receptor {
    c: Conexao,
    numeros: Arc<Mutex<Numeros>>,
}

impl Receptor {
    /// Responde a uma oferta. `faixa` é chamada quando começa a chegar imagem.
    fn novo(canal: &str, de: &str, s: &Sessao, ice: &Ice, oferta: &str, faixa: mpsc::UnboundedSender<Chave>) -> Result<Self> {
        let c = Conexao::nova(canal, de, Papel::Viewer, s, ice)?;
        c.webrtc.set_property("latency", ESPERA);
        c.webrtc.connect("on-new-transceiver", false, |v| {
            let t = v[1].get::<gst_webrtc::WebRTCRTPTransceiver>().ok()?;
            preferir(&t);
            None
        });
        let numeros = Arc::new(Mutex::new(Numeros::default()));
        let (pipeline, guarda, chave) = (c.pipeline.downgrade(), numeros.clone(), (de.to_owned(), canal.to_owned()));
        c.webrtc.connect_pad_added(move |_, pad| {
            let Some(p) = pipeline.upgrade().filter(|_| pad.direction() == gst::PadDirection::Src) else { return };
            match receber(&p, pad, chave.1 == "mic", &guarda) {
                Ok(true) => drop(faixa.send(chave.clone())),
                Ok(false) => {}
                Err(e) => eprintln!("recepção: {e:#}"),
            }
        });
        c.ligar()?;

        let (fraco, s) = (c.webrtc.downgrade(), s.clone());
        let (canal, de) = (canal.to_owned(), de.to_owned());
        let aplicada = gst::Promise::with_change_func(move |_| {
            let Some(w) = fraco.upgrade() else { return };
            let fraco = w.downgrade();
            let resposta = gst::Promise::with_change_func(move |r| {
                let r = r.ok().flatten().and_then(|r| r.get::<gst_webrtc::WebRTCSessionDescription>("answer").ok());
                let (Some(r), Some(w)) = (r, fraco.upgrade()) else { return eprintln!("recepção: sem resposta") };
                let Ok(sdp) = r.sdp().as_text() else { return };
                let sdp = Sdp { tipo: "answer".into(), sdp };
                s.enviar(&de, Midia { sdp: Some(sdp), ..Midia::nova(&canal, Papel::Viewer, Tipo::Answer) });
                w.emit_by_name::<()>("set-local-description", &[&r, &None::<gst::Promise>]);
            });
            w.emit_by_name::<()>("create-answer", &[&None::<gst::Structure>, &resposta]);
        });
        c.remota(gst_webrtc::WebRTCSDPType::Offer, oferta, Some(aplicada));
        Ok(Self { c, numeros })
    }
}

/// H.264, que a placa de vídeo decodifica, em vez do VP8 que o navegador oferece primeiro.
fn preferir(t: &gst_webrtc::WebRTCRTPTransceiver) {
    let (caps, video) = match t.kind() {
        gst_webrtc::WebRTCKind::Video => ("application/x-rtp,media=video,encoding-name=H264,packetization-mode=(string)1", true),
        _ => ("application/x-rtp,media=audio,encoding-name=OPUS", false),
    };
    t.set_codec_preferences(caps.parse::<gst::Caps>().ok().as_ref());
    t.set_property("do-nack", video);
}

fn decodificador() -> &'static str {
    ["vah264dec", "avdec_h264"].into_iter().find(|d| gst::ElementFactory::find(d).is_some()).unwrap_or("openh264dec")
}

/// Liga uma faixa que chegou ao decodificador dela. Devolve se é imagem.
fn receber(p: &gst::Pipeline, pad: &gst::Pad, mono: bool, numeros: &Arc<Mutex<Numeros>>) -> Result<bool> {
    let caps = pad.current_caps().unwrap_or_else(|| pad.query_caps(None));
    let video = caps.structure(0).and_then(|c| c.get::<String>("media").ok()).as_deref() == Some("video");
    let bin = if video {
        let d = decodificador();
        numeros.lock().unwrap().decodificador = d.into();
        gst::parse::bin_from_description(
            &format!("queue ! rtph264depay wait-for-keyframe=true request-keyframe=true ! h264parse ! {d} ! fakesink name=fim sync=false"),
            true,
        )?
    } else {
        gst::parse::bin_from_description(
            &format!(
                "queue ! rtpopusdepay ! opusdec use-inband-fec=true ! audio/x-raw,channels={} ! audioconvert \
                 ! audio/x-raw,format=S16LE,layout=interleaved ! fakesink name=fim sync=false",
                if mono { 1 } else { 2 }
            ),
            true,
        )?
    };
    let numeros = numeros.clone();
    let fim = bin.by_name("fim").and_then(|f| f.static_pad("sink")).context("fim")?;
    fim.add_probe(gst::PadProbeType::BUFFER, move |pad, i| {
        let caps = pad.current_caps();
        let campo = |nome| caps.as_ref()?.structure(0)?.get::<i32>(nome).ok().map(|v| v as u32);
        let mut n = numeros.lock().unwrap();
        if video {
            n.quadros += 1;
            n.largura = campo("width").unwrap_or(0);
        } else if let Some(m) = i.buffer().and_then(|b| b.map_readable().ok()) {
            n.canais = campo("channels").unwrap_or(0);
            n.energia_audio += m.as_chunks().0.iter().map(|a| (i16::from_le_bytes(*a) as f64 / 32768.0).powi(2)).sum::<f64>();
        }
        gst::PadProbeReturn::Ok
    });
    p.add(&bin)?;
    bin.sync_state_with_parent()?;
    pad.link(&bin.static_pad("sink").context("entrada")?)?;
    Ok(video)
}

/// Pessoa e canal.
type Chave = (String, String);

/// Quem recebe a sala inteira. Uma conexão por pessoa e canal.
pub struct Plateia {
    dentro: Arc<Mutex<Dentro>>,
    tarefa: JoinHandle<()>,
}

struct Vindo {
    /// Vazio enquanto se espera uma oferta.
    r: Option<Receptor>,
    desde: Instant,
    /// Candidatos que chegaram antes da oferta.
    guardados: Vec<Candidato>,
    pedido: (Nivel, bool),
    /// O que já foi dito a quem transmite sobre passarmos por TURN.
    turn: bool,
    /// Última `quality` enviada. Vazio até a primeira imagem.
    dito: Option<Instant>,
    falhas: u32,
}

struct Dentro {
    s: Sessao,
    ice: Ice,
    tempos: Tempos,
    pessoas: BTreeMap<String, Pessoa>,
    canais: BTreeMap<Chave, Vindo>,
    rede: Rede,
    faixa: mpsc::UnboundedSender<Chave>,
}

impl Plateia {
    pub fn abrir(s: Sessao, mut eventos: mpsc::Receiver<Evento>, ice: Ice, tempos: Tempos) -> Self {
        let (faixa, mut faixas) = mpsc::unbounded_channel();
        let dentro = Arc::new(Mutex::new(Dentro { s, ice, tempos, pessoas: BTreeMap::new(), canais: BTreeMap::new(), rede: Rede::nova(), faixa }));
        let d = dentro.clone();
        let tarefa = tokio::spawn(async move {
            let mut passo = interval(Duration::from_millis(100));
            loop {
                tokio::select! {
                    _ = passo.tick() => tranca(&d).acertar(Instant::now()),
                    Some(c) = faixas.recv() => tranca(&d).dizer_qualidade(&c),
                    e = eventos.recv() => match e {
                        Some(e) => tranca(&d).evento(e),
                        None => return,
                    },
                }
            }
        });
        Self { dentro, tarefa }
    }

    pub fn pessoas(&self) -> Vec<Pessoa> {
        tranca(&self.dentro).pessoas.values().cloned().collect()
    }

    /// O que está chegando agora de uma pessoa, em um canal.
    pub fn numeros(&self, id: &str, canal: &str) -> Option<Numeros> {
        let d = tranca(&self.dentro);
        let r = d.canais.get(&(id.to_owned(), canal.to_owned()))?.r.as_ref()?;
        let n = r.numeros.lock().unwrap().clone();
        Some(n)
    }

    /// O que se quer ver desta pessoa; `parado` quando a imagem está fora da tela.
    pub fn qualidade(&self, id: &str, canal: &str, n: Nivel, parado: bool) {
        let mut d = tranca(&self.dentro);
        let c = (id.to_owned(), canal.to_owned());
        if let Some(v) = d.canais.get_mut(&c) {
            v.pedido = (n, parado);
            d.dizer_qualidade(&c);
        }
    }

    /// Conexões abertas agora.
    pub fn vivos(&self) -> usize {
        tranca(&self.dentro).canais.values().filter(|v| v.r.is_some()).count()
    }
}

impl Plateia {
    /// Conexões que já estão de pé.
    pub fn ligados(&self) -> usize {
        let d = tranca(&self.dentro);
        d.canais.values().filter(|v| v.r.as_ref().is_some_and(|r| r.c.estado() == Estado::Ligado)).count()
    }
}

impl Drop for Plateia {
    fn drop(&mut self) {
        self.tarefa.abort();
    }
}

fn tranca(d: &Mutex<Dentro>) -> MutexGuard<'_, Dentro> {
    d.lock().unwrap()
}

impl Vindo {
    fn novo() -> Self {
        Self {
            r: None,
            desde: Instant::now(),
            guardados: vec![],
            pedido: (por_nome("1080p60").expect("nível da tabela"), false),
            turn: false,
            dito: None,
            falhas: 0,
        }
    }

    /// Joga fora o que há e pede tudo de novo. No site, `resume` sempre refaz do zero.
    fn refazer(&mut self, (de, canal): &Chave, s: &Sessao, agora: Instant) {
        self.r = None;
        self.guardados.clear();
        self.dito = None;
        self.desde = agora;
        s.enviar(de, Midia::nova(canal, Papel::Viewer, Tipo::Resume));
    }
}

impl Dentro {
    fn evento(&mut self, e: Evento) {
        match e {
            Evento::Entrou { pessoas, .. } => {
                self.pessoas = pessoas.into_iter().map(|p| (p.id.clone(), p)).collect();
                self.canais.retain(|(de, _), _| self.pessoas.contains_key(de));
            }
            Evento::Chegou(p) => {
                self.canais.retain(|(de, _), _| *de != p.id);
                self.pessoas.insert(p.id.clone(), p);
            }
            Evento::Saiu(id) => {
                self.canais.retain(|(de, _), _| *de != id);
                self.pessoas.remove(&id);
            }
            Evento::Midia { de, dado } if dado.role == Papel::Broadcaster => self.midia(de, dado),
            _ => {}
        }
    }

    fn midia(&mut self, de: String, m: Midia) {
        let c = (de, m.channel);
        match (m.kind, m.sdp, m.candidate) {
            // O webrtcbin aceita um reinício de caminho e não faz nada com ele.
            (Tipo::Offer, ..) if m.ice_restart => {
                self.canais.entry(c.clone()).or_insert_with(Vindo::novo).refazer(&c, &self.s, Instant::now());
            }
            (Tipo::Offer, Some(oferta), _) => {
                let v = self.canais.entry(c.clone()).or_insert_with(Vindo::novo);
                // A antiga sai antes, para as duas não disputarem o decodificador.
                (v.r, v.desde, v.dito, v.turn) = (None, Instant::now(), None, false);
                match Receptor::novo(&c.1, &c.0, &self.s, &self.ice, &oferta.sdp, self.faixa.clone()) {
                    Ok(r) => {
                        v.guardados.drain(..).for_each(|x| r.c.candidato(x));
                        v.r = Some(r);
                    }
                    Err(e) => eprintln!("recepção: {e:#}"),
                }
            }
            (Tipo::Ice, _, Some(x)) => {
                let v = self.canais.entry(c).or_insert_with(Vindo::novo);
                match &v.r {
                    Some(r) => r.c.candidato(x),
                    None => v.guardados.push(x),
                }
            }
            (Tipo::Stop, ..) => drop(self.canais.remove(&c)),
            _ => {}
        }
    }

    fn acertar(&mut self, agora: Instant) {
        let sumiram = self.rede.sumiram(agora);
        let mut dizer = vec![];
        for (c, v) in &mut self.canais {
            let espera = self.tempos.conectar.saturating_mul(1 << v.falhas.min(8)).min(PEDIR_MAX.max(self.tempos.conectar));
            let no_prazo = agora < v.desde + espera;
            let bom = match &v.r {
                Some(r) if !sumiram.is_empty() && r.c.endereco().is_none_or(|e| sumiram.contains(&e)) => false,
                Some(r) => match r.c.estado() {
                    Estado::Ligado => {
                        v.falhas = 0;
                        let turn = r.c.por_turn();
                        if turn != v.turn && c.1 != "mic" {
                            v.turn = turn;
                            let aviso = Midia::nova(&c.1, Papel::Viewer, Tipo::Route);
                            self.s.enviar(&c.0, Midia { cloudflare: Some(turn), ..aviso });
                        }
                        true
                    }
                    Estado::Conectando => no_prazo,
                    Estado::Falhou => false,
                },
                None => no_prazo,
            };
            if !bom {
                v.falhas += 1;
                v.refazer(c, &self.s, agora);
            } else if v.dito.is_some_and(|d| agora >= d + self.tempos.repetir_qualidade) {
                dizer.push(c.clone());
            }
        }
        dizer.iter().for_each(|c| self.dizer_qualidade(c));
    }

    fn dizer_qualidade(&mut self, c: &Chave) {
        let Some(v) = self.canais.get_mut(c) else { return };
        v.dito = Some(Instant::now());
        let (n, idle) = v.pedido;
        self.s.enviar(&c.0, Midia { tier: Some(n.nome()), idle, ..Midia::nova(&c.1, Papel::Viewer, Tipo::Quality) });
    }
}
