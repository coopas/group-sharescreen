//! Fontes e codificadores. Cada nível é codificado uma vez, só enquanto alguém assiste nele.

use crate::{
    hub::{Hub, Quadro},
    niveis::Nivel,
};
use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use std::{
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

/// O codificador da AMD erra o controle de bits logo ao nascer; começar baixo evita a rajada.
const KBPS_INICIAL: u32 = 1500;
const SUBIR_EM: Duration = Duration::from_millis(1500);

/// Marca de teste, para medir se som e imagem chegam juntos: 100 ms no começo de cada segundo.
const MARCA: gst::ClockTime = gst::ClockTime::from_mseconds(100);

pub enum Fonte {
    /// Barras coloridas em movimento, com um clarão por segundo.
    Teste,
}

pub enum FonteAudio {
    /// Um bipe por segundo, junto com o clarão. Nunca vai para o alto-falante.
    Teste,
}

/// Um relógio e um zero para todos os pipelines: sem isso, som e imagem chegam separados.
fn relogio() -> &'static (gst::Clock, gst::ClockTime) {
    static ZERO: OnceLock<(gst::Clock, gst::ClockTime)> = OnceLock::new();
    ZERO.get_or_init(|| {
        let r = gst::SystemClock::obtain();
        let t = r.time();
        (r, t)
    })
}

/// Que horas são no relógio comum.
pub fn agora() -> gst::ClockTime {
    let (r, zero) = relogio();
    r.time().saturating_sub(*zero)
}

pub(crate) fn acertar_relogio(p: &gst::Pipeline) {
    let (relogio, zero) = relogio();
    p.use_clock(Some(relogio));
    p.set_start_time(gst::ClockTime::NONE);
    p.set_base_time(*zero);
}

/// Erro de pipeline sai no terminal; sem isto ele só para em silêncio.
pub(crate) fn mostrar_erros(p: &gst::Pipeline, quem: &'static str) {
    if let Some(bus) = p.bus() {
        bus.set_sync_handler(move |_, m| {
            if let gst::MessageView::Error(e) = m.view() {
                eprintln!("{quem}: {} ({:?})", e.error(), e.debug());
            }
            gst::BusSyncReply::Drop
        });
    }
}

fn na_marca(b: &gst::BufferRef) -> bool {
    b.pts().is_some_and(|t| t.nseconds() % gst::ClockTime::SECOND.nseconds() < MARCA.nseconds())
}

fn publicar_em(hub: Hub, nivel: usize, conta: Arc<AtomicU64>) -> gst_app::AppSinkCallbacks {
    gst_app::AppSinkCallbacks::builder()
        .new_sample(move |s| {
            let amostra = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
            let mut dados = amostra.buffer_owned().ok_or(gst::FlowError::Error)?;
            let chave = !dados.flags().contains(gst::BufferFlags::DELTA_UNIT);
            // O codificador soma 1000 horas ao horário e desconta no segmento. Quem envia só vê o quadro,
            // então a conta precisa ser feita aqui.
            let hora = amostra
                .segment()
                .and_then(|s| s.downcast_ref::<gst::ClockTime>())
                .and_then(|s| s.to_running_time(dados.pts()))
                .ok_or(gst::FlowError::Error)?;
            let b = dados.make_mut();
            b.set_pts(hora);
            b.set_dts(gst::ClockTime::NONE);
            conta.fetch_add(1, Relaxed);
            hub.publicar(nivel, Quadro { dados, chave });
            Ok(gst::FlowSuccess::Ok)
        })
        .build()
}

struct Ramo {
    bin: gst::Bin,
    enc: gst::Element,
    /// Lado do `tee`.
    saida: gst::Pad,
}

struct Degrau {
    nivel: Nivel,
    kbps: u32,
    ramo: Option<Ramo>,
    codificados: Arc<AtomicU64>,
}

struct Dentro {
    pipeline: gst::Pipeline,
    tee: gst::Element,
    fps_fonte: u32,
    degraus: Mutex<Vec<Degrau>>,
    hub: Hub,
}

pub struct Codificador(Arc<Dentro>);

