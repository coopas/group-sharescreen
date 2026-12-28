//! Mensagens da página oficial do captcha (app/desktop/captcha/route.ts).

use serde_json::Value;

#[derive(Debug, PartialEq)]
pub enum Msg {
    Token(String),
    Interativo,
    InterativoFim,
    Erro(String),
    Expirou,
    SemChave,
    /// Não vem da página: é a hora de olhar o prazo.
    Relogio,
}

/// Lê uma mensagem da página. `None` para tudo que não for dela.
pub fn ler(texto: &str) -> Option<Msg> {
    let v: Value = serde_json::from_str(texto).ok()?;
    if v["source"] != "golive-captcha" {
        return None;
    }
    match v["kind"].as_str()? {
        "token" => v["token"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(|t| Msg::Token(t.into())),
        "interactive" => Some(Msg::Interativo),
        "interactive-done" => Some(Msg::InterativoFim),
        "error" => Some(Msg::Erro(v["code"].as_str().unwrap_or("sem código").into())),
        "expired" | "timeout" => Some(Msg::Expirou),
        "unconfigured" => Some(Msg::SemChave),
        _ => None,
    }
}

/// O `wry` consulta também os quadros internos do desafio, por isso `about:` e `blob:`.
pub fn pode_navegar(url: &str) -> bool {
    url.starts_with("about:")
        || url.starts_with("blob:")
        || matches!(
            so_o_site(url),
            "https://golive.nemtudo.me" | "https://challenges.cloudflare.com"
        )
}

/// Esquema e servidor, sem caminho nem parâmetros: o que pode ir para o terminal.
pub fn so_o_site(url: &str) -> &str {
    match url.find("://") {
        Some(i) => {
            let inicio = i + 3;
            let fim = url[inicio..]
                .find(['/', '?', '#'])
                .map_or(url.len(), |f| inicio + f);
            &url[..fim]
        }
        None => url.find(':').map_or("", |i| &url[..=i]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_as_mensagens_da_pagina() {
        assert_eq!(
            ler(r#"{"kind":"token","token":"abc","source":"golive-captcha"}"#),
            Some(Msg::Token("abc".into()))
        );
        assert_eq!(
            ler(r#"{"kind":"timeout","source":"golive-captcha"}"#),
            Some(Msg::Expirou)
        );
        assert_eq!(
            ler(r#"{"kind":"expired","source":"golive-captcha"}"#),
            Some(Msg::Expirou)
        );
        assert_eq!(
            ler(r#"{"kind":"error","code":"300010","source":"golive-captcha"}"#),
            Some(Msg::Erro("300010".into()))
        );
        assert_eq!(
            ler(r#"{"kind":"unconfigured","source":"golive-captcha"}"#),
            Some(Msg::SemChave)
        );
        assert_eq!(
            ler(r#"{"kind":"interactive","source":"golive-captcha"}"#),
            Some(Msg::Interativo)
        );
        assert_eq!(
            ler(r#"{"kind":"interactive-done","source":"golive-captcha"}"#),
            Some(Msg::InterativoFim)
        );
    }

    #[test]
    fn ignora_o_que_nao_e_da_pagina() {
        assert_eq!(ler(r#"{"kind":"token","token":"abc"}"#), None);
        assert_eq!(
            ler(r#"{"kind":"token","token":"","source":"golive-captcha"}"#),
            None
        );
        assert_eq!(ler("lixo"), None);
    }

    #[test]
    fn navega_so_no_golive_e_no_desafio() {
        for sim in [
            "https://golive.nemtudo.me/desktop/captcha?action=join_room",
            "https://challenges.cloudflare.com/turnstile/v0/x",
            "about:blank",
            "about:srcdoc",
            "blob:https://challenges.cloudflare.com/1",
        ] {
            assert!(pode_navegar(sim), "{sim}");
        }
        for nao in [
            "http://golive.nemtudo.me/",
            "https://golive.nemtudo.me.exemplo.com/",
            "https://exemplo.com/?u=https://golive.nemtudo.me/",
            "https://golive.nemtudo.me@exemplo.com/",
            "file:///etc/passwd",
        ] {
            assert!(!pode_navegar(nao), "{nao}");
        }
    }

    #[test]
    fn registro_mostra_so_o_site() {
        assert_eq!(
            so_o_site("https://exemplo.com/a?token=segredo"),
            "https://exemplo.com"
        );
        assert_eq!(so_o_site("data:text/html,segredo"), "data:");
    }
}
