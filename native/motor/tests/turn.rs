mod comum;

use comum::{
    NAV, Navegador, SALA, UM_POR_VEZ, medir, relatorio, s, servidor::Servidor, transmitir_com,
};
use motor::{conexao::Ice, niveis::por_nome, receptor::Plateia, sessao::*};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, UdpSocket},
    process::{Child, Command, Stdio},
    sync::Arc,
};
use tokio::time::{Instant, sleep};

/// TURN no endereço da rede local: o Chrome não usa um em 127.0.0.1.
struct Turn {
    processo: Child,
    ip: IpAddr,
    porta: u16,
    senha: String,
}

impl Turn {
    fn abrir() -> Self {
        let ip = if_addrs::get_if_addrs()
            .unwrap()
            .into_iter()
            .filter(|i| {
                !i.is_loopback()
                    && i.ip().is_ipv4()
                    && !i.name.starts_with("docker")
                    && !i.name.starts_with("br-")
            })
            .map(|i| i.ip())
            .next()
            .expect("precisa de uma rede local");
        let porta = UdpSocket::bind((ip, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let senha = format!("{:x}", rand::random::<u64>());
        let processo = Command::new("turnserver")
            .args([
                "-c",
                concat!(env!("CARGO_MANIFEST_DIR"), "/../turn.conf"),
                "-l",
                "/dev/null",
            ])
            .args([
                "-L",
                &ip.to_string(),
                "-E",
                &ip.to_string(),
                "-p",
                &porta.to_string(),
            ])
            .args(["-u", &format!("prova:{senha}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("turnserver não abriu");
        Self {
            processo,
            ip,
            porta,
            senha,
        }
    }

    fn ice(&self, transporte: &str) -> Ice {
        let t = format!(
            "turn://prova:{}@{}:{}?transport={transporte}",
            self.senha, self.ip, self.porta
        );
        Ice {
            stun: None,
            turn: vec![t],
            so_turn: true,
        }
    }

    fn pagina(&self, transporte: &str) -> String {
        format!(
            "&relay=1&usuario=prova&senha={}&turn=turn:{}:{}%3Ftransport={transporte}",
            self.senha, self.ip, self.porta
        )
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
        // Ele abre um registro ali antes de ler que não deve.
        if let Ok(d) = std::fs::read_dir("/var/tmp") {
            let nosso = format!("turn_{}_", self.processo.id());
            d.flatten()
                .filter(|f| f.file_name().to_string_lossy().starts_with(&nosso))
                .for_each(|f| drop(std::fs::remove_file(f.path())));
        }
    }
}

fn rotas(serv: &Servidor) -> Vec<Value> {
    serv.recebidas("signal")
        .into_iter()
        .map(|v| v["data"].clone())
        .filter(|d| d["kind"] == "route")
        .collect()
}

async fn conecta_so_por_turn(transporte: &str) {
    let _um = UM_POR_VEZ.lock().await;
    let turn = Turn::abrir();
    {
        let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
        let t = transmitir_com(&serv, Tempos::default(), |o| o.ice = turn.ice(transporte)).await;
        let _n = Navegador::abrir(&serv, NAV, &turn.pagina(transporte));
        relatorio(&serv, NAV, s(25), |r| {
            r["largura"] == 1920 && r["relay"] == true
        })
        .await;
        sleep(s(3)).await;
        let (fps, _, _) = medir(&serv, NAV, s(10)).await;
        println!(
            "envio por TURN {transporte}: {fps:.1} quadros/s, {} kbps",
            t.kbps(0)
        );
        assert!(fps >= 55.0, "{fps:.1} quadros/s");
        assert!(t.kbps(0) <= 4000, "{} kbps por TURN", t.kbps(0));
    }
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let config = Config {
        conta: None,
        confirmar: false,
        url: serv.url(),
        nome: "Prova Rust".into(),
        sala: SALA.into(),
        captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
        tempos: Tempos::default(),
    };
    let (sessao, eventos) = Sessao::abrir(config).await.unwrap();
    let p = Plateia::abrir(sessao, eventos, turn.ice(transporte), Tempos::default());
    let _n = Navegador::abrir(
        &serv,
        NAV,
        &format!("{}&envia=screen", turn.pagina(transporte)),
    );
    let ver = || p.pessoas().first().and_then(|x| p.numeros(&x.id, "screen"));
    let t0 = Instant::now();
    while ver().is_none_or(|n| n.largura != 1280) {
        assert!(t0.elapsed() < s(30), "{:?}", ver());
        sleep(s(1) / 10).await;
    }
    let antes = ver().unwrap().quadros;
    sleep(s(10)).await;
    let fps = (ver().unwrap().quadros - antes) as f64 / 10.0;
    println!("recepção por TURN {transporte}: {fps:.1} quadros/s");
    assert!(fps >= 25.0, "{fps:.1} quadros/s de 30");
    // Quem transmite não enxerga a nossa ponta: é preciso avisar.
    assert_eq!(
        rotas(&serv)
            .iter()
            .map(|r| &r["cloudflare"])
            .collect::<Vec<_>>(),
        [&json!(true)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn conecta_so_por_turn_udp() {
    conecta_so_por_turn("udp").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn conecta_so_por_turn_tcp() {
    conecta_so_por_turn("tcp").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn aviso_de_rota() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let t = transmitir_com(&serv, Tempos::default(), |o| {
        o.escolhido = por_nome("1440p60").unwrap()
    })
    .await;
    let _n = Navegador::abrir(&serv, NAV, "&tier=1440p60");
    relatorio(&serv, NAV, s(20), |r| r["largura"] == 2560).await;
    let avisar = |v: bool| {
        serv.mandar(
            NAV,
            json!({"type":"teste","sinal":"route","extra":{"cloudflare":v}}),
        )
    };
    avisar(true);
    relatorio(&serv, NAV, s(5), |r| r["largura"] == 1920).await;
    sleep(s(2)).await;
    println!("{} kbps", t.kbps(1));
    assert!(t.kbps(1) <= 4000, "{} kbps", t.kbps(1));
    avisar(false);
    relatorio(&serv, NAV, s(5), |r| r["largura"] == 2560).await;
}
