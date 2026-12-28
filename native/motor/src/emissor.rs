//! Uma conexão de envio: um canal para uma pessoa.

use crate::Trancar;
use crate::{
    conexao::{Conexao, Estado, Ice},
    espaco::Espaco,
    hub::Assinatura,
    niveis::Codec,
    proto::{Midia, Papel, Sdp, Tipo},
    sessao::Sessao,
};
use anyhow::{Context, Result};
use gstreamer as gst;
use gstreamer_app as gst_app;
use gstreamer_rtp as gst_rtp;
use gstreamer_rtp::prelude::*;
use gstreamer_video as gst_video;
use gstreamer_webrtc as gst_webrtc;
use std::{
    net::IpAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{Notify, watch},
    task::JoinHandle,
    time::timeout,
};

pub(crate) const TWCC: &str =
    "http://www.ietf.org/id/draft-holmer-rmcat-transport-wide-cc-extensions-01";

/// Começa alto: os bits seguem o mais fraco do nível, e um palpite baixo para quem acabou de
/// chegar pioraria a imagem de todos.
const BANDA_INICIAL: u32 = 8_000;
const REENVIO_MS: u32 = 500;
/// O envio avisa quando esvazia; isto é só para o aviso que se perder.
const ESPIAR: Duration = Duration::from_millis(50);
const BANDA_MAX: u32 = 20_000;

pub struct Emissor {
    c: Conexao,
    video: Option<Arc<Assinatura>>,
    pedidos: Arc<AtomicU64>,
    banda: Arc<AtomicU32>,
    tarefas: Vec<JoinHandle<()>>,
}

impl Emissor {
    pub fn novo(
        canal: &str,
        para: &str,
        s: Sessao,
        ice: Ice,
        video: Option<(Codec, Assinatura)>,
        audio: Option<Assinatura>,
    ) -> Result<Self> {
        let c = Conexao::nova(canal, para, Papel::Broadcaster, &s, &ice)?;
        let (pipeline, webrtc) = (&c.pipeline, &c.webrtc);
        // Quem envia não guarda nada esperando.
        webrtc.set_property("latency", 0u32);
        // Som não muda de nível: medir a banda dele só gastaria processador, uma vez por pessoa.
        let banda = if video.is_some() {
            medir_banda(webrtc)
        } else {
            Arc::new(BANDA_INICIAL.into())
        };
        esquecer_o_velho(webrtc);
        let mut tarefas = vec![];
        let pedidos = Arc::new(AtomicU64::new(0));
        let conjunto = format!("golive-{canal}");
        let (codec, video) = video.map(|(c, a)| (c, Arc::new(a))).unzip();
        if let Some((codec, a)) = codec.zip(video.as_ref()) {
            let ssrc: u32 = rand::random();
            // Lista completa e fixa: se os parâmetros do codificador vazassem para cá, cada troca
            // de nível abriria uma negociação nova.
            let (nome, empacota) = match codec {
                Codec::H264 => (
                    "H264,packetization-mode=(string)1,profile-level-id=(string)42e01f,level-asymmetry-allowed=(string)1",
                    "rtph264pay aggregate-mode=zero-latency",
                ),
                Codec::Av1 => ("AV1", "rtpav1pay"),
            };
            let caps = format!(
                "application/x-rtp,media=(string)video,encoding-name=(string){nome},clock-rate=(int)90000,payload=(int)96,\
                 rtcp-fb-nack-pli=(boolean)true,rtcp-fb-ccm-fir=(boolean)true,rtcp-fb-transport-cc=(boolean)true,\
                 extmap-1=(string){TWCC},ssrc=(uint){ssrc}"
            );
            let entrada = trilha(
                pipeline,
                webrtc,
                codec.formato(),
                &format!("{empacota} name=pay pt=96 ssrc={ssrc}"),
                &caps,
                &conjunto,
            )?;
            let (conta, quem) = (pedidos.clone(), Arc::downgrade(a));
            entrada.static_pad("src").context("appsrc")?.add_probe(
                gst::PadProbeType::EVENT_UPSTREAM,
                move |_, i| {
                    if i.event()
                        .is_some_and(|e| gst_video::UpstreamForceKeyUnitEvent::parse(e).is_ok())
                    {
                        conta.fetch_add(1, Relaxed);
                        if let Some(a) = quem.upgrade() {
                            a.pedir_chave();
                        }
                    }
                    gst::PadProbeReturn::Ok
                },
            );
            espacar(&entrada, banda.clone())?;
            tarefas.push(tokio::spawn(alimentar(a.clone(), entrada)));
        }
        if let Some(a) = audio {
            let ssrc: u32 = rand::random();
            // O site também deixa o microfone mono.
            let estereo = if canal == "mic" {
                ""
            } else {
                "stereo=(string)1,sprop-stereo=(string)1,"
            };
            let canais = if canal == "mic" { 1 } else { 2 };
            let caps = format!(
                "application/x-rtp,media=(string)audio,encoding-name=(string)OPUS,clock-rate=(int)48000,payload=(int)111,\
                 encoding-params=(string)2,minptime=(string)10,useinbandfec=(string)1,{estereo}\
                 rtcp-fb-transport-cc=(boolean)true,extmap-1=(string){TWCC},ssrc=(uint){ssrc}"
            );
            let entrada = trilha(
                pipeline,
                webrtc,
                &format!("audio/x-opus,rate=48000,channels={canais},channel-mapping-family=0"),
                &format!("rtpopuspay name=pay pt=111 ssrc={ssrc}"),
                &caps,
                &conjunto,
            )?;
            tarefas.push(tokio::spawn(tocar(a, entrada, c.avisos())));
        }

        oferecer_uma_vez(webrtc, canal, para, &s);
        c.ligar()?;
        Ok(Self {
            c,
            video,
            pedidos,
            banda,
            tarefas,
        })
    }

