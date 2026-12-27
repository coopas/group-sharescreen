//! O que envio e recepção têm em comum: abrir o caminho até a pessoa e saber se ele está de pé.

use crate::{
    encoder::{acertar_relogio, mostrar_erros},
    proto::{Candidato, Midia, Papel, Tipo},
    sessao::Sessao,
};
use anyhow::Result;
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_sdp as gst_sdp;
use gstreamer_webrtc as gst_webrtc;
use std::{net::IpAddr, sync::Mutex};
use tokio::sync::watch;

#[derive(Clone, Default)]
pub struct Ice {
    pub stun: Option<String>,
    pub turn: Vec<String>,
    /// Só aceita caminho pelo TURN. Serve para provar que ele funciona.
    pub so_turn: bool,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Estado {
    Conectando,
    Ligado,
    Falhou,
}

#[derive(Default)]
struct Remoto {
    descrito: bool,
    /// Candidatos que chegaram antes da resposta.
    guardados: Vec<(u32, String)>,
}

pub struct Conexao {
    pub pipeline: gst::Pipeline,
    pub webrtc: gst::Element,
    remoto: Mutex<Remoto>,
    estado: watch::Receiver<Estado>,
}

impl Conexao {
    /// Monta sem ligar: quem chama ainda acrescenta o que vai passar por ela.
    pub fn nova(canal: &str, para: &str, papel: Papel, s: &Sessao, ice: &Ice) -> Result<Self> {
        gst::init()?;
        let pipeline = gst::Pipeline::new();
        acertar_relogio(&pipeline);
        mostrar_erros(&pipeline, "conexão");
        let webrtc = gst::ElementFactory::make("webrtcbin")
            .property_from_str("bundle-policy", "max-bundle")
            .build()?;
        // De fábrica ele pede ao roteador da pessoa para abrir portas (UPnP).
        let agente = webrtc
            .property::<gst::glib::Object>("ice-agent")
            .property::<gst::glib::Object>("agent");
        agente.set_property("upnp", false);
        if let Some(stun) = &ice.stun {
            webrtc.set_property("stun-server", stun);
        }
        for t in &ice.turn {
            webrtc.emit_by_name::<bool>("add-turn-server", &[t]);
        }
        if ice.so_turn {
            webrtc.set_property_from_str("ice-transport-policy", "relay");
        }
        pipeline.add(&webrtc)?;

        let (muda, estado) = watch::channel(Estado::Conectando);
        webrtc.connect_notify(Some("connection-state"), move |w, _| {
            use gst_webrtc::WebRTCPeerConnectionState as E;
            let novo = match w.property::<E>("connection-state") {
                E::Connected => Estado::Ligado,
                E::Failed | E::Closed => Estado::Falhou,
                _ => return,
            };
            let _ = muda.send(novo);
        });
        let (canal, para, s) = (canal.to_owned(), para.to_owned(), s.clone());
        webrtc.connect("on-ice-candidate", false, move |v| {
            let (linha, candidate) = (v[1].get::<u32>().ok()?, v[2].get::<String>().ok()?);
            if !candidate.is_empty() {
                let c = Candidato {
                    candidate,
                    sdp_mid: None,
                    sdp_m_line_index: linha,
                };
                s.enviar(
                    &para,
                    Midia {
                        candidate: Some(c),
                        ..Midia::nova(&canal, papel, Tipo::Ice)
                    },
                );
            }
            None
        });
        Ok(Self {
            pipeline,
            webrtc,
            remoto: Default::default(),
            estado,
        })
    }

    pub fn ligar(&self) -> Result<()> {
        self.pipeline.set_state(gst::State::Playing)?;
        Ok(())
    }

    /// Aplica a oferta ou a resposta da pessoa e solta os candidatos que chegaram antes dela.
    pub fn remota(&self, tipo: gst_webrtc::WebRTCSDPType, sdp: &str, pronta: Option<gst::Promise>) {
        let Ok(sdp) = gst_sdp::SDPMessage::parse_buffer(sdp.as_bytes()) else {
            return;
        };
        let d = gst_webrtc::WebRTCSessionDescription::new(tipo, sdp);
        let mut r = self.remoto.lock().unwrap();
        self.webrtc
            .emit_by_name::<()>("set-remote-description", &[&d, &pronta]);
        r.descrito = true;
        for (linha, c) in r.guardados.drain(..) {
            self.aplicar(linha, &c);
        }
    }

    pub fn candidato(&self, c: Candidato) {
        let mut r = self.remoto.lock().unwrap();
        if c.candidate.is_empty() {
        } else if r.descrito {
            self.aplicar(c.sdp_m_line_index, &c.candidate);
        } else {
            r.guardados.push((c.sdp_m_line_index, c.candidate));
        }
    }

    fn aplicar(&self, linha: u32, c: &str) {
        self.webrtc
            .emit_by_name::<()>("add-ice-candidate", &[&linha, &c]);
    }

    pub fn estado(&self) -> Estado {
        *self.estado.borrow()
    }

    pub fn avisos(&self) -> watch::Receiver<Estado> {
        self.estado.clone()
    }

    /// O endereço deste computador que a conexão usa agora.
    pub fn endereco(&self) -> Option<IpAddr> {
        let c = self.daqui()?;
        // Fora da rede local, o endereço do candidato é o público; o daqui vem como relacionado.
        let daqui = if c.0 == "host" { c.1 } else { c.2 };
        daqui?.parse().ok()
    }

    /// Se a nossa ponta passa por TURN.
    pub fn por_turn(&self) -> bool {
        self.daqui().is_some_and(|c| c.0 == "relay")
    }

    /// Tipo, endereço e endereço relacionado do candidato em uso.
    fn daqui(&self) -> Option<(String, Option<String>, Option<String>)> {
        let t = self
            .webrtc
            .pads()
            .into_iter()
            .next()?
            .property::<Option<gst_webrtc::WebRTCRTPTransceiver>>("transceiver")?;
        let par = t
            .sender()?
            .transport()?
            .transport()?
            .selected_candidate_pair()?;
        let c = par.local()?.stats()?;
        Some((
            c.type_()?.to_owned(),
            c.ipaddr().map(Into::into),
            c.related_address().map(Into::into),
        ))
    }
}

impl Drop for Conexao {
    fn drop(&mut self) {
        // Fechar o webrtcbin espera a rede; não pode segurar quem chamou.
        let p = self.pipeline.clone();
        std::thread::spawn(move || {
            let _ = p.set_state(gst::State::Null);
        });
    }
}
