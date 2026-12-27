mod comum;

use comum::{NAV, Navegador, UM_POR_VEZ, relatorio, s, servidor::Servidor, transmitir};
use prova::sessao::Tempos;
use serde_json::json;
use tokio::time::{Instant, sleep};

fn qualidade(serv: &Servidor, nome: &str, tier: &str, idle: bool) {
    serv.mandar(nome, json!({"type":"teste","sinal":"quality","extra":{"tier":tier,"idle":idle}}));
}

#[tokio::test(flavor = "multi_thread")]
async fn troca_de_nivel_sem_travar() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _t = transmitir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "");
    relatorio(&serv, NAV, s(20), |r| r["largura"] == 1920).await;
    sleep(s(3)).await;
    for (tier, largura) in [("576p30", 1024), ("1080p60", 1920), ("576p30", 1024), ("1080p60", 1920)] {
        let t0 = Instant::now();
        qualidade(&serv, NAV, tier, false);
        relatorio(&serv, NAV, s(5), |r| r["largura"] == largura).await;
        println!("{tier} em {:?}", t0.elapsed());
        sleep(s(3)).await;
    }
    let r = relatorio(&serv, NAV, s(1), |_| true).await;
    println!("congelado_ms {}, perdidos {}", r["congelado_ms"], r["perdidos"]);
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
    assert!(t0.elapsed() < std::time::Duration::from_millis(1500), "{:?}", t0.elapsed());
}
