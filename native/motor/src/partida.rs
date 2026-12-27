//! Abrir junto com o computador, direto na bandeja.

#[cfg(unix)]
use anyhow::Context;
use anyhow::Result;
use std::path::PathBuf;

pub const ESCONDIDO: &str = "--escondido";

/// O que abrir: o arquivo do AppImage, se for um, ou o programa.
fn programa() -> Result<PathBuf> {
    match crate::atualiza::jeito() {
        Some(crate::atualiza::Jeito::AppImage(i)) => Ok(i),
        _ => Ok(std::env::current_exe()?),
    }
}

#[cfg(unix)]
fn arquivo() -> Result<PathBuf> {
    let var = |v: &str| std::env::var_os(v).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config"))).context("sem pasta pessoal")?;
    Ok(base.join("autostart/golive-rust.desktop"))
}

#[cfg(unix)]
fn atalho(programa: &str) -> String {
    // As regras de aspas do Exec: barra, aspas, crase e cifrão escapados, e % dobrado.
    let p: String = programa.chars().flat_map(|c| match c {
        '"' | '`' | '$' | '\\' => vec!['\\', '\\', c],
        '%' => vec!['%', '%'],
        c => vec![c],
    }).collect();
    format!("[Desktop Entry]\nType=Application\nName=Go Live Rust\nExec=\"{p}\" {ESCONDIDO}\nIcon=golive-rust\nTerminal=false\nX-GNOME-Autostart-enabled=true\n")
}

#[cfg(unix)]
pub fn ligada() -> bool {
    arquivo().is_ok_and(|a| a.is_file())
}

#[cfg(unix)]
pub fn mudar(sim: bool) -> Result<()> {
    let a = arquivo()?;
    if !sim {
        return if a.exists() { Ok(std::fs::remove_file(a)?) } else { Ok(()) };
    }
    std::fs::create_dir_all(a.parent().context("sem pasta")?)?;
    std::fs::write(a, atalho(programa()?.to_str().context("caminho estranho")?))?;
    Ok(())
}

#[cfg(windows)]
mod janelas {
    use super::*;
    use windows::{
        Win32::{
            Foundation::ERROR_FILE_NOT_FOUND,
            System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW},
        },
        core::{HSTRING, PCWSTR, w},
    };

    const CHAVE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    /// O desinstalador apaga este mesmo nome.
    const NOME: PCWSTR = w!("Go Live Rust");

    pub fn ligada() -> bool {
        // SAFETY: só pergunta se o valor existe.
        unsafe { RegGetValueW(HKEY_CURRENT_USER, CHAVE, NOME, RRF_RT_REG_SZ, None, None, None).is_ok() }
    }

    pub fn mudar(sim: bool) -> Result<()> {
        if !sim {
            // SAFETY: nomes fixos.
            let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, CHAVE, NOME) };
            return if r == ERROR_FILE_NOT_FOUND { Ok(()) } else { Ok(r.ok()?) };
        }
        let v = HSTRING::from(format!("\"{}\" {ESCONDIDO}", programa()?.display()));
        let bytes = (v.len() as u32 + 1) * 2;
        // SAFETY: o texto termina em zero e vive durante a chamada.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, CHAVE, NOME, REG_SZ.0, Some(v.as_ptr().cast()), bytes).ok()? };
        Ok(())
    }
}
#[cfg(windows)]
pub use janelas::{ligada, mudar};

#[cfg(all(test, unix))]
mod testes {
    #[test]
    fn caminho_com_espaco_e_sinais_abre_certo() {
        assert!(super::atalho("/a b/50%/x").contains("Exec=\"/a b/50%%/x\" --escondido\n"));
        assert!(super::atalho("/a$b").contains(r#"Exec="/a\\$b""#));
    }
}
