//! Recebe tela, câmera e microfone de quem está na sala.

use crate::Trancar;
use crate::{
    conexao::{Conexao, Estado, Ice},
    emissor::TWCC,
    folego::{Acao, Espera, Folego},
    niveis::{Nivel, por_nome},
    placa::{Leitura, leitura, leitura_reserva},
    proto::{Candidato, Midia, Papel, Pessoa, Sdp, Tipo},
    rede::Rede,
    saida::{Entrada, Saida, energia_de},
    sessao::{Evento, Sessao, Tempos},
};
use anyhow::{Context, Result};
use gstreamer as gst;
use gstreamer_video::{self as gst_video, prelude::*};
use gstreamer_webrtc as gst_webrtc;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{Instant, interval},
};

/// Espera da voz por pacotes fora de ordem, em ms. A imagem e o som dela esperam o que `Espera` disser.
const ESPERA_VOZ: u32 = 60;
const PEDIR_MAX: Duration = Duration::from_secs(30);
/// Decodificador que quebrou esta quantidade de vezes dá lugar ao do processador.
const QUEBRAS: u32 = 2;
/// Alguém diz que está mostrando e a oferta não vem.
const SEM_OFERTA: Duration = Duration::from_secs(3);
/// Sem quebrar por este tempo, a placa volta a ter crédito.
const PERDOAR: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Default)]
pub struct Numeros {
    pub quadros: u64,
    pub largura: u32,
    pub altura: u32,
    /// O que chegou pela rede, só da imagem.
    pub pacotes: u64,
    pub bytes: u64,
    /// Vezes em que faltou pedaço da imagem, mesmo com o reenvio.
    pub perdidos: u64,
    /// Quadros que chegaram pela rede, antes de decodificar.
    pub chegaram: u64,
    pub energia_audio: f64,
    pub canais: u32,
    pub decodificador: String,
}

/// Um quadro pronto para desenhar, sem sobras no fim das linhas.
pub struct Imagem {
    pub largura: u32,
    pub altura: u32,
    pub bgra: Vec<u8>,
}

/// Quem desenha: pessoa, canal e o quadro. Chamado na linha do decodificador, então precisa ser rápido.
pub type Janela = Arc<dyn Fn(&str, &str, Imagem) + Send + Sync>;

/// O que a pessoa escolheu para um canal. Continua valendo quando a conexão é refeita.
pub(crate) struct Ajuste {
    volume: f64,
    /// O maior lado que interessa, em pontos da tela.
    pub cabe: (u32, u32),
    pub fonte: Option<(u32, u32)>,
    pub filtro: Option<gst::Element>,
    som: Option<gst::Element>,
}

impl Default for Ajuste {
    fn default() -> Self {
        Self {
            volume: 1.0,
            cabe: (1920, 1080),
            fonte: None,
            filtro: None,
            som: None,
        }
    }
}

impl Ajuste {
    pub fn aplicar(&self) {
        if let Some(s) = &self.som {
            s.set_property("volume", self.volume);
        }
        if let Some((f, t)) = self.filtro.as_ref().zip(self.fonte) {
            let (l, a) = caber(t, self.cabe);
            let mut caps = f.property::<gst::Caps>("caps");
            let c = caps.make_mut();
            c.set("width", l as i32);
            c.set("height", a as i32);
            c.set("pixel-aspect-ratio", gst::Fraction::new(1, 1));
            f.set_property("caps", &caps);
        }
    }
}

/// O maior tamanho par que cabe no quadro sem esticar nem passar do original.
fn caber((l, a): (u32, u32), (ql, qa): (u32, u32)) -> (u32, u32) {
    let e = (ql as f64 / l as f64).min(qa as f64 / a as f64).min(1.0);
    let par = |v: u32| (((v as f64 * e).round() as u32) & !1).max(16);
    (par(l), par(a))
}

struct Receptor {
    c: Conexao,
    numeros: Arc<Mutex<Numeros>>,
    /// Por onde a imagem sai da conexão.
    imagem: Arc<Mutex<Option<gst::Pad>>>,
    alargado: bool,
}

