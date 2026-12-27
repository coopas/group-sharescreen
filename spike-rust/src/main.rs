// PROTÓTIPO DESCARTÁVEL. Responde a uma pergunta: captura + encode na GPU +
// decode + vídeo em GPUI é leve o bastante? Não reaproveitar como produto.
//
// golive-spike [--screen] [--viewers N] [--naive] [--no-window] [--seconds S]
//              [--size 1920x1080] [--tile 1280x720] [--fps 60]
use std::os::fd::{IntoRawFd, OwnedFd};
use std::sync::{Arc, Mutex, atomic::{AtomicU64, Ordering::Relaxed}};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use futures::StreamExt;
use gpui::{App, Bounds, Context, ObjectFit, RenderImage, Window, WindowBounds, WindowOptions, div, img, prelude::*, px, rgb, size};
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;

static DECODED: AtomicU64 = AtomicU64::new(0);
static PAINTED: AtomicU64 = AtomicU64::new(0);
static ENCODED: AtomicU64 = AtomicU64::new(0);
static UPDATED: AtomicU64 = AtomicU64::new(0);

struct Args { screen: bool, viewers: usize, naive: bool, window: bool, seconds: u64, size: (u32, u32), tile: (u32, u32), fps: u32 }

fn args() -> Args {
    let v: Vec<String> = std::env::args().collect();
    let has = |k: &str| v.iter().any(|a| a == k);
    let get = |k: &str| v.iter().position(|a| a == k).and_then(|i| v.get(i + 1)).cloned();
    let dim = |k: &str, d| get(k).and_then(|s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()))).unwrap_or(d);
    Args {
        screen: has("--screen"), naive: has("--naive"), window: !has("--no-window"),
        viewers: get("--viewers").map_or(1, |s| s.parse().unwrap()),
        seconds: get("--seconds").map_or(15, |s| s.parse().unwrap()),
        fps: get("--fps").map_or(60, |s| s.parse().unwrap()),
        size: dim("--size", (1920, 1080)), tile: dim("--tile", (1280, 720)),
    }
}

/// Abre o seletor de tela do sistema (portal) e devolve o stream do PipeWire.
async fn pick_screen() -> Result<(OwnedFd, u32)> {
    use ashpd::desktop::{PersistMode, screencast::{CursorMode, Screencast, SourceType}};
    let proxy = Screencast::new().await?;
    let session = proxy.create_session().await?;
    proxy.select_sources(&session, CursorMode::Embedded, SourceType::Monitor | SourceType::Window, false, None, PersistMode::DoNot).await?;
    let picked = proxy.start(&session, None).await?.response()?;
    let node = picked.streams().first().context("nenhuma tela escolhida")?.pipe_wire_node_id();
    let fd = proxy.open_pipe_wire_remote(&session).await?;
    std::mem::forget(session);
    Ok((fd, node))
}

fn pipeline(a: &Args) -> Result<gst::Pipeline> {
    let (w, h) = a.size;
    let src = if a.screen {
        let (fd, node) = futures::executor::block_on(pick_screen())?;
        format!("pipewiresrc fd={} path={node} do-timestamp=true ! videorate drop-only=true ! video/x-raw(ANY),max-framerate={}/1", fd.into_raw_fd(), a.fps)
    } else {
        format!("videotestsrc is-live=true pattern=ball ! video/x-raw,format=NV12,width={w},height={h},framerate={}/1", a.fps)
    };
    let enc = "queue max-size-buffers=2 leaky=downstream ! vapostproc ! video/x-raw(memory:VAMemory),format=NV12 ! vah264enc rate-control=cbr bitrate=8000 key-int-max=120 b-frames=0 ! h264parse config-interval=-1";
    let pay = "queue ! rtph264pay ! fakesink sync=false async=false";
    let mut d = format!("{src} ! tee name=raw  raw. ! queue leaky=downstream ! fakesink sync=false async=false ");
    let encoders = if a.naive { a.viewers } else { a.viewers.min(1) };
    for i in 0..encoders {
        d += &format!(" raw. ! {enc} ! tee name=e{i} ");
        let outs = if a.naive { 1 } else { a.viewers };
        for _ in 0..outs { d += &format!(" e{i}. ! {pay} "); }
    }
    if a.window {
        let (tw, th) = a.tile;
        d += &format!(" e0. ! queue ! vah264dec ! vapostproc ! video/x-raw,format=BGRA,width={tw},height={th} ! appsink name=out sync=false max-buffers=1 drop=true ");
    }
    let p = gst::parse::launch(&d)?.downcast::<gst::Pipeline>().unwrap();
    for i in 0..encoders {
        let pad = p.by_name(&format!("e{i}")).unwrap().static_pad("sink").unwrap();
        pad.add_probe(gst::PadProbeType::BUFFER, |_, _| { ENCODED.fetch_add(1, Relaxed); gst::PadProbeReturn::Ok });
    }
    Ok(p)
}

