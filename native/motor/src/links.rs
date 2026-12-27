//! Códigos e links de sala, com as regras do site (lib/roomsApi.ts).

use rand::Rng;

/// Letras, números, `-` e `_`, até 32.
pub fn codigo_valido(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A sala que a pessoa quis dizer, do que ela colou. O que não é link nosso volta como veio.
pub fn sala_de(colado: &str) -> String {
    let c = colado.trim();
    if !c.contains(['.', '/']) {
        return c.into();
    }
    let resto = c.split_once("://").map_or(c, |(_, r)| r);
    let resto = resto.split(['?', '#']).next().unwrap_or_default();
    let mut partes = resto.split('/').filter(|p| !p.is_empty());
    let site = partes.next().unwrap_or_default().to_lowercase();
    let partes: Vec<_> = partes.map(abrir).collect();
    let sala = match (site.trim_start_matches("www."), partes.as_slice()) {
        ("golive.nemtudo.me", [Some(w), Some(s), ..]) if w == "watch" => Some(s),
        ("g.nemtudo.me", [Some(s)]) => Some(s),
        _ => None,
    };
    sala.cloned().unwrap_or_else(|| c.into())
}

/// Desfaz os `%2D` de um endereço.
fn abrir(p: &str) -> Option<String> {
    let mut b = p.bytes();
    let mut r = vec![];
    while let Some(c) = b.next() {
        r.push(if c == b'%' {
            let par = [b.next()?, b.next()?];
            u8::from_str_radix(std::str::from_utf8(&par).ok()?, 16).ok()?
        } else {
            c
        });
    }
    String::from_utf8(r).ok()
}

/// O que a pessoa digitou, do jeito que cabe em um código.
fn limpar(nome: &str, ate: usize) -> String {
    let mut limpo = String::new();
    for c in nome.trim().chars().map(sem_acento) {
        if c.is_ascii_alphanumeric() || c == '_' {
            limpo.push(c.to_ascii_lowercase());
        } else if !limpo.is_empty() && !limpo.ends_with('-') {
            limpo.push('-');
        }
    }
    limpo.truncate(ate);
    limpo.trim_end_matches('-').into()
}

/// Começo do código de uma sala privada, sem o número sorteado.
pub fn sala_privada(nome: &str) -> String {
    let limpo = limpar(nome, 20);
    format!("priv-{}-", if limpo.is_empty() { "sala" } else { &limpo })
}

/// Uma sala privada nova: quem tem o link entra, então o código é sorteado.
pub fn sala_nova(nome: &str) -> String {
    format!("{}{:06}", sala_privada(nome), rand::rng().random_range(0..1_000_000))
}

/// O código de uma sala pública é o próprio nome. Vazio quando não sobra nome.
pub fn sala_publica(nome: &str) -> String {
    let limpo = limpar(nome, 32);
    // Com este começo o Go Live trataria a sala como privada.
    limpo.trim_start_matches("priv-").into()
}

fn sem_acento(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'ê' | 'è' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        c => c,
    }
}

/// O nome que a pessoa reconhece, sem `priv-` nem o código.
pub fn nome_da_sala(sala: &str) -> &str {
    sala.strip_prefix("priv-")
        .and_then(|s| s.rsplit_once('-'))
        .filter(|(n, c)| !n.is_empty() && c.len() == 6 && c.bytes().all(|b| b.is_ascii_digit()))
        .map_or(sala, |(n, _)| n)
}

pub fn link(sala: &str) -> String {
    format!("https://golive.nemtudo.me/watch/{sala}")
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Os mesmos casos de lib/roomsApi.test.mts.
    #[test]
    fn links_do_site() {
        for (colado, sala) in [
            ("reuniao-time", "reuniao-time"),
            ("  reuniao-time  ", "reuniao-time"),
            ("", ""),
            ("priv-familia-123456", "priv-familia-123456"),
            (
                "https://golive.nemtudo.me/watch/reuniao-time",
                "reuniao-time",
            ),
            ("golive.nemtudo.me/watch/reuniao-time", "reuniao-time"),
            (
                "https://www.golive.nemtudo.me/watch/reuniao-time",
                "reuniao-time",
            ),
            (
                "https://golive.nemtudo.me/watch/priv-familia-123456?x=1#y",
                "priv-familia-123456",
            ),
            ("https://golive.nemtudo.me/watch/sala/", "sala"),
            ("g.nemtudo.me/reuniao-time", "reuniao-time"),
            ("https://g.nemtudo.me/sala%2Dteste", "sala-teste"),
            (
                "https://golive.nemtudo.me/pro",
                "https://golive.nemtudo.me/pro",
            ),
            (
                "https://golive.nemtudo.me/watch",
                "https://golive.nemtudo.me/watch",
            ),
            ("https://g.nemtudo.me/a/b", "https://g.nemtudo.me/a/b"),
            (
                "https://exemplo.com/watch/sala",
                "https://exemplo.com/watch/sala",
            ),
        ] {
            assert_eq!(sala_de(colado), sala, "{colado}");
        }
        assert!(
            !codigo_valido("https://golive.nemtudo.me/pro")
                && !codigo_valido("")
                && codigo_valido("a_b-1")
        );
    }

    #[test]
    fn sala_nova_e_valida() {
        for nome in [
            "Noite de Jogo",
            "",
            "ação!!",
            "um nome comprido demais para caber na sala",
        ] {
            let s = sala_nova(nome);
            assert!(codigo_valido(&s), "{s}");
        }
        assert!(sala_nova("Ação de Sábado").starts_with("priv-acao-de-sabado-"));
        assert_eq!(sala_privada("Ação!"), "priv-acao-");
        assert_eq!(nome_da_sala("priv-reuniao-time-123456"), "reuniao-time");
        assert_eq!(nome_da_sala("priv-familia-12345"), "priv-familia-12345");
        assert_eq!(nome_da_sala("time"), "time");
    }

    #[test]
    fn sala_publica_e_o_proprio_nome() {
        assert_eq!(sala_publica(" Noite de Jogos! "), "noite-de-jogos");
        assert_eq!(sala_publica("priv-priv-familia-123456"), "familia-123456", "pública nunca vira privada");
        assert_eq!(sala_publica("!!!"), "");
        assert_eq!(sala_publica("priv-"), "priv");
        let s = sala_publica("um nome bem mais comprido do que cabe em uma sala");
        assert!(codigo_valido(&s) && !s.ends_with('-'), "{s}");
    }
}
