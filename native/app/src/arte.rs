//! Desenhos, bichos e fonte, dentro do próprio programa.

use anyhow::Result;
use gpui::{AssetSource, SharedString};
use std::borrow::Cow;

pub struct Arte;

macro_rules! tracos {
    ($($nome:literal => $d:literal),* $(,)?) => {
        fn traco(nome: &str) -> Option<&'static [u8]> {
            Some(match nome {
                $($nome => concat!(
                    r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="none" stroke="#000" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">"##,
                    $d, "</svg>").as_bytes(),)*
                _ => return None,
            })
        }
        #[cfg(test)]
        const TRACOS: &[&str] = &[$($nome),*];
    };
}

tracos! {
    "tela" => r#"<rect x="2.5" y="3.5" width="15" height="10.5" rx="1.5"/><path d="M10 11.5v-5M7.5 8.5 10 6l2.5 2.5M7 17h6"/>"#,
    "parar-tela" => r#"<rect x="2.5" y="3.5" width="15" height="10.5" rx="1.5"/><path d="m8 6.800 4 4M12 6.800l-4 4M7 17h6"/>"#,
    "trocar" => r#"<path d="M3.500 8.500V6a1.500 1.500 0 0 1 1.500-1.500h11M13.500 2 16 4.500 13.500 7M16.500 11.500V14a1.500 1.500 0 0 1-1.500 1.500H4M6.500 18 4 15.500 6.500 13"/>"#,
    "inicio" => r#"<path d="M3.500 9 10 3.500 16.500 9v7a1 1 0 0 1-1 1h-3.500v-5h-4v5H4.500a1 1 0 0 1-1-1z"/>"#,
    "pro" => r#"<path d="m3 7 3.500 3L10 4l3.500 6L17 7l-1.500 9h-11z"/>"#,
    "mais" => r#"<path d="M10 4.500v11M4.500 10h11"/>"#,
    "menos" => r#"<path d="M4.500 10h11"/>"#,
    "busca" => r#"<circle cx="9" cy="9" r="5.500"/><path d="m13.500 13.500 4 4"/>"#,
    "elo" => r#"<path d="M8.500 11.500a3 3 0 0 0 4.200 0l3-3a3 3 0 0 0-4.200-4.200l-1 1M11.500 8.500a3 3 0 0 0-4.200 0l-3 3a3 3 0 0 0 4.200 4.200l1-1"/>"#,
    "mic" => r#"<rect x="7.500" y="2.500" width="5" height="9" rx="2.500"/><path d="M4.500 9.500a5.500 5.500 0 0 0 11 0M10 15v3"/>"#,
    "mic-mudo" => r#"<rect x="7.500" y="2.500" width="5" height="9" rx="2.500"/><path d="M4.500 9.500a5.500 5.500 0 0 0 11 0M10 15v3M3 3l14 14"/>"#,
    "som" => r#"<path d="M3.500 8v4H6l4 3.500v-11L6 8zM13 7.500a3.500 3.500 0 0 1 0 5M15.200 5.200a6.800 6.800 0 0 1 0 9.600"/>"#,
    "surdo" => r#"<path d="M3.500 8v4H6l4 3.500v-11L6 8zM13 8l4 4M17 8l-4 4"/>"#,
    "conversa" => r#"<path d="M3 4h14v10H9l-4 3v-3H3z"/>"#,
    "sair" => r#"<path d="M8 3H4v14h4M12 6l4 4-4 4M16 10H8"/>"#,
    "estrela" => r##"<path d="m10 2.800 2.200 4.600 5 .7-3.600 3.500.9 5-4.500-2.400-4.500 2.400.9-5L2.800 8.100l5-.7z"/>"##,
    "estrela-cheia" => r##"<path fill="#000" d="m10 2.800 2.200 4.600 5 .7-3.600 3.500.9 5-4.500-2.400-4.500 2.400.9-5L2.800 8.100l5-.7z"/>"##,
    "gente" => r#"<circle cx="8" cy="7" r="3"/><path d="M2.500 16.500c.5-3.200 2.700-5 5.500-5s5 1.800 5.500 5M13 4.300a3 3 0 0 1 0 5.400M15 12c1.400.8 2.300 2.300 2.500 4.500"/>"#,
    "ajustes" => r#"<path d="M3 6h7M14 6h3M3 14h3M10 14h7"/><circle cx="12" cy="6" r="2"/><circle cx="8" cy="14" r="2"/>"#,
    "lua" => r#"<path d="M16.500 12A7 7 0 0 1 8 3.500 7 7 0 1 0 16.500 12z"/>"#,
    "sol" => r#"<circle cx="10" cy="10" r="3.500"/><path d="M10 2.500v1.500M10 16v1.500M2.500 10H4M16 10h1.500M4.700 4.700l1 1M14.300 14.300l1 1M15.300 4.700l-1 1M5.700 14.300l-1 1"/>"#,
    "fechar" => r#"<path d="m5 5 10 10M15 5 5 15"/>"#,
    "copiar" => r#"<rect x="7" y="7" width="9.500" height="9.500" rx="1.500"/><path d="M13 7V5a1.500 1.500 0 0 0-1.500-1.500H5A1.500 1.500 0 0 0 3.500 5v6.500A1.500 1.500 0 0 0 5 13h2"/>"#,
    "grade" => r#"<rect x="3" y="3" width="6" height="6" rx="1.200"/><rect x="11" y="3" width="6" height="6" rx="1.200"/><rect x="3" y="11" width="6" height="6" rx="1.200"/><rect x="11" y="11" width="6" height="6" rx="1.200"/>"#,
    "cheia" => r#"<path d="M3.500 7.500v-4h4M12.500 3.500h4v4M16.500 12.500v4h-4M7.500 16.500h-4v-4"/>"#,
    "enviar" => r#"<path d="M3 10 17 3.500 13.500 17l-3.800-5.200zM9.700 11.800 17 3.500"/>"#,
    "certo" => r#"<path d="m4.500 10.500 3.500 3.500 7.500-8"/>"#,
    "lateral-fecha" => r#"<rect x="3" y="4" width="14" height="12" rx="2"/><path d="M7.500 4v12M13.500 8l-2 2 2 2"/>"#,
    "lateral-abre" => r#"<rect x="3" y="4" width="14" height="12" rx="2"/><path d="M7.500 4v12M11.500 8l2 2-2 2"/>"#,
    "minimizar" => r#"<path d="M5 14h10"/>"#,
    "maximizar" => r#"<rect x="5" y="5" width="10" height="10" rx="1"/>"#,
    "cadeado" => r#"<rect x="4" y="9" width="12" height="8" rx="2"/><path d="M6.500 9V6.500a3.500 3.500 0 0 1 7 0V9M10 12.300v1.500"/>"#,
    "globo" => r#"<circle cx="10" cy="10" r="7"/><path d="M3 10h14M10 3c2.200 2 3.200 4.300 3.200 7s-1 5-3.200 7c-2.200-2-3.200-4.300-3.200-7s1-5 3.200-7z"/>"#,
    "baixar" => r#"<path d="M10 3v9.500M6 9l4 4 4-4M4 16.500h12"/>"#,
    "so-telas" => r#"<rect x="2.500" y="4" width="8.500" height="6" rx="1.200"/><rect x="9" y="10" width="8.500" height="6" rx="1.200"/>"#,
    "imagem" => r#"<rect x="3" y="4" width="14" height="12" rx="2"/><circle cx="7.500" cy="8.300" r="1.300"/><path d="m4 14.500 4-3.800 2.800 2.500 2.400-2.200 3 3"/>"#,
    "lapis" => r#"<path d="M4 16l.8-3.500L13.500 3.800l2.700 2.700-8.700 8.700zM11.800 5.500l2.700 2.700"/>"#,
    "pessoa" => r#"<circle cx="10" cy="7" r="3.200"/><path d="M4 17c.5-3.400 2.900-5.300 6-5.300s5.500 1.900 6 5.300"/>"#,
}