struct Player { frame: Option<Arc<RenderImage>> }

impl Render for Player {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.frame.is_some() { PAINTED.fetch_add(1, Relaxed); }
        div().size_full().bg(rgb(0x0b0b0f)).text_color(rgb(0xffffff)).flex().flex_col()
            .child(div().p_2().child("Go Live · protótipo Rust + GPUI"))
            .children(self.frame.clone().map(|f| img(f).flex_1().w_full().object_fit(ObjectFit::Contain)))
    }
}

fn cpu_seconds() -> f64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap();
    let f: Vec<&str> = s[s.rfind(')').unwrap() + 2..].split(' ').collect();
    (f[11].parse::<f64>().unwrap() + f[12].parse::<f64>().unwrap()) / 100.0
}

fn mem(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/smaps_rollup").unwrap().lines()
        .find(|l| l.starts_with(key)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0) / 1024
}

/// Mede depois de 4 s de aquecimento e encerra o processo.
fn measure(seconds: u64, pipe: gst::Pipeline) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(4));
        let (en, up) = (ENCODED.load(Relaxed), UPDATED.load(Relaxed));
        let gpu = || std::fs::read_dir("/sys/class/drm").unwrap().flatten().find_map(|e| std::fs::read_to_string(e.path().join("device/gpu_busy_percent")).ok()).map_or(-1.0, |s| s.trim().parse::<f64>().unwrap());
        let (t, c, d, p) = (Instant::now(), cpu_seconds(), DECODED.load(Relaxed), PAINTED.load(Relaxed));
        let mut g = 0.0;
        for _ in 0..seconds * 10 { std::thread::sleep(Duration::from_millis(100)); g += gpu(); }
        let g = g / (seconds * 10) as f64;
        let e = t.elapsed().as_secs_f64();
        if let Some(m) = pipe.bus().unwrap().pop_filtered(&[gst::MessageType::Error]) { println!("ERRO {m:?}"); }
        println!("cpu={:.1}% de um núcleo  rss={}MB pss={}MB  decodificados={:.1}/s renders={:.1}/s",
            100.0 * (cpu_seconds() - c) / e, mem("Rss"), mem("Pss:"),
            (DECODED.load(Relaxed) - d) as f64 / e, (PAINTED.load(Relaxed) - p) as f64 / e);
        println!("  codificados={:.1}/s (soma) updates={:.1}/s gpu={g:.0}%", (ENCODED.load(Relaxed) - en) as f64 / e, (UPDATED.load(Relaxed) - up) as f64 / e);
        std::process::exit(0);
    });
}

fn main() -> Result<()> {
    let a = args();
    gst::init()?;
    let pipe = pipeline(&a)?;
    if !a.window {
        pipe.set_state(gst::State::Playing)?;
        measure(a.seconds, pipe);
        loop { std::thread::park(); }
    }
    let (tx, mut rx) = futures::channel::mpsc::channel::<()>(1);
    let slot: Arc<Mutex<Option<image::RgbaImage>>> = Default::default();
    let sink = pipe.by_name("out").unwrap().downcast::<gst_app::AppSink>().unwrap();
    let (tx, out) = (Mutex::new(tx), slot.clone());
    sink.set_callbacks(gst_app::AppSinkCallbacks::builder().new_sample(move |s| {
        let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
        let info = gstreamer_video::VideoInfo::from_caps(sample.caps().unwrap()).unwrap();
        let map = sample.buffer().unwrap().map_readable().map_err(|_| gst::FlowError::Error)?;
        let row = info.width() as usize * 4;
        let mut px = Vec::with_capacity(row * info.height() as usize);
        for y in map.chunks(info.stride()[0] as usize).take(info.height() as usize) { px.extend_from_slice(&y[..row]); }
        *out.lock().unwrap() = image::RgbaImage::from_raw(info.width(), info.height(), px);
        DECODED.fetch_add(1, Relaxed);
        let _ = tx.lock().unwrap().try_send(());
        Ok(gst::FlowSuccess::Ok)
    }).build());
    pipe.set_state(gst::State::Playing)?;
    measure(a.seconds, pipe);

    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(760.)), cx);
        let opts = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        cx.open_window(opts, move |window, cx| {
            cx.new(|cx: &mut Context<Player>| {
                cx.spawn_in(window, async move |this, cx| {
                    while rx.next().await.is_some() {
                        let Some(px) = slot.lock().unwrap().take() else { continue };
                        let next = Arc::new(RenderImage::new(vec![image::Frame::new(px)]));
                        let done = this.update_in(cx, |this, window, cx| {
                            if let Some(old) = this.frame.replace(next) { let _ = window.drop_image(old); }
                            UPDATED.fetch_add(1, Relaxed);
                            cx.notify();
                        });
                        if done.is_err() { break; }
                    }
                }).detach();
                Player { frame: None }
            })
        }).detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