    /// Resposta ou candidato vindo de quem assiste.
    pub fn sinal(&self, m: Midia) {
        match (m.kind, m.sdp, m.candidate) {
            (Tipo::Answer, Some(sdp), _) => {
                self.c
                    .remota(gst_webrtc::WebRTCSDPType::Answer, &sdp.sdp, None)
            }
            (Tipo::Ice, _, Some(c)) => self.c.candidato(c),
            _ => {}
        }
    }

    pub fn estado(&self) -> Estado {
        self.c.estado()
    }

    pub fn quebrou(&self) -> bool {
        self.c.quebrou().is_some()
    }

    pub fn alargar(&self) {
        self.c.alargar();
    }

    /// Quantas vezes a pessoa perdeu imagem e pediu para recomeçar.
    pub fn pedidos_de_imagem(&self) -> u64 {
        self.pedidos.load(Relaxed)
    }

    pub fn mudar(&self, nivel: usize) {
        if let Some(v) = &self.video {
            v.mudar(nivel);
        }
    }

    /// O envio nasce pausado; quem cuida da sala solta quando a conexão fica de pé.
    pub fn pausar(&self, sim: bool) {
        if let Some(v) = &self.video {
            v.pausar(sim);
        }
    }

    pub fn endereco(&self) -> Option<IpAddr> {
        self.c.endereco()
    }

    pub fn por_turn(&self) -> bool {
        self.c.por_turn()
    }

    /// Quanto a conexão parece aguentar.
    pub fn banda_kbps(&self) -> u32 {
        self.banda.load(Relaxed)
    }
}

impl Drop for Emissor {
    fn drop(&mut self) {
        self.tarefas.iter().for_each(|t| t.abort());
    }
}

