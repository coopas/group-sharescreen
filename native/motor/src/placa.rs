//! Escolhe quem codifica e quem decodifica neste computador. Estar instalado não basta: cada
//! candidato codifica alguns quadros antes de ser aceito, porque um driver quebrado também se registra.

use crate::{Trancar, niveis::Nivel};
use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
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
            Memoria::D3d11 => "d3d11upload ! d3d11convert add-borders=false",
            Memoria::Comum => "videoconvertscale add-borders=false",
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
const PROVAR_LEITURA: &str = "--provar-decodificador";

/// Um driver quebrado pode fechar o programa que o testa. Com isto, quem fecha é um filho, não o app.
pub fn provar_fora(exe: PathBuf) {
    let _ = PROVADOR.set(exe);
}

/// Se este processo é o filho da prova, prova e devolve o código de saída. Chame no começo do programa.
pub fn sou_a_prova(mut args: impl Iterator<Item = String>) -> Option<u8> {
    let o_que = args.next()?;
    if o_que != PROVAR && o_que != PROVAR_LEITURA {
        return None;
    }
    let nome = args.next()?;
    let r = if o_que == PROVAR_LEITURA {
        let l = nome.parse::<usize>().ok().and_then(|i| LEITURAS.get(i)).context("não conheço");
        gst::init().map_err(Into::into).and_then(|()| l?.funciona())
    } else { gst::init().map_err(Into::into).and_then(|()| {
        CANDIDATAS.iter().find(|p| p.codificador == nome).context("não conheço")?.funciona()
    }) };
    if let Err(e) = &r {
        let _ = std::io::Write::write_all(&mut std::io::stderr(), format!("{e:#}").as_bytes());
    }
    Some(r.is_err().into())
}

fn provar(p: &Placa) -> Result<()> {
    gst::ElementFactory::find(p.codificador).context("não há")?;
    fora(PROVAR, p.codificador).unwrap_or_else(|| p.funciona())
}

/// Prova em outro programa. Vazio quando não há qual.
fn fora(o_que: &str, qual: &str) -> Option<Result<()>> {
    PROVADOR.get().map(|exe| esperar(exe, o_que, qual))
}

fn esperar(exe: &PathBuf, o_que: &str, qual: &str) -> Result<()> {
    // Uma de cada vez: com a placa ocupada, um codificador bom recusa os primeiros quadros e pareceria quebrado.
    static VEZ: Mutex<()> = Mutex::new(());
    let _so_eu = VEZ.trancar();
    let mut f = Command::new(exe)
        .args([o_que, qual])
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

/// Todos sem bordas. A transmissão pode dizer que o ponto da imagem não é quadrado, e já disse 1 por 65535: para respeitar
/// isso, o conversor espremia a imagem até sumir e pintava o resto de preto. O tamanho pedido já vem na proporção certa.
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
        converter: "d3d11convert add-borders=false",
        recurso: Some("memory:D3D11Memory"),
        descer: "! d3d11download ",
    },
    // O Direct3D 12 reduz por um programa nosso na placa, sem o redutor do driver: em AMD é a primeira tentativa.
    #[cfg(windows)]
    Leitura {
        decodificador: "d3d12h264dec",
        converter: "d3d12convert add-borders=false",
        recurso: Some("memory:D3D12Memory"),
        descer: "! d3d12download ",
    },
    // Em placa AMD: o redutor do driver (VideoProcessorBlt) derruba o app. A placa decodifica e o processador reduz.
    #[cfg(windows)]
    Leitura {
        decodificador: "d3d11h264dec",
        converter: "d3d11download ! videoconvertscale add-borders=false n-threads=2",
        recurso: None,
        descer: "",
    },
    #[cfg(windows)]
    Leitura {
        decodificador: "d3d12h264dec",
        converter: "d3d12download ! videoconvertscale add-borders=false n-threads=2",
        recurso: None,
        descer: "",
    },
    Leitura {
        decodificador: "openh264dec",
        converter: "videoconvertscale add-borders=false",
        recurso: None,
        descer: "",
    },
    // Por último: com o ponto de 1 por 65535, que ele não aceita, só o primeiro quadro sai certo e o resto vem cinza.
    Leitura {
        decodificador: "avdec_h264",
        converter: "videoconvertscale add-borders=false",
        recurso: None,
        descer: "",
    },
];

