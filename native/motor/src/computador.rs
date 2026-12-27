//! O som que os outros programas tocam, sem o que este aqui toca: quem está na chamada não pode se
//! ouvir de volta.

#[cfg(target_os = "linux")]
pub use linux::{Ouvinte, fonte};
#[cfg(windows)]
pub use windows::{Ouvinte, fonte};

#[cfg(target_os = "linux")]
mod linux {
    use crate::{
        encoder::{acertar_relogio, agora},
        saida::Entrada,
    };
    use anyhow::{Context, Result};
    use gst::prelude::*;
    use gstreamer as gst;
    use std::{
        collections::BTreeMap,
        io::BufReader,
        process::{Child, Command, Stdio},
        sync::{Arc, Mutex},
    };

    /// Uma mesa em que cada programa que toca entra e sai. O silêncio de fundo mantém tudo andando.
    pub fn fonte() -> String {
        "audiotestsrc is-live=true wave=silence samplesperbuffer=480 ! audio/x-raw,format=S16LE,rate=48000,channels=2 ! programas. \
         audiomixer name=programas latency=80000000 ! audio/x-raw,format=S16LE,rate=48000,channels=2"
            .into()
    }

    /// Acompanha quem começa e para de tocar, até ser solto.
    pub struct Ouvinte(Child);

