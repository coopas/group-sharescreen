//! O login na página oficial: senha, Discord ou conta nova, tudo como no site. A sessão que o site guarda ao
//! final é a que este programa entrega; senha nenhuma passa por aqui.

use crate::mensagem::{Msg, so_o_site};

const SITE: &str = "https://golive.nemtudo.me";
/// Onde o site guarda a sessão (TOKEN_STORAGE_KEY, em lib/accountApi.ts).
const SESSAO: &str = "sharescreen:accountToken";

/// Só na versão de desenvolvimento dá para apontar para uma cópia local do site.
fn site() -> String {
    #[cfg(debug_assertions)]
    if let Ok(s) = std::env::var("GOLIVE_SITE") {
        return s;
    }
    SITE.into()
}

pub fn pagina() -> String {
    format!("{}/login", site())
}

/// Sem janela extra, o site faz o login pelo Discord nesta mesma, que é o caminho dele para quem bloqueia pop-up.
pub fn roteiro() -> String {
    format!(
        r#"if (location.origin === "{}") {{
  window.open = () => null;
  setInterval(() => {{
    const token = localStorage.getItem("{SESSAO}");
    if (token) window.ipc.postMessage(JSON.stringify({{ source: "golive-rust", token }}));
  }}, 200);
}}"#,
        site()
    )
}

/// Só vale o que veio de uma página do próprio Go Live.
pub fn ler(de: &str, texto: &str) -> Option<Msg> {
    if so_o_site(de) != site() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(texto).ok()?;
    let token = v["token"].as_str().filter(|t| !t.is_empty() && v["source"] == "golive-rust")?;
    Some(Msg::Token(token.into()))
}

/// O Discord e a verificação dele passam por vários endereços; nenhum fora da conexão segura.
pub fn pode_navegar(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("about:") || url.starts_with("blob:") || so_o_site(url) == site()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn a_sessao_so_vale_vinda_do_go_live() {
        let m = r#"{"source":"golive-rust","token":"abc"}"#;
        assert_eq!(ler("https://golive.nemtudo.me/login", m), Some(Msg::Token("abc".into())));
        for de in ["https://discord.com/login", "https://golive.nemtudo.me.exemplo.com/", "http://golive.nemtudo.me/", ""] {
            assert_eq!(ler(de, m), None, "{de}");
        }
        assert_eq!(ler("https://golive.nemtudo.me/", r#"{"token":"abc"}"#), None);
        assert_eq!(ler("https://golive.nemtudo.me/", r#"{"source":"golive-rust","token":""}"#), None);
    }

    #[test]
    fn nada_fora_da_conexao_segura() {
        assert!(pode_navegar("https://discord.com/oauth2/authorize?x=1"));
        assert!(pode_navegar("about:blank"));
        for nao in ["http://discord.com/", "file:///etc/passwd", "golive://oauth#token=x", "javascript:1"] {
            assert!(!pode_navegar(nao), "{nao}");
        }
    }
}
