//! A verificação do Go Live, sempre na página oficial, em um programa à parte ao lado deste.

use anyhow::{Context, Result, bail};
use motor::sessao::Captcha;
use std::{path::PathBuf, process::Output, sync::Arc};

fn programa() -> Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(format!("golive-captcha{}", std::env::consts::EXE_SUFFIX)))
}

fn ler(r: Output) -> Result<String> {
    // O carregador do Linux sai com 127 quando falta uma biblioteca.
    if cfg!(target_os = "linux") && r.status.code() == Some(127) {
        bail!("Falta o WebKitGTK 4.1 neste computador. Instale o pacote webkit2gtk-4.1 e tente de novo.");
    }
    if !r.status.success() {
        bail!("a verificação não terminou");
    }
    let v: serde_json::Value = serde_json::from_slice(&r.stdout)?;
    Ok(v["token"].as_str().context("a verificação não terminou")?.to_owned())
}

/// Espera a pessoa terminar. Chame fora da linha da interface.
pub fn pedir(acao: &str) -> Result<String> {
    let mut c = std::process::Command::new(programa()?);
    c.args(["--action", acao, "--lang", "pt"]);
    crate::pacote::limpar(&mut c);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, SEM_TERMINAL);
    ler(c.output().context("não consegui abrir a verificação")?)
}

/// Para a entrada na sala: desistir da entrada fecha a verificação junto.
pub fn da_sala() -> Captcha {
    Arc::new(|| {
        Box::pin(async {
            let mut c = tokio::process::Command::new(programa()?);
            c.args(["--action", "join_room", "--lang", "pt"]).kill_on_drop(true);
            crate::pacote::limpar(c.as_std_mut());
            #[cfg(windows)]
            c.creation_flags(SEM_TERMINAL);
            ler(c.output().await.context("não consegui abrir a verificação")?)
        })
    })
}

#[cfg(windows)]
const SEM_TERMINAL: u32 = 0x0800_0000;