/// `appsrc ! empacotador ! campos fixos ! webrtcbin`, só envio.
fn trilha(
    pipeline: &gst::Pipeline,
    webrtc: &gst::Element,
    entra: &str,
    empacota: &str,
    caps: &str,
    conjunto: &str,
) -> Result<gst_app::AppSrc> {
    let bin = gst::parse::bin_from_description(
        &format!(
            "appsrc name=entrada is-live=true format=time caps=\"{entra}\" ! {empacota} \
             ! capssetter name=campos replace=true join=false"
        ),
        false,
    )?;
    bin.by_name("campos")
        .context("campos")?
        .set_property("caps", caps.parse::<gst::Caps>()?);
    let ext = gst_rtp::RTPHeaderExtension::create_from_uri(TWCC)
        .context("extensão de medição de banda")?;
    ext.set_id(1);
    bin.by_name("pay")
        .context("empacotador")?
        .emit_by_name::<()>("add-extension", &[&ext]);
    let fim = bin
        .by_name("campos")
        .and_then(|c| c.static_pad("src"))
        .context("campos")?;
    bin.add_pad(&gst::GhostPad::with_target(&fim)?)?;
    pipeline.add(&bin)?;

    let entrada = webrtc
        .request_pad_simple("sink_%u")
        .context("webrtcbin sem entrada")?;
    entrada.set_property("msid", conjunto);
    let t = entrada.property::<gst_webrtc::WebRTCRTPTransceiver>("transceiver");
    t.set_direction(gst_webrtc::WebRTCRTPTransceiverDirection::Sendonly);
    // Sem retransmissão, cada pacote perdido custaria uma imagem inteira.
    t.set_property("do-nack", caps.contains("media=(string)video"));
    bin.static_pad("src").context("trilha")?.link(&entrada)?;
    bin.by_name("entrada")
        .and_then(|e| e.downcast().ok())
        .context("appsrc")
}

/// Segura cada pacote até a conexão ter lugar para ele. Roda na linha própria deste envio.
fn espacar(entrada: &gst_app::AppSrc, banda: Arc<AtomicU32>) -> Result<()> {
    let bin = entrada
        .parent()
        .and_downcast::<gst::Bin>()
        .context("trilha")?;
    let saida = bin
        .by_name("campos")
        .and_then(|c| c.static_pad("src"))
        .context("campos")?;
    let espaco = Mutex::new(Espaco::default());
    saida.add_probe(
        gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST,
        move |pad, i| {
            if let Some(gst::PadProbeData::BufferList(l)) = &i.data {
                // Um por um, cada qual passando por aqui de novo.
                let r = l.iter_owned().try_for_each(|b| pad.push(b).map(drop));
                i.flow_res = r.map(|_| gst::FlowSuccess::Ok);
                i.data = None;
                return gst::PadProbeReturn::Handled;
            }
            if let Some(b) = i.buffer() {
                let falta =
                    espaco
                        .trancar()
                        .espera(Instant::now(), b.size(), banda.load(Relaxed));
                if !falta.is_zero() {
                    std::thread::sleep(falta);
                }
            }
            gst::PadProbeReturn::Ok
        },
    );
    Ok(())
}

/// Um primeiro quadro diz ao `webrtcbin` o que será enviado; o resto só vai com a conexão de pé,
/// para ninguém começar por um acúmulo de imagens velhas.
async fn alimentar(a: Arc<Assinatura>, entrada: gst_app::AppSrc) {
    let fila = a.receber();
    let Ok(q) = fila.recv_async().await else {
        return;
    };
    // Olhar de tempos em tempos custava até 31 ms por quadro no Windows, cujo relógio anda de 15,6 em 15,6: a 60
    // quadros por segundo a fila crescia sozinha.
    let saiu = Arc::new(Notify::new());
    if let Some(p) = entrada.static_pad("src") {
        let saiu = saiu.clone();
        p.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            saiu.notify_one();
            gst::PadProbeReturn::Ok
        });
    }
    let _ = entrada.push_buffer(q.dados);
    a.pausar(true);
    while fila.try_recv().is_ok() {}
    while let Ok(q) = {
        // Quem espera fica na nossa fila, onde um quadro inteiro novo dispensa os velhos.
        while entrada.property::<u64>("current-level-buffers") > 0 {
            let _ = timeout(ESPIAR, saiu.notified()).await;
        }
        fila.recv_async().await
    } {
        if entrada.push_buffer(q.dados).is_err() {
            return;
        }
    }
}