impl Receptor {
    /// Responde a uma oferta. `faixa` é chamada quando começa a chegar imagem.
    fn novo(
        canal: &str,
        de: &str,
        s: &Sessao,
        ice: &Ice,
        oferta: &str,
        faixa: mpsc::UnboundedSender<Chave>,
        fim: Fim,
    ) -> Result<Self> {
        let imagem: Arc<Mutex<Option<gst::Pad>>> = Arc::default();
        let por_onde = imagem.clone();
        let c = Conexao::nova(canal, de, Papel::Viewer, s, ice)?;
        c.webrtc.set_property("latency", fim.espera.load(Relaxed));
        let medida = numero_da_medida(oferta);
        c.webrtc.connect("on-new-transceiver", false, move |v| {
            let t = v[1].get::<gst_webrtc::WebRTCRTPTransceiver>().ok()?;
            preferir(&t, medida);
            None
        });
        if canal != "mic" {
            responder_rapido(&c.webrtc);
        }
        let numeros = Arc::new(Mutex::new(Numeros::default()));
        let (pipeline, guarda, chave) = (
            c.pipeline.downgrade(),
            numeros.clone(),
            (de.to_owned(), canal.to_owned()),
        );
        c.webrtc.connect_pad_added(move |_, pad| {
            let Some(p) = pipeline
                .upgrade()
                .filter(|_| pad.direction() == gst::PadDirection::Src)
            else {
                return;
            };
            match receber(&p, pad, &chave, &guarda, &fim) {
                Ok(true) => {
                    *por_onde.trancar() = Some(pad.clone());
                    drop(faixa.send(chave.clone()));
                }
                Ok(false) => {}
                Err(e) => crate::anota!("recepção: {e:#}"),
            }
        });
        c.ligar()?;

        let (fraco, s) = (c.webrtc.downgrade(), s.clone());
        let (canal, de) = (canal.to_owned(), de.to_owned());
        let aplicada = gst::Promise::with_change_func(move |_| {
            let Some(w) = fraco.upgrade() else { return };
            let fraco = w.downgrade();
            let resposta = gst::Promise::with_change_func(move |r| {
                let r = r
                    .ok()
                    .flatten()
                    .and_then(|r| r.get::<gst_webrtc::WebRTCSessionDescription>("answer").ok());
                let (Some(r), Some(w)) = (r, fraco.upgrade()) else {
                    return crate::anota!("recepção: sem resposta");
                };
                let Ok(sdp) = r.sdp().as_text() else { return };
                let sdp = Sdp {
                    tipo: "answer".into(),
                    sdp,
                };
                s.enviar(
                    &de,
                    Midia {
                        sdp: Some(sdp),
                        ..Midia::nova(&canal, Papel::Viewer, Tipo::Answer)
                    },
                );
                w.emit_by_name::<()>("set-local-description", &[&r, &None::<gst::Promise>]);
            });
            w.emit_by_name::<()>("create-answer", &[&None::<gst::Structure>, &resposta]);
        });
        c.remota(gst_webrtc::WebRTCSDPType::Offer, oferta, Some(aplicada));
        Ok(Self { c, numeros, imagem, alargado: false })
    }

    /// Pede a quem transmite uma imagem inteira, que não dependa do que se perdeu.
    fn pedir_imagem(&self) {
        let pad = self.imagem.trancar().clone();
        if let Some(p) = pad {
            p.send_event(gst_video::UpstreamForceKeyUnitEvent::builder().all_headers(true).build());
        }
    }
}

/// De quanto em quanto tempo contamos a quem transmite como os pacotes chegaram. É o menor intervalo
/// do Chrome. O padrão do GStreamer espera o fim de cada quadro, e a primeira sondagem de banda
/// erra para baixo: a imagem levava 5 s a mais para ficar nítida.
const MEDIDA: Duration = Duration::from_millis(50);

fn responder_rapido(webrtc: &gst::Element) {
    let Some(rtp) = webrtc
        .downcast_ref::<gst::Bin>()
        .and_then(|b| b.by_name("rtpbin"))
    else {
        return;
    };
    rtp.connect("on-new-ssrc", false, |v| {
        let (rtp, sessao) = (v[0].get::<gst::Element>().ok()?, v[1].get::<u32>().ok()?);
        let sessao =
            rtp.emit_by_name::<Option<gst::glib::Object>>("get-internal-session", &[&sessao])?;
        sessao.set_property("twcc-feedback-interval", MEDIDA.as_nanos() as u64);
        None
    });
}

/// O número que quem transmite deu à contagem de pacotes usada para medir a rede.
fn numero_da_medida(oferta: &str) -> Option<u8> {
    oferta.lines().find_map(|l| {
        let (n, uri) = l.strip_prefix("a=extmap:")?.split_once(' ')?;
        (uri.split(' ').next()? == TWCC).then(|| n.split('/').next()?.parse().ok())?
    })
}

/// H.264, que a placa de vídeo decodifica, em vez do VP8 que o navegador oferece primeiro.
fn preferir(t: &gst_webrtc::WebRTCRTPTransceiver, medida: Option<u8>) {
    let (caps, video) = match t.kind() {
        gst_webrtc::WebRTCKind::Video => (
            "application/x-rtp,media=video,encoding-name=H264,packetization-mode=(string)1",
            true,
        ),
        _ => ("application/x-rtp,media=audio,encoding-name=OPUS", false),
    };
    // Só entra na resposta o que estiver aqui. Sem a contagem, quem transmite não sabe a banda que tem.
    let medida = medida
        .map(|n| format!(",extmap-{n}=(string){TWCC}"))
        .unwrap_or_default();
    t.set_codec_preferences(format!("{caps}{medida}").parse::<gst::Caps>().ok().as_ref());
    t.set_property("do-nack", video);
}

/// Para onde vai o que chega de um canal.
#[derive(Clone)]
struct Fim {
    espera: Arc<AtomicU32>,
    /// Decodificar no processador.
    reserva: bool,
    saida: Option<Arc<Saida>>,
    janela: Option<Janela>,
    ajuste: Arc<Mutex<Ajuste>>,
}

