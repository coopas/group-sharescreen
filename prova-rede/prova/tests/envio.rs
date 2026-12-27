mod comum;

use comum::{Navegador, SALA, UM_POR_VEZ, medir, relatorio, servidor::Servidor};
use prova::{
    encoder::{Fonte, FonteAudio},
    emissor::Ice,
    niveis::por_nome,
    sessao::*,
    transmissao::*,
};
use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tokio::time::{Instant, sleep};

const NAV: &str = "Ana";

fn s(n: u64) -> Duration {
    Duration::from_secs(n)
}

async fn transmitir(serv: &Servidor, tempos: Tempos) -> Transmissao {
    let c = Config {
        url: serv.url(),
        nome: "Prova Rust".into(),
        sala: SALA.into(),
        captcha: Arc::new(|| Box::pin(async { Ok("t".to_owned()) })),
        tempos: tempos.clone(),
    };
    let (sessao, eventos) = Sessao::abrir(c).await.unwrap();
    Transmissao::abrir(
        sessao,
        eventos,
        Opcoes {
            canal: "screen".into(),
            fonte: Fonte::Teste,
            som: Some(FonteAudio::Teste),
            escolhido: por_nome("1080p60").unwrap(),
            texto: false,
            ice: Ice::default(),
            tempos,
        },
    )
    .unwrap()
}

fn sinais(serv: &Servidor, kind: &str) -> Vec<Value> {
    serv.recebidas("signal").into_iter().map(|v| v["data"].clone()).filter(|d| d["role"] == "broadcaster" && d["kind"] == kind).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn chrome_recebe_1080p60() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["largura"] == 1920).await;
    // O codificador começa em 1500 kbps e sobe em 1,5 s.
    sleep(s(3)).await;
    let (fps, congelado, r) = medir(&serv, NAV, s(10)).await;
    println!("{fps:.1} quadros/s; {r}");
    assert_eq!((r["largura"].as_u64(), r["altura"].as_u64()), (Some(1920), Some(1080)));
    assert!(fps >= 55.0, "{fps:.1} quadros/s; {r}");
    assert_eq!(congelado, 0, "{r}");
}

#[tokio::test(flavor = "multi_thread")]
async fn som_e_imagem_juntos_no_mesmo_stream() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    let r = relatorio(&serv, NAV, s(30), |r| r["bipes"].as_u64() >= Some(9)).await;
    println!("{r}");
    assert_eq!((r["faixas"].as_u64(), r["streams"].as_u64()), (Some(2), Some(1)));
    assert_eq!(r["estereo"], true);
    let atraso = r["atraso_av_ms"].as_i64().unwrap();
    assert!(atraso.abs() < 80, "som e imagem separados por {atraso} ms");
}

#[tokio::test(flavor = "multi_thread")]
async fn oferta_do_jeito_que_o_navegador_precisa() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["estado"] == "connected").await;
    let sdp = sinais(&serv, "offer")[0]["sdp"]["sdp"].as_str().unwrap().to_owned();
    for parte in [
        " nack\r\n",
        " nack pli\r\n",
        " transport-cc\r\n",
        "rtx/90000",
        "profile-level-id=42e01f",
        "level-asymmetry-allowed=1",
        "packetization-mode=1",
        "sprop-stereo=1",
        "a=group:BUNDLE",
        "a=sendonly",
    ] {
        assert!(sdp.contains(parte), "falta {parte:?} em\n{sdp}");
    }
    let ordem: Vec<_> = serv
        .recebidas("signal")
        .iter()
        .filter(|v| v["data"]["role"] == "broadcaster")
        .map(|v| v["data"]["kind"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ordem[0], "offer");
    assert!(ordem[1..].iter().all(|k| k == "ice"), "{ordem:?}");
    assert!(ordem.len() > 1);
    // Uma conexão, uma oferta: quadro novo com outros parâmetros não pode renegociar.
    sleep(s(3)).await;
    assert_eq!(sinais(&serv, "offer").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn candidato_adiantado_nao_se_perde() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    serv.modo(|m| m.atrasar_resposta = true);
    let _t = transmitir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["estado"] != "sem").await;
    relatorio(&serv, NAV, s(5), |r| r["estado"] == "connected").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_nao_responde_e_refeito() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    serv.modo(|m| m.engolir_resposta = true);
    let conectar = s(3);
    let _t = transmitir(&serv, Tempos { conectar, ..Default::default() }).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    let quando = |n: usize| {
        let serv = serv.clone();
        async move {
            while sinais(&serv, "offer").len() < n {
                sleep(Duration::from_millis(20)).await;
            }
            Instant::now()
        }
    };
    let (a, b) = tokio::time::timeout(s(30), async { (quando(1).await, quando(2).await) }).await.expect("não refez a oferta");
    let passou = b - a;
    assert!(passou >= conectar + s(2) - Duration::from_millis(100), "refez cedo demais: {passou:?}");
    serv.modo(|m| m.engolir_resposta = false);
    relatorio(&serv, NAV, s(20), |r| r["quadros"].as_u64() > Some(30)).await;
}