/// O mesmo para o som, que não pausa: quem minimiza a janela continua ouvindo.
async fn tocar(a: Assinatura, entrada: gst_app::AppSrc, mut estado: watch::Receiver<Estado>) {
    let fila = a.receber();
    let Ok(q) = fila.recv_async().await else {
        return;
    };
    let _ = entrada.push_buffer(q.dados);
    let ligou = estado.wait_for(|e| *e == Estado::Ligado);
    tokio::pin!(ligou);
    loop {
        // Joga fora o que toca antes de a pessoa poder ouvir.
        tokio::select! {
            r = &mut ligou => if r.is_err() { return } else { break },
            q = fila.recv_async() => if q.is_err() { return },
        }
    }
    while let Ok(q) = fila.recv_async().await {
        if entrada.push_buffer(q.dados).is_err() {
            return;
        }
    }
}

/// O padrão guarda 500 pacotes para reenvio. Com a rede entupida, isso são segundos de imagem que
/// ninguém vai usar, disputando espaço com a nova.
fn esquecer_o_velho(webrtc: &gst::Element) {
    if let Some(b) = webrtc.downcast_ref::<gst::Bin>() {
        b.connect_deep_element_added(|_, _, e| {
            if e.factory().is_some_and(|f| f.name() == "rtprtxsend") {
                e.set_property("max-size-time", REENVIO_MS);
            }
        });
    }
}

/// Põe o estimador de banda no caminho de saída e devolve onde ler o valor, em kbps.
fn medir_banda(webrtc: &gst::Element) -> Arc<AtomicU32> {
    let banda = Arc::new(AtomicU32::new(BANDA_INICIAL));
    let guarda = banda.clone();
    webrtc.connect("request-aux-sender", false, move |_| {
        let gcc = gst::ElementFactory::make("rtpgccbwe")
            .property("estimated-bitrate", BANDA_INICIAL * 1000)
            .property("min-bitrate", 100_000u32)
            .property("max-bitrate", BANDA_MAX * 1000)
            .build();
        let gcc = gcc
            .inspect_err(|e| crate::anota!("envio: sem estimador de banda: {e}"))
            .ok()?;
        let guarda = guarda.clone();
        gcc.connect_notify(Some("estimated-bitrate"), move |g, _| {
            guarda.store(g.property::<u32>("estimated-bitrate") / 1000, Relaxed);
        });
        Some(gcc.to_value())
    });
    banda
}

/// A oferta sai antes de aplicar a descrição local, porque é aí que os candidatos começam a surgir.
fn oferecer_uma_vez(webrtc: &gst::Element, canal: &str, para: &str, s: &Sessao) {
    let (canal, para, s) = (canal.to_owned(), para.to_owned(), s.clone());
    let ofereceu = AtomicBool::new(false);
    webrtc.connect("on-negotiation-needed", false, move |v| {
        let w = v[0].get::<gst::Element>().ok()?;
        if ofereceu.swap(true, Relaxed) {
            return None;
        }
        let (canal, para, s, fraco) = (canal.clone(), para.clone(), s.clone(), w.downgrade());
        let promessa = gst::Promise::with_change_func(move |r| {
            let oferta = r
                .ok()
                .flatten()
                .and_then(|r| r.get::<gst_webrtc::WebRTCSessionDescription>("offer").ok());
            let (Some(o), Some(w)) = (oferta, fraco.upgrade()) else {
                return crate::anota!("envio: sem oferta");
            };
            let Ok(sdp) = o.sdp().as_text() else { return };
            let sdp = Sdp {
                tipo: "offer".into(),
                sdp,
            };
            s.enviar(
                &para,
                Midia {
                    sdp: Some(sdp),
                    ..Midia::nova(&canal, Papel::Broadcaster, Tipo::Offer)
                },
            );
            w.emit_by_name::<()>("set-local-description", &[&o, &None::<gst::Promise>]);
        });
        w.emit_by_name::<()>("create-offer", &[&None::<gst::Structure>, &promessa]);
        None
    });
}
