//! O som do computador, em uma saída que não vai para caixa nenhuma.
#![cfg(target_os = "linux")]

use gst::prelude::*;
use gstreamer as gst;
use motor::{
    computador::{self, Escolha},
    encoder::{CodificadorAudio, FonteAudio},
    hub::Hub,
};
use std::{process::Command, thread::sleep, time::Duration};

/// Um teste por vez: os dois usam os mesmos tons.
static VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Mudo(String);

impl Mudo {
    fn novo() -> Self {
        let r = Command::new("pactl")
            .args(["load-module", "module-null-sink", "sink_name=golive_teste"])
            .output()
            .unwrap();
        assert!(r.status.success());
        Self(String::from_utf8(r.stdout).unwrap().trim().into())
    }
}

impl Drop for Mudo {
    fn drop(&mut self) {
        let _ = Command::new("pactl")
            .args(["unload-module", &self.0])
            .status();
    }
}

/// Em que parte dos próximos 2 s cada tom está inteiro, em janelas de 50 ms (0 a 1). Tons assim agudos e firmes não existem
/// em música, então o que mais estiver tocando neste computador não atrapalha.
fn tons(r: &flume::Receiver<motor::hub::Quadro>) -> [f64; 2] {
    r.drain().for_each(drop);
    sleep(Duration::from_secs(2));
    let p = gst::parse::launch("appsrc name=e format=time caps=audio/x-opus,channels=2,rate=48000,channel-mapping-family=0 ! opusdec ! audioconvert ! audio/x-raw,format=F32LE,channels=1 ! appsink name=s sync=false")
        .unwrap()
        .downcast::<gst::Pipeline>()
        .unwrap();
    let e = p
        .by_name("e")
        .unwrap()
        .downcast::<gstreamer_app::AppSrc>()
        .unwrap();
    let s = p
        .by_name("s")
        .unwrap()
        .downcast::<gstreamer_app::AppSink>()
        .unwrap();
    p.set_state(gst::State::Playing).unwrap();
    for q in r.drain() {
        e.push_buffer(q.dados).unwrap();
    }
    e.end_of_stream().unwrap();
    let mut som: Vec<f32> = vec![];
    while let Ok(a) = s.pull_sample() {
        let m = a.buffer().unwrap().map_readable().unwrap();
        som.extend(m.as_chunks().0.iter().map(|x| f32::from_le_bytes(*x)));
    }
    p.set_state(gst::State::Null).unwrap();
    [NOSSO, OUTRO].map(|f| {
        let w = std::f64::consts::TAU * f as f64 / 48000.0;
        let forca = |janela: &[f32]| {
            let (a, b) = janela
                .iter()
                .enumerate()
                .fold((0.0, 0.0), |(a, b), (i, x)| {
                    let (sen, cos) = (w * i as f64).sin_cos();
                    (a + *x as f64 * cos, b + *x as f64 * sen)
                });
            2.0 * (a * a + b * b).sqrt() / janela.len() as f64
        };
        let janelas: Vec<_> = som.as_chunks::<2400>().0.iter().map(|j| forca(j)).collect();
        janelas.iter().filter(|f| **f > 0.27).count() as f64 / janelas.len().max(1) as f64
    })
}

const NOSSO: u32 = 7013;
const OUTRO: u32 = 9011;

fn tom(f: u32) -> String {
    format!(
        "audiotestsrc is-live=true freq={f} volume=0.3 ! audio/x-raw,rate=48000,channels=2 ! pulsesink device=golive_teste"
    )
}