/// Liga uma faixa que chegou ao decodificador dela. Devolve se é imagem.
fn receber(
    p: &gst::Pipeline,
    pad: &gst::Pad,
    chave: &Chave,
    numeros: &Arc<Mutex<Numeros>>,
    fim: &Fim,
) -> Result<bool> {
    let caps = pad.current_caps().unwrap_or_else(|| pad.query_caps(None));
    let video = caps
        .structure(0)
        .and_then(|c| c.get::<String>("media").ok())
        .as_deref()
        == Some("video");
    let canais = if chave.1 == "mic" { 1 } else { 2 };
    let mesa: Option<Entrada> = fim
        .saida
        .as_ref()
        .filter(|_| !video)
        .map(|s| s.entrada(canais))
        .transpose()?;
    let bin = if video {
        let Leitura {
            decodificador: d,
            converter,
            recurso,
            descer,
        } = *if fim.reserva { leitura_reserva() } else { leitura() };
        numeros.trancar().decodificador = d.into();
        let ver = if fim.janela.is_some() {
            let r = recurso.map(|r| format!("({r})")).unwrap_or_default();
            format!(
                "! queue max-size-buffers=1 leaky=downstream ! {converter} name=converte ! capsfilter name=tamanho caps=video/x-raw{r},format=BGRA {descer}"
            )
        } else {
            String::new()
        };
        gst::parse::bin_from_description(
            &format!(
                "queue ! rtph264depay wait-for-keyframe=true request-keyframe=true ! h264parse ! {d} name=imagem {ver}! fakesink name=fim sync=false"
            ),
            true,
        )?
    } else {
        gst::parse::bin_from_description(
            &format!(
                "queue ! rtpopusdepay ! opusdec use-inband-fec=true ! audio/x-raw,channels={canais} ! audioconvert \
                 ! audio/x-raw,format=S16LE,layout=interleaved ! volume name=som ! fakesink name=fim sync=false"
            ),
            true,
        )?
    };
    let recebidos = numeros.clone();
    let numeros = numeros.clone();
    if video {
        contar_imagem(&bin, numeros.clone(), fim)?;
    } else {
        let mut a = fim.ajuste.trancar();
        a.som = bin.by_name("som");
        a.aplicar();
        // Antes do volume: quem está mudo aqui continua falando lá.
        let antes = bin
            .by_name("som")
            .and_then(|f| f.static_pad("sink"))
            .context("som")?;
        antes.add_probe(gst::PadProbeType::BUFFER, move |pad, i| {
            let canais = pad
                .current_caps()
                .and_then(|c| c.structure(0)?.get::<i32>("channels").ok());
            let mut n = numeros.trancar();
            n.canais = canais.unwrap_or(0) as u32;
            n.energia_audio += i
                .buffer()
                .and_then(|b| b.map_readable().ok())
                .map_or(0.0, |m| energia_de(&m));
            gst::PadProbeReturn::Ok
        });
    }
    let (janela, espera) = (fim.janela.clone(), fim.espera.clone());
    let chave = chave.clone();
    let fim = bin
        .by_name("fim")
        .and_then(|f| f.static_pad("sink"))
        .context("fim")?;
    fim.add_probe(gst::PadProbeType::BUFFER, move |pad, i| {
        let Some(b) = i.buffer() else {
            return gst::PadProbeReturn::Ok;
        };
        if let Some(mesa) = &mesa {
            let mut b = b.to_owned();
            // A mesa toca no horário marcado: o som da tela anda junto com a imagem, que esperou mais.
            let a_mais = espera.load(Relaxed).saturating_sub(ESPERA_VOZ);
            if let Some(t) = b.pts().filter(|_| a_mais > 0) {
                b.make_mut().set_pts(t + gst::ClockTime::from_mseconds(a_mais.into()));
            }
            mesa.tocar(b);
        }
        if let Some(j) = janela.as_ref().filter(|_| video)
            && let Some(img) = pad.current_caps().and_then(|c| copiar(b, &c))
        {
            j(&chave.0, &chave.1, img);
        }
        gst::PadProbeReturn::Ok
    });
    if video {
        let numeros = recebidos;
        entrada_de(&bin)?.add_probe(gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST, move |_, i| {
            // O último pacote de cada quadro vem marcado.
            let acaba = |b: &gst::BufferRef| {
                let mut c = [0; 2];
                (b.copy_to_slice(0, &mut c).is_ok() && c[1] & 0x80 != 0) as u64
            };
            let (n, bytes, perdeu, fins) = match &i.data {
                Some(gst::PadProbeData::Buffer(b)) => (1, b.size(), b.flags().contains(gst::BufferFlags::DISCONT), acaba(b)),
                Some(gst::PadProbeData::BufferList(l)) => (l.len(), l.calculate_size(), false, l.iter().map(acaba).sum()),
                _ => (0, 0, false, 0),
            };
            let mut m = numeros.trancar();
            // O primeiro pacote de todos também vem marcado.
            m.perdidos += (perdeu && m.pacotes > 0) as u64;
            m.pacotes += n as u64;
            m.chegaram += fins;
            m.bytes += bytes as u64;
            gst::PadProbeReturn::Ok
        });
    }
    p.add(&bin)?;
    bin.sync_state_with_parent()?;
    pad.link(&bin.static_pad("sink").context("entrada")?)?;
    Ok(video)
}

fn entrada_de(bin: &gst::Bin) -> Result<gst::Pad> {
    bin.static_pad("sink").context("entrada")
}

/// Conta os quadros na saída do decodificador e acompanha o tamanho original.
fn contar_imagem(bin: &gst::Bin, numeros: Arc<Mutex<Numeros>>, fim: &Fim) -> Result<()> {
    let sai = bin
        .by_name("imagem")
        .and_then(|e| e.static_pad("src"))
        .context("decodificador")?;
    let ajuste = fim.ajuste.clone();
    ajuste.trancar().filtro = bin.by_name("tamanho");
    sai.add_probe(
        gst::PadProbeType::BUFFER | gst::PadProbeType::EVENT_DOWNSTREAM,
        move |_, i| {
            if i.buffer().is_some() {
                numeros.trancar().quadros += 1;
            } else if let Some(gst::EventView::Caps(c)) = i.event().map(|e| e.view())
                && let Ok(v) = gst_video::VideoInfo::from_caps(c.caps())
            {
                {
                    let mut n = numeros.trancar();
                    (n.largura, n.altura) = (v.width(), v.height());
                }
                let mut a = ajuste.trancar();
                a.fonte = Some((v.width(), v.height()));
                a.aplicar();
            }
            gst::PadProbeReturn::Ok
        },
    );
    Ok(())
}

