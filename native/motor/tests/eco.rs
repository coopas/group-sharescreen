//! Eco medido sem alto-falante: a "sala" é uma conta, e a saída de som vai para lugar nenhum.
use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;
use motor::{
    encoder::{acertar_relogio, agora, voz},
    saida::{Destino, Saida},
};
use std::{ops::Range, sync::Mutex, time::Duration};

const HZ: usize = 48_000;
const BLOCO: usize = HZ / 100;

/// Gravações de voz que vêm com o sistema (alsa-utils), 48 kHz mono, em sequência até dar o tempo.
fn voz_gravada(nomes: &[&str], segundos: usize) -> Vec<f64> {
    let mut v = vec![];
    for n in nomes.iter().cycle() {
        let b = std::fs::read(format!("/usr/share/sounds/alsa/{n}.wav")).unwrap();
        let dados = b.windows(4).position(|w| w == b"data").unwrap() + 8;
        v.extend(
            b[dados..]
                .as_chunks()
                .0
                .iter()
                .map(|a| i16::from_le_bytes(*a) as f64 / 32768.0),
        );
        if v.len() >= segundos * HZ {
            v.truncate(segundos * HZ);
            return v;
        }
    }
    unreachable!()
}

fn db(a: f64, b: f64) -> f64 {
    10.0 * (a / b).log10()
}

fn energia(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64
}

