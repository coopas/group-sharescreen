//! Escolhe quem codifica e quem decodifica neste computador. Estar instalado não basta: cada
//! candidato codifica alguns quadros antes de ser aceito, porque um driver quebrado também se registra.

use crate::{Trancar, niveis::Nivel};
use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

/// Onde a imagem fica entre a captura e o codificador.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memoria {
    /// Na placa, pela VA-API.
    Va,
    /// Na placa, pelo Direct3D 11. Desce para a memória comum logo antes de codificar, porque em
    /// notebook a placa que mostra a tela nem sempre é a que codifica.
    D3d11,
    Comum,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placa {
    /// Para mostrar à pessoa.
    pub nome: &'static str,
    pub codificador: &'static str,
    pub memoria: Memoria,
    /// Codifica no processador: só aguenta 720p30.
    pub lenta: bool,
}

const fn p(nome: &'static str, codificador: &'static str, memoria: Memoria) -> Placa {
    Placa {
        nome,
        codificador,
        memoria,
        lenta: false,
    }
}

const CANDIDATAS: &[Placa] = &[
    #[cfg(target_os = "linux")]
    p("VA-API", "vah264enc", Memoria::Va),
    #[cfg(target_os = "linux")]
    p("VA-API", "vah264lpenc", Memoria::Va),
    #[cfg(windows)]
    p("NVIDIA NVENC", "nvh264enc", Memoria::D3d11),
    #[cfg(windows)]
    p("AMD AMF", "amfh264enc", Memoria::D3d11),
    #[cfg(windows)]
    p("Intel Quick Sync", "qsvh264enc", Memoria::D3d11),
    #[cfg(windows)]
    p("Media Foundation", "mfh264enc", Memoria::D3d11),
    #[cfg(target_os = "linux")]
    p("NVIDIA NVENC", "nvh264enc", Memoria::Comum),
    Placa {
        lenta: true,
        ..p("Processador", "openh264enc", Memoria::Comum)
    },
];

/// Cada codificador chama as mesmas coisas de outro jeito. O que ele não tem é ignorado.
const AJUSTES: &[(&str, &[(&str, &str)])] = &[
    // Nesta placa (RX 7600) o esforço 1 usa 27% menos do motor de vídeo, com a mesma imagem.
    (
        "va",
        &[
            ("target-usage", "1"),
            ("rate-control", "cbr"),
            ("b-frames", "0"),
            ("key-int-max", "600"),
        ],
    ),
    (
        "nv",
        &[
            ("preset", "p3"),
            ("tune", "ultra-low-latency"),
            ("rc-mode", "cbr"),
            ("zerolatency", "true"),
            ("bframes", "0"),
            ("gop-size", "600"),
        ],
    ),
    (
        "amf",
        &[
            ("usage", "ultra-low-latency"),
            ("rate-control", "cbr"),
            ("gop-size", "600"),
        ],
    ),
    (
        "qsv",
        &[
            ("low-latency", "true"),
            ("rate-control", "cbr"),
            ("b-frames", "0"),
            ("gop-size", "600"),
        ],
    ),
    (
        "mf",
        &[
            ("low-latency", "true"),
            ("rc-mode", "cbr"),
            ("bframes", "0"),
            ("gop-size", "600"),
        ],
    ),
    (
        "openh264",
        &[
            ("rate-control", "bitrate"),
            ("complexity", "low"),
            ("gop-size", "600"),
            ("multi-thread", "0"),
        ],
    ),
];

impl Memoria {
    /// Leva a imagem que veio da fonte para esta memória e muda o tamanho dela.
    pub fn converter(self) -> &'static str {
        match self {
            Memoria::Va => "vapostproc",
            Memoria::D3d11 => "d3d11upload ! d3d11convert",
            Memoria::Comum => "videoconvertscale",
        }
    }

    /// Como o `caps` diz que a imagem está aqui.
    pub fn recurso(self) -> Option<&'static str> {
        match self {
            Memoria::Va => Some("memory:VAMemory"),
            Memoria::D3d11 => Some("memory:D3D11Memory"),
            Memoria::Comum => None,
        }
    }

    pub fn caps(self) -> String {
        self.recurso()
            .map_or("video/x-raw".into(), |r| format!("video/x-raw({r})"))
    }

    /// `processador` codifica em outro formato: ali quem escolhe é a negociação.
    pub fn formato(self) -> &'static str {
        if self == Memoria::Comum {
            ""
        } else {
            ",format=NV12"
        }
    }

    /// O que falta entre esta memória e o codificador.
    pub fn descer(self) -> &'static str {
        if self == Memoria::D3d11 {
            "! d3d11download "
        } else {
            ""
        }
    }
}