/// O driver de vídeo já derrubou o app: a placa não recebe mais nada.
static SEM_PLACA: AtomicBool = AtomicBool::new(false);

pub fn receber_sem_placa() {
    SEM_PLACA.store(true, Relaxed);
}

/// O relato de uma queda que aconteceu dentro do caminho da placa de vídeo.
pub fn foi_o_video(relato: &str) -> bool {
    // Em ordem: AMD, NVIDIA, Intel e o próprio Direct3D do GStreamer.
    const DRIVERS: [&str; 9] =
        ["amdxx64", "atidxx64", "amdxc64", "nvwgf2um", "nvd3dum", "igd10", "igd11", "igc64", "gstd3d11"];
    let r = relato.to_lowercase();
    // Só com o GStreamer na pilha: a janela também usa o driver, e receber pelo processador não a ajudaria.
    r.contains("queda") && r.contains("gst") && DRIVERS.iter().any(|d| r.contains(d))
}

const AMD: u32 = 0x1002;

/// O fabricante da placa que decodifica no Windows.
fn fabricante() -> u32 {
    static F: OnceLock<u32> = OnceLock::new();
    *F.get_or_init(|| {
        let e = gst::ElementFactory::make("d3d11h264dec").build().ok();
        e.filter(|e| e.find_property("vendor-id").is_some_and(|p| p.value_type() == u32::static_type()))
            .map_or(0, |e| e.property("vendor-id"))
    })
}

/// O redutor da placa só serve onde o driver o aguenta.
fn serve(l: &Leitura, fabricante: impl Fn() -> u32) -> bool {
    // Fora da AMD, o Direct3D 12 fica para quando o 11 falha.
    l.decodificador != "d3d11h264dec" || l.recurso.is_none() == (fabricante() == AMD)
}

/// O do processador, para quando o da placa quebra.
pub fn leitura_reserva() -> &'static Leitura {
    let da_placa = |l: &&Leitura| l.decodificador.starts_with("va") || l.decodificador.starts_with("d3d11");
    LEITURAS
        .iter()
        .filter(|l| !da_placa(l))
        .find(|l| gst::ElementFactory::find(l.decodificador).is_some())
        .unwrap_or(&LEITURAS[LEITURAS.len() - 1])
}

/// O primeiro que acerta as cores de um vídeo conhecido. Um driver pode entregar todos os quadros no tempo certo, sem
/// erro nenhum, e todos pretos: foi assim em uma RX 7800 XT.
pub fn leitura() -> &'static Leitura {
    static ESCOLHIDA: OnceLock<&'static Leitura> = OnceLock::new();
    if SEM_PLACA.load(Relaxed) {
        return leitura_reserva();
    }
    ESCOLHIDA.get_or_init(|| {
        if gst::init().is_err() {
            return leitura_reserva();
        }
        let pedida = std::env::var("GOLIVE_DECODIFICADOR").ok();
        let certa = LEITURAS.iter().enumerate().find(|(i, l)| {
            if pedida.as_deref().is_some_and(|q| q != l.decodificador)
                || gst::ElementFactory::find(l.decodificador).is_none()
                || !serve(l, fabricante)
            {
                return false;
            }
            let nome = format!("{} ! {}", l.decodificador, l.converter);
            match fora(PROVAR_LEITURA, &i.to_string()).unwrap_or_else(|| l.funciona()) {
                Ok(()) => {
                    crate::anota!("decodifica com {nome}");
                    true
                }
                Err(e) => {
                    crate::anota!("decodificador {nome}: {e:#}");
                    false
                }
            }
        });
        certa.map_or_else(leitura_reserva, |(_, l)| l)
    })
}

