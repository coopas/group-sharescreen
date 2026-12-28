//! Fontes e codificadores. Cada nível é codificado uma vez, só enquanto alguém assiste nele.

use crate::Trancar;
use crate::{
    computador::{self, Escolha, Ouvinte},
    hub::{Hub, Quadro},
    niveis::{Codec, Nivel, encaixar},
    placa::{Memoria, Placa, placa},
    receptor::{Ajuste, Imagem, copiar},
    ritmo::Ritmo,
    saida::SONDA,
};
use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, Weak,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

/// O codificador da AMD erra o controle de bits logo ao nascer; começar baixo evita a rajada.
const KBPS_INICIAL: u32 = 1500;
const SUBIR_EM: Duration = Duration::from_millis(1500);

/// Marca de teste, para medir se som e imagem chegam juntos: 100 ms no começo de cada segundo.
const MARCA: gst::ClockTime = gst::ClockTime::from_mseconds(100);

pub enum Fonte {
    /// Barras coloridas em movimento, com um clarão por segundo.
    Teste,
    /// Uma imagem que nunca muda, repetida como a captura repete uma tela parada.
    TesteParado,
    /// H.264 puro, sem quadros B, repetido sem parar e decodificado pela placa. Para medir e comparar.
    Arquivo(PathBuf),
    /// Um arquivo igual, mandado do jeito que está, sem codificar. Só para simular gente sem ocupar a placa.
    Pronta(PathBuf),
    /// O que a pessoa escolheu em `captura::escolher`.
    Tela {
        alvo: crate::captura::Alvo,
        /// Só no Windows: no Linux quem decide é `captura::escolher`.
        cursor: bool,
    },
}

/// A captura só entrega quadro quando algo muda. Repetir o último 5 vezes por segundo
/// é o que dá imagem a quem chega com a tela parada.
const REPETIR: Duration = Duration::from_millis(200);