impl Placa {
    pub fn ajustar(&self, enc: &gst::Element) {
        for (familia, ajustes) in AJUSTES
            .iter()
            .filter(|(f, _)| self.codificador.starts_with(f))
        {
            debug_assert!(!familia.is_empty());
            for (nome, valor) in ajustes
                .iter()
                .filter(|(n, _)| enc.find_property(n).is_some())
            {
                enc.set_property_from_str(nome, valor);
            }
        }
    }

    pub fn bits(&self, enc: &gst::Element, kbps: u32) {
        let vezes = if self.codificador == "openh264enc" {
            1000
        } else {
            1
        };
        enc.set_property_from_str("bitrate", &(kbps * vezes).to_string());
    }

    /// O maior nível que este computador consegue mostrar.
    pub fn limitar(&self, n: Nivel) -> Nivel {
        if self.lenta && (n.altura > 720 || n.fps > 30) {
            return crate::niveis::por_nome("720p30").expect("nível da tabela");
        }
        n
    }

    fn funciona(&self) -> Result<()> {
        gst::ElementFactory::find(self.codificador).context("não há")?;
        let m = self.memoria;
        let p = gst::parse::launch(&format!(
            "videotestsrc num-buffers=10 ! video/x-raw,format=NV12,width=640,height=360,framerate=30/1 ! {} \
             ! {}{},width=320,height=240 {}! {} name=enc ! h264parse ! fakesink",
            m.converter(),
            m.caps(),
            m.formato(),
            m.descer(),
            self.codificador
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        self.ajustar(&p.by_name("enc").context("codificador")?);
        p.set_state(gst::State::Playing)?;
        let fim = p.bus().context("bus")?.timed_pop_filtered(
            gst::ClockTime::from_seconds(5),
            &[gst::MessageType::Eos, gst::MessageType::Error],
        );
        let _ = p.set_state(gst::State::Null);
        match fim.as_ref().map(|m| m.view()) {
            Some(gst::MessageView::Eos(_)) => Ok(()),
            Some(gst::MessageView::Error(e)) => Err(e.error().into()),
            _ => anyhow::bail!("não respondeu"),
        }
    }
}

/// Programa que prova os codificadores no lugar deste. Vazio prova aqui mesmo.
static PROVADOR: OnceLock<PathBuf> = OnceLock::new();
/// O escolhido, e para qual pedido.
static ESCOLHIDA: Mutex<Option<(Option<String>, Option<&'static Placa>)>> = Mutex::new(None);
static PEDIDA: Mutex<Option<String>> = Mutex::new(None);
const PROVAR: &str = "--provar-codificador";

/// Um driver quebrado pode fechar o programa que o testa. Com isto, quem fecha é um filho, não o app.
pub fn provar_fora(exe: PathBuf) {
    let _ = PROVADOR.set(exe);
}

/// Se este processo é o filho da prova, prova e devolve o código de saída. Chame no começo do programa.
pub fn sou_a_prova(mut args: impl Iterator<Item = String>) -> Option<u8> {
    if args.next()? != PROVAR {
        return None;
    }
    let nome = args.next()?;
    let r = gst::init().map_err(Into::into).and_then(|()| {
        CANDIDATAS.iter().find(|p| p.codificador == nome).context("não conheço")?.funciona()
    });
    if let Err(e) = &r {
        let _ = std::io::Write::write_all(&mut std::io::stderr(), format!("{e:#}").as_bytes());
    }
    Some(r.is_err().into())
}

fn provar(p: &Placa) -> Result<()> {
    gst::ElementFactory::find(p.codificador).context("não há")?;
    let Some(exe) = PROVADOR.get() else { return p.funciona() };
    let mut f = Command::new(exe)
        .args([PROVAR, p.codificador])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let ate = Instant::now() + Duration::from_secs(15);
    let fim = loop {
        match f.try_wait()? {
            Some(s) => break s,
            None if Instant::now() > ate => {
                let _ = f.kill();
                let _ = f.wait();
                anyhow::bail!("não respondeu");
            }
            None => std::thread::sleep(Duration::from_millis(15)),
        }
    };
    let mut dito = String::new();
    if let Some(mut e) = f.stderr.take() {
        let _ = std::io::Read::read_to_string(&mut e, &mut dito);
    }
    match fim.code() {
        Some(0) => Ok(()),
        Some(1) => anyhow::bail!("{}", dito.lines().last().unwrap_or("não funciona")),
        c => anyhow::bail!("fechou o programa que o testava ({c:x?})"),
    }
}

/// O codificador que a pessoa quer. Vazio deixa o app escolher.
pub fn preferir(codificador: Option<String>) {
    *PEDIDA.trancar() = codificador;
}

/// Os que podem ser escolhidos aqui: nome para mostrar e nome do codificador.
pub fn opcoes() -> Vec<(&'static str, &'static str)> {
    if gst::init().is_err() {
        return vec![];
    }
    let mut o: Vec<(&str, &str)> = vec![];
    for p in CANDIDATAS {
        if o.iter().all(|(n, _)| *n != p.nome) && gst::ElementFactory::find(p.codificador).is_some() {
            o.push((p.nome, p.codificador));
        }
    }
    o
}

/// `GOLIVE_CODIFICADOR=openh264enc` força um deles, para testar o caminho de quem não tem placa.
pub fn placa() -> Result<&'static Placa> {
    let forcada = std::env::var("GOLIVE_CODIFICADOR").ok();
    let pedida = forcada.clone().or_else(|| PEDIDA.trancar().clone());
    let mut e = ESCOLHIDA.trancar();
    if e.as_ref().is_none_or(|(p, _)| *p != pedida) {
        gst::init()?;
        let serve = |p: &&Placa| match provar(p) {
            Ok(()) => true,
            Err(e) => {
                crate::anota!("codificador {}: {e:#}", p.codificador);
                false
            }
        };
        let quer = |p: &&Placa| pedida.as_deref() == Some(p.codificador);
        let mut achada = CANDIDATAS.iter().filter(quer).find(serve);
        // Escolhido que parou de funcionar não impede ninguém de mostrar a tela.
        if achada.is_none() && forcada.is_none() {
            achada = CANDIDATAS.iter().filter(|p| !quer(p)).find(serve);
        }
        if let Some(p) = achada {
            crate::anota!("codifica com {}", p.codificador);
        }
        *e = Some((pedida, achada));
    }
    e.as_ref().and_then(|(_, p)| *p).context("nenhum codificador de vídeo H.264 funciona neste computador")
}

/// Quem decodifica, e como a imagem dele chega à memória comum no tamanho pedido.
#[derive(Debug, Clone, Copy)]
pub struct Leitura {
    pub decodificador: &'static str,
    /// Termina em um `capsfilter name=tamanho`.
    pub converter: &'static str,
    pub recurso: Option<&'static str>,
    pub descer: &'static str,
}

const LEITURAS: &[Leitura] = &[
    #[cfg(target_os = "linux")]
    Leitura {
        decodificador: "vah264dec",
        converter: "vapostproc",
        recurso: None,
        descer: "",
    },
    #[cfg(windows)]
    Leitura {
        decodificador: "d3d11h264dec",
        converter: "d3d11convert",
        recurso: Some("memory:D3D11Memory"),
        descer: "! d3d11download ",
    },
    Leitura {
        decodificador: "avdec_h264",
        converter: "videoconvertscale",
        recurso: None,
        descer: "",
    },
    Leitura {
        decodificador: "openh264dec",
        converter: "videoconvertscale",
        recurso: None,
        descer: "",
    },
];

/// O do processador, para quando o da placa quebra.
pub fn leitura_reserva() -> &'static Leitura {
    let da_placa = |l: &&Leitura| l.recurso.is_some() || l.decodificador.starts_with("va");
    LEITURAS
        .iter()
        .filter(|l| !da_placa(l))
        .find(|l| gst::ElementFactory::find(l.decodificador).is_some())
        .unwrap_or(&LEITURAS[LEITURAS.len() - 1])
}

pub fn leitura() -> &'static Leitura {
    let pedida = std::env::var("GOLIVE_DECODIFICADOR").ok();
    let mut ha = LEITURAS
        .iter()
        .filter(|l| pedida.as_deref().is_none_or(|q| q == l.decodificador));
    ha.find(|l| gst::ElementFactory::find(l.decodificador).is_some())
        .unwrap_or(&LEITURAS[LEITURAS.len() - 1])
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::niveis::por_nome;