/// Barras de cor em 1080p, 720p e 576p, dez quadros de cada, como sai do codificador de uma placa. A do meio diz que o
/// ponto da imagem mede 1 por 65535, como uma transmissão de verdade já disse.
const BARRAS: &[u8] = include_bytes!("../provas/barras.h264");
const QUADROS: usize = 30;
/// Vermelho, verde e azul de cada barra, da esquerda para a direita.
const CORES: [[u8; 3]; 7] =
    [[245, 245, 245], [245, 245, 0], [0, 245, 245], [0, 245, 0], [245, 0, 245], [245, 0, 0], [0, 0, 245]];

/// As barras ocupam dois terços da altura. Olhar muitas linhas pega também a imagem torta.
fn conferir(i: &crate::receptor::Imagem) -> Result<()> {
    let (l, a) = (i.largura as usize, i.altura as usize);
    for linha in 0..40 {
        let y = a * (2 + linha * 3 / 2) / 100;
        for (b, cor) in CORES.iter().enumerate() {
            let p = (y * l + l * (2 * b + 1) / 14) * 4;
            let veio = i.bgra.get(p..p + 3).map(|p| [p[2], p[1], p[0]]).context("faltou imagem")?;
            // Folgado: sem dizerem qual é o padrão de cor, cada decodificador adivinha o seu.
            if veio.iter().zip(cor).any(|(v, c)| v.abs_diff(*c) > 90) {
                let preta = i.bgra.chunks_exact(4).all(|p| p[..3] == [0, 0, 0]);
                anyhow::bail!("{} em {l}x{a}, barra {b}, linha {y}: era {cor:?} e veio {veio:?}", if preta { "saiu preta" } else { "cor errada" });
            }
        }
    }
    Ok(())
}