fn quadro(v: &[f64], pts: gst::ClockTime) -> gst::Buffer {
    let b: Vec<u8> = v
        .iter()
        .flat_map(|x| ((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut b = gst::Buffer::from_slice(b);
    b.get_mut().unwrap().set_pts(pts);
    b.get_mut()
        .unwrap()
        .set_duration(gst::ClockTime::from_mseconds(10));
    b
}

/// O que sai do microfone tratado quando a sala fala `longe` e a pessoa fala `perto`.
/// Devolve o que entrou no microfone e o que saiu, alinhados em passos de 10 ms.
fn conversar(longe: &[f64], perto: &[f64], eco: bool) -> (Vec<f64>, Vec<f64>) {
    gst::init().unwrap();
    let saida = Saida::nova(Destino::Nenhum).unwrap();
    let entrada = saida.entrada(1).unwrap();
    let mic = gst::parse::launch(&format!(
        "appsrc name=mic is-live=true format=time caps=audio/x-raw,format=S16LE,rate=48000,channels=1,layout=interleaved \
         ! clocksync ! {} ! appsink name=fim sync=false",
        voz(eco)
    ))
    .unwrap()
    .downcast::<gst::Pipeline>()
    .unwrap();
    acertar_relogio(&mic);
    let (src, fim): (gst_app::AppSrc, gst_app::AppSink) = (
        mic.by_name("mic").unwrap().downcast().unwrap(),
        mic.by_name("fim").unwrap().downcast().unwrap(),
    );
    mic.set_state(gst::State::Playing).unwrap();
    std::thread::sleep(Duration::from_millis(300));

    // O som sai da caixa depois da espera da mesa, e volta ao microfone 80 ms depois, 10 dB mais baixo.
    let atraso = (saida.latencia().mseconds() as usize + 80) * HZ / 1000;
    let volta = 10f64.powf(-10.0 / 20.0);
    let entrou: Vec<f64> = (0..longe.len())
        .map(|i| {
            perto[i]
                + if i >= atraso {
                    longe[i - atraso] * volta
                } else {
                    0.0
                }
        })
        .collect();
    let t0 = agora() + gst::ClockTime::from_mseconds(50);
    let hora = |i: usize| t0 + gst::ClockTime::from_mseconds(10 * i as u64);
    let blocos = longe.len() / BLOCO;
    for i in 0..blocos {
        while agora() + gst::ClockTime::from_mseconds(40) < hora(i) {
            std::thread::sleep(Duration::from_millis(1));
        }
        let r = i * BLOCO..(i + 1) * BLOCO;
        entrada.tocar(quadro(&longe[r.clone()], hora(i)));
        src.push_buffer(quadro(&entrou[r], hora(i))).unwrap();
    }
    let mut saiu = vec![0.0; longe.len()];
    while let Some(a) = fim.try_pull_sample(gst::ClockTime::from_mseconds(300)) {
        let b = a.buffer().unwrap();
        let Some(ms) = b.pts().and_then(|p| p.checked_sub(t0)) else {
            continue;
        };
        let de = (ms.nseconds() as f64 / 1e9 * HZ as f64).round() as usize;
        for (i, x) in b.map_readable().unwrap().as_chunks().0.iter().enumerate() {
            if let Some(s) = saiu.get_mut(de + i) {
                *s = i16::from_le_bytes(*x) as f64 / 32768.0;
            }
        }
    }
    mic.set_state(gst::State::Null).unwrap();
    (entrou, saiu)
}

/// Quanto da voz `perto` sobrou em `saiu`, procurando o melhor alinhamento em até 40 ms.
fn sobrou(perto: &[f64], saiu: &[f64]) -> f64 {
    let melhor = (0..HZ * 40 / 1000)
        .step_by(4)
        .map(|d| {
            perto
                .iter()
                .zip(&saiu[d..])
                .map(|(a, b)| a * b)
                .sum::<f64>()
        })
        .fold(0.0, f64::max);
    20.0 * (melhor / perto.iter().map(|x| x * x).sum::<f64>()).log10()
}

/// O cancelador acha a mesa pelo nome: duas ao mesmo tempo se confundiriam.
static UMA_MESA: Mutex<()> = Mutex::new(());

#[test]
fn eco_medido() {
    let _uma = UMA_MESA.lock().unwrap_or_else(|e| e.into_inner());
    let mut longe = voz_gravada(&["Front_Left", "Rear_Right", "Side_Left"], 19);
    let mut perto = voz_gravada(&["Front_Center"], 19);
    perto[..9 * HZ].fill(0.0);
    longe[13 * HZ..].fill(0.0);
    let (so_eco, juntos, so_voz) = (5 * HZ..9 * HZ, 9 * HZ..13 * HZ, 14 * HZ..18 * HZ);

    let (entrou, saiu) = conversar(&longe, &perto, true);
    let menos = db(
        energia(&entrou[so_eco.clone()]),
        energia(&saiu[so_eco.clone()]),
    );
    // O filtro de graves gira a fase da voz sem abaixá-la: a comparação é com a voz sozinha, também tratada.
    let perda = |r: Range<usize>| sobrou(&perto[r.clone()], &saiu[r.start..]);
    let (sozinha, junto) = (perda(so_voz), perda(juntos));
    println!(
        "eco {menos:.1} dB menor; voz: {sozinha:.1} dB sozinha, {junto:.1} dB por cima do eco"
    );
    assert!(menos >= 20.0, "eco só {menos:.1} dB menor");
    assert!(
        sozinha - junto < 5.0,
        "falar por cima do eco custa {:.1} dB",
        sozinha - junto
    );

    // Sem o cancelador o eco passa: é o que prova que a medida mede alguma coisa.
    let (entrou, saiu) = conversar(&longe, &perto, false);
    let menos = db(energia(&entrou[so_eco.clone()]), energia(&saiu[so_eco]));
    println!("sem cancelador: {menos:.1} dB");
    assert!(menos < 10.0, "{menos:.1} dB");
}

#[test]
fn gente_entra_e_sai_da_mesa() {
    let _uma = UMA_MESA.lock().unwrap_or_else(|e| e.into_inner());
    let saida = Saida::nova(Destino::Nenhum).unwrap();
    let fica = saida.entrada(1).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let t0 = agora();
    let mut antes = 0.0;
    for i in 0..500u64 {
        let hora = t0 + gst::ClockTime::from_mseconds(10 * i);
        while agora() < hora {
            std::thread::sleep(Duration::from_millis(1));
        }
        fica.tocar(quadro(&[0.1; BLOCO], hora));
        if i % 10 == 0 {
            let passa = saida.entrada(2).unwrap();
            passa.tocar(quadro(&[0.0; 2 * BLOCO], hora));
        }
        if i == 100 {
            antes = saida.energia();
        }
    }
    // Quatro segundos de 0,1 nos dois lados. Quem fica não pode ter falha por causa de quem passa.
    let (veio, certo) = (saida.energia() - antes, 4.0 * HZ as f64 * 2.0 * 0.01);
    println!("{:.1}% do som", veio / certo * 100.0);
    assert!(
        (0.98..1.02).contains(&(veio / certo)),
        "{:.1}% do som",
        veio / certo * 100.0
    );
}