macro_rules! figuras {
    ($($n:literal),*) => {
        fn figura(nome: &str) -> Option<&'static [u8]> {
            Some(match nome { $($n => include_bytes!(concat!("../arte/", $n)),)* _ => return None })
        }
    };
}
figuras!["arara.png", "boto.png", "capivara.png", "mico.png", "onca.png", "tatu.png", "marca-original.png"];

/// O ícone do app, para a bandeja.
pub fn icone(lado: u32) -> image::RgbaImage {
    let i = image::load_from_memory(include_bytes!("../../pacotes/icone.png")).expect("ícone do app");
    i.resize_exact(lado, lado, image::imageops::FilterType::Lanczos3).into_rgba8()
}

const BICHOS: [&str; 6] = ["onca.png", "arara.png", "capivara.png", "mico.png", "boto.png", "tatu.png"];

/// Sempre o mesmo número para o mesmo nome (FNV-1a).
fn conta(nome: &str) -> usize {
    (nome.bytes().fold(0x811c_9dc5u32, |a, b| (a ^ b as u32).wrapping_mul(0x0100_0193)) >> 4) as usize
}

/// Sempre o mesmo bicho para o mesmo nome.
pub fn bicho(nome: &str) -> SharedString {
    BICHOS[conta(nome) % BICHOS.len()].into()
}

/// Qual das três cores de fundo: com ela, dois bichos iguais ainda se distinguem.
pub fn fundo(nome: &str) -> usize {
    conta(nome) / BICHOS.len() % 3
}

impl AssetSource for Arte {
    fn load(&self, caminho: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(traco(caminho).or_else(|| figura(caminho)).map(Cow::Borrowed))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

pub fn fontes() -> Vec<Cow<'static, [u8]>> {
    [
        &include_bytes!("../arte/Outfit-Regular.ttf")[..],
        &include_bytes!("../arte/Outfit-Medium.ttf")[..],
        &include_bytes!("../arte/Outfit-SemiBold.ttf")[..],
        &include_bytes!("../arte/Outfit-Bold.ttf")[..],
    ]
    .map(Cow::Borrowed)
    .into()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn tudo_o_que_se_desenha_existe() {
        for f in ["janela.rs", "telas.rs", "editor.rs", "no_tema.rs"] {
            let fonte = std::fs::read_to_string(format!("{}/src/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap_or_default();
            for p in fonte.split("(icone(\"").skip(1) {
                let nome = p.split('"').next().unwrap();
                assert!(TRACOS.contains(&nome), "{f}: ícone {nome}");
            }
        }
        for b in BICHOS {
            assert!(figura(b).is_some());
        }
    }
}
