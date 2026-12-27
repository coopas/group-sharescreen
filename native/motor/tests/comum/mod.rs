#![allow(dead_code)]

pub mod servidor;

use motor::{
    conexao::Ice,
    encoder::{Fonte, FonteAudio},
    niveis::por_nome,
    sessao::*,
    transmissao::*,
};
use serde_json::Value;
use servidor::Servidor;
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    time::Duration,
};
use tokio::{sync::Mutex, time::sleep};

pub const SALA: &str = "priv-teste-000001";
pub const NAV: &str = "Ana";

pub fn s(n: u64) -> Duration {
    Duration::from_secs(n)
}

/// A placa de vídeo e o processador são um só: um teste com navegador por vez.
pub static UM_POR_VEZ: Mutex<()> = Mutex::const_new(());

/// Chrome isolado, sem janela e **sempre mudo**.
pub struct Navegador {
    processo: Child,
    perfil: PathBuf,
}

const FIREFOX: &str = r#"
user_pref("media.volume_scale", "0.0");
user_pref("media.autoplay.default", 0);
user_pref("media.autoplay.blocking_policy", 0);
user_pref("media.peerconnection.ice.obfuscate_host_addresses", false);
user_pref("media.peerconnection.ice.loopback", true);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.aboutwelcome.enabled", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);
user_pref("app.normandy.enabled", false);
"#;

impl Navegador {
    /// Firefox sem janela e sem som. Perfil novo pode levar um tempo baixando o decodificador H.264.
    pub fn abrir_firefox(s: &Servidor, nome: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let perfil = std::env::temp_dir().join(format!(
            "prova-firefox-{}-{}",
            std::process::id(),
            N.fetch_add(1, SeqCst)
        ));
        std::fs::create_dir_all(&perfil).unwrap();
        std::fs::write(perfil.join("user.js"), FIREFOX).unwrap();
        let processo = Command::new("firefox")
            .args(["--headless", "--no-remote", "--profile"])
            .arg(&perfil)
            .arg(format!(
                "http://127.0.0.1:{}/pagina.html?sala={SALA}&nome={nome}",
                s.porta
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("firefox não abriu");
        Self { processo, perfil }
    }

    pub fn abrir(s: &Servidor, nome: &str, extra: &str) -> Self {
        Self::chrome(
            Command::new("google-chrome-stable"),
            "127.0.0.1",
            s,
            nome,
            extra,
        )
    }

    /// Chrome em um espaço de rede de `rede-ruim.sh`. O isolamento próprio dele não funciona ali dentro.
    pub fn abrir_na_rede(s: &Servidor, nome: &str, rede: &str) -> Self {
        let mut c = Command::new("ip");
        c.args([
            "netns",
            "exec",
            rede,
            "google-chrome-stable",
            "--no-sandbox",
        ]);
        Self::chrome(c, "10.9.9.1", s, nome, "")
    }

    /// Fora dos espaços de rede, mas dentro de `rede-ruim.sh`.
    pub fn abrir_no_meio(s: &Servidor, nome: &str, extra: &str) -> Self {
        let mut c = Command::new("google-chrome-stable");
        c.arg("--no-sandbox");
        Self::chrome(c, "127.0.0.1", s, nome, extra)
    }

    fn chrome(mut comando: Command, host: &str, s: &Servidor, nome: &str, extra: &str) -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let perfil = std::env::temp_dir().join(format!(
            "prova-chrome-{}-{}",
            std::process::id(),
            N.fetch_add(1, SeqCst)
        ));
        let processo = comando
            .args([
                "--headless=new",
                "--mute-audio",
                "--autoplay-policy=no-user-gesture-required",
                "--use-fake-device-for-media-stream",
                "--use-fake-ui-for-media-stream",
                "--disable-features=WebRtcHideLocalIpsWithMdns",
                "--no-first-run",
                "--no-default-browser-check",
                "--window-size=1280,720",
            ])
            .arg(format!("--user-data-dir={}", perfil.display()))
            .arg(format!(
                "http://{host}:{}/pagina.html?sala={SALA}&nome={nome}{extra}",
                s.porta
            ))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("google-chrome-stable não abriu");
        Self { processo, perfil }
    }
}

impl Drop for Navegador {
    fn drop(&mut self) {
        let _ = self.processo.kill();
        let _ = self.processo.wait();
        for _ in 0..20 {
            if std::fs::remove_dir_all(&self.perfil).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Último relatório deste navegador que atende à condição, ou o motivo de não haver.
pub async fn relatorio(
    s: &Servidor,
    nome: &str,
    limite: Duration,
    f: impl Fn(&Value) -> bool,
) -> Value {
    let mut ultimo = Value::Null;
    for _ in 0..limite.as_millis() / 50 {
        if let Some(r) = s
            .recebidas("relatorio")
            .into_iter()
            .rev()
            .find(|r| r["nome"] == nome)
        {
            assert_ne!(
                r["tem_h264"], false,
                "navegador sem H.264: não é falha do envio"
            );
            if f(&r) {
                return r;
            }
            ultimo = r;
        }
        sleep(Duration::from_millis(50)).await;
    }
    panic!("{nome} não chegou lá em {limite:?}; último relatório: {ultimo}");
}

/// Quadros por segundo e congelamento em uma janela de tempo.
pub async fn medir(s: &Servidor, nome: &str, janela: Duration) -> (f64, u64, Value) {
    let a = relatorio(s, nome, Duration::from_secs(1), |_| true).await;
    let ate = a["t"].as_f64().unwrap() + janela.as_millis() as f64;
    let b = relatorio(s, nome, janela * 2, |r| r["t"].as_f64().unwrap() >= ate).await;
    let d = |c: &str| b[c].as_f64().unwrap() - a[c].as_f64().unwrap();
    (d("quadros") * 1000.0 / d("t"), d("congelado_ms") as u64, b)
}

/// Transmite a imagem de teste em 1080p60, com som, para a sala dos testes.
pub async fn transmitir(serv: &Servidor, tempos: Tempos) -> Transmissao {
    transmitir_de(serv, tempos, Fonte::Teste).await
}

pub async fn transmitir_de(serv: &Servidor, tempos: Tempos, fonte: Fonte) -> Transmissao {
    transmitir_com(serv, tempos, |o| o.fonte = Some(fonte)).await
}

pub async fn transmitir_com(
    serv: &Servidor,
    tempos: Tempos,
    muda: impl FnOnce(&mut Opcoes),
) -> Transmissao {
    let c = Config {
        conta: None,
        confirmar: false,
        url: serv.url(),
        nome: "Prova Rust".into(),
        sala: SALA.into(),
        captcha: Arc::new(|| Box::pin(async { Ok("t".to_owned()) })),
        tempos,
    };
    let (sessao, eventos) = Sessao::abrir(c).await.unwrap();
    let mut o = Opcoes {
        canal: "screen".into(),
        fonte: Some(Fonte::Teste),
        som: Some(FonteAudio::Teste),
        escolhido: por_nome("1080p60").unwrap(),
        teto_kbps: None,
        texto: false,
        codec: Default::default(),
        ice: Ice::default(),
        tempos,
        parados: Default::default(),
    };
    muda(&mut o);
    Transmissao::abrir(sessao, eventos, o).unwrap()
}
