//! A verificação e o login do Go Live, sempre nas páginas oficiais, em um programa à parte ao lado deste.

use anyhow::{Context, Result, bail};
use motor::sessao::Captcha;
use std::{path::PathBuf, process::{Output, Stdio}, sync::Arc};

fn programa() -> Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(format!("golive-captcha{}", std::env::consts::EXE_SUFFIX)))
}

fn ler(r: Output) -> Result<String> {
    // O carregador do Linux sai com 127 quando falta uma biblioteca.
    if cfg!(target_os = "linux") && r.status.code() == Some(127) {
        bail!("Falta o WebKitGTK 4.1 neste computador. Instale o pacote webkit2gtk-4.1 e tente de novo.");
    }
    if r.status.code() == Some(FECHOU) {
        bail!("A janela foi fechada antes de terminar.");
    }
    if !r.status.success() {
        bail!("a verificação não terminou");
    }
    let v: serde_json::Value = serde_json::from_slice(&r.stdout)?;
    Ok(v["token"].as_str().context("a verificação não terminou")?.to_owned())
}

/// `SAIDA_FECHOU` do programa da verificação.
const FECHOU: i32 = 5;

/// Largar o fio fecha a verificação, mesmo que seja porque o app caiu.
pub type Fio = std::process::ChildStdin;

pub struct Verificacao(std::process::Child);

impl Verificacao {
    /// Espera a pessoa terminar. Chame fora da linha da interface.
    pub fn esperar(self) -> Result<String> {
        ler(self.0.wait_with_output()?)
    }
}

/// A página de login do site, com tudo o que ela oferece. Entrega a sessão.
pub fn login() -> Result<(Fio, Verificacao)> {
    let mut c = std::process::Command::new(programa()?);
    c.args(["--entrar", "--junto"]);
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::pacote::limpar(&mut c);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, SEM_TERMINAL);
    let mut filho = c.spawn().context("não consegui abrir a janela de login")?;
    let fio = filho.stdin.take().context("janela sem entrada")?;
    Ok((fio, Verificacao(filho)))
}

/// Para a entrada na sala: desistir da entrada fecha a verificação junto.
pub fn da_sala() -> Captcha {
    Arc::new(|| {
        Box::pin(async {
            let mut c = tokio::process::Command::new(programa()?);
            c.args(["--action", "join_room", "--lang", "pt", "--junto"]).kill_on_drop(true);
            c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            crate::pacote::limpar(c.as_std_mut());
            #[cfg(windows)]
            c.creation_flags(SEM_TERMINAL);
            let mut filho = c.spawn().context("não consegui abrir a verificação")?;
            let _fio = filho.stdin.take();
            ler(filho.wait_with_output().await?)
        })
    })
}

#[cfg(windows)]
const SEM_TERMINAL: u32 = 0x0800_0000;
