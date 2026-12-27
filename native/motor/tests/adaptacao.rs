mod comum;

use comum::{NAV, Navegador, UM_POR_VEZ, medir, relatorio, s, servidor::Servidor, transmitir};
use motor::sessao::Tempos;
use serde_json::json;
use tokio::time::{Instant, sleep};

const OUTRO: &str = "Bia";

fn qualidade(serv: &Servidor, nome: &str, tier: &str, idle: bool) {
    serv.mandar(
        nome,
        json!({"type":"teste","sinal":"quality","extra":{"tier":tier,"idle":idle}}),
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn troca_de_nivel_sem_travar() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["largura"] == 1920).await;
    sleep(s(3)).await;
    // A conta do navegador é a soma desde o começo: sem separar, não dá para saber onde parou.
    let congelado = async || relatorio(&serv, NAV, s(1), |_| true).await["congelado_ms"].as_f64().unwrap();
    let mut antes = congelado().await;
    println!("ao entrar: congelado {antes} ms");
    for (tier, largura) in [
        ("576p30", 1024),
        ("1080p60", 1920),
        ("576p30", 1024),
        ("1080p60", 1920),
    ] {
        let t0 = Instant::now();
        qualidade(&serv, NAV, tier, false);
        relatorio(&serv, NAV, s(5), |r| r["largura"] == largura).await;
        let levou = t0.elapsed();
        sleep(s(3)).await;
        let agora = congelado().await;
        println!("{tier} em {levou:?}, congelado {} ms", agora - antes);
        antes = agora;
    }
    let r = relatorio(&serv, NAV, s(1), |_| true).await;
    println!(
        "congelado_ms {}, perdidos {}",
        r["congelado_ms"], r["perdidos"]
    );
    assert!(r["congelado_ms"].as_f64().unwrap() <= 500.0, "{r}");
}

#[tokio::test(flavor = "multi_thread")]
async fn pausa_de_30_s_volta() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let t = transmitir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["quadros"].as_u64() > Some(60)).await;
    qualidade(&serv, NAV, "1080p60", true);
    sleep(s(2)).await;
    let quadros = async || relatorio(&serv, NAV, s(1), |_| true).await["quadros"].as_u64();
    let (parou, codificados) = (quadros().await, t.codificados(0));
    sleep(s(30)).await;
    assert_eq!(quadros().await, parou, "continuou enviando");
    assert_eq!(t.codificados(0), codificados, "continuou codificando");
    let t0 = Instant::now();
    qualidade(&serv, NAV, "1080p60", false);
    relatorio(&serv, NAV, s(5), |r| r["quadros"].as_u64() > parou).await;
    println!("voltou em {:?}", t0.elapsed());
    // O navegador conta de meio em meio segundo.
    assert!(
        t0.elapsed() < std::time::Duration::from_millis(1500),
        "{:?}",
        t0.elapsed()
    );
}

/// Estes dois precisam da rede de mentira: rode `tests/rede-ruim.sh`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de rede-ruim.sh"]
async fn uma_ruim_nao_estraga_a_outra() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("0.0.0.0", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let (_a, _b) = (
        Navegador::abrir_na_rede(&serv, NAV, "boa"),
        Navegador::abrir_na_rede(&serv, OUTRO, "ruim"),
    );
    for n in [NAV, OUTRO] {
        relatorio(&serv, n, s(30), |r| r["quadros"].as_u64() > Some(0)).await;
    }
    let t0 = Instant::now();
    relatorio(&serv, OUTRO, s(40), |r| r["largura"] == 1024).await;
    println!("desceu em {:?}", t0.elapsed());
    assert!(t0.elapsed() < s(8), "{:?} com imagem ruim", t0.elapsed());
    sleep(s(10)).await;
    let (a, b) = tokio::join!(medir(&serv, NAV, s(20)), medir(&serv, OUTRO, s(20)));
    let (ra, rb) = (
        relatorio(&serv, NAV, s(1), |_| true).await,
        relatorio(&serv, OUTRO, s(1), |_| true).await,
    );
    println!(
        "boa {:.1} quadros/s {ra}\nruim {:.1} quadros/s {rb}",
        a.0, b.0
    );
    assert_eq!(
        (&ra["largura"], &rb["largura"]),
        (&json!(1920), &json!(1024))
    );
    assert!(a.0 >= 55.0, "a boa ficou em {:.1} quadros/s", a.0);
    assert!(b.0 >= 25.0, "a ruim ficou em {:.1} quadros/s", b.0);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "precisa de rede-ruim.sh"]
async fn troca_de_rede() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("0.0.0.0", 0).await.unwrap();
    let t = transmitir(&serv, Tempos::default()).await;
    let _a = Navegador::abrir_na_rede(&serv, NAV, "boa");
    relatorio(&serv, NAV, s(30), |r| r["quadros"].as_u64() > Some(120)).await;
    let ofertas = |s: &Servidor| {
        s.recebidas("signal")
            .into_iter()
            .filter(|v| v["data"]["kind"] == "offer")
            .collect::<Vec<_>>()
    };
    assert_eq!(ofertas(&serv).len(), 1);
    let ip = |a: &[&str]| {
        assert!(
            std::process::Command::new("ip")
                .args(a)
                .status()
                .unwrap()
                .success()
        )
    };
    ip(&["addr", "del", "10.9.2.1/24", "dev", "ruim0"]);
    sleep(s(2)).await;
    assert_eq!(
        ofertas(&serv).len(),
        1,
        "sumiu um endereço que ninguém usava"
    );
    ip(&["addr", "add", "10.9.1.9/24", "dev", "boa0"]);
    ip(&["addr", "del", "10.9.1.1/24", "dev", "boa0"]);
    let t0 = Instant::now();
    // Conexão nova recomeça a contagem de quadros.
    relatorio(&serv, NAV, s(30), |r| {
        r["estado"] == "connected" && (1..60).contains(&r["quadros"].as_u64().unwrap_or(0))
    })
    .await;
    println!("voltou em {:?}", t0.elapsed());
    assert!(t0.elapsed() < s(3), "{:?}", t0.elapsed());
    let o = ofertas(&serv);
    assert_eq!(o.len(), 2);
    assert_ne!(
        o[1]["data"]["iceRestart"], true,
        "o webrtcbin não sabe reiniciar o caminho"
    );
    assert_eq!(t.vivos(), 1);
}