pub(crate) fn copiar(b: &gst::BufferRef, caps: &gst::CapsRef) -> Option<Imagem> {
    let v = gst_video::VideoInfo::from_caps(caps)
        .ok()
        .filter(|v| v.format() == gst_video::VideoFormat::Bgra)?;
    let q = gst_video::VideoFrameRef::from_buffer_ref_readable(b, &v).ok()?;
    let (linha, passo) = (v.width() as usize * 4, q.plane_stride()[0] as usize);
    let bgra = juntar(q.plane_data(0).ok()?, linha, passo, v.height() as usize)?;
    Some(Imagem {
        largura: v.width(),
        altura: v.height(),
        bgra,
    })
}

/// Tira a sobra do fim de cada linha. Imagem menor do que diz ser é recusada: um pânico aqui, dentro do
/// GStreamer, fecharia o app.
fn juntar(dados: &[u8], linha: usize, passo: usize, altura: usize) -> Option<Vec<u8>> {
    let mut junto = Vec::with_capacity(linha * altura);
    for i in 0..altura {
        junto.extend_from_slice(dados.get(i * passo..)?.get(..linha)?);
    }
    Some(junto)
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
    folego: Folego,
    espera: Espera,
    /// A mesma, para quem marca a hora do som.
    ms: Arc<AtomicU32>,
    /// Quantas vezes a recepção quebrou, e a última.
    quebras: (u32, Instant),
    ajuste: Arc<Mutex<Ajuste>>,
}

struct Dentro {
    s: Sessao,
    ice: Ice,
    tempos: Tempos,
    pessoas: BTreeMap<String, Pessoa>,
    canais: BTreeMap<Chave, Vindo>,
    /// Quem está em pausa de anúncio: a imagem dele para de propósito.
    em_anuncio: BTreeSet<String>,
    rede: Rede,
    faixa: mpsc::UnboundedSender<Chave>,
    saida: Option<Arc<Saida>>,
    janela: Option<Janela>,
}

impl Plateia {
    pub fn abrir(s: Sessao, mut eventos: mpsc::Receiver<Evento>, ice: Ice, tempos: Tempos) -> Self {
        let (faixa, mut faixas) = mpsc::unbounded_channel();
        let dentro = Arc::new(Mutex::new(Dentro {
            s,
            ice,
            tempos,
            pessoas: BTreeMap::new(),
            canais: BTreeMap::new(),
            em_anuncio: BTreeSet::new(),
            rede: Rede::nova(),
            faixa,
            saida: None,
            janela: None,
        }));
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

    /// Onde tocar o que chegar daqui em diante. Sem isto nada toca.
    pub fn tocar_em(&self, saida: Arc<Saida>) {
        tranca(&self.dentro).saida = Some(saida);
    }

    /// Quem desenha o que chegar daqui em diante. Sem isto só contamos.
    pub fn mostrar_em(&self, janela: Janela) {
        tranca(&self.dentro).janela = Some(janela);
    }

    fn ajustar(&self, id: &str, canal: &str, muda: impl FnOnce(&mut Ajuste) -> bool) {
        if let Some(v) = tranca(&self.dentro)
            .canais
            .get(&(id.to_owned(), canal.to_owned()))
        {
            let mut a = v.ajuste.trancar();
            if muda(&mut a) {
                a.aplicar();
            }
        }
    }

    /// O tamanho do quadro na tela: a imagem já chega reduzida, sem gastar com o que não se vê.
    pub fn tamanho(&self, id: &str, canal: &str, largura: u32, altura: u32) {
        let novo = (largura.max(16), altura.max(16));
        self.ajustar(id, canal, |a| std::mem::replace(&mut a.cabe, novo) != novo);
    }

    /// 1 é o original; vai até 3.
    pub fn volume(&self, id: &str, canal: &str, v: f64) {
        let novo = v.clamp(0.0, 3.0);
        self.ajustar(id, canal, |a| std::mem::replace(&mut a.volume, novo) != novo);
    }

    pub fn pessoas(&self) -> Vec<Pessoa> {
        tranca(&self.dentro).pessoas.values().cloned().collect()
    }

    /// O que está chegando agora de uma pessoa, em um canal.
    pub fn numeros(&self, id: &str, canal: &str) -> Option<Numeros> {
        let d = tranca(&self.dentro);
        let r = d
            .canais
            .get(&(id.to_owned(), canal.to_owned()))?
            .r
            .as_ref()?;
        let n = r.numeros.trancar().clone();
        Some(n)
    }

    /// O que se quer ver desta pessoa; `parado` quando a imagem está fora da tela.
    pub fn qualidade(&self, id: &str, canal: &str, n: Nivel, parado: bool) {
        let mut d = tranca(&self.dentro);
        let c = (id.to_owned(), canal.to_owned());
        if let Some(v) = d.canais.get_mut(&c)
            && v.pedido != (n, parado)
        {
            v.pedido = (n, parado);
            d.dizer_qualidade(&c);
        }
    }

    /// Telas, câmeras e arquivos além dos que o servidor anuncia.
    pub fn extras(&self) -> BTreeSet<(String, &'static str)> {
        let d = tranca(&self.dentro);
        let com_imagem = d.canais.iter().filter(|(_, v)| v.r.is_some());
        com_imagem.filter_map(|((id, c), _)| CANAIS[3..].iter().find(|x| *x == c).map(|c| (id.clone(), *c))).collect()
    }

    /// Conexões abertas agora.
    pub fn vivos(&self) -> usize {
        tranca(&self.dentro)
            .canais
            .values()
            .filter(|v| v.r.is_some())
            .count()
    }
}

impl Plateia {
    /// Conexões que já estão de pé.
    pub fn ligados(&self) -> usize {
        let d = tranca(&self.dentro);
        d.canais
            .values()
            .filter(|v| v.r.as_ref().is_some_and(|r| r.c.estado() == Estado::Ligado))
            .count()
    }
}

impl Drop for Plateia {
    fn drop(&mut self) {
        self.tarefa.abort();
    }
}

/// Tudo o que alguém pode mandar. Os três primeiros são os anunciados pelo servidor; os outros (segunda tela,
/// outra câmera, arquivo tocando) só aparecem quando a oferta chega.
pub const CANAIS: [&str; 24] = [
    "mic", "screen", "camera", "screen2", "screen3", "screen4", "screen5", "screen6", "screen7", "screen8", "screen9",
    "screen10", "camera2", "camera3", "camera4", "camera5", "camera6", "camera7", "camera8", "camera9", "camera10",
    "file1", "file2", "file3",
];
/// Conexões de uma pessoa só: cada uma custa um decodificador.
const POR_PESSOA: usize = 9;
const CANDIDATOS_MAX: usize = 64;

pub fn canal(nome: &str) -> Option<&'static str> {
    CANAIS.into_iter().find(|c| *c == nome)
}