    #[test]
    fn processador_so_vai_ate_720p30() {
        let lenta = CANDIDATAS.last().unwrap();
        assert!(lenta.lenta);
        assert_eq!(lenta.limitar(por_nome("1080p60").unwrap()).nome(), "720p30");
        assert_eq!(lenta.limitar(por_nome("720p60").unwrap()).nome(), "720p30");
        assert_eq!(lenta.limitar(por_nome("576p30").unwrap()).nome(), "576p30");
        assert_eq!(
            CANDIDATAS[0].limitar(por_nome("1080p60").unwrap()).nome(),
            "1080p60"
        );
    }

    #[test]
    fn o_processador_sempre_serve() {
        gst::init().unwrap();
        CANDIDATAS.last().unwrap().funciona().unwrap();
    }

    #[test]
    fn a_prova_acontece_so_quando_pedida() {
        let com = |a: &[&str]| sou_a_prova(a.iter().map(|s| s.to_string()));
        assert_eq!(com(&[]), None);
        assert_eq!(com(&["uma-sala"]), None);
        assert_eq!(com(&[PROVAR, "openh264enc"]), Some(0));
        assert_eq!(com(&[PROVAR, "nao-existe"]), Some(1));
    }

    #[test]
    fn toda_familia_tem_ajuste() {
        for c in CANDIDATAS {
            assert!(
                AJUSTES.iter().any(|(f, _)| c.codificador.starts_with(f)),
                "{}",
                c.codificador
            );
        }
    }
}