    impl Ouvinte {
        pub fn novo(p: &gst::Pipeline) -> Result<Self> {
            let mut filho = Command::new("pw-dump")
                .args(["--monitor", "--no-colors"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .context("o som do computador precisa do PipeWire (pw-dump não abriu)")?;
            let lido = BufReader::new(filho.stdout.take().context("pw-dump")?);
            let p = p.downgrade();
            std::thread::spawn(move || {
                let mut tocando: BTreeMap<u64, Programa> = BTreeMap::new();
                for lista in serde_json::Deserializer::from_reader(lido)
                    .into_iter::<Vec<serde_json::Value>>()
                {
                    let (Ok(lista), Some(p)) = (lista, p.upgrade()) else {
                        break;
                    };
                    for o in lista {
                        match mudanca(&o, std::process::id()) {
                            Some(Mudanca::Toca { no, serie }) if !tocando.contains_key(&no) => {
                                match Programa::novo(&p, serie) {
                                    Ok(g) => drop(tocando.insert(no, g)),
                                    Err(e) => eprintln!("som do computador: {e:#}"),
                                }
                            }
                            Some(Mudanca::Parou(no)) => drop(tocando.remove(&no)),
                            _ => {}
                        }
                    }
                }
            });
            Ok(Self(filho))
        }
    }

    impl Drop for Ouvinte {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[derive(Debug, PartialEq)]
    pub(super) enum Mudanca {
        Toca { no: u64, serie: u64 },
        Parou(u64),
    }

    pub(super) fn mudanca(o: &serde_json::Value, eu: u32) -> Option<Mudanca> {
        let no = o["id"].as_u64()?;
        if o["info"].is_null() {
            return Some(Mudanca::Parou(no));
        }
        let p = &o["info"]["props"];
        let numero = |v: &serde_json::Value| v.as_u64().or_else(|| v.as_str()?.parse().ok());
        if p["media.class"] != "Stream/Output/Audio"
            || numero(&p["application.process.id"]) == Some(eu as u64)
        {
            return None;
        }
        // Programa aberto e calado prenderia a captura esperando som.
        if o["info"]["state"] != "running" {
            return Some(Mudanca::Parou(no));
        }
        Some(Mudanca::Toca {
            no,
            serie: numero(&p["object.serial"])?,
        })
    }

    /// Põe os pedaços de som em fila, um colado no outro. Pela hora em que chegam, que oscila, a mesa
    /// cortaria um pouco de cada.
    #[derive(Default)]
    struct Fila {
        proximo: Option<u64>,
    }

    /// Quanto o som pode se afastar da hora de chegada antes de recomeçar a fila.
    const DESVIO: u64 = 60_000_000;

    impl Fila {
        fn hora(&mut self, chegou: u64, dura: u64) -> u64 {
            let certo = self
                .proximo
                .filter(|p| p.abs_diff(chegou) < DESVIO)
                .unwrap_or(chegou);
            self.proximo = Some(certo + dura);
            certo
        }
    }

    /// A captura de um programa, em um pipeline só dela: se falhar, os outros nem percebem.
    struct Programa {
        captura: gst::Pipeline,
        /// Fecha depois da captura, que ainda pode estar entregando som.
        _entrada: Arc<Entrada>,
    }

    impl Programa {
        fn novo(mesa: &gst::Pipeline, serie: u64) -> Result<Self> {
            let entrada = Arc::new(Entrada::nova(mesa, "programas", 2)?);
            let captura = gst::parse::launch(&format!(
                "pipewiresrc target-object={serie} do-timestamp=true stream-properties=p,node.dont-reconnect=true \
                 ! queue max-size-time=200000000 leaky=downstream ! audioconvert ! audioresample \
                 ! audio/x-raw,format=S16LE,rate=48000,channels=2,layout=interleaved ! fakesink name=fim sync=false"
            ))?
            .downcast::<gst::Pipeline>()
            .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
            acertar_relogio(&captura);
            let fim = captura
                .by_name("fim")
                .and_then(|f| f.static_pad("sink"))
                .context("fim")?;
            let (e, fila) = (Arc::downgrade(&entrada), Mutex::new(Fila::default()));
            fim.add_probe(gst::PadProbeType::BUFFER, move |_, i| {
                if let Some((b, e)) = i.buffer().zip(e.upgrade()) {
                    let mut b = b.to_owned();
                    let (chegou, dura) = (
                        agora().nseconds(),
                        b.size() as u64 / 4 * 1_000_000_000 / 48_000,
                    );
                    let quando = fila.lock().unwrap().hora(chegou, dura);
                    let m = b.make_mut();
                    m.set_pts(gst::ClockTime::from_nseconds(quando));
                    m.set_duration(gst::ClockTime::from_nseconds(dura));
                    m.unset_flags(gst::BufferFlags::DISCONT);
                    e.tocar(b);
                }
                gst::PadProbeReturn::Ok
            });
            let c = captura.clone();
            // Ligar espera o PipeWire responder; quem acompanha a lista não pode parar por isso.
            std::thread::spawn(move || {
                let _ = c.set_state(gst::State::Playing);
            });
            Ok(Self {
                captura,
                _entrada: entrada,
            })
        }
    }

    impl Drop for Programa {
        fn drop(&mut self) {
            let c = self.captura.clone();
            std::thread::spawn(move || {
                let _ = c.set_state(gst::State::Null);
            });
        }
    }

    #[cfg(test)]
    mod testes {
        use super::*;
        use serde_json::json;

        #[test]
        fn som_em_fila_sem_buraco() {
            let mut f = Fila::default();
            assert_eq!(f.hora(1_000, 20), 1_000);
            assert_eq!(
                f.hora(1_035, 20),
                1_020,
                "chegou tarde, mas continua colado"
            );
            assert_eq!(f.hora(1_030, 20), 1_040);
            let depois = 1_060 + 2 * DESVIO;
            assert_eq!(f.hora(depois, 20), depois, "ficou calado: recomeça");
        }

        #[test]
        fn so_quem_toca_e_nao_somos_nos() {
            let o = |classe: &str, pid| json!({"id":7,"info":{"state":"running","props":{"media.class":classe,"object.serial":99,"application.process.id":pid}}});
            assert_eq!(
                mudanca(&o("Stream/Output/Audio", 1), 5),
                Some(Mudanca::Toca { no: 7, serie: 99 })
            );
            assert_eq!(
                mudanca(&o("Stream/Output/Audio", 5), 5),
                None,
                "a própria chamada"
            );
            assert_eq!(
                mudanca(&o("Stream/Input/Audio", 1), 5),
                None,
                "quem grava não toca"
            );
            let mut calado = o("Stream/Output/Audio", 1);
            calado["info"]["state"] = json!("idle");
            assert_eq!(mudanca(&calado, 5), Some(Mudanca::Parou(7)));
            assert_eq!(
                mudanca(&json!({"id":7,"info":null}), 5),
                Some(Mudanca::Parou(7))
            );
        }
    }
}

#[cfg(windows)]
mod windows {
    use anyhow::Result;
    use gstreamer as gst;

    /// O próprio Windows deixa de fora este processo e os filhos dele.
    pub fn fonte() -> String {
        format!(
            "wasapi2src loopback=true loopback-mode=exclude-process-tree loopback-target-pid={} low-latency=true do-timestamp=true",
            std::process::id()
        )
    }

    pub struct Ouvinte;

    impl Ouvinte {
        pub fn novo(_: &gst::Pipeline) -> Result<Self> {
            Ok(Self)
        }
    }
}