fn tranca(d: &Mutex<Dentro>) -> MutexGuard<'_, Dentro> {
    d.trancar()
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
            folego: Folego::novo(Instant::now().into_std()),
            espera: Espera::default(),
            ms: Arc::new(ESPERA_VOZ.into()),
            quebras: (0, Instant::now()),
            ajuste: Default::default(),
        }
    }

    /// Joga fora o que há e pede tudo de novo. No site, `resume` sempre refaz do zero.
    fn refazer(&mut self, (de, canal): &Chave, s: &Sessao, agora: Instant) {
        self.r = None;
        self.guardados.clear();
        self.dito = None;
        self.desde = agora;
        self.folego.recomecar(agora.into_std());
        s.enviar(de, Midia::nova(canal, Papel::Viewer, Tipo::Resume));
    }
}

impl Dentro {
    fn evento(&mut self, e: Evento) {
        match e {
            Evento::Entrou { pessoas, .. } => {
                self.pessoas = pessoas.into_iter().map(|p| (p.id.clone(), p)).collect();
                self.canais
                    .retain(|(de, _), _| self.pessoas.contains_key(de));
            }
            Evento::Chegou(p) => {
                // Quem só perdeu o servidor por um instante volta com o mesmo id, sem aviso de saída, e a imagem dela
                // nunca parou: jogar fora congelava a tela, porque para ela a conexão ainda servia.
                let agora = Instant::now();
                for (c, v) in self.canais.iter_mut().filter(|((de, _), _)| *de == p.id) {
                    let boa = v.r.as_ref().is_some_and(|r| r.c.estado() == Estado::Ligado) && v.folego.ouvindo(agora.into_std());
                    if !boa {
                        v.falhas = 0;
                        v.refazer(c, &self.s, agora);
                    }
                }
                self.pessoas.insert(p.id.clone(), p);
            }
            Evento::Saiu(id) => {
                self.canais.retain(|(de, _), _| *de != id);
                self.pessoas.remove(&id);
                self.em_anuncio.remove(&id);
            }
            Evento::Mostra { id, ligado, anuncio } => {
                // Quem saiu e voltou acha que a conexão velha ainda serve e não manda outra oferta: sem uma em 3 s, pedimos.
                for (canal, sim) in [("screen", ligado.screen), ("camera", ligado.camera)] {
                    let c = (id.clone(), canal.to_owned());
                    if sim && self.pessoas.contains_key(&id) && !self.canais.contains_key(&c) {
                        let mut v = Vindo::novo();
                        let ja = self.tempos.conectar.saturating_sub(SEM_OFERTA);
                        v.desde = v.desde.checked_sub(ja).unwrap_or(v.desde);
                        self.canais.insert(c, v);
                    }
                }
                if anuncio { self.em_anuncio.insert(id) } else { self.em_anuncio.remove(&id) };
            }
            Evento::Midia { de, dado } if dado.role == Papel::Broadcaster => self.midia(de, dado),
            _ => {}
        }
    }

