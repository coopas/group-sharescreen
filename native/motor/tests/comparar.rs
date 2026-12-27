//! Uma medida da régua de imagem. Quem roda é `prova-rede/comparar.sh`.
mod comum;

use comum::{NAV, Navegador, relatorio, s, servidor::Servidor, transmitir_com};
use motor::{encoder::Fonte, niveis::Codec, sessao::Tempos};
use serde_json::json;
use std::{env::var, path::PathBuf};
use tokio::time::sleep;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de comparar.sh"]
async fn uma_medida() {
    let (pasta, cena, quem) = (
        PathBuf::from(var("PASTA").unwrap()),
        var("CENA").unwrap(),
        var("QUEM").unwrap(),
    );
    let serv = Servidor::abrir("0.0.0.0", 0).await.unwrap();
    serv.modo(|m| m.pasta = Some(pasta.clone()));
    // Quem assiste já está na sala: a cena começa junto com o envio.
    let _v = Navegador::abrir_na_rede(&serv, NAV, "ruim");
    relatorio(&serv, NAV, s(20), |_| true).await;
    let (mut _app, mut _nav) = (None, None);
    if quem.starts_with("prova") {
        _app = Some(
            transmitir_com(&serv, Tempos::default(), |o| {
                o.fonte = Some(Fonte::Arquivo(pasta.join(format!("{cena}.h264"))));
                o.som = None;
                o.texto = cena == "texto";
                o.codec = if quem == "prova-av1" {
                    Codec::Av1
                } else {
                    Codec::H264
                };
            })
            .await,
        );
    } else {
        _nav = Some(Navegador::abrir_no_meio(
            &serv,
            "Bia",
            &format!("&envia=screen&cena={cena}&modo={quem}"),
        ));
    }
    relatorio(&serv, NAV, s(20), |r| r["quadros"].as_u64() > Some(0)).await;
    sleep(s(15)).await;
    let a = relatorio(&serv, NAV, s(1), |_| true).await;
    serv.mandar(
        NAV,
        json!({"type":"teste","captura":{"ms":20000,"quadros":60}}),
    );
    let b = relatorio(&serv, NAV, s(120), |r| r["colhido"].is_object()).await;
    let kbps = |x: &serde_json::Value| {
        (
            x["bytes"].as_f64().unwrap() * 8.0 / 1000.0,
            x["t"].as_f64().unwrap() / 1000.0,
        )
    };
    let ((k0, t0), (k1, t1)) = (kbps(&a), kbps(&b));
    let c = &b["colhido"];
    let larguras = c["larguras"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(l, n)| format!("{l}:{n}"))
        .collect::<Vec<_>>()
        .join(",");
    println!(
        "MEDIDA {:.1} {:.0} {larguras} {} {}",
        c["vistos"].as_f64().unwrap() / 20.0,
        (k1 - k0) / (t1 - t0),
        b["decodificador"].as_str().unwrap_or("-").replace(' ', "_"),
        b["envia_codificador"]
    );
}