impl Leitura {
    fn funciona(&self) -> Result<()> {
        use gstreamer_app as gst_app;
        let r = self.recurso.map(|r| format!("({r})")).unwrap_or_default();
        let caps = |l: u32, a: u32| format!("video/x-raw{r},format=BGRA,width={l},height={a},pixel-aspect-ratio=1/1");
        let p = gst::parse::launch(&format!(
            "appsrc name=entra format=time caps=video/x-h264,stream-format=byte-stream,framerate=30/1 ! h264parse ! {} \
             ! queue max-size-buffers=1 ! {} ! capsfilter name=tamanho caps={} {} ! appsink name=sai sync=false max-buffers=1",
            self.decodificador,
            self.converter,
            caps(1378, 774),
            self.descer
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        let pega = |n: &str| p.by_name(n).context("peça");
        let entra = pega("entra")?.downcast::<gst_app::AppSrc>().map_err(|_| anyhow::anyhow!("entrada"))?;
        let sai = pega("sai")?.downcast::<gst_app::AppSink>().map_err(|_| anyhow::anyhow!("saída"))?;
        let tamanho = pega("tamanho")?;
        p.set_state(gst::State::Playing)?;
        entra.push_buffer(gst::Buffer::from_slice(BARRAS))?;
        entra.end_of_stream()?;
        let mut quantos = 0;
        let r = loop {
            let Some(q) = sai.try_pull_sample(gst::ClockTime::from_seconds(5)) else {
                let erro = p.bus().and_then(|b| b.pop_filtered(&[gst::MessageType::Error]));
                break match erro.as_ref().map(|m| m.view()) {
                    Some(gst::MessageView::Error(e)) => Err(e.error().into()),
                    // O decodificador pode segurar os últimos na troca de tamanho.
                    _ if quantos + 3 >= QUADROS => Ok(()),
                    _ => Err(anyhow::anyhow!("só saíram {quantos} quadros de {QUADROS}")),
                };
            };
            let i = q.buffer().zip(q.caps()).and_then(|(b, c)| crate::receptor::copiar(b, c));
            if let Err(e) = i.context("imagem ilegível").and_then(|i| conferir(&i)) {
                break Err(e.context(format!("quadro {quantos}")));
            }
            quantos += 1;
            // Como quando a pessoa muda o tamanho da janela.
            if quantos == 5 {
                tamanho.set_property("caps", caps(642, 362).parse::<gst::Caps>()?);
            }
        };
        let _ = p.set_state(gst::State::Null);
        r
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::niveis::por_nome;

    /// A queda de quem tem uma RX 7800 XT, como o diário a contou.
    #[test]
    fn placa_amd_nao_usa_o_redutor_do_driver() {
        gst::init().unwrap();
        let l = |recurso| Leitura { decodificador: "d3d11h264dec", converter: "", recurso, descer: "" };
        let (na_placa, no_processador) = (l(Some("memory:D3D11Memory")), l(None));
        assert!(!serve(&na_placa, || AMD) && serve(&no_processador, || AMD));
        assert!(serve(&na_placa, || 0x10de) && !serve(&no_processador, || 0x10de));
        assert!(serve(&LEITURAS[LEITURAS.len() - 1], || AMD));
        assert!(foi_o_video("QUEDA 0xc0000005 em amdxx64.dll+0x1c11ef ()\n  d3d11.dll+0x167bc\n  gstd3d11.dll+0xe20f"));
        assert!(!foi_o_video("QUEDA 0xc0000005 em amdxx64.dll+0x1 ()\n  golive-rust.exe+0x1"), "foi a janela");
        assert!(!foi_o_video("PÂNICO em main (x): y"));
        assert!(!leitura_reserva().decodificador.starts_with("d3d11"));
    }

    /// O caminho das placas AMD, sem o decodificador: a máquina que testa não tem placa.
    #[cfg(windows)]
    #[test]
    fn a_imagem_desce_da_placa_e_e_reduzida_no_processador() {
        gst::init().unwrap();
        let amd = LEITURAS.iter().find(|l| l.decodificador == "d3d11h264dec" && l.recurso.is_none()).unwrap();
        let p = gst::parse::launch(&format!(
            "videotestsrc num-buffers=10 ! video/x-raw,format=NV12,width=1920,height=1080 ! d3d11upload name=imagem \
             ! queue ! {} name=converte ! video/x-raw,format=BGRA,width=642,height=361 ! fakesink",
            amd.converter
        ))
        .unwrap();
        p.set_state(gst::State::Playing).unwrap();
        let fim = p.bus().unwrap().timed_pop_filtered(gst::ClockTime::from_seconds(20), &[gst::MessageType::Eos, gst::MessageType::Error]);
        let _ = p.set_state(gst::State::Null);
        assert!(matches!(fim.unwrap().view(), gst::MessageView::Eos(_)));
    }

    #[test]
    fn todo_decodificador_daqui_acerta_as_cores() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        gst::init().unwrap();
        for l in LEITURAS.iter().filter(|l| gst::ElementFactory::find(l.decodificador).is_some()) {
            // As máquinas que testam o Windows não têm placa.
            if cfg!(windows) && l.decodificador.starts_with("d3d") {
                continue;
            }
            // Não aceita o ponto de 1 por 65535. O app o recusa na conferência e usa o anterior da lista.
            if l.decodificador == "avdec_h264" {
                continue;
            }
            l.funciona().unwrap_or_else(|e| panic!("{}: {e:#}", l.decodificador));
        }
    }

    #[test]
    fn imagem_preta_ou_torta_nao_passa() {
        let (l, a) = (700usize, 300usize);
        let mut certa = vec![0; l * a * 4];
        for (i, p) in certa.chunks_exact_mut(4).enumerate() {
            let c = CORES[i % l / 100];
            p.copy_from_slice(&[c[2], c[1], c[0], 255]);
        }
        let img = |bgra| crate::receptor::Imagem { largura: l as u32, altura: a as u32, bgra };
        conferir(&img(certa.clone())).unwrap();
        assert!(conferir(&img(vec![0; l * a * 4])).unwrap_err().to_string().contains("preta"));
        let mut torta = certa.clone();
        for y in 0..a {
            torta[y * l * 4..(y + 1) * l * 4].rotate_left(y % l * 4);
        }
        assert!(conferir(&img(torta)).is_err());
    }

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