    fn midia(&mut self, de: String, m: Midia) {
        // Cada oferta custa uma conexão: só vale o que o app mostra, de quem está na sala.
        if canal(&m.channel).is_none() || !self.pessoas.contains_key(&de) {
            return;
        }
        if !self.canais.contains_key(&(de.clone(), m.channel.clone()))
            && self.canais.keys().filter(|(d, _)| *d == de).count() >= POR_PESSOA
        {
            return;
        }
        let c = (de, m.channel);
        match (m.kind, m.sdp, m.candidate) {
            // O webrtcbin aceita um reinício de caminho e não faz nada com ele.
            (Tipo::Offer, ..) if m.ice_restart => {
                self.canais
                    .entry(c.clone())
                    .or_insert_with(Vindo::novo)
                    .refazer(&c, &self.s, Instant::now());
            }
            (Tipo::Offer, Some(oferta), _) => {
                let v = self.canais.entry(c.clone()).or_insert_with(Vindo::novo);
                // A antiga sai antes, para as duas não disputarem o decodificador.
                (v.r, v.desde, v.dito, v.turn) = (None, Instant::now(), None, false);
                v.folego.recomecar(v.desde.into_std());
                v.espera.recomecar();
                v.ms.store(if c.1 == "mic" { ESPERA_VOZ } else { v.espera.ms() }, Relaxed);
                let fim = Fim {
                    reserva: v.quebras.0 >= QUEBRAS,
                    espera: v.ms.clone(),
                    saida: self.saida.clone(),
                    janela: self.janela.clone(),
                    ajuste: v.ajuste.clone(),
                };
                match Receptor::novo(
                    &c.1,
                    &c.0,
                    &self.s,
                    &self.ice,
                    &oferta.sdp,
                    self.faixa.clone(),
                    fim,
                ) {
                    Ok(r) => {
                        v.guardados.drain(..).for_each(|x| r.c.candidato(x));
                        v.r = Some(r);
                    }
                    Err(e) => crate::anota!("recepção: {e:#}"),
                }
            }
            (Tipo::Ice, _, Some(x)) => {
                let v = self.canais.entry(c).or_insert_with(Vindo::novo);
                match &v.r {
                    Some(r) => r.c.candidato(x),
                    None if v.guardados.len() < CANDIDATOS_MAX => v.guardados.push(x),
                    None => {}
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
            if v.quebras.0 > 0 && agora > v.quebras.1 + PERDOAR {
                v.quebras.0 = 0;
            }
            if let Some(m) = v.r.as_ref().and_then(|r| r.c.quebrou()) {
                // Quebrando sem parar, cada tentativa espera mais.
                if agora >= v.desde + Duration::from_secs(1 << v.quebras.0.min(5)) {
                    v.quebras = (v.quebras.0 + 1, agora);
                    crate::anota!("a recepção de {} quebrou e será refeita: {m}", c.1);
                    v.refazer(c, &self.s, agora);
                }
                continue;
            }
            let espera = self
                .tempos
                .conectar
                .saturating_mul(1 << v.falhas.min(8))
                .min(PEDIR_MAX.max(self.tempos.conectar));
            let no_prazo = agora < v.desde + espera;
            let bom = match &mut v.r {
                Some(r)
                    if !sumiram.is_empty()
                        && r.c.endereco().is_none_or(|e| sumiram.contains(&e)) =>
                {
                    false
                }
                Some(r) => match r.c.estado() {
                    Estado::Ligado => {
                        v.falhas = 0;
                        if c.1 != "mic" && !std::mem::replace(&mut r.alargado, true) {
                            r.c.alargar();
                        }
                        let turn = r.c.por_turn();
                        if turn != v.turn && c.1 != "mic" {
                            v.turn = turn;
                            let aviso = Midia::nova(&c.1, Papel::Viewer, Tipo::Route);
                            self.s.enviar(
                                &c.0,
                                Midia {
                                    cloudflare: Some(turn),
                                    ..aviso
                                },
                            );
                        }
                        let (pacotes, quadros, perdidos, imagem) = {
                            let n = r.numeros.trancar();
                            (n.pacotes, n.quadros, n.perdidos, r.imagem.trancar().is_some())
                        };
                        if imagem && let Some(ms) = v.espera.olhar(agora.into_std(), perdidos) {
                            crate::anota!("{}: faltou pedaço da imagem mais de uma vez, a espera vai a {ms} ms", c.1);
                            r.c.webrtc.set_property("latency", ms);
                            v.ms.store(ms, Relaxed);
                        }
                        let quer = imagem && !v.pedido.1 && !self.em_anuncio.contains(&c.0);
                        match v.folego.olhar(agora.into_std(), pacotes, quadros, quer) {
                            Acao::Nada => true,
                            Acao::PedirImagem => {
                                crate::anota!("{} travou com dados chegando: pedindo imagem nova", c.1);
                                r.pedir_imagem();
                                true
                            }
                            Acao::Redizer => {
                                dizer.push(c.clone());
                                true
                            }
                            Acao::Refazer => {
                                crate::anota!("{} continuou parada: refazendo a conexão", c.1);
                                false
                            }
                        }
                    }
                    Estado::Conectando => no_prazo,
                    Estado::Falhou => false,
                },
                None => no_prazo,
            };
            if !bom {
                v.falhas += 1;
                v.refazer(c, &self.s, agora);
            } else if v
                .dito
                .is_some_and(|d| agora >= d + self.tempos.repetir_qualidade)
            {
                dizer.push(c.clone());
            }
        }
        dizer.iter().for_each(|c| self.dizer_qualidade(c));
    }

    fn dizer_qualidade(&mut self, c: &Chave) {
        let Some(v) = self.canais.get_mut(c) else {
            return;
        };
        v.dito = Some(Instant::now());
        let (n, idle) = v.pedido;
        self.s.enviar(
            &c.0,
            Midia {
                tier: Some(n.nome()),
                idle,
                ..Midia::nova(&c.1, Papel::Viewer, Tipo::Quality)
            },
        );
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cabe_sem_esticar() {
        assert_eq!(caber((1920, 1080), (640, 640)), (640, 360));
        assert_eq!(caber((1280, 720), (4000, 4000)), (1280, 720));
        assert_eq!(caber((1080, 1920), (500, 500)), (280, 500));
    }

    #[test]
    fn acha_o_numero_da_medida() {
        let o = |l: &str| {
            format!("v=0\r\na=extmap:1 urn:ietf:params:rtp-hdrext:ssrc-audio-level\r\n{l}\r\n")
        };
        assert_eq!(numero_da_medida(&o(&format!("a=extmap:3 {TWCC}"))), Some(3));
        assert_eq!(
            numero_da_medida(&o(&format!("a=extmap:7/sendrecv {TWCC}"))),
            Some(7)
        );
        assert_eq!(numero_da_medida(&o("a=sendrecv")), None);
    }
}

#[cfg(test)]
mod testes_da_copia {
    use super::juntar;

    #[test]
    fn imagem_torta_e_recusada_sem_panico() {
        assert_eq!(juntar(&[1, 2, 0, 3, 4, 0], 2, 3, 2), Some(vec![1, 2, 3, 4]));
        assert_eq!(juntar(&[1, 2, 0, 3, 4], 2, 3, 2), Some(vec![1, 2, 3, 4]), "a última linha pode vir sem a sobra");
        assert_eq!(juntar(&[1, 2, 0, 3], 2, 3, 2), None);
        assert_eq!(juntar(&[], 4, 0, 1), None);
    }
}

#[cfg(test)]
#[path = "../tests/comum/servidor.rs"]
mod servidor;

#[cfg(test)]
mod testes_de_folego {
    use super::{servidor::Servidor, *};
    use crate::{
        encoder::Fonte,
        sessao::Config,
        transmissao::{Opcoes, Transmissao},
    };
    use tokio::time::sleep;

    async fn sessao(serv: &Servidor, nome: &str) -> (Sessao, mpsc::Receiver<Evento>) {
        Sessao::abrir(Config {
            conta: None,
            confirmar: false,
            url: serv.url(),
            nome: nome.into(),
            sala: "sala".into(),
            captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
            tempos: Tempos::default(),
        })
        .await
        .unwrap()
    }

    /// Alguém mostra a tela e a imagem já está chegando. Devolve o canal.
    async fn vendo(serv: &Servidor) -> (Transmissao, Plateia, Chave) {
        let (s, e) = sessao(serv, "Ana").await;
        let o = Opcoes {
            canal: "screen".into(),
            fonte: Some(Fonte::Teste),
            som: None,
            escolhido: por_nome("720p30").unwrap(),
            teto_kbps: None,
            texto: false,
            codec: Default::default(),
            ice: Ice::default(),
            tempos: Tempos::default(),
            parados: Default::default(),
        };
        let t = Transmissao::abrir(s, e, o).unwrap();
        let (s, e) = sessao(serv, "Bia").await;
        let p = Plateia::abrir(s, e, Ice::default(), Tempos::default());
        for _ in 0..300 {
            let quem = p.pessoas().into_iter().find(|x| x.name == "Ana").map(|x| (x.id, "screen".to_owned()));
            if let Some(c) = quem
                && p.numeros(&c.0, &c.1).is_some_and(|n| n.quadros > 60)
            {
                return (t, p, c);
            }
            sleep(Duration::from_millis(50)).await;
        }
        panic!("a imagem não chegou");
    }

    fn webrtc(p: &Plateia, c: &Chave) -> gst::Element {
        tranca(&p.dentro).canais[c].r.as_ref().unwrap().c.webrtc.clone()
    }

    fn quadros(p: &Plateia, c: &Chave) -> u64 {
        p.numeros(&c.0, &c.1).map_or(0, |n| n.quadros)
    }

    /// Pacotes que somem levam junto o pedido de imagem nova, que vai pela mesma rede. Sem insistir, a tela
    /// fica parada até o próximo quadro inteiro, que pode levar minutos ou nunca vir.
    #[tokio::test(flavor = "multi_thread")]
    async fn pedido_de_imagem_perdido_nao_congela() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let (_t, p, c) = vendo(&serv).await;
        let pad = webrtc(&p, &c).src_pads().into_iter().next().unwrap();
        let zero = std::time::Instant::now();
        let ruim = move || zero.elapsed() < Duration::from_millis(300);
        pad.add_probe(gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST, move |_, _| {
            if ruim() { gst::PadProbeReturn::Drop } else { gst::PadProbeReturn::Ok }
        });
        // O pedido sai junto com o primeiro pacote que volta a chegar.
        pad.add_probe(gst::PadProbeType::EVENT_UPSTREAM, move |_, i| {
            let pede = i.event().is_some_and(|e| gst_video::UpstreamForceKeyUnitEvent::parse(e).is_ok());
            if pede && zero.elapsed() < Duration::from_millis(600) { gst::PadProbeReturn::Drop } else { gst::PadProbeReturn::Ok }
        });
        sleep(Duration::from_millis(700)).await;
        let antes = quadros(&p, &c);
        sleep(Duration::from_millis(2500)).await;
        let n = quadros(&p, &c) - antes;
        assert!(n > 20, "a imagem ficou parada: {n} quadros em 2,5 s");
    }

    /// O que sai do decodificador tem de chegar à janela, e não só ser contado.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_janela_recebe_quadros_sem_parar() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let mut ruins = vec![];
        for vez in 0..2 {
            let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
            let (s, e) = sessao(&serv, "Bia").await;
            let p = Plateia::abrir(s, e, Ice::default(), Tempos::default());
            let vistos = Arc::new(std::sync::atomic::AtomicU64::new(0));
            let pretos = Arc::new(std::sync::atomic::AtomicU64::new(0));
            let (v, pr) = (vistos.clone(), pretos.clone());
            p.mostrar_em(Arc::new(move |_, _, i| {
                v.fetch_add(1, Relaxed);
                pr.fetch_add(i.bgra.chunks_exact(4).step_by(97).all(|p| p[..3] == [0, 0, 0]) as u64, Relaxed);
            }));
            let (s, e) = sessao(&serv, "Ana").await;
            let o = Opcoes {
                canal: "screen".into(),
                fonte: Some(Fonte::Teste),
                som: Some(crate::encoder::FonteAudio::Teste),
                escolhido: por_nome("720p60").unwrap(),
                teto_kbps: None,
                texto: false,
                codec: Default::default(),
                ice: Ice::default(),
                tempos: Tempos::default(),
                parados: Default::default(),
            };
            let _t = Transmissao::abrir(s, e, o).unwrap();
            let mut n = 0;
            for _ in 0..120 {
                sleep(Duration::from_millis(50)).await;
                let quem = p.pessoas().into_iter().find(|x| x.name == "Ana").map(|x| x.id);
                if let Some(id) = quem {
                    p.tamanho(&id, "screen", 1378 - (n % 2) as u32 * 200, 774);
                    n = p.numeros(&id, "screen").map_or(0, |n| n.quadros);
                }
            }
            let (v, pr) = (vistos.load(Relaxed), pretos.load(Relaxed));
            println!("{vez}: decodificados {n}, na janela {v}, pretos {pr}");
            if v * 10 < n * 7 || pr > 0 || n < 60 {
                ruins.push((vez, n, v, pr));
            }
        }
        assert!(ruins.is_empty(), "{ruins:?}");
    }

    /// A conexão de quem mostra com o servidor cai e volta, com verificação ou sem. A imagem não passa por ele.
    #[tokio::test(flavor = "multi_thread")]
    async fn quem_mostra_volta_ao_servidor_sem_parar_a_imagem() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let (_t, p, c) = vendo(&serv).await;
        let velha = webrtc(&p, &c);
        serv.derrubar("Ana");
        for _ in 0..100 {
            sleep(Duration::from_millis(50)).await;
            if serv.recebidas("join").len() >= 3 { break }
        }
        sleep(Duration::from_millis(500)).await;
        let antes = quadros(&p, &c);
        assert!(antes > 0, "a imagem que ainda chegava foi jogada fora");
        sleep(Duration::from_secs(2)).await;
        assert!(quadros(&p, &c) > antes + 20, "a imagem parou");
        assert!(webrtc(&p, &c) == velha, "nem precisava refazer a conexão");
    }

