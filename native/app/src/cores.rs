//! As 12 paletas claras e as 12 escuras do desenho aprovado (docs/mockups/app-nativo.html).

use gpui::{Background, Hsla, Rgba, linear_color_stop, linear_gradient};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cores {
    pub fundo: [Hsla; 2],
    pub painel: [Hsla; 2],
    pub folha: [Hsla; 2],
    pub tinta: Hsla,
    pub suave: Hsla,
    pub fraca: Hsla,
    pub linha: Hsla,
    pub cartao: Hsla,
    pub borda: Hsla,
    pub ficha: Hsla,
    pub campo: Hsla,
    pub destaque: Hsla,
    pub no_destaque: Hsla,
    pub destaque_leve: Hsla,
    pub destaque_texto: Hsla,
    pub mata: Hsla,
    pub noite: Hsla,
    pub perigo: Hsla,
    pub ok: Hsla,
    pub sombra: Hsla,
    /// A borda de quem está falando.
    pub fala: Hsla,
    /// Atrás dos vídeos, onde a imagem não alcança.
    pub video: Hsla,
    /// O fundo dos nomes e botões por cima dos vídeos, e o texto deles.
    pub sobre_video: Hsla,
    pub texto_video: Hsla,
    pub alerta_video: Hsla,
    /// Escurece a janela atrás de um diálogo.
    pub veu: Hsla,
}

struct Paleta {
    nome: &'static str,
    /// Matiz e croma do fundo.
    h: f32,
    k: f32,
    /// Destaque: luz, croma e matiz.
    a: (f32, f32, f32),
    h1: f32,
    h2: f32,
    preto: bool,
}

#[allow(clippy::too_many_arguments)]
const fn p(nome: &'static str, h: f32, k: f32, l: f32, c: f32, ah: f32, h1: f32, h2: f32) -> Paleta {
    Paleta { nome, h, k, a: (l, c, ah), h1, h2, preto: false }
}

const CLARAS: [Paleta; 11] = [
    p("Céu", 240., 1., 0.52, 0.17, 257., 232., 292.),
    p("Menta", 168., 1., 0.5, 0.105, 168., 168., 95.),
    p("Lavanda", 297., 1., 0.51, 0.2, 296., 296., 350.),
    p("Rosa", 355., 1., 0.54, 0.2, 358., 355., 62.),
    p("Limão", 108., 1.1, 0.87, 0.19, 112., 112., 172.),
    p("Sol", 86., 1.15, 0.82, 0.16, 82., 84., 32.),
    p("Lagoa", 205., 1., 0.5, 0.09, 212., 205., 150.),
    p("Cereja", 18., 0.9, 0.47, 0.18, 10., 14., 318.),
    p("Sálvia", 138., 0.8, 0.46, 0.085, 142., 138., 76.),
    p("Tinta", 270., 0., 0.27, 0., 270., 250., 40.),
    p("Sorvete", 342., 1., 0.52, 0.18, 264., 342., 228.),
];
const ESCURAS: [Paleta; 11] = [
    p("Meia-noite", 262., 1.3, 0.78, 0.13, 256., 256., 300.),
    p("Floresta", 155., 1., 0.83, 0.16, 150., 155., 95.),
    p("Ameixa", 312., 1.2, 0.8, 0.14, 316., 312., 358.),
    p("Vinho", 12., 1.2, 0.78, 0.13, 8., 12., 50.),
    p("Oceano", 218., 1.2, 0.83, 0.12, 205., 215., 172.),
    p("Café", 62., 1., 0.84, 0.1, 72., 62., 25.),
    p("Grafite", 270., 0., 0.94, 0., 270., 250., 60.),
    Paleta { preto: true, ..p("Preto", 130., 0., 0.9, 0.2, 125., 128., 200.) },
    p("Neon", 285., 1.5, 0.76, 0.19, 350., 285., 205.),
    p("Aurora", 188., 1.1, 0.86, 0.15, 165., 185., 312.),
    p("Dourado", 92., 0.7, 0.86, 0.15, 92., 92., 40.),
];

