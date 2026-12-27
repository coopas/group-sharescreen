//! A mesa de som: tudo que a sala fala passa por aqui antes da caixa de som. É o que ela mostra ao
//! cancelador de eco do microfone como "isto fomos nós que tocamos".

use crate::encoder::{acertar_relogio, mostrar_erros};
use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use std::sync::{Arc, Mutex};

/// Nome pelo qual o cancelador encontra a mesa.
pub(crate) const SONDA: &str = "saida-eco";
/// Folga para o que chega pela rede: a espera da recepção mais a decodificação.
const FOLGA: gst::ClockTime = gst::ClockTime::from_mseconds(100);

pub enum Destino {
    /// Faz tudo, menos tocar.
    Nenhum,
    /// A saída de som padrão do computador.
    Alto,
}

pub struct Saida {
    pipeline: gst::Pipeline,
    energia: Arc<Mutex<f64>>,
}

/// O lugar de uma voz na mesa. Soltar é sair.
pub struct Entrada {
    src: gst_app::AppSrc,
    bin: gst::Bin,
    pipeline: gst::Pipeline,
}

impl Saida {
    pub fn nova(d: Destino) -> Result<Self> {
        gst::init()?;
        let fim = match d {
            Destino::Nenhum => "fakesink sync=true",
            #[cfg(target_os = "linux")]
            Destino::Alto => "pulsesink buffer-time=40000 latency-time=10000",
            #[cfg(windows)]
            Destino::Alto => "audioresample ! wasapi2sink low-latency=true",
        };
        // O silêncio de fundo mantém a mesa andando quando ninguém fala.
        let pipeline = gst::parse::launch(&format!(
            "audiotestsrc is-live=true wave=silence samplesperbuffer=480 ! audio/x-raw,rate=48000,channels=2 ! mesa. \
             audiomixer name=mesa latency={} ! audio/x-raw,format=S16LE,rate=48000,channels=2,layout=interleaved \
             ! webrtcechoprobe name={SONDA} ! audioconvert ! {fim}",
            FOLGA.nseconds()
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        acertar_relogio(&pipeline);
        mostrar_erros(&pipeline, "saída de som");
        let energia = Arc::new(Mutex::new(0.0));
        let soma = energia.clone();
        let sonda = pipeline
            .by_name(SONDA)
            .and_then(|e| e.static_pad("sink"))
            .context("sonda")?;
        ajustar_sonda(&pipeline.by_name(SONDA).context("sonda")?)?;
        sonda.add_probe(gst::PadProbeType::BUFFER, move |_, i| {
            if let Some(m) = i.buffer().and_then(|b| b.map_readable().ok()) {
                *soma.lock().unwrap() += energia_de(&m);
            }
            gst::PadProbeReturn::Ok
        });
        pipeline.set_state(gst::State::Playing)?;
        Ok(Self { pipeline, energia })
    }

    pub fn entrada(&self, canais: u32) -> Result<Entrada> {
        Entrada::nova(&self.pipeline, "mesa", canais)
    }

    /// Quanto depois do horário marcado o som sai da caixa.
    pub fn latencia(&self) -> gst::ClockTime {
        let mut q = gst::query::Latency::new();
        if self.pipeline.query(&mut q) {
            q.result().1
        } else {
            gst::ClockTime::ZERO
        }
    }

    /// Soma da energia de tudo que passou.
    pub fn energia(&self) -> f64 {
        *self.energia.lock().unwrap()
    }
}

/// A sonda entrega ao cancelador o que vai tocar daqui a D ms, sendo D a espera da mesa. Esse som a
/// mesa ainda não soltou, e o cancelador recebia silêncio. Somar D à latência que ela ouve faz com
/// que entregue o que está saindo da caixa agora.
fn ajustar_sonda(sonda: &gst::Element) -> Result<()> {
    let entra = sonda.static_pad("sink").context("sonda")?;
    sonda.static_pad("src").context("sonda")?.add_probe(
        gst::PadProbeType::EVENT_UPSTREAM,
        move |_, i| {
            if let Some(gst::PadProbeData::Event(e)) = &mut i.data
                && let gst::EventView::Latency(l) = e.view()
            {
                let mut q = gst::query::Latency::new();
                let antes = if entra.peer_query(&mut q) {
                    q.result().1
                } else {
                    gst::ClockTime::ZERO
                };
                *e = gst::event::Latency::new(l.latency() + antes);
            }
            gst::PadProbeReturn::Ok
        },
    );
    Ok(())
}

/// Soma dos quadrados das amostras de 16 bits.
pub(crate) fn energia_de(som: &[u8]) -> f64 {
    som.as_chunks()
        .0
        .iter()
        .map(|a| (i16::from_le_bytes(*a) as f64 / 32768.0).powi(2))
        .sum()
}

impl Entrada {
    /// Um lugar na mesa `nome` deste pipeline.
    pub(crate) fn nova(pipeline: &gst::Pipeline, nome: &str, canais: u32) -> Result<Self> {
        let bin = gst::parse::bin_from_description(
            &format!(
                "appsrc name=voz is-live=true format=time max-bytes=0 \
                 caps=audio/x-raw,format=S16LE,rate=48000,channels={canais},layout=interleaved ! queue ! audioconvert"
            ),
            true,
        )?;
        let src = bin
            .by_name("voz")
            .and_then(|e| e.downcast().ok())
            .context("entrada")?;
        pipeline.add(&bin)?;
        let lugar = pipeline
            .by_name(nome)
            .and_then(|m| m.request_pad_simple("sink_%u"))
            .context("mesa cheia")?;
        bin.static_pad("src").context("entrada")?.link(&lugar)?;
        bin.sync_state_with_parent()?;
        Ok(Self {
            src,
            bin,
            pipeline: pipeline.clone(),
        })
    }

    /// Som de 16 bits, 48 kHz, com o horário no relógio comum.
    pub fn tocar(&self, som: gst::Buffer) {
        let _ = self.src.push_buffer(som);
    }
}

impl Drop for Entrada {
    fn drop(&mut self) {
        let saida = self.bin.static_pad("src");
        self.bin.set_locked_state(true);
        let _ = self.bin.set_state(gst::State::Null);
        if let Some(lugar) = saida.and_then(|s| s.peer())
            && let Some(mesa) = lugar.parent_element()
        {
            mesa.release_request_pad(&lugar);
        }
        let _ = self.pipeline.remove(&self.bin);
    }
}

impl Drop for Saida {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

/// Toca um som curto (S16LE, um canal, 48 kHz) e espera ele acabar.
pub fn tocar_uma_vez(som: Vec<u8>, dura: std::time::Duration) -> Result<()> {
    gst::init()?;
    let fim = if cfg!(windows) { "wasapi2sink" } else { "pulsesink" };
    let p = gst::parse::launch(&format!(
        "appsrc name=a format=time caps=audio/x-raw,format=S16LE,rate=48000,channels=1,layout=interleaved \
         ! audioconvert ! audioresample ! {fim}"
    ))?
    .downcast::<gst::Pipeline>()
    .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
    let a = p.by_name("a").and_then(|a| a.downcast::<gst_app::AppSrc>().ok()).context("entrada")?;
    a.push_buffer(gst::Buffer::from_slice(som))?;
    a.end_of_stream()?;
    p.set_state(gst::State::Playing)?;
    if let Some(bus) = p.bus() {
        let tempo = gst::ClockTime::from_mseconds(dura.as_millis() as u64 + 1000);
        bus.timed_pop_filtered(tempo, &[gst::MessageType::Eos, gst::MessageType::Error]);
    }
    p.set_state(gst::State::Null)?;
    Ok(())
}
