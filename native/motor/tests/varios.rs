mod comum;

use comum::{
    NAV, Navegador, UM_POR_VEZ, medir, relatorio, s, servidor::Servidor, transmitir, transmitir_de,
};
use motor::{encoder::Fonte, sessao::Tempos};
use serde_json::json;
use tokio::time::{Instant, sleep};

const OUTRO: &str = "Bia";

#[tokio::test(flavor = "multi_thread")]
async fn duas_pessoas_uma_codificacao() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let t = transmitir(&serv, Tempos::default()).await;
    let (_a, _b) = (
        Navegador::abrir(&serv, NAV, ""),
        Navegador::abrir(&serv, OUTRO, ""),
    );
    for n in [NAV, OUTRO] {
        relatorio(&serv, n, s(20), |r| r["largura"] == 1920).await;
    }
    sleep(s(3)).await;
    let (antes, t0) = (t.codificados(0), Instant::now());
    let (a, b) = tokio::join!(medir(&serv, NAV, s(8)), medir(&serv, OUTRO, s(8)));
    let por_s = (t.codificados(0) - antes) as f64 / t0.elapsed().as_secs_f64();
    println!(
        "{NAV} {:.1}, {OUTRO} {:.1}, codificados {por_s:.1} por segundo",
        a.0, b.0
    );
    assert!(
        a.0 >= 55.0 && b.0 >= 55.0,
        "{:.1} e {:.1} quadros/s",
        a.0,
        b.0
    );
    assert!(
        (55.0..=62.0).contains(&por_s),
        "codificou {por_s:.1} por segundo para duas pessoas"
    );
    assert_eq!(
        (t.codificados(1), t.codificados(2)),
        (0, 0),
        "nível sem ninguém não pode gastar"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_recarrega_volta() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let t = transmitir(&serv, Tempos::default()).await;
    let (_a, _b) = (
        Navegador::abrir(&serv, NAV, ""),
        Navegador::abrir(&serv, OUTRO, ""),
    );
    for n in [NAV, OUTRO] {
        relatorio(&serv, n, s(20), |r| r["quadros"].as_u64() > Some(60)).await;
    }
    // O relógio da página recomeça do zero ao recarregar: é o que separa o aviso novo do antigo.
    sleep(s(4)).await;
    let antiga = relatorio(&serv, NAV, s(1), |_| true).await["t"].as_f64();
    let entradas = serv.recebidas("join").len();
    serv.mandar(NAV, json!({"type":"teste","recarregar":true}));
    while serv.recebidas("join").len() == entradas {
        sleep(std::time::Duration::from_millis(20)).await;
    }
    let r = relatorio(&serv, NAV, s(10), |r| {
        r["t"].as_f64() < antiga && r["quadros"].as_u64() > Some(0) && !r["imagem_ms"].is_null()
    })
    .await;
    println!("voltou em {} ms", r["imagem_ms"]);
    assert!(r["imagem_ms"].as_f64().unwrap() < 3000.0, "{r}");
    assert_eq!(t.vivos(), 2, "a conexão antiga ficou aberta");
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_chega_com_tela_parada_ve_imagem() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir_de(&serv, Tempos::default(), Fonte::TesteParado).await;
    let _a = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["quadros"].as_u64() > Some(0)).await;
    sleep(s(10)).await;
    let _b = Navegador::abrir(&serv, OUTRO, "");
    let r = relatorio(&serv, OUTRO, s(20), |r| !r["imagem_ms"].is_null()).await;
    println!("imagem em {} ms", r["imagem_ms"]);
    assert!(r["imagem_ms"].as_f64().unwrap() < 2000.0, "{r}");
    let (fps, _, _) = medir(&serv, OUTRO, s(4)).await;
    assert!(
        (4.0..=6.0).contains(&fps),
        "tela parada a {fps:.1} quadros/s"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn parar_e_voltar_a_ver() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let t = transmitir(&serv, Tempos::default()).await;
    let _a = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["quadros"].as_u64() > Some(60)).await;
    serv.mandar(NAV, json!({"type":"teste","sinal":"stop"}));
    sleep(s(1)).await;
    let (codificados, r) = (
        t.codificados(0),
        relatorio(&serv, NAV, s(1), |_| true).await,
    );
    sleep(s(5)).await;
    assert_eq!(t.vivos(), 0);
    assert_eq!(
        t.codificados(0),
        codificados,
        "continuou codificando sem ninguém"
    );
    assert_eq!(
        relatorio(&serv, NAV, s(1), |_| true).await["quadros"],
        r["quadros"]
    );

    let ofertas = |s: &Servidor| {
        s.recebidas("signal")
            .iter()
            .filter(|v| v["data"]["kind"] == "offer")
            .count()
    };
    assert_eq!(ofertas(&serv), 1);
    let t0 = Instant::now();
    serv.mandar(NAV, json!({"type":"teste","sinal":"resume"}));
    relatorio(&serv, NAV, s(5), |r| {
        r["estado"] == "connected"
            && r["quadros"].as_u64() > Some(0)
            && r["quadros"].as_u64() < Some(50)
    })
    .await;
    println!("voltou em {:?}", t0.elapsed());
    assert!(t0.elapsed() < s(2), "{:?}", t0.elapsed());
    assert_eq!(ofertas(&serv), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn moderador_tambem_recebe() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let t = transmitir(&serv, Tempos::default()).await;
    let _a = Navegador::abrir(&serv, NAV, "&cargo=moderator");
    relatorio(&serv, NAV, s(20), |r| r["quadros"].as_u64() > Some(30)).await;
    assert_eq!(t.vivos(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn miniatura_de_um_nao_piora_a_tela_do_outro() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let (_a, _b) = (
        Navegador::abrir(&serv, NAV, ""),
        Navegador::abrir(&serv, OUTRO, ""),
    );
    for n in [NAV, OUTRO] {
        relatorio(&serv, n, s(20), |r| r["largura"] == 1920).await;
    }
    serv.mandar(
        OUTRO,
        json!({"type":"teste","sinal":"quality","extra":{"tier":"576p30"}}),
    );
    relatorio(&serv, OUTRO, s(8), |r| r["largura"] == 1024).await;
    sleep(s(2)).await;
    let (a, b) = tokio::join!(medir(&serv, NAV, s(5)), medir(&serv, OUTRO, s(5)));
    println!("{NAV} {:.1}, {OUTRO} {:.1} quadros/s", a.0, b.0);
    let (ra, rb) = (
        relatorio(&serv, NAV, s(1), |_| true).await,
        relatorio(&serv, OUTRO, s(1), |_| true).await,
    );
    assert_eq!(
        (&ra["largura"], &rb["largura"]),
        (&json!(1920), &json!(1024))
    );
    assert!(
        a.0 >= 55.0 && (27.0..=33.0).contains(&b.0),
        "{:.1} e {:.1} quadros/s",
        a.0,
        b.0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn chrome_e_firefox_juntos() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let t = transmitir(&serv, Tempos::default()).await;
    let (_a, _b) = (
        Navegador::abrir(&serv, NAV, ""),
        Navegador::abrir_firefox(&serv, OUTRO),
    );
    relatorio(&serv, NAV, s(20), |r| r["largura"] == 1920).await;
    relatorio(&serv, OUTRO, s(120), |r| r["largura"] == 1920).await;
    sleep(s(3)).await;
    let (a, b) = tokio::join!(medir(&serv, NAV, s(8)), medir(&serv, OUTRO, s(8)));
    println!(
        "Chrome {:.1}, Firefox {:.1} quadros/s; {}",
        a.0,
        b.0,
        relatorio(&serv, OUTRO, s(1), |_| true).await
    );
    assert!(
        a.0 >= 55.0 && b.0 >= 55.0,
        "{:.1} e {:.1} quadros/s",
        a.0,
        b.0
    );
    assert_eq!((t.codificados(1), t.codificados(2)), (0, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn parar_de_mostrar_avisa_a_sala() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let t = transmitir(&serv, Tempos::default()).await;
    let _a = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["quadros"].as_u64() > Some(30)).await;
    drop(t);
    relatorio(&serv, NAV, s(3), |r| r["estado"] == "sem").await;
    let ultimo = serv.recebidas("sharing").pop().unwrap();
    assert_eq!(
        (&ultimo["sharing"], &ultimo["screen"]),
        (&json!(false), &json!(false))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nao_mexe_no_roteador() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let _a = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["quadros"].as_u64() > Some(30)).await;
    // O fio que pede ao roteador para abrir portas (UPnP). O navegador não faz isso, e nós também não.
    let fios = std::fs::read_dir("/proc/self/task").unwrap().flatten();
    let nomes: Vec<_> = fios
        .filter_map(|f| std::fs::read_to_string(f.path().join("comm")).ok())
        .collect();
    assert!(!nomes.iter().any(|n| n.starts_with("gupnp")), "{nomes:?}");
}