pub const QUANTAS: usize = 12;

pub fn nome(escuro: bool, i: usize) -> &'static str {
    match (escuro, i.checked_sub(1)) {
        (false, None) => "Pêssego",
        (true, None) => "Brasa",
        (false, Some(i)) => CLARAS[i % 11].nome,
        (true, Some(i)) => ESCURAS[i % 11].nome,
    }
}

pub fn paleta(escuro: bool, i: usize) -> Cores {
    match (escuro, i.checked_sub(1)) {
        (false, None) => pessego(),
        (true, None) => brasa(),
        (false, Some(i)) => clara(&CLARAS[i % 11]),
        (true, Some(i)) => escura(&ESCURAS[i % 11]),
    }
}

pub fn degrade(angulo: f32, c: [Hsla; 2]) -> Background {
    linear_gradient(angulo, linear_color_stop(c[0], 0.), linear_color_stop(c[1], 1.))
}

fn hex(v: u32) -> Hsla {
    gpui::rgb(v).into()
}

fn hexa(v: u32) -> Hsla {
    gpui::rgba(v).into()
}

/// A mesma conversão do navegador, com o que passa do sRGB cortado.
pub fn oklch(l: f32, c: f32, h: f32, a: f32) -> Hsla {
    let (s, co) = h.to_radians().sin_cos();
    let (x, y) = (c * co, c * s);
    let lms = [
        l + 0.396_337_78 * x + 0.215_803_76 * y,
        l - 0.105_561_346 * x - 0.063_854_17 * y,
        l - 0.089_484_18 * x - 1.291_485_5 * y,
    ]
    .map(|v| v * v * v);
    let m = |r: [f32; 3]| r[0] * lms[0] + r[1] * lms[1] + r[2] * lms[2];
    let g = |v: f32| {
        let v = v.clamp(0., 1.);
        if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
    };
    Rgba {
        r: g(m([4.076_741_7, -3.307_711_6, 0.230_969_94])),
        g: g(m([-1.268_438, 2.609_757_4, -0.341_319_4])),
        b: g(m([-0.004_196_086, -0.703_418_6, 1.707_614_7])),
        a,
    }
    .into()
}

/// O que é igual em todas as paletas; só um tema da pessoa muda.
fn de_toda_paleta() -> Cores {
    let n = gpui::transparent_black();
    Cores {
        fundo: [n; 2],
        painel: [n; 2],
        folha: [n; 2],
        tinta: n,
        suave: n,
        fraca: n,
        linha: n,
        cartao: n,
        borda: n,
        ficha: n,
        campo: n,
        destaque: n,
        no_destaque: n,
        destaque_leve: n,
        destaque_texto: n,
        mata: n,
        noite: n,
        perigo: n,
        ok: n,
        sombra: n,
        fala: gpui::hsla(0.4, 0.7, 0.45, 1.),
        video: gpui::black(),
        sobre_video: gpui::hsla(0., 0., 0., 0.68),
        texto_video: gpui::white(),
        alerta_video: gpui::hsla(0.02, 0.75, 0.42, 0.95),
        veu: gpui::hsla(0.05, 0.3, 0.06, 0.42),
    }
}

/// Uma paleta inteira a partir de uma cor de destaque.
pub fn da_cor(escuro: bool, destaque: Hsla) -> Cores {
    let (l, c, h) = para_oklch(destaque);
    let k = if c < 0.02 { 0. } else { 1. };
    let l = if escuro { l.clamp(0.76, 0.94) } else if l > 0.68 { l.max(0.8) } else { l.min(0.52) };
    let p = Paleta { nome: "", h, k, a: (l, c, h), h1: h - 30., h2: h + 45., preto: false };
    if escuro { escura(&p) } else { clara(&p) }
}

