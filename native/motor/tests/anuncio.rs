mod comum;

use comum::{NAV, Navegador, medir, s, servidor::Servidor, transmitir};
use motor::{
    anuncio::{Anuncio, Situacao},
    sessao::Tempos,
};
use serde_json::json;
use std::{
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
};
use tokio::time::sleep;

#[tokio::test(flavor = "multi_thread")]
async fn na_pausa_ninguem_recebe_imagem_ate_o_servidor_liberar() {
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    comum::relatorio(&serv, NAV, s(20), |r| r["altura"] == 1080).await;
    serv.mandar(
        "Prova Rust",
        json!({"type":"broadcast-ad-gate","totalSeconds":60}),
    );
    sleep(s(1)).await;
    let (fps, ..) = medir(&serv, NAV, s(3)).await;
    assert_eq!(fps, 0.0, "a imagem para");
    let som = |r: &serde_json::Value| r["soadas"].as_f64().unwrap();
    let antes = som(&comum::relatorio(&serv, NAV, s(1), |_| true).await);
    sleep(s(2)).await;
    assert!(
        som(&comum::relatorio(&serv, NAV, s(1), |_| true).await) > antes,
        "o som segue"
    );
    serv.mandar("Prova Rust", json!({"type":"broadcast-ad-gate-cleared"}));
    sleep(s(2)).await;
    let (fps, ..) = medir(&serv, NAV, s(3)).await;
    assert!(fps > 50.0, "{fps:.0} quadros/s depois de liberar");
}

#[tokio::test(flavor = "multi_thread")]
async fn o_video_do_anuncio_toca_ate_o_fim() {
    let pasta = std::env::temp_dir().join(format!("anuncio-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let feito = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=1920x1080:rate=30",
            "-f",
            "lavfi",
            "-i",
            "sine",
            "-t",
            "3",
        ])
        .args([
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libx264",
            "-c:a",
            "aac",
            "-movflags",
            "+faststart",
        ])
        .arg(pasta.join("v.mp4"))
        .status()
        .unwrap();
    assert!(feito.success());
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    serv.modo(|m| m.pasta = Some(pasta.clone()));
    let n = Arc::new(AtomicU32::new(0));
    let c = n.clone();
    let a = Anuncio::tocar(
        &format!("http://127.0.0.1:{}/arquivo/v.mp4", serv.porta),
        true,
        move |i| {
            assert!(
                i.largura <= 960 && i.largura * 9 == i.altura * 16,
                "{}x{}",
                i.largura,
                i.altura
            );
            c.fetch_add(1, SeqCst);
        },
    )
    .unwrap();
    let mut maior = std::time::Duration::ZERO;
    for _ in 0..100 {
        match a.situacao() {
            Situacao::Tocando { visto } => maior = maior.max(visto),
            Situacao::Falhou => panic!("não tocou"),
            Situacao::Acabou => {
                assert!(maior.as_secs_f64() > 2.5, "{maior:?}");
                assert!(n.load(SeqCst) > 75, "{} quadros", n.load(SeqCst));
                let _ = std::fs::remove_dir_all(&pasta);
                return;
            }
        }
        sleep(std::time::Duration::from_millis(100)).await;
    }
    panic!("não acabou em 10 s");
}