    /// A queda durou, e o servidor chegou a dizer que ela saiu. Quem mostra acha que a conexão velha ainda serve.
    #[tokio::test(flavor = "multi_thread")]
    async fn quem_mostra_saiu_e_voltou_e_a_imagem_volta() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let (_t, p, c) = vendo(&serv).await;
        serv.derrubar("Ana");
        serv.mandar("Bia", serde_json::json!({"type":"peer-left","id":c.0}));
        for _ in 0..160 {
            sleep(Duration::from_millis(50)).await;
            if serv.recebidas("join").len() >= 3 && quadros(&p, &c) > 10 {
                return;
            }
        }
        panic!("a imagem não voltou em 8 s");
    }

    /// O decodificador que quebra (placa ocupada com um jogo, driver que reinicia) não pode deixar a tela parada.
    #[tokio::test(flavor = "multi_thread")]
    async fn recepcao_que_quebra_e_refeita() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let (_t, p, c) = vendo(&serv).await;
        let velha = webrtc(&p, &c);
        velha.post_error_message(gst::error_msg!(gst::StreamError::Decode, ["quebrou de propósito"]));
        velha.src_pads()[0].add_probe(gst::PadProbeType::BUFFER | gst::PadProbeType::BUFFER_LIST, |_, _| gst::PadProbeReturn::Drop);
        for _ in 0..100 {
            sleep(Duration::from_millis(50)).await;
            let outra = tranca(&p.dentro).canais[&c].r.as_ref().is_some_and(|r| r.c.webrtc != velha);
            if outra && quadros(&p, &c) > 10 {
                return;
            }
        }
        panic!("a recepção não foi refeita em 5 s");
    }


    /// Em uma rede ruim montada por fora, sem sair deste computador:
    /// `unshare -rn sh -c 'ip link set lo up; ip link add d0 type dummy; ip addr add 10.9.9.1/24 dev d0; ip link set d0 up;
    /// tc qdisc add dev lo root netem delay 20ms loss 1%; <teste> medir_rede --ignored --nocapture'`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "mede uma rede montada por fora"]
    async fn medir_rede() {
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let (_t, p, c) = vendo(&serv).await;
        sleep(Duration::from_secs(5)).await;
        let zero = p.numeros(&c.0, &c.1).unwrap();
        let (mut parada, mut maior, mut vista, mut ultimo) = (0, 0, Instant::now(), zero.quadros);
        let inicio = Instant::now();
        while inicio.elapsed() < Duration::from_secs(40) {
            sleep(Duration::from_millis(10)).await;
            let q = quadros(&p, &c);
            if q != ultimo {
                let ms = vista.elapsed().as_millis();
                if ms > 150 { parada += ms }
                maior = maior.max(ms);
                (vista, ultimo) = (Instant::now(), q);
            }
        }
        let n = p.numeros(&c.0, &c.1).unwrap();
        println!("quadros/s {:.1}, parado {parada} ms de 40 s, maior {maior} ms, faltas {}, kbps {}",
            (n.quadros - zero.quadros) as f64 / 40., n.perdidos - zero.perdidos, (n.bytes - zero.bytes) * 8 / 40_000);
    }
}