pub enum FonteAudio {
    /// Um bipe por segundo, junto com o clarão. Nunca vai para o alto-falante.
    Teste,
    /// O mesmo bipe, com o tratamento de voz do microfone.
    TesteVoz,
    /// O que está tocando no computador, inteiro ou só de alguns programas.
    Sistema(Escolha),
    /// Com `eco`, tira do microfone o que a `Saida` tocou. Ela precisa existir antes.
    Microfone { eco: bool },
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

pub fn acertar_relogio(p: &gst::Pipeline) {
    let (relogio, zero) = relogio();
    p.use_clock(Some(relogio));
    p.set_start_time(gst::ClockTime::NONE);
    p.set_base_time(*zero);
}

/// Por que o pipeline parou sozinho. Vazio enquanto ele anda.
pub(crate) type Parou = Arc<OnceLock<String>>;

/// O fim comum, sem erro.
pub(crate) const ACABOU: &str = "a captura terminou";

/// Guarda por que o pipeline parou: sem isto a sala veria a última imagem congelada para sempre.
pub(crate) fn vigiar(p: &gst::Pipeline, quem: &'static str) -> Parou {
    let parou = Parou::default();
    if let Some(bus) = p.bus() {
        let parou = parou.clone();
        bus.set_sync_handler(move |_, m| {
            match m.view() {
                gst::MessageView::Error(e) => {
                    crate::anota!("{quem}: {} ({:?})", e.error(), e.debug());
                    if let Some(previa) = m.src().and_then(da_previa) {
                        calar(&previa);
                        return gst::BusSyncReply::Drop;
                    }
                    let _ = parou.set(e.error().to_string());
                }
                gst::MessageView::Eos(_) => drop(parou.set(ACABOU.into())),
                _ => {}
            }
            gst::BusSyncReply::Drop
        });
    }
    parou
}

const PREVIA: &str = "previa-";

fn da_previa(de: &gst::Object) -> Option<gst::Bin> {
    std::iter::successors(Some(de.clone()), |o| o.parent())
        .find(|o| o.name().starts_with(PREVIA))
        .and_then(|o| o.downcast().ok())
}

/// A prévia que falhou não recebe mais nada, nem a troca de tamanho, que ela recusaria.
fn calar(previa: &gst::Bin) {
    if let Some(p) = previa.static_pad("sink") {
        p.add_probe(gst::PadProbeType::DATA_DOWNSTREAM, |_, _| gst::PadProbeReturn::Drop);
    }
}

/// "Element failed to change its state" não ajuda ninguém; o motivo de verdade veio pelo bus.
fn tocar(p: &gst::Pipeline, parou: &Parou) -> Result<()> {
    if p.set_state(gst::State::Playing).is_err() {
        anyhow::bail!("{}", parou.get().map_or("o sistema não entregou a captura", |m| m));
    }
    Ok(())
}

/// Desliga em outra linha: a última referência pode morrer dentro do próprio pipeline, que esperaria por si mesmo.
fn desligar(p: &gst::Pipeline) {
    let p = p.clone();
    std::thread::spawn(move || p.set_state(gst::State::Null));
}

fn na_marca(b: &gst::BufferRef) -> bool {
    b.pts()
        .is_some_and(|t| t.nseconds() % gst::ClockTime::SECOND.nseconds() < MARCA.nseconds())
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

/// Quem desenha a prévia. Chamado na linha da captura, então precisa ser rápido.
pub type Previa = Arc<dyn Fn(Imagem) + Send + Sync>;

/// Basta para conferir o que está indo.
const FPS_PREVIA: u32 = 15;

/// Tempo para quem já assistia passar para a transmissão nova antes de a prévia entrar.
const PARTIDA: Duration = Duration::from_millis(1200);

/// A tela de quem transmite, para a própria pessoa ver.
struct Espelho {
    bin: gst::Bin,
    saida: gst::Pad,
    ajuste: Arc<Mutex<Ajuste>>,
}

struct Ramo {
    bin: gst::Bin,
    enc: gst::Element,
    /// Lado do `tee`.
    saida: gst::Pad,
    /// Tamanho da fonte quando o ramo nasceu.
    fonte: (u32, u32),
    /// O último valor dado ao codificador.
    kbps: u32,
}

struct Degrau {
    /// Muda a cada ramo novo, para o aumento de bits de um não cair no seguinte.
    vez: u64,
    aquecido: bool,
    nivel: Nivel,
    kbps: u32,
    ramo: Option<Ramo>,
    codificados: Arc<AtomicU64>,
}

struct Dentro {
    pipeline: gst::Pipeline,
    parou: Parou,
    tee: gst::Element,
    fps_fonte: u32,
    /// A fonte já vem codificada.
    so_repassa: bool,
    /// A captura vive enquanto isto viver.
    #[allow(dead_code)]
    fonte: Option<Fonte>,
    /// Vazio quando a fonte já vem codificada.
    placa: Option<&'static Placa>,
    codec: Codec,
    degraus: Mutex<Vec<Degrau>>,
    espelho: Mutex<Option<Espelho>>,
    nasceu: Instant,
    hub: Hub,
}

pub struct Codificador(Arc<Dentro>);

impl Codificador {
    pub fn novo(f: Fonte, escada: &[Nivel], hub: Hub) -> Result<Self> {
        Self::com(Codec::H264, f, escada, hub)
    }

    pub fn com(codec: Codec, f: Fonte, escada: &[Nivel], hub: Hub) -> Result<Self> {
        gst::init()?;
        let maior = escada[0];
        if let Fonte::Pronta(a) = &f {
            return Self::pronta(a, escada, hub);
        }
        let placa = placa()?;
        if codec == Codec::Av1 && placa.memoria != Memoria::Va {
            anyhow::bail!("AV1 ainda só funciona pela VA-API");
        }
        let fonte = match &f {
            Fonte::Teste => format!(
                "videotestsrc is-live=true pattern=smpte ! video/x-raw,format=NV12,width={},height={},framerate={}/1 \
                 ! identity name=marca drop-allocation=true",
                maior.largura, maior.altura, maior.fps
            ),
            Fonte::TesteParado => format!(
                "appsrc name=parada is-live=true format=time caps=video/x-raw,format=NV12,width={},height={},framerate={}/1",
                maior.largura, maior.altura, maior.fps
            ),
            Fonte::Pronta(_) => unreachable!("já saiu acima"),
            Fonte::Arquivo(a) => format!(
                "{} ! decodebin3 ! identity name=arquivo ! clocksync",
                repetir_arquivo(a, maior.fps)
            ),
            Fonte::Tela { alvo, cursor } => alvo.fonte(REPETIR, maior.fps, *cursor),
        };
        let pipeline = gst::parse::launch(&format!(
            "{fonte} ! identity name=sobe ! {} ! capsfilter name=inteira ! tee name=t allow-not-linked=true",
            placa.memoria.converter()
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        acertar_relogio(&pipeline);
        let parou = vigiar(&pipeline, "codificador");
        manter_tamanho(&pipeline, placa.memoria)?;
        limitar(
            &pipeline
                .by_name("sobe")
                .and_then(|e| e.static_pad("sink"))
                .context("entrada")?,
            maior.fps,
        );
        if let Some(p) = pipeline
            .by_name("arquivo")
            .and_then(|e| e.static_pad("src"))
        {
            // O arquivo começa do zero; o relógio comum, não.
            p.set_offset(agora().nseconds() as i64);
        }
        if let Some(m) = pipeline.by_name("marca") {
            marcar_video(&m, maior)?;
        }
        if let Some(p) = pipeline
            .by_name("parada")
            .and_then(|e| e.downcast::<gst_app::AppSrc>().ok())
        {
            repetir_imagem(p, maior);
        }
        let mut dentro = Self::dentro(codec, Some(placa), pipeline, parou, escada, &hub)?;
        Arc::get_mut(&mut dentro).expect("acabou de nascer").fonte = Some(f);
        let fraco = Arc::downgrade(&dentro);
        hub.ao_pedir_chave(Box::new(move |n| {
            if let Some(d) = fraco.upgrade() {
                d.pedir_chave(n);
            }
        }));
        tocar(&dentro.pipeline, &dentro.parou)?;
        Ok(Self(dentro))
    }

    /// Sem ramos para ligar: a mesma imagem vai para todos os níveis.
    fn pronta(a: &Path, escada: &[Nivel], hub: Hub) -> Result<Self> {
        let pipeline = gst::parse::launch(&format!(
            "{} ! video/x-h264,stream-format=byte-stream,alignment=au ! identity name=arquivo ! clocksync \
             ! tee name=t ! appsink name=saida sync=false max-buffers=4",
            repetir_arquivo(a, escada[0].fps)
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        acertar_relogio(&pipeline);
        let parou = vigiar(&pipeline, "arquivo");
        // Sem decodificador no caminho os quadros vêm sem horário: marca pela contagem.
        let (zero, fps, conta) = (agora(), escada[0].fps as u64, AtomicU64::new(0));
        let marca = pipeline
            .by_name("arquivo")
            .and_then(|e| e.static_pad("src"))
            .context("arquivo")?;
        marca.add_probe(gst::PadProbeType::BUFFER, move |_, i| {
            if let Some(b) = i.buffer_mut() {
                b.make_mut()
                    .set_pts(zero + gst::ClockTime::SECOND * conta.fetch_add(1, Relaxed) / fps);
            }
            gst::PadProbeReturn::Ok
        });
        let mut dentro = Self::dentro(Codec::H264, None, pipeline, parou, escada, &hub)?;
        Arc::get_mut(&mut dentro)
            .expect("acabou de nascer")
            .so_repassa = true;
        let saida = dentro
            .pipeline
            .by_name("saida")
            .and_then(|e| e.downcast::<gst_app::AppSink>().ok())
            .context("saída")?;
        saida.set_callbacks(publicar_em(
            hub,
            0,
            dentro.degraus.trancar()[0].codificados.clone(),
        ));
        dentro.pipeline.set_state(gst::State::Playing)?;
        Ok(Self(dentro))
    }

    fn dentro(
        codec: Codec,
        placa: Option<&'static Placa>,
        pipeline: gst::Pipeline,
        parou: Parou,
        escada: &[Nivel],
        hub: &Hub,
    ) -> Result<Arc<Dentro>> {
        Ok(Arc::new(Dentro {
            tee: pipeline.by_name("t").context("tee")?,
            pipeline,
            parou,
            so_repassa: false,
            fonte: None,
            placa,
            codec,
            fps_fonte: escada[0].fps,
            degraus: Mutex::new(
                escada
                    .iter()
                    .map(|n| Degrau {
                        vez: 0,
                        aquecido: false,
                        nivel: *n,
                        kbps: n.kbps,
                        ramo: None,
                        codificados: Default::default(),
                    })
                    .collect(),
            ),
            espelho: Mutex::default(),
            nasceu: Instant::now(),
            hub: hub.clone(),
        }))
    }

    /// Mostra a quem transmite o que está indo, no tamanho do quadro. Zero desliga.
    /// Na partida ainda não liga nada: chame de novo.
    pub fn previa(&self, cabe: (u32, u32), ver: &Previa) -> Result<()> {
        let d = &self.0;
        let mut espelho = d.espelho.trancar();
        if d.so_repassa || cabe.0 == 0 || cabe.1 == 0 {
            if let Some(e) = espelho.take() {
                d.desligar(e.bin, e.saida);
            }
            return Ok(());
        }
        if let Some(e) = &*espelho {
            let mut a = e.ajuste.trancar();
            if a.cabe != cabe {
                a.cabe = cabe;
                a.aplicar();
            }
            return Ok(());
        }
        // Nascendo junto com um codificador, a prévia fazia o driver da placa recusar os primeiros quadros
        // ("internal encoding error") e a transmissão parava. Ela espera a vez.
        let calmo = d.degraus.trancar().iter().all(|g| g.ramo.is_none() || g.aquecido);
        if d.tamanho().is_some() && d.nasceu.elapsed() > PARTIDA && calmo {
            *espelho = Some(d.espelhar(cabe, ver.clone())?);
        }
        Ok(())
    }

    /// Por que a captura parou sozinha: janela fechada, aparelho que sumiu.
    pub fn parou(&self) -> Option<String> {
        self.0.parou.get().cloned()
    }

    /// Liga ou desliga a codificação de um nível. Ligar sempre cria um codificador novo.
    /// Enquanto a fonte não entrega o primeiro quadro não há o que ligar: chame de novo.
    pub fn ativar(&self, nivel: usize, sim: bool) -> Result<()> {
        let d = &self.0;
        if d.so_repassa {
            return Ok(());
        }
        let mut degraus = d.degraus.trancar();
        let g = &mut degraus[nivel];
        let Some(fonte) = d.tamanho() else {
            return Ok(());
        };
        // Janela que muda de tamanho pede ramo novo, senão a imagem sairia esticada.
        if g.ramo.as_ref().is_some_and(|r| !sim || r.fonte != fonte) {
            let r = g.ramo.take().expect("acabou de ser visto");
            d.desligar(r.bin, r.saida);
        }
        if sim && g.ramo.is_none() {
            g.vez += 1;
            g.aquecido = false;
            g.ramo = Some(d.ligar(nivel, g, fonte)?);
            aquecer(Arc::downgrade(d), nivel, g.vez);
        }
        Ok(())
    }

    pub fn kbps(&self, nivel: usize, v: u32) {
        let g = &mut self.0.degraus.trancar()[nivel];
        let mudou = std::mem::replace(&mut g.kbps, v) != v;
        // Nesta placa, até repetir o valor custa um quadro inteiro.
        if let Some(r) = g.ramo.as_mut().filter(|_| g.aquecido && mudou) {
            self.0.bits(&r.enc, v);
            r.kbps = v;
        }
    }

    /// O que o codificador deste nível tem mesmo aplicado, se ele existe.
    pub fn kbps_aplicado(&self, nivel: usize) -> Option<u32> {
        self.0.degraus.trancar()[nivel].ramo.as_ref().map(|r| r.kbps)
    }

    /// Bits em uso neste nível.
    pub fn kbps_atual(&self, nivel: usize) -> u32 {
        self.0.degraus.trancar()[nivel].kbps
    }

    pub fn pedir_chave(&self, nivel: usize) {
        self.0.pedir_chave(nivel);
    }

    /// Quantos quadros este nível já codificou.
    pub fn codificados(&self, nivel: usize) -> u64 {
        self.0
            .degraus
            .trancar()
            .get(nivel)
            .map_or(0, |g| g.codificados.load(Relaxed))
    }
}

impl Dentro {
    fn bits(&self, enc: &gst::Element, kbps: u32) {
        if let Some(p) = self.placa {
            p.bits(enc, kbps);
        }
    }

    /// Tamanho da fonte, depois do primeiro quadro.
    fn tamanho(&self) -> Option<(u32, u32)> {
        let caps = self.tee.static_pad("sink")?.current_caps()?;
        let c = caps.structure(0)?;
        Some((
            c.get::<i32>("width").ok()? as u32,
            c.get::<i32>("height").ok()? as u32,
        ))
    }

    fn ligar(&self, i: usize, g: &Degrau, fonte: (u32, u32)) -> Result<Ramo> {
        let n = g.nivel;
        let (largura, altura) = encaixar(fonte, n);
        let kbps = g.kbps.min(KBPS_INICIAL);
        let placa = self.placa.context("fonte já codificada")?;
        let m = placa.memoria;
        let codificar = match self.codec {
            Codec::H264 => format!(
                "{} name=enc ! video/x-h264,profile=constrained-baseline ! h264parse config-interval=-1 ! {}",
                placa.codificador,
                self.codec.formato()
            ),
            // Nível 1: sem isto o codificador pode esperar quadros futuros, e a imagem atrasa.
            Codec::Av1 => format!(
                "vaav1enc name=enc hierarchical-level=1 rate-control=cbr key-int-max=600 bitrate={kbps} ! av1parse ! {}",
                self.codec.formato()
            ),
        };
        let bin = gst::parse::bin_from_description(
            &format!(
                "queue max-size-buffers=2 max-size-bytes=0 max-size-time=0 leaky=downstream \
                 ! capssetter caps=video/x-raw,framerate={}/1 ! {} \
                 ! {}{},width={largura},height={altura},pixel-aspect-ratio=1/1 \
                 {}! {codificar} ! appsink name=saida sync=false max-buffers=4",
                n.fps,
                m.converter(),
                m.caps(),
                m.formato(),
                m.descer(),
            ),
            true,
        )?;
        let enc = bin.by_name("enc").context("codificador")?;
        if self.codec == Codec::H264 {
            placa.ajustar(&enc);
            placa.bits(&enc, kbps);
        }
        bin.by_name("saida")
            .and_then(|e| e.downcast::<gst_app::AppSink>().ok())
            .context("saída")?
            .set_callbacks(publicar_em(self.hub.clone(), i, g.codificados.clone()));
        self.pipeline.add(&bin)?;
        let saida = self
            .tee
            .request_pad_simple("src_%u")
            .context("tee sem saída")?;
        bin.sync_state_with_parent()?;
        if n.fps < self.fps_fonte {
            limitar(&saida, n.fps);
        }
        saida.link(&bin.static_pad("sink").context("ramo sem entrada")?)?;
        Ok(Ramo {
            bin,
            enc,
            saida,
            fonte,
            kbps,
        })
    }

    fn espelhar(&self, cabe: (u32, u32), ver: Previa) -> Result<Espelho> {
        let m = self.placa.context("fonte já codificada")?.memoria;
        // A placa da VA-API entrega na memória comum sozinha.
        let recurso = m.recurso().filter(|_| m != Memoria::Va).map(|r| format!("({r})")).unwrap_or_default();
        let bin = gst::parse::bin_from_description(
            &format!(
                "queue name=entra max-size-buffers=1 max-size-bytes=0 max-size-time=0 leaky=downstream ! {} \
                 ! capsfilter name=tamanho caps=video/x-raw{recurso},format=BGRA {}! fakesink name=fim sync=false async=false",
                m.converter(),
                m.descer(),
            ),
            true,
        )?;
        // A anterior pode ainda estar saindo do pipeline, e dois nomes iguais não entram nele.
        static VEZ: AtomicU64 = AtomicU64::new(0);
        bin.set_property("name", format!("{PREVIA}{}", VEZ.fetch_add(1, Relaxed)));
        let mut ajuste = Ajuste::default();
        (ajuste.cabe, ajuste.filtro) = (cabe, bin.by_name("tamanho"));
        let ajuste = Arc::new(Mutex::new(ajuste));
        let pad = |nome: &str| bin.by_name(nome).and_then(|e| e.static_pad("sink")).context("prévia");
        let a = ajuste.clone();
        // A janela mostrada pode mudar de tamanho no meio.
        pad("entra")?.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, i| {
            if let Some(gst::EventView::Caps(c)) = i.event().map(|e| e.view())
                && let Some(c) = c.caps().structure(0)
                && let (Ok(l), Ok(h)) = (c.get::<i32>("width"), c.get::<i32>("height"))
            {
                let mut a = a.trancar();
                a.fonte = Some((l as u32, h as u32));
                a.aplicar();
            }
            gst::PadProbeReturn::Ok
        });
        pad("fim")?.add_probe(gst::PadProbeType::BUFFER, move |pad, i| {
            if let Some((b, caps)) = i.buffer().zip(pad.current_caps())
                && let Some(imagem) = copiar(b, &caps)
            {
                ver(imagem);
            }
            gst::PadProbeReturn::Ok
        });
        self.pipeline.add(&bin)?;
        let saida = self.tee.request_pad_simple("src_%u").context("tee sem saída")?;
        limitar(&saida, FPS_PREVIA);
        let entrada = bin.static_pad("sink").context("prévia sem entrada")?;
        // O erro da prévia não pode voltar pelo tee e parar a transmissão: entrega e ignora a resposta.
        let destino = entrada.downgrade();
        saida.add_probe(gst::PadProbeType::BUFFER, move |_, i| {
            if let (Some(gst::PadProbeData::Buffer(b)), Some(d)) = (i.data.take(), destino.upgrade()) {
                let _ = d.chain(b);
            }
            i.flow_res = Ok(gst::FlowSuccess::Ok);
            gst::PadProbeReturn::Handled
        });
        // Nem pedir à captura que combine o formato de novo: ele já serve, e mexeria com todos os ramos.
        saida.add_probe(gst::PadProbeType::EVENT_UPSTREAM, |_, i| match i.event().map(|e| e.type_()) {
            Some(gst::EventType::Reconfigure) => gst::PadProbeReturn::Drop,
            _ => gst::PadProbeReturn::Ok,
        });
        let calada = gst::PadLinkCheck::DEFAULT | gst::PadLinkCheck::NO_RECONFIGURE;
        let r = bin.sync_state_with_parent().map_err(anyhow::Error::from);
        if let Err(e) = r.and_then(|_| Ok(saida.link_full(&entrada, calada).map(drop)?)) {
            self.desligar(bin, saida);
            return Err(e);
        }
        Ok(Espelho { bin, saida, ajuste })
    }

    fn desligar(&self, bin: gst::Bin, saida: gst::Pad) {
        let pipeline = self.pipeline.downgrade();
        let ramo = Mutex::new(Some(bin));
        // Só entre dois quadros: soltar no meio de um derruba o pipeline inteiro.
        saida.add_probe(gst::PadProbeType::IDLE, move |pad, _| {
            let Some(bin) = ramo.trancar().take() else {
                return gst::PadProbeReturn::Remove;
            };
            if let Some(par) = pad.peer() {
                let _ = pad.unlink(&par);
            }
            if let Some(tee) = pad.parent_element() {
                tee.release_request_pad(pad);
            }
            let pipeline = pipeline.clone();
            std::thread::spawn(move || {
                // Travado, o pipeline não o religa no meio do caminho.
                bin.set_locked_state(true);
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
        let enc = self.degraus.trancar()[nivel]
            .ramo
            .as_ref()
            .map(|r| r.enc.clone());
        if let Some(e) = enc {
            e.send_event(
                gst_video::UpstreamForceKeyUnitEvent::builder()
                    .all_headers(true)
                    .build(),
            );
        }
    }
}

fn aquecer(d: Weak<Dentro>, nivel: usize, vez: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(SUBIR_EM);
        let Some(d) = d.upgrade() else { return };
        let g = &mut d.degraus.trancar()[nivel];
        if let Some(r) = g.ramo.as_mut().filter(|_| g.vez == vez) {
            // Enquanto aquecia, o valor pode ter subido ou descido. Repetir o mesmo custaria um quadro inteiro.
            if g.kbps != r.kbps {
                d.bits(&r.enc, g.kbps);
                r.kbps = g.kbps;
            }
            g.aquecido = true;
        }
    });
}

impl Drop for Dentro {
    fn drop(&mut self) {
        desligar(&self.pipeline);
    }
}

fn repetir_arquivo(a: &Path, fps: u32) -> String {
    format!(
        "multifilesrc location=\"{}\" loop=true caps=video/x-h264,stream-format=byte-stream,framerate={fps}/1 ! h264parse config-interval=-1",
        a.display()
    )
}

fn limitar(pad: &gst::Pad, fps: u32) {
    let ritmo = Mutex::new(Ritmo::novo(fps));
    pad.add_probe(gst::PadProbeType::BUFFER, move |_, i| {
        match i.buffer().and_then(|b| b.pts()) {
            Some(t) if !ritmo.trancar().passa(t.nseconds()) => gst::PadProbeReturn::Drop,
            _ => gst::PadProbeReturn::Ok,
        }
    });
}

/// Prende o tamanho da fonte antes da divisão. Solto, o GStreamer reduziria ali a imagem para atender
/// o menor nível, e todos os outros receberiam a miniatura.
fn manter_tamanho(p: &gst::Pipeline, memoria: Memoria) -> Result<()> {
    let caps = move |c: Option<(i32, i32)>| {
        let mut c2 = memoria.caps().parse::<gst::Caps>().expect("caps fixo");
        let campos = c2.make_mut();
        if memoria.recurso().is_some() {
            campos.set("format", "NV12");
        }
        // Solto, o ponto da imagem absorvia a troca de tamanho da fonte e saía com medidas absurdas no vídeo.
        campos.set("pixel-aspect-ratio", gst::Fraction::new(1, 1));
        if let Some((l, a)) = c {
            campos.set("width", l);
            campos.set("height", a);
        }
        c2
    };
    let filtro = p.by_name("inteira").context("filtro")?;
    filtro.set_property("caps", caps(None));
    let entrada = p
        .by_name("sobe")
        .and_then(|e| e.static_pad("sink"))
        .context("entrada")?;
    entrada.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, move |_, i| {
        if let Some(gst::EventView::Caps(c)) = i.event().map(|e| e.view()) {
            let tamanho = c
                .caps()
                .structure(0)
                .and_then(|c| Some((c.get("width").ok()?, c.get("height").ok()?)));
            filtro.set_property("caps", caps(tamanho));
        }
        gst::PadProbeReturn::Ok
    });
    Ok(())
}

/// Um degradê, sempre o mesmo, até o pipeline sumir.
fn repetir_imagem(entrada: gst_app::AppSrc, n: Nivel) {
    let (l, a) = (n.largura as usize, n.altura as usize);
    let mut nv12 = vec![128u8; l * a * 3 / 2];
    for (y, linha) in nv12[..l * a].chunks_mut(l).enumerate() {
        linha
            .iter_mut()
            .enumerate()
            .for_each(|(x, p)| *p = 16 + ((x + y) * 219 / (l + a)) as u8);
    }
    let imagem = gst::Buffer::from_slice(nv12);
    let fraca = entrada.downgrade();
    drop(entrada);
    std::thread::spawn(move || {
        while let Some(e) = fraca.upgrade() {
            let mut q = imagem.copy();
            q.make_mut().set_pts(agora());
            // Antes de o pipeline ligar a fila recusa; só acaba quando ele some.
            let _ = e.push_buffer(q);
            drop(e);
            std::thread::sleep(REPETIR);
        }
    });
}

/// Pinta de preto o canto da imagem, e de branco durante a marca.
fn marcar_video(marca: &gst::Element, n: Nivel) -> Result<()> {
    let info =
        gst_video::VideoInfo::builder(gst_video::VideoFormat::Nv12, n.largura, n.altura).build()?;
    marca
        .static_pad("src")
        .context("marca")?
        .add_probe(gst::PadProbeType::BUFFER, move |_, i| {
            if let Some(b) = i.buffer_mut() {
                let luz = if na_marca(b) { 235 } else { 16 };
                if let Ok(mut q) =
                    gst_video::VideoFrameRef::from_buffer_ref_writable(b.make_mut(), &info)
                {
                    let lado = info.width() as usize / 8;
                    for (plano, linhas, valor) in [(0, lado, luz), (1, lado / 2, 128)] {
                        let passo = info.stride()[plano] as usize;
                        if let Ok(d) = q.plane_data_mut(plano as u32) {
                            d.chunks_mut(passo)
                                .take(linhas)
                                .for_each(|l| l[..lado].fill(valor));
                        }
                    }
                }
            }
            gst::PadProbeReturn::Ok
        });
    Ok(())
}

#[cfg(target_os = "linux")]
const MICROFONE: &str = "pulsesrc do-timestamp=true buffer-time=40000 latency-time=10000";
#[cfg(windows)]
const MICROFONE: &str = "wasapi2src low-latency=true do-timestamp=true";

/// Trata a voz: tira ruído e, se pedido, o eco. O tratamento anda em blocos de 10 ms e perde o que
/// chega picado em pedaços menores, como em aparelho de baixa latência; por isso são reagrupados antes.
pub fn voz(eco: bool) -> String {
    format!(
        "audioconvert ! audioresample ! audio/x-raw,format=S16LE,rate=48000,channels=1,layout=interleaved \
         ! audiobuffersplit output-buffer-duration=1/100 ! webrtcdsp probe={SONDA} echo-cancel={eco} noise-suppression=true gain-control=false"
    )
}

pub struct CodificadorAudio {
    pipeline: gst::Pipeline,
    parou: Parou,
    ouvinte: Option<Ouvinte>,
    codificados: Arc<AtomicU64>,
}

impl CodificadorAudio {
    /// Opus de 20 ms em um `Hub` de um nível só. Todo pacote serve para começar.
    pub fn novo(f: FonteAudio, estereo: bool, hub: Hub) -> Result<Self> {
        gst::init()?;
        const BIPE: &str = "audiotestsrc is-live=true wave=sine freq=880 volume=0.5 samplesperbuffer=240 \
             ! audio/x-raw,format=S16LE,rate=48000 ! identity name=marca";
        let sistema = match &f {
            FonteAudio::Sistema(e) => Some(e.clone()),
            _ => None,
        };
        let fonte = match f {
            FonteAudio::TesteVoz => &format!("{BIPE} ! {}", voz(true)),
            FonteAudio::Microfone { eco } => &format!("{MICROFONE} ! {}", voz(eco)),
            FonteAudio::Teste => BIPE,
            FonteAudio::Sistema(_) => &computador::fonte(),
        };
        let codificados = Arc::new(AtomicU64::new(0));
        let (canais, bits) = if estereo { (2, 128_000) } else { (1, 32_000) };
        let pipeline = gst::parse::launch(&format!(
            "{fonte} ! audioconvert ! audioresample ! audio/x-raw,rate=48000,channels={canais} \
             ! volume name=boca ! opusenc frame-size=20 bitrate={bits} ! appsink name=saida sync=false max-buffers=4"
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        acertar_relogio(&pipeline);
        let parou = vigiar(&pipeline, "áudio");
        if let Some(m) = pipeline.by_name("marca") {
            m.static_pad("src")
                .context("marca")?
                .add_probe(gst::PadProbeType::BUFFER, |_, i| {
                    if let Some(b) = i.buffer_mut().filter(|b| !na_marca(b))
                        && let Ok(mut m) = b.make_mut().map_writable()
                    {
                        m.fill(0);
                    }
                    gst::PadProbeReturn::Ok
                });
        }
        pipeline
            .by_name("saida")
            .and_then(|e| e.downcast::<gst_app::AppSink>().ok())
            .context("saída")?
            .set_callbacks(publicar_em(hub, 0, codificados.clone()));
        tocar(&pipeline, &parou)?;
        let ouvinte = sistema.map(|e| Ouvinte::novo(&pipeline, e)).transpose()?;
        Ok(Self {
            pipeline,
            parou,
            codificados,
            ouvinte,
        })
    }

    pub fn parou(&self) -> Option<String> {
        self.parou.get().cloned()
    }

    /// Manda silêncio sem desligar nada: desligar e religar custaria a primeira palavra.
    pub fn calar(&self, sim: bool) {
        if let Some(b) = self.pipeline.by_name("boca") {
            b.set_property("mute", sim);
        }
    }

    /// Troca de quais programas o som do computador vai. Vazio é silêncio, que vale já no próximo pedaço de som,
    /// sem esperar as capturas fecharem.
    pub fn escolher(&self, e: Option<Escolha>) {
        if e.is_none() {
            self.calar(true);
        }
        let quieto = e.is_none();
        if let Some(o) = &self.ouvinte {
            o.escolher(e.unwrap_or(Escolha::Nada));
        }
        if !quieto {
            self.calar(false);
        }
    }

    pub fn codificados(&self) -> u64 {
        self.codificados.load(Relaxed)
    }
}

impl Drop for CodificadorAudio {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gst::State::Null);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Uma placa em que a prévia não funcione não pode custar a transmissão.
    #[test]
    fn previa_que_falha_nao_para_a_transmissao() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        gst::init().unwrap();
        let nivel = crate::niveis::por_nome("720p30").unwrap();
        let hub = Hub::novo(1);
        let c = Codificador::novo(Fonte::Teste, &[nivel], hub.clone()).unwrap();
        while c.codificados(0) == 0 {
            c.ativar(0, true).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        let ver: Previa = Arc::new(|_| {});
        while c.0.espelho.lock().unwrap().is_none() {
            c.previa((320, 180), &ver).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        let fim = c.0.espelho.lock().unwrap().as_ref().unwrap().bin.by_name("fim").unwrap();
        fim.static_pad("sink").unwrap().add_probe(gst::PadProbeType::BUFFER, |_, i| {
            i.flow_res = Err(gst::FlowError::Error);
            i.data = None;
            gst::PadProbeReturn::Handled
        });
        std::thread::sleep(Duration::from_millis(700));
        let antes = c.codificados(0);
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(c.parou(), None);
        assert!(c.codificados(0) > antes + 20, "a transmissão seguiu");
        c.previa((0, 0), &ver).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(c.parou(), None);
    }

    /// A janela mostrada muda de tamanho, e o vídeo continua dizendo que o ponto da imagem é quadrado.
    #[test]
    fn ponto_da_imagem_fica_quadrado_quando_a_fonte_muda() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        gst::init().unwrap();
        let nivel = crate::niveis::por_nome("720p30").unwrap();
        let c = Codificador::novo(Fonte::Teste, &[nivel], Hub::novo(1)).unwrap();
        while c.codificados(0) == 0 {
            c.ativar(0, true).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut vistos = vec![];
        let mut ver = || {
            let enc = c.0.pipeline.iterate_recurse().into_iter().flatten().find(|e| e.name() == "enc");
            let caps = enc.and_then(|e| e.static_pad("sink")?.current_caps());
            if let Some(s) = caps.as_ref().and_then(|c| c.structure(0)) {
                let p = s.get::<gst::Fraction>("pixel-aspect-ratio").map_or((1, 1), |p| (p.numer(), p.denom()));
                let agora = (s.get::<i32>("width").unwrap(), s.get::<i32>("height").unwrap(), p);
                if vistos.last() != Some(&agora) {
                    vistos.push(agora);
                }
            }
        };
        let marca = c.0.pipeline.by_name("marca").unwrap();
        let filtro = marca.static_pad("sink").unwrap().peer().unwrap().parent_element().unwrap();
        for (l, a) in [(1920, 1080), (800, 900), (64, 1000), (1600, 64), (1378, 774), (1280, 720)] {
            let caps = format!("video/x-raw,format=NV12,width={l},height={a},framerate=30/1");
            filtro.set_property("caps", caps.parse::<gst::Caps>().unwrap());
            for vez in 0..60 {
                // O app demora um pouco a refazer o ramo no tamanho novo.
                if vez > 30 {
                    let _ = c.ativar(0, true);
                }
                ver();
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        println!("{vistos:?} {:?}", c.parou());
        assert_eq!(c.parou(), None);
        assert!(vistos.len() > 3 && vistos.iter().all(|v| v.2 == (1, 1)), "{vistos:?}");
    }
}