#[test]
fn leva_os_outros_programas_e_nao_o_nosso() {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let _mudo = Mudo::novo();
    let hub = Hub::novo(1);
    let assinatura = hub.assinar(0);
    let recebe = assinatura.receber();
    let _c = CodificadorAudio::novo(FonteAudio::Sistema(Escolha::Tudo), true, hub).unwrap();
    let nosso = gst::parse::launch(&tom(NOSSO)).unwrap();
    nosso.set_state(gst::State::Playing).unwrap();
    let mut outro = Command::new("gst-launch-1.0")
        .arg("-q")
        .args(tom(OUTRO).split(' '))
        .spawn()
        .unwrap();
    sleep(Duration::from_secs(2));
    let [n, o] = tons(&recebe);
    outro.kill().unwrap();
    outro.wait().unwrap();
    sleep(Duration::from_secs(1));
    let [_, depois] = tons(&recebe);
    nosso.set_state(gst::State::Null).unwrap();
    println!("nosso {n:.4}, outro {o:.4}, outro depois de fechar {depois:.4}");
    assert!(o > 0.8, "o som dos outros programas vai");
    assert!(n == 0.0, "o som da própria chamada não volta");
    assert!(depois == 0.0, "quem fechou sai da mesa");
}

#[test]
fn programa_tirado_nao_vai_e_da_para_trocar_no_meio() {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let _mudo = Mudo::novo();
    let mut outro = Command::new("gst-launch-1.0")
        .arg("-q")
        .args(tom(OUTRO).split(' '))
        .spawn()
        .unwrap();
    sleep(Duration::from_secs(1));
    let lista = computador::programas();
    let nome = lista
        .iter()
        .find(|n| n.contains("gst-launch"))
        .expect("quem toca aparece na lista")
        .clone();
    let menos = |n: &str| Escolha::Menos([n.to_owned()].into());
    let hub = Hub::novo(1);
    let assinatura = hub.assinar(0);
    let recebe = assinatura.receber();
    let c = CodificadorAudio::novo(FonteAudio::Sistema(menos(&nome)), true, hub).unwrap();
    sleep(Duration::from_secs(2));
    let [_, fora] = tons(&recebe);
    c.escolher(Some(menos("Outro que não existe")));
    sleep(Duration::from_secs(1));
    let [_, dentro] = tons(&recebe);
    c.escolher(Some(menos(&nome)));
    sleep(Duration::from_secs(1));
    let [_, tirado] = tons(&recebe);
    outro.kill().unwrap();
    outro.wait().unwrap();
    println!("fora {fora:.4}, dentro {dentro:.4}, tirado {tirado:.4}");
    assert!(fora == 0.0, "quem foi tirado não vai");
    assert!(dentro > 0.9, "devolvido no meio entra");
    assert!(tirado == 0.0, "tirado no meio sai");
}

/// As trocas entre tudo, tudo menos um app e nada, com o som ligado o tempo todo: só passa o que não foi tirado.
#[test]
fn calar_e_trocar_valem_na_hora() {
    let _vez = VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let _mudo = Mudo::novo();
    let hub = Hub::novo(1);
    let assinatura = hub.assinar(0);
    let recebe = assinatura.receber();
    let c = CodificadorAudio::novo(FonteAudio::Sistema(Escolha::Tudo), true, hub).unwrap();
    let mut outro = Command::new("gst-launch-1.0").arg("-q").args(tom(OUTRO).split(' ')).spawn().unwrap();
    sleep(Duration::from_secs(2));
    let nome = computador::programas().into_iter().find(|p| p.contains("gst-launch")).unwrap();
    let menos = |n: &str| Some(Escolha::Menos([n.to_owned()].into()));
    let modos = [("tudo", Some(Escolha::Tudo), true), ("sem este app", menos(&nome), false), ("nada", None, false), ("sem outro app", menos("nenhum destes"), true)];
    let mut erros = vec![];
    for (de, antes, _) in &modos {
        for (para, depois, passa) in &modos {
            c.escolher(antes.clone());
            sleep(Duration::from_millis(700));
            c.escolher(depois.clone());
            // O que já estava na fila da mesa, e a volta da captura.
            sleep(Duration::from_millis(if *passa { 700 } else { 200 }));
            let [_, o] = tons(&recebe);
            println!("{de} -> {para}: {o:.3}");
            if (*passa && o < 0.8) || (!*passa && o > 0.) {
                erros.push(format!("{de} -> {para}: {o:.3}"));
            }
        }
    }
    outro.kill().unwrap();
    outro.wait().unwrap();
    assert!(erros.is_empty(), "{erros:?}");
}
