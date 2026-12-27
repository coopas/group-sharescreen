//! O vídeo da pausa de anúncio. Toca com som, do começo ao fim, sem controle de avançar.

use crate::receptor::{Imagem, copiar};
use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use std::time::Duration;

/// O que mais uma pausa custa, seja qual for o tamanho do vídeo (MAX_GATE_SECONDS no site).
pub const ESPERA: Duration = Duration::from_secs(30);

pub struct Anuncio(gst::Element);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Situacao {
    Tocando { visto: Duration },
    Acabou,
    Falhou,
}

impl Anuncio {
    /// `mudo` é só para teste: no app o anúncio tem som, como no site.
    pub fn tocar(
        url: &str,
        mudo: bool,
        desenhar: impl Fn(Imagem) + Send + Sync + 'static,
    ) -> Result<Self> {
        gst::init()?;
        let p = gst::ElementFactory::make("playbin3")
            .property("uri", url)
            .build()?;
        let video = gst::parse::bin_from_description(
            "videoconvertscale ! video/x-raw,format=BGRA,width=[16,960],height=[16,960],pixel-aspect-ratio=1/1 ! fakesink name=fim sync=true",
            true,
        )?;
        let fim = video
            .by_name("fim")
            .and_then(|f| f.static_pad("sink"))
            .context("fim")?;
        fim.add_probe(gst::PadProbeType::BUFFER, move |pad, i| {
            if let Some(img) = i
                .buffer()
                .zip(pad.current_caps())
                .and_then(|(b, c)| copiar(b, &c))
            {
                desenhar(img);
            }
            gst::PadProbeReturn::Ok
        });
        p.set_property("video-sink", &video);
        if mudo {
            p.set_property(
                "audio-sink",
                gst::ElementFactory::make("fakesink")
                    .property("sync", true)
                    .build()?,
            );
        }
        p.set_state(gst::State::Playing)?;
        Ok(Self(p))
    }

    pub fn situacao(&self) -> Situacao {
        let fim = self
            .0
            .bus()
            .and_then(|b| b.pop_filtered(&[gst::MessageType::Eos, gst::MessageType::Error]));
        match fim.as_ref().map(|m| m.view()) {
            Some(gst::MessageView::Eos(_)) => Situacao::Acabou,
            Some(gst::MessageView::Error(e)) => {
                crate::anota!("anúncio: {}", e.error());
                Situacao::Falhou
            }
            _ => Situacao::Tocando {
                visto: self
                    .0
                    .query_position::<gst::ClockTime>()
                    .map_or(Duration::ZERO, Into::into),
            },
        }
    }
}

impl Drop for Anuncio {
    fn drop(&mut self) {
        let _ = self.0.set_state(gst::State::Null);
    }
}