impl Codificador {
    pub fn novo(f: Fonte, escada: &[Nivel], hub: Hub) -> Result<Self> {
        gst::init()?;
        let maior = escada[0];
        let fonte = match f {
            Fonte::Teste => format!(
                "videotestsrc is-live=true pattern=smpte ! video/x-raw,format=NV12,width={},height={},framerate={}/1 \
                 ! identity name=marca drop-allocation=true",
                maior.largura, maior.altura, maior.fps
            ),
        };
        let pipeline = gst::parse::launch(&format!(
            "{fonte} ! vapostproc ! video/x-raw(memory:VAMemory),format=NV12 ! tee name=t allow-not-linked=true"
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        acertar_relogio(&pipeline);
        mostrar_erros(&pipeline, "codificador");
        if let Some(m) = pipeline.by_name("marca") {
            marcar_video(&m, maior)?;
        }
        let dentro = Arc::new(Dentro {
            tee: pipeline.by_name("t").context("tee")?,
            pipeline,
            fps_fonte: maior.fps,
            degraus: Mutex::new(
                escada.iter().map(|n| Degrau { nivel: *n, kbps: n.kbps, ramo: None, codificados: Default::default() }).collect(),
            ),
            hub: hub.clone(),
        });
        let fraco = Arc::downgrade(&dentro);
        hub.ao_pedir_chave(Box::new(move |n| {
            if let Some(d) = fraco.upgrade() {
                d.pedir_chave(n);
            }
        }));
        dentro.pipeline.set_state(gst::State::Playing)?;
        Ok(Self(dentro))
    }

    /// Liga ou desliga a codificação de um nível. Ligar sempre cria um codificador novo.
    pub fn ativar(&self, nivel: usize, sim: bool) -> Result<()> {
        let d = &self.0;
        let mut degraus = d.degraus.lock().unwrap();
        let g = &mut degraus[nivel];
        match (sim, g.ramo.take()) {
            (true, None) => g.ramo = Some(d.ligar(nivel, g)?),
            (true, ja) => g.ramo = ja,
            (false, Some(r)) => d.desligar(r),
            (false, None) => {}
        }
        Ok(())
    }

    pub fn kbps(&self, nivel: usize, v: u32) {
        let g = &mut self.0.degraus.lock().unwrap()[nivel];
        g.kbps = v;
        if let Some(r) = &g.ramo {
            r.enc.set_property("bitrate", v);
        }
    }

    pub fn pedir_chave(&self, nivel: usize) {
        self.0.pedir_chave(nivel);
    }

    /// Quantos quadros este nível já codificou.
    pub fn codificados(&self, nivel: usize) -> u64 {
        self.0.degraus.lock().unwrap()[nivel].codificados.load(Relaxed)
    }
}

impl Dentro {
    fn ligar(&self, i: usize, g: &Degrau) -> Result<Ramo> {
        let n = g.nivel;
        let ritmo = if n.fps < self.fps_fonte { format!("videorate drop-only=true max-rate={} !", n.fps) } else { String::new() };
        let bin = gst::parse::bin_from_description(
            &format!(
                "queue max-size-buffers=2 max-size-bytes=0 max-size-time=0 leaky=downstream ! {ritmo} vapostproc \
                 ! video/x-raw(memory:VAMemory),format=NV12,width={},height={} \
                 ! vah264enc name=enc rate-control=cbr b-frames=0 key-int-max=600 bitrate={} \
                 ! video/x-h264,profile=constrained-baseline ! h264parse config-interval=-1 \
                 ! video/x-h264,stream-format=byte-stream,alignment=au ! appsink name=saida sync=false max-buffers=4",
                n.largura & !1,
                n.altura & !1,
                g.kbps.min(KBPS_INICIAL),
            ),
            true,
        )?;
        let enc = bin.by_name("enc").context("codificador")?;
        bin.by_name("saida")
            .and_then(|e| e.downcast::<gst_app::AppSink>().ok())
            .context("saída")?
            .set_callbacks(publicar_em(self.hub.clone(), i, g.codificados.clone()));
        self.pipeline.add(&bin)?;
        let saida = self.tee.request_pad_simple("src_%u").context("tee sem saída")?;
        bin.sync_state_with_parent()?;
        saida.link(&bin.static_pad("sink").context("ramo sem entrada")?)?;

        let (fraco, alvo) = (enc.downgrade(), g.kbps);
        std::thread::spawn(move || {
            std::thread::sleep(SUBIR_EM);
            // Se alguém já mudou os bits nesse meio-tempo, vale o que foi pedido.
            if let Some(e) = fraco.upgrade().filter(|e| e.property::<u32>("bitrate") == alvo.min(KBPS_INICIAL)) {
                e.set_property("bitrate", alvo);
            }
        });
        Ok(Ramo { bin, enc, saida })
    }

    fn desligar(&self, r: Ramo) {
        let pipeline = self.pipeline.downgrade();
        let ramo = Mutex::new(Some(r.bin));
        // Só entre dois quadros: soltar no meio de um derruba o pipeline inteiro.
        r.saida.add_probe(gst::PadProbeType::IDLE, move |pad, _| {
            let Some(bin) = ramo.lock().unwrap().take() else { return gst::PadProbeReturn::Remove };
            if let Some(par) = pad.peer() {
                let _ = pad.unlink(&par);
            }
            if let Some(tee) = pad.parent_element() {
                tee.release_request_pad(pad);
            }
            let pipeline = pipeline.clone();
            std::thread::spawn(move || {
                let _ = bin.set_state(gst::State::Null);
                if let Some(p) = pipeline.upgrade() {
                    let _ = p.remove(&bin);
                }
            });
            gst::PadProbeReturn::Remove
        });
    }

    fn pedir_chave(&self, nivel: usize) {
        // Sem ramo não há o que pedir: um codificador novo já nasce em quadro-chave.
        let enc = self.degraus.lock().unwrap()[nivel].ramo.as_ref().map(|r| r.enc.clone());
        if let Some(e) = enc {
            e.send_event(gst_video::UpstreamForceKeyUnitEvent::builder().all_headers(true).build());
        }
    }
}

impl Drop for Dentro {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// Pinta de preto o canto da imagem, e de branco durante a marca.
fn marcar_video(marca: &gst::Element, n: Nivel) -> Result<()> {
    let info = gst_video::VideoInfo::builder(gst_video::VideoFormat::Nv12, n.largura, n.altura).build()?;
    marca.static_pad("src").context("marca")?.add_probe(gst::PadProbeType::BUFFER, move |_, i| {
        if let Some(b) = i.buffer_mut() {
            let luz = if na_marca(b) { 235 } else { 16 };
            if let Ok(mut q) = gst_video::VideoFrameRef::from_buffer_ref_writable(b.make_mut(), &info) {
                let lado = info.width() as usize / 8;
                for (plano, linhas, valor) in [(0, lado, luz), (1, lado / 2, 128)] {
                    let passo = info.stride()[plano] as usize;
                    if let Ok(d) = q.plane_data_mut(plano as u32) {
                        d.chunks_mut(passo).take(linhas).for_each(|l| l[..lado].fill(valor));
                    }
                }
            }
        }
        gst::PadProbeReturn::Ok
    });
    Ok(())
}

pub struct CodificadorAudio(gst::Pipeline);

impl CodificadorAudio {
    /// Opus de 20 ms em um `Hub` de um nível só. Todo pacote serve para começar.
    pub fn novo(f: FonteAudio, estereo: bool, hub: Hub) -> Result<Self> {
        gst::init()?;
        let fonte = match f {
            FonteAudio::Teste => "audiotestsrc is-live=true wave=sine freq=880 volume=0.5 samplesperbuffer=240 \
                 ! audio/x-raw,format=S16LE,rate=48000 ! identity name=marca",
        };
        let (canais, bits) = if estereo { (2, 128_000) } else { (1, 32_000) };
        let pipeline = gst::parse::launch(&format!(
            "{fonte} ! audioconvert ! audioresample ! audio/x-raw,rate=48000,channels={canais} \
             ! opusenc frame-size=20 bitrate={bits} ! appsink name=saida sync=false max-buffers=4"
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        acertar_relogio(&pipeline);
        mostrar_erros(&pipeline, "áudio");
        if let Some(m) = pipeline.by_name("marca") {
            m.static_pad("src").context("marca")?.add_probe(gst::PadProbeType::BUFFER, |_, i| {
                if let Some(b) = i.buffer_mut().filter(|b| !na_marca(b))
                    && let Ok(mut m) = b.make_mut().map_writable() {
                        m.fill(0);
                    }
                gst::PadProbeReturn::Ok
            });
        }
        pipeline
            .by_name("saida")
            .and_then(|e| e.downcast::<gst_app::AppSink>().ok())
            .context("saída")?
            .set_callbacks(publicar_em(hub, 0, Default::default()));
        pipeline.set_state(gst::State::Playing)?;
        Ok(Self(pipeline))
    }
}

impl Drop for CodificadorAudio {
    fn drop(&mut self) {
        let _ = self.0.set_state(gst::State::Null);
    }
}