fn linear(v: f32) -> f32 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn para_oklch(c: Hsla) -> (f32, f32, f32) {
    let c: Rgba = c.into();
    let (r, g, b) = (linear(c.r), linear(c.g), linear(c.b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let x = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
    let y = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
    (0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, x.hypot(y), y.atan2(x).to_degrees().rem_euclid(360.))
}

fn luz(c: Hsla) -> f32 {
    let c: Rgba = c.into();
    0.2126 * linear(c.r) + 0.7152 * linear(c.g) + 0.0722 * linear(c.b)
}

/// De 1 a 21. Texto comum precisa de 4,5 para ser lido por todos.
pub fn contraste(a: Hsla, b: Hsla) -> f32 {
    let (a, b) = (luz(a), luz(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn pessego() -> Cores {
    Cores {
        fundo: [hex(0xc9c3c0), hex(0xe3d3c6)],
        painel: [hex(0xffffff), hex(0xfbf5f1)],
        folha: [hex(0xfffdfb), hex(0xf8f1ec)],
        tinta: hex(0x2b211c),
        suave: hex(0x54463e),
        fraca: hex(0x6d5d54),
        linha: hexa(0x8a6f6030),
        cartao: hex(0xffffff),
        borda: hex(0xefe4dc),
        ficha: hexa(0x8a604616),
        campo: hex(0xffffff),
        destaque: hex(0xbd4310),
        no_destaque: hex(0xffffff),
        destaque_leve: hex(0xffe5d6),
        destaque_texto: hex(0x9a3409),
        mata: hex(0x276b74),
        noite: hex(0x7543b3),
        perigo: hex(0xb3261e),
        ok: hex(0x17693a),
        sombra: hexa(0x2d180f38),
        ..de_toda_paleta()
    }
}

fn brasa() -> Cores {
    Cores {
        fundo: [hex(0x1f1c1b), hex(0x141211)],
        painel: [hex(0x35291f), hex(0x2a211b)],
        folha: [hex(0x2c231d), hex(0x221b17)],
        tinta: hex(0xfff4ed),
        suave: hex(0xead9ce),
        fraca: hex(0xc4b0a4),
        linha: hexa(0xffffff14),
        cartao: hex(0x3a2d25),
        borda: hex(0x523f34),
        ficha: hexa(0xffffff12),
        campo: hex(0x241c17),
        destaque: hex(0xff9a66),
        no_destaque: hex(0x34150a),
        destaque_leve: hexa(0xff9a6629),
        destaque_texto: hex(0xffb48c),
        mata: hex(0x4fa9b5),
        noite: hex(0xc7a3ff),
        perigo: hex(0xff7a6e),
        ok: hex(0x4cc483),
        sombra: hexa(0x00000099),
        ..de_toda_paleta()
    }
}

fn clara(p: &Paleta) -> Cores {
    let n = |l, c: f32| oklch(l, c * p.k, p.h, 1.);
    let (al, ac, ah) = p.a;
    let croma = if p.k > 0. { 0.13 } else { 0.05 };
    Cores {
        fundo: [n(0.83, 0.045), n(0.91, 0.055)],
        painel: [n(0.995, 0.004), n(0.968, 0.02)],
        folha: [n(0.993, 0.005), n(0.96, 0.024)],
        tinta: n(0.25, 0.03),
        suave: n(0.38, 0.035),
        fraca: n(0.46, 0.035),
        linha: oklch(0.4, 0.05 * p.k, p.h, 0.17),
        cartao: n(0.997, 0.003),
        borda: n(0.905, 0.024),
        ficha: oklch(0.45, 0.06 * p.k, p.h, 0.1),
        campo: n(0.997, 0.003),
        destaque: oklch(al, ac, ah, 1.),
        no_destaque: if al > 0.7 { oklch(0.24, 0.05, ah, 1.) } else { hex(0xffffff) },
        destaque_leve: oklch(0.925, (ac * 0.4).min(0.06), ah, 1.),
        destaque_texto: oklch(0.41, ac.min(0.13), ah, 1.),
        mata: oklch(0.5, croma, p.h1, 1.),
        noite: oklch(0.5, croma, p.h2, 1.),
        perigo: hex(0xb3261e),
        ok: hex(0x17693a),
        sombra: oklch(0.25, 0.05 * p.k, p.h, 0.24),
        ..de_toda_paleta()
    }
}

fn escura(p: &Paleta) -> Cores {
    let n = |l, c: f32| oklch(l, c * p.k, p.h, 1.);
    let (al, ac, ah) = p.a;
    let d = if p.preto { -0.115 } else { 0. };
    let croma = if p.k > 0. || p.preto { 0.12 } else { 0.05 };
    Cores {
        fundo: if p.preto { [n(0.09, 0.03), n(0., 0.)] } else { [n(0.225, 0.03), n(0.17, 0.025)] },
        painel: [n(0.3 + d, 0.036), n(0.25 + d, 0.032)],
        folha: [n(0.265 + d, 0.032), n(0.225 + d, 0.028)],
        tinta: n(0.97, 0.01),
        suave: n(0.89, 0.018),
        fraca: n(0.78, 0.028),
        linha: hexa(0xffffff16),
        cartao: n(0.325 + d, 0.038),
        borda: n(0.42 + d, 0.04),
        ficha: hexa(0xffffff14),
        campo: n(0.225 + d, 0.028),
        destaque: oklch(al, ac, ah, 1.),
        no_destaque: oklch(0.22, ac.min(0.05), ah, 1.),
        destaque_leve: oklch(al, ac, ah, 0.17),
        destaque_texto: oklch(0.87, ac.min(0.11), ah, 1.),
        mata: oklch(0.68, croma, p.h1, 1.),
        noite: oklch(0.68, croma, p.h2, 1.),
        perigo: hex(0xff7a6e),
        ok: hex(0x4cc483),
        sombra: hexa(0x00000099),
        ..de_toda_paleta()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn todo_texto_se_le_nas_24_paletas() {
        for escuro in [false, true] {
            for i in 0..QUANTAS {
                let c = paleta(escuro, i);
                let quem = nome(escuro, i);
                for fundo in [c.folha[0], c.folha[1], c.painel[1], c.cartao] {
                    assert!(contraste(c.tinta, fundo) >= 7., "{quem}: tinta");
                    assert!(contraste(c.fraca, fundo) >= 4.5, "{quem}: fraca");
                    assert!(contraste(c.destaque_texto, fundo) >= 4.5, "{quem}: destaque_texto");
                }
                assert!(contraste(c.no_destaque, c.destaque) >= 4.5, "{quem}: botão {}", contraste(c.no_destaque, c.destaque));
            }
        }
    }

    #[test]
    fn paleta_de_qualquer_cor_se_le() {
        for escuro in [false, true] {
            for h in 0..12 {
                for l in [0.1, 0.35, 0.5, 0.65, 0.9] {
                    let c = da_cor(escuro, gpui::hsla(h as f32 / 12., 0.9, l, 1.));
                    assert!(contraste(c.tinta, c.folha[1]) >= 7. && contraste(c.fraca, c.folha[1]) >= 4.5);
                    let b = contraste(c.no_destaque, c.destaque);
                    assert!(b >= 4., "escuro {escuro}, matiz {h}, luz {l}: botão {b}");
                }
            }
        }
    }

    #[test]
    fn oklch_como_no_navegador() {
        let c: Rgba = oklch(0.627_955, 0.257_683, 29.234, 1.).into();
        assert!((c.r - 1.).abs() < 0.01 && c.g < 0.02 && c.b < 0.02, "vermelho puro: {c:?}");
    }
}
