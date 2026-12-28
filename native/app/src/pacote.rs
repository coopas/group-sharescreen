//! O app baixado traz o próprio GStreamer ao lado. Aqui ele aprende onde está, e os outros programas que ele
//! abre não herdam isso: um navegador com as nossas bibliotecas não funcionaria direito.

use std::path::{Path, PathBuf};

const NOSSAS: &[&str] = &[
    "GST_PLUGIN_SYSTEM_PATH_1_0",
    "GST_PLUGIN_SCANNER_1_0",
    "GST_REGISTRY_1_0",
    "SPA_PLUGIN_DIR",
    "PIPEWIRE_MODULE_DIR",
    "PIPEWIRE_CONFIG_DIR",
];

/// `<raiz>/bin/golive-rust`, com `<raiz>/lib/gstreamer-1.0` junto.
fn raiz(exe: &Path) -> Option<PathBuf> {
    let raiz = exe.parent()?.parent()?;
    raiz.join("lib/gstreamer-1.0").is_dir().then(|| raiz.into())
}

fn variaveis(raiz: &Path, cache: &Path) -> [(&'static str, PathBuf); 6] {
    let versao = concat!("gstreamer-", env!("CARGO_PKG_VERSION"), ".bin");
    let lib = raiz.join("lib");
    [
        (NOSSAS[0], lib.join("gstreamer-1.0")),
        (NOSSAS[1], raiz.join(format!("libexec/gstreamer-1.0/gst-plugin-scanner{}", std::env::consts::EXE_SUFFIX))),
        (NOSSAS[2], cache.join(versao)),
        (NOSSAS[3], lib.join("spa-0.2")),
        (NOSSAS[4], lib.join("pipewire-0.3")),
        (NOSSAS[5], raiz.join("share/pipewire")),
    ]
}

/// Chame antes de tudo, com uma linha só no programa.
pub fn preparar(cache: &Path) {
    let Some(raiz) = std::env::current_exe().ok().and_then(|e| raiz(&e)) else { return };
    let _ = std::fs::create_dir_all(cache);
    for (nome, valor) in variaveis(&raiz, cache) {
        // SAFETY: ainda não há outra linha para ler o ambiente ao mesmo tempo.
        unsafe { std::env::set_var(nome, valor) };
    }
}

pub fn limpar(c: &mut std::process::Command) {
    for n in NOSSAS {
        c.env_remove(n);
    }
}

/// Abre no navegador da pessoa. Parte dos endereços vem do servidor: só páginas passam.
pub fn abrir(url: &str, cx: &gpui::App) {
    if !url.starts_with("https://") {
        return motor::anota!("endereço que não é de página, ignorado");
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os(NOSSAS[0]).is_some() {
        let mut c = std::process::Command::new("xdg-open");
        limpar(c.arg(url));
        std::thread::spawn(move || c.status().inspect_err(|e| motor::anota!("xdg-open: {e}")));
        return;
    }
    cx.open_url(url);
}

/// Mostra uma pasta no gerenciador de arquivos.
pub fn abrir_pasta(p: &Path, cx: &gpui::App) {
    #[cfg(target_os = "linux")]
    if std::env::var_os(NOSSAS[0]).is_some() {
        let mut c = std::process::Command::new("xdg-open");
        limpar(c.arg(p));
        std::thread::spawn(move || c.status().inspect_err(|e| motor::anota!("xdg-open: {e}")));
        return;
    }
    cx.open_with_system(p);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_o_app_baixado_usa_o_que_vem_junto() {
        let r = std::env::temp_dir().join(format!("golive-pacote-{}", std::process::id()));
        let exe = r.join("bin/golive-rust");
        assert_eq!(raiz(&exe), None, "compilado da fonte usa o GStreamer do sistema");
        std::fs::create_dir_all(r.join("lib/gstreamer-1.0")).unwrap();
        assert_eq!(raiz(&exe).as_deref(), Some(&*r));
        std::fs::remove_dir_all(&r).unwrap();
    }

    #[test]
    fn programa_aberto_por_nos_nao_herda_nada() {
        let mut c = std::process::Command::new("x");
        for (n, v) in variaveis(Path::new("/a"), Path::new("/b")) {
            c.env(n, v);
        }
        limpar(&mut c);
        assert!(c.get_envs().all(|(_, v)| v.is_none()));
    }
}
