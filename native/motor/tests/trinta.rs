//! Trinta pessoas com o microfone aberto. Rode com `--release -- --ignored`.
mod comum;

use comum::{SALA, s, servidor::Servidor};
use motor::{
    conexao::Ice,
    encoder::FonteAudio,
    niveis::por_nome,
    receptor::Plateia,
    sessao::*,
    transmissao::{Opcoes, Transmissao},
};
use std::{process::Command, sync::Arc, time::Duration};
use tokio::time::{Instant, sleep};

const EU: &str = "Prova Rust";

/// Segundos de processador gastos por este processo, e memória em MB.
fn gasto() -> (f64, f64) {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let c: Vec<_> = stat[stat.rfind(')').unwrap() + 2..].split(' ').collect();
    let ticks: f64 = c[11].parse::<f64>().unwrap() + c[12].parse::<f64>().unwrap();
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let kb = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .unwrap()
        .trim()
        .trim_end_matches(" kB")
        .parse::<f64>()
        .unwrap();
    (ticks / 100.0, kb / 1024.0)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "um minuto e muito processador"]
async fn trinta_microfones() {
    let quantas: usize = std::env::var("PESSOAS").map_or(30, |v| v.parse().unwrap());
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let config = Config {
        conta: None,
        confirmar: false,
        url: serv.url(),
        nome: EU.into(),
        sala: SALA.into(),
        captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
        tempos: Tempos::default(),
    };
    let (sessao, eventos) = Sessao::abrir(config).await.unwrap();
    let [a, b] = repartir(eventos, 2).try_into().unwrap();
    let o = Opcoes {
        canal: "mic".into(),
        fonte: None,
        som: Some(FonteAudio::Teste),
        escolhido: por_nome("1080p60").unwrap(),
        teto_kbps: None,
        texto: false,
        codec: Default::default(),
        ice: Ice::default(),
        tempos: Tempos::default(),
        parados: Default::default(),
    };
    let t = Transmissao::abrir(sessao.clone(), a, o).unwrap();
    let p = Plateia::abrir(sessao, b, Ice::default(), Tempos::default());
    let mut gente = Command::new(env!("CARGO_BIN_EXE_gente"))
        .args([&serv.url(), SALA, EU])
        .args(vec!["mic+ve"; quantas])
        .spawn()
        .unwrap();

    let t0 = Instant::now();
    while (t.ligados(), p.ligados()) != (quantas, quantas) {
        if t0.elapsed() > s(40) {
            let _ = gente.kill();
            panic!(
                "em 40 s ligaram {} envios e {} recepções de {quantas}",
                t.ligados(),
                p.ligados()
            );
        }
        sleep(Duration::from_millis(50)).await;
    }
    let ligou = t0.elapsed();
    sleep(s(5)).await;
    let ((cpu0, _), c0, t0) = (gasto(), t.som_codificado(), Instant::now());
    let mut pior = (quantas, quantas);
    for _ in 0..60 {
        sleep(s(1)).await;
        pior = (pior.0.min(t.ligados()), pior.1.min(p.ligados()));
    }
    let ((cpu1, mb), passou) = (gasto(), t0.elapsed().as_secs_f64());
    let nucleo = (cpu1 - cpu0) / passou * 100.0;
    let pacotes = (t.som_codificado() - c0) as f64 / passou;
    let mudos = p
        .pessoas()
        .iter()
        .filter(|x| {
            p.numeros(&x.id, "mic")
                .is_none_or(|n| n.energia_audio == 0.0)
        })
        .count();
    let _ = gente.kill();
    let _ = gente.wait();
    println!(
        "{quantas} pessoas: ligaram em {ligou:?}; {nucleo:.1}% de um núcleo, {mb:.0} MB; menor número de ligações {pior:?}; {pacotes:.1} pacotes codificados/s; mudos {mudos}"
    );
    assert!(ligou < s(15), "{ligou:?}");
    assert_eq!((pior, mudos), ((quantas, quantas), 0));
    assert!(
        (49.0..=51.0).contains(&pacotes),
        "o som deve ser codificado uma vez só: {pacotes:.1} pacotes/s"
    );
    assert!(nucleo < 60.0 && mb < 300.0, "{nucleo:.1}% e {mb:.0} MB");
}
