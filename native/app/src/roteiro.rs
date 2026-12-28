//! Temas com código: uma pasta com `tema.json`, `tela.rhai`, ícones, imagens e fontes.
//!
//! O código não desenha nada e não alcança o computador: recebe o estado do app e devolve uma descrição, que vira
//! [`No`]. Sem arquivos, sem rede e com limite de tempo, um tema de um estranho só muda a aparência.

use crate::{
    cores::{Cores, degrade},
    temas::{self, CORES, letra},
};
use anyhow::{Context as _, Result, bail, ensure};
use gpui::{
    AbsoluteLength, Background, BoxShadow, DefiniteLength, FontWeight, Hsla, Length, RenderImage, SharedString, StyleRefinement,
    Styled, TextAlign, point, px, relative,
};
use rhai::{AST, Array, Dynamic, Engine, Map, Scope, packages::Package};
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub const CODIGO: &str = "tela.rhai";
pub const FICHA: &str = "tema.json";
/// O que o app conta sobre o código. Uma IA que edita os arquivos lê aqui o que errou.
pub const ERROS: &str = "erros.txt";
const CODIGO_MAX: u64 = 512 << 10;
const TUDO_MAX: u64 = 40 << 20;
const TEXTO_MAX: usize = 4 << 20;
const TEMPO: Duration = Duration::from_millis(if cfg!(debug_assertions) { 1500 } else { 150 });
const NOS_MAX: usize = 4000;
const FUNDO_MAX: usize = 32;

/// O que o código pode desenhar no lugar do app: `fn desenhar_<nome>(g)`.
pub const PARTES: &[(&str, &str)] = &[
    ("tela", "Tudo: a barra lateral e a página. É por aqui que se refaz a interface inteira."),
    ("fundo", "Atrás de tudo, na janela inteira."),
    ("moldura", "A barra do título, nos sistemas em que o app desenha a sua."),
    ("lateral", "A barra da esquerda."),
    ("inicio", "A página de entrar em uma sala."),
    ("ajustes", "A página de ajustes. Coloque `peca(\"ajustes\")` em algum lugar dela."),
    ("chamada", "A página da chamada."),
    ("topo", "O nome da sala e os botões de cima, na chamada."),
    ("palco", "Os quadros de telas, câmeras e pessoas."),
    ("quadro", "Um quadro. Recebe também `q`: `fn desenhar_quadro(g, q)`."),
    ("controles", "Os botões de baixo, na chamada."),
    ("conversa", "As mensagens."),
    ("recado", "O aviso curto que aparece em cima. O texto está em `g.recado`."),
];

/// Outros pedaços prontos, que só servem para `peca`.
pub const PEDACOS: &[(&str, &str)] = &[
    ("entrada", "O cartão de entrar e de criar uma sala."),
    ("salas", "A lista de salas públicas."),
    ("ultimas", "As últimas chamadas e os botões rápidos."),
    ("pessoa", "O cartão com a foto e o nome da pessoa."),
    ("versao", "O aviso de versão nova. Some quando não há nenhuma."),
    ("fechadas", "As transmissões que a pessoa fechou, para abrir de novo."),
    ("ouvintes", "Uma linha com quem não mostra nada."),
];

/// O que um clique pode fazer.
pub const ACOES: &[(&str, &str)] = &[
    ("ir", "`acao(\"ir\", \"inicio\")`, `\"ajustes\"` ou `\"chamada\"`."),
    ("entrar", "Entra em uma sala: `acao(\"entrar\", s.codigo)`. Só vale para salas que estão em `g`."),
    ("entrar_digitado", "Entra na sala escrita no campo `busca`."),
    ("criar_sala", "Cria a sala com o nome do campo `sala`."),
    ("sala_rapida", "Cria uma sala privada na hora."),
    ("mostrar_minha_tela", "Cria uma sala e já abre a escolha da tela."),
    ("sala_publica", "A próxima sala criada será pública."),
    ("sala_privada", "A próxima sala criada será privada."),
    ("mic_ao_entrar", "Liga ou desliga entrar com o microfone aberto."),
    ("favoritar", "Põe ou tira dos favoritos: `acao(\"favoritar\", s.codigo)`."),
    ("esquecer", "Tira uma sala das recentes: `acao(\"esquecer\", s.codigo)`. Sem o código, tira todas."),
    ("copiar_link", "Copia o link da sala em que se está."),
    ("mic", "Liga ou desliga o microfone."),
    ("vozes", "Cala ou volta a ouvir as vozes."),
    ("tela", "Mostra a tela ou para de mostrar."),
    ("trocar_tela", "Escolhe outra tela sem parar."),
    ("ajustar_tela", "Abre os ajustes da tela que está no ar."),
    ("previa", "Mostra ou esconde a própria tela na chamada."),
    ("conversa", "Abre ou fecha a conversa."),
    ("enviar", "Manda o que está no campo `mensagem`."),
    ("grade", "Alterna entre grade e um quadro grande."),
    ("so_telas", "Mostra só telas e câmeras, ou todo mundo."),
    ("tela_cheia", "Entra e sai da tela cheia."),
    ("sair", "Sai da chamada."),
    ("focar", "Põe um quadro em destaque: `acao(\"focar\", q.id, q.canal)`."),
    ("fechar_quadro", "Deixa de ver uma transmissão, ou volta a ver: `acao(\"fechar_quadro\", q.id, q.canal)`."),
    ("mudo", "Cala ou volta a ouvir um quadro: `acao(\"mudo\", q.id, q.canal)`."),
    ("volume", "Abre os volumes de uma pessoa: `acao(\"volume\", q.id)`."),
    ("encolher_lateral", "Encolhe ou abre a barra lateral padrão."),
    ("claro_escuro", "Volta às cores de fábrica, trocando entre claro e escuro."),
    ("tema_padrao", "Deixa de usar este tema."),
    ("perfil", "Abre o perfil da conta."),
    ("pro", "Abre a página do Go Live Pro."),
    ("atualizar", "Instala a versão nova."),
    ("guardar", "Guarda um valor em `g.memoria`: `acao(\"guardar\", \"aba\", \"salas\")`."),
    ("alternar", "Troca um valor de `g.memoria` entre verdadeiro e falso: `acao(\"alternar\", \"menu\")`."),
    ("minimizar", "Minimiza a janela."),
    ("maximizar", "Maximiza a janela ou volta ao tamanho de antes."),
    ("fechar_janela", "Fecha a janela."),
];

/// Tudo o que um estilo aceita.
pub const ESTILOS: &[&str] = &[
    "largura", "altura", "largura_min", "largura_max", "altura_min", "altura_max", "cresce", "encolhe", "proporcao", "direcao",
    "alinha", "alinha_eu", "distribui", "quebra", "folga", "folga_x", "folga_y", "dentro", "fora", "colunas", "ocupa", "topo",
    "baixo", "esquerda", "direita", "fundo", "borda", "borda_largura", "borda_tracejada", "cantos", "corte", "forma", "sombra",
    "brilho", "opacidade", "cor", "tamanho", "peso", "fonte", "italico", "sublinhado", "riscado", "espaco_linha", "texto", "corta",
    "linhas", "rola", "no_fim", "esconde", "lado", "ajuste", "cheio", "clique", "clique_duplo", "clique_direito", "dica", "cursor",
    "passa", "aperta", "grupo", "passa_grupo", "anima", "arrasta", "id",
];

pub const CAMPOS: &[&str] = &["busca", "sala", "mensagem", "nome"];

// --- os arquivos ---

pub enum Figura {
    Pronta(Arc<RenderImage>),
    Svg(Arc<gpui::Image>),
}

/// A pasta de um tema, lida e conferida fora da janela.
#[derive(Default)]
pub struct Pacote {
    pub codigo: String,
    pub icones: HashMap<String, Arc<[u8]>>,
    pub figuras: HashMap<String, Figura>,
    pub fontes: Vec<Vec<u8>>,
    pub avisos: Vec<String>,
}

/// Um desenho que busca outro arquivo mostraria algo do computador da pessoa.
fn svg_seguro(b: &[u8]) -> bool {
    let t = String::from_utf8_lossy(b).to_lowercase();
    b.len() <= 512 << 10 && t.contains("<svg") && !["<image", "<feimage", "<!entity", "<script"].iter().any(|x| t.contains(x))
}

/// A fonte do app não pode ser trocada por outra com o mesmo nome.
fn fonte_segura(b: &[u8]) -> Result<()> {
    let f = ttf_parser::Face::parse(b, 0).context("não é uma fonte TTF ou OTF")?;
    for n in f.names() {
        let nome = n.to_string().unwrap_or_else(|| String::from_utf8_lossy(n.name).into_owned());
        let so: String = nome.chars().filter(|c| c.is_alphanumeric()).collect();
        ensure!(!so.to_lowercase().contains(&temas::FONTE.to_lowercase()), "o nome dela é o da fonte do app");
    }
    Ok(())
}

impl Pacote {
    pub fn ler(pasta: &Path) -> Result<Self> {
        let f = pasta.join(CODIGO);
        ensure!(fs::metadata(&f)?.len() <= CODIGO_MAX, "{CODIGO} é grande demais");
        let mut p = Pacote { codigo: fs::read_to_string(&f).context("não li o código")?, ..Default::default() };
        let mut total = 0;
        for sub in ["", "icones", "imagens", "fontes"] {
            for a in fs::read_dir(pasta.join(sub)).into_iter().flatten().flatten() {
                let nome = a.file_name().to_string_lossy().into_owned();
                // `file_type` não segue atalhos: um deles poderia apontar para fora da pasta.
                if !a.file_type().is_ok_and(|t| t.is_file()) || sub.is_empty() && [CODIGO, FICHA, ERROS].contains(&&*nome) {
                    continue;
                }
                let Some((nu, tipo)) = nome.rsplit_once('.').map(|(n, t)| (n.to_owned(), t.to_lowercase())) else { continue };
                if !matches!(&*tipo, "svg" | "png" | "jpg" | "jpeg" | "webp" | "ttf" | "otf") {
                    continue;
                }
                total += a.metadata()?.len();
                ensure!(total <= TUDO_MAX, "as imagens e fontes passam de 40 MB");
                let b = fs::read(a.path())?;
                let r = match &*tipo {
                    "svg" if !svg_seguro(&b) => Err(anyhow::anyhow!("não é um SVG simples, sem imagens dentro")),
                    "svg" => {
                        p.icones.insert(nu, b.clone().into());
                        p.figuras.insert(nome.clone(), Figura::Svg(gpui::Image::from_bytes(gpui::ImageFormat::Svg, b).into()));
                        Ok(())
                    }
                    "ttf" | "otf" => fonte_segura(&b).map(|()| p.fontes.push(b)),
                    _ => temas::pronta(&b, 0.).map(|i| drop(p.figuras.insert(nome.clone(), Figura::Pronta(i)))),
                };
                if let Err(e) = r {
                    p.avisos.push(format!("{nome}: {e:#}"));
                }
            }
        }
        Ok(p)
    }
}

/// O tema inteiro em um texto só, para copiar, mandar e receber de uma IA.
pub fn juntar(pasta: &Path) -> Result<String> {
    let mut s = String::new();
    let mut arquivos = vec![];
    for sub in ["", "icones", "imagens", "fontes"] {
        for a in fs::read_dir(pasta.join(sub)).into_iter().flatten().flatten() {
            if a.file_type()?.is_file() && a.file_name() != ERROS {
                let nome = a.file_name().to_string_lossy().into_owned();
                arquivos.push((if sub.is_empty() { nome } else { format!("{sub}/{nome}") }, a.path()));
            }
        }
    }
    // A ficha e o código primeiro: é o que se quer ler.
    arquivos.sort_by_key(|(n, _)| (n != FICHA, n != CODIGO, n.clone()));
    for (nome, f) in arquivos.into_iter().filter(|(n, _)| caminho_bom(n)) {
        ensure!(fs::metadata(&f)?.len() <= TEXTO_MAX as u64, "{nome} é grande demais para copiar");
        let b = fs::read(f)?;
        match String::from_utf8(b) {
            Ok(t) => s += &format!("=== {nome} ===\n{}\n", t.trim_end()),
            Err(e) => s += &format!("=== {nome} base64 ===\n{}\n", em_base64(e.as_bytes())),
        }
        ensure!(s.len() <= TEXTO_MAX, "o tema é grande demais para copiar");
    }
    Ok(s)
}

/// Só os lugares que um tema usa, com nomes que qualquer sistema aceita.
fn caminho_bom(n: &str) -> bool {
    let (sub, nome) = n.split_once('/').unwrap_or(("", n));
    let limpo = !nome.is_empty()
        && nome.len() <= 80
        && !nome.starts_with(['.', ' '])
        && !nome.ends_with(['.', ' '])
        && nome.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '));
    let tipo = nome.rsplit_once('.').map(|(_, t)| t.to_lowercase()).unwrap_or_default();
    let figura = matches!(&*tipo, "svg" | "png" | "jpg" | "jpeg" | "webp");
    limpo
        && match sub {
            "" => nome == FICHA || nome == CODIGO || figura || tipo == "txt" || tipo == "md",
            "icones" => tipo == "svg",
            "imagens" => figura,
            "fontes" => matches!(&*tipo, "ttf" | "otf" | "txt"),
            _ => false,
        }
}

fn marcador(l: &str) -> Option<(&str, bool)> {
    let n = l.trim().trim_matches(['*', '#', '`', ' ']).strip_prefix("===")?.strip_suffix("===")?.trim();
    Some(match n.strip_suffix(" base64") {
        Some(n) => (n.trim(), true),
        None => (n, false),
    })
}

/// O contrário de [`juntar`]. Vazio quando o texto não tem arquivos: aí é um tema só de cores.
pub fn separar(texto: &str) -> Result<Vec<(String, Vec<u8>)>> {
    ensure!(texto.len() <= TEXTO_MAX, "o tema é grande demais");
    let mut l: Vec<(String, bool, Vec<&str>)> = vec![];
    for linha in texto.lines() {
        match (marcador(linha), l.last_mut()) {
            (Some((n, b)), _) => l.push((n.into(), b, vec![])),
            // IAs costumam cercar cada arquivo com ```.
            (None, Some(_)) if linha.trim_start().starts_with("```") => {}
            (None, Some((_, _, c))) => c.push(linha),
            (None, None) => {}
        }
    }
    if l.is_empty() {
        return Ok(vec![]);
    }
    let mut r: Vec<(String, Vec<u8>)> = vec![];
    for (n, em_base, c) in l {
        ensure!(caminho_bom(&n), "um tema não pode ter o arquivo \"{}\"", n.chars().take(60).collect::<String>());
        ensure!(r.iter().all(|(o, _)| !o.eq_ignore_ascii_case(&n)), "o arquivo \"{n}\" aparece duas vezes");
        let b = if em_base { de_base64(&c.concat()).with_context(|| format!("\"{n}\" veio cortado"))? } else { (c.join("\n") + "\n").into_bytes() };
        r.push((n, b));
    }
    for falta in [FICHA, CODIGO] {
        ensure!(r.iter().any(|(n, _)| n == falta), "falta o arquivo {falta}");
    }
    Ok(r)
}

const LETRAS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn em_base64(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for t in b.chunks(3) {
        let n = u32::from(t[0]) << 16 | u32::from(*t.get(1).unwrap_or(&0)) << 8 | u32::from(*t.get(2).unwrap_or(&0));
        for i in 0..4 {
            s.push(if i <= t.len() { LETRAS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

fn de_base64(t: &str) -> Option<Vec<u8>> {
    let (mut r, mut n, mut bits) = (vec![], 0u32, 0);
    for c in t.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        n = n << 6 | LETRAS.iter().position(|l| *l == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            r.push((n >> bits) as u8);
            n &= (1 << bits) - 1;
        }
    }
    (bits < 6 && n == 0).then_some(r)
}

// --- a descrição ---

#[derive(Debug, Clone, PartialEq)]
pub struct Acao {
    pub nome: String,
    pub args: Vec<Value>,
}

impl Acao {
    pub fn texto(&self, i: usize) -> &str {
        self.args.get(i).and_then(Value::as_str).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Movimento {
    Aparece,
    Sobe,
    Desce,
    DaEsquerda,
    DaDireita,
    Pulsa,
    Pisca,
    Treme,
    Gira,
}

impl Movimento {
    pub fn sem_fim(self) -> bool {
        matches!(self, Self::Pulsa | Self::Pisca | Self::Treme | Self::Gira)
    }
}

pub const MOVIMENTOS: &[(&str, Movimento, u64)] = &[
    ("aparece", Movimento::Aparece, 220),
    ("sobe", Movimento::Sobe, 260),
    ("desce", Movimento::Desce, 260),
    ("da_esquerda", Movimento::DaEsquerda, 260),
    ("da_direita", Movimento::DaDireita, 260),
    ("pulsa", Movimento::Pulsa, 1600),
    ("pisca", Movimento::Pisca, 1000),
    ("treme", Movimento::Treme, 2400),
    ("gira", Movimento::Gira, 1600),
];

/// O recorte de uma caixa que não é um retângulo.
#[derive(Debug, Clone, PartialEq)]
pub enum Recorte {
    /// Quanto cada canto é cortado, a partir de cima à esquerda, no sentido do relógio.
    Cantos([f32; 4]),
    /// Pontos em porcentagem da caixa.
    Pontos(Vec<(f32, f32)>),
}

#[derive(Default)]
pub struct Visual {
    pub refino: StyleRefinement,
    pub passa: Option<Box<Visual>>,
    pub aperta: Option<Box<Visual>>,
    pub passa_grupo: Option<Box<Visual>>,
    pub grupo: bool,
    pub id: Option<SharedString>,
    pub rola: (bool, bool),
    pub no_fim: bool,
    pub clique: Vec<Acao>,
    pub duplo: Vec<Acao>,
    pub direito: Vec<Acao>,
    pub dica: Option<SharedString>,
    pub recorte: Option<Recorte>,
    pub fundo: Option<Background>,
    pub borda: Option<Hsla>,
    pub borda_largura: f32,
    pub cor: Option<Hsla>,
    pub lado: Option<f32>,
    pub cantos: Option<f32>,
    pub ajuste: Option<gpui::ObjectFit>,
    pub cheio: bool,
    pub arrasta: bool,
    pub anima: Option<(Movimento, u64)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tipo {
    Caixa,
    Texto(SharedString),
    Icone(String),
    Imagem(String),
    Foto(String),
    Bicho(String),
    Campo(String),
    Botao(SharedString),
    Quadro(String, String),
    Video(String, String),
    Peca(String),
}

pub struct No {
    pub tipo: Tipo,
    pub v: Visual,
    pub filhos: Vec<No>,
}

fn numero(d: &Dynamic) -> Option<f32> {
    let n = d.as_float().ok().or_else(|| d.as_int().ok().map(|i| i as f64))?;
    // Um número sem fim travaria a conta de quem posiciona tudo.
    n.is_finite().then(|| n.clamp(-20_000., 20_000.) as f32)
}

fn por_cento(d: &Dynamic) -> Option<f32> {
    let t = d.read_lock::<rhai::ImmutableString>()?;
    let n: f32 = t.strip_suffix('%')?.trim().parse().ok()?;
    n.is_finite().then(|| n.clamp(-1000., 1000.) / 100.)
}

fn definida(d: &Dynamic) -> Option<DefiniteLength> {
    numero(d).map(|n| px(n).into()).or_else(|| por_cento(d).map(relative))
}

fn medida(d: &Dynamic) -> Option<Length> {
    if d.is_string() && d.to_string() == "auto" {
        return Some(Length::Auto);
    }
    definida(d).map(Length::Definite)
}

fn lista(d: &Dynamic) -> Option<Array> {
    d.is_array().then(|| d.clone().into_array().ok()).flatten()
}

/// Um valor para os quatro lados, `[vertical, horizontal]` ou `[cima, direita, baixo, esquerda]`.
fn quatro<T: Copy>(d: &Dynamic, f: impl Fn(&Dynamic) -> Option<T>) -> Option<[T; 4]> {
    let Some(l) = lista(d) else { return f(d).map(|v| [v; 4]) };
    let l: Vec<T> = l.iter().map(f).collect::<Option<_>>()?;
    match l[..] {
        [v, h] => Some([v, h, v, h]),
        [a, b, c, d] => Some([a, b, c, d]),
        _ => None,
    }
}

fn simples(d: &Dynamic) -> Option<Value> {
    if d.is_string() {
        return Some(d.to_string().chars().take(1000).collect::<String>().into());
    }
    d.as_bool().ok().map(Value::from).or_else(|| d.as_int().ok().map(Value::from)).or_else(|| numero(d).map(Value::from))
}

/// Confere o que o código devolveu. O que não se entende vira aviso e o resto continua.
struct Leitor<'a> {
    cores: Cores,
    avisos: &'a mut Vec<String>,
    nos: usize,
}

impl Leitor<'_> {
    fn avisar(&mut self, a: String) {
        if self.avisos.len() < 40 && !self.avisos.contains(&a) {
            self.avisos.push(a);
        }
    }

    /// `#rrggbb`, `#rrggbbaa`, o nome de uma cor do tema, ou `nome/40` com a opacidade.
    fn cor(&mut self, d: &Dynamic) -> Option<Hsla> {
        if !d.is_string() {
            return None;
        }
        let t = d.to_string();
        if t == "nada" {
            return Some(gpui::transparent_black());
        }
        let (nome, a) = match t.split_once('/') {
            Some((n, a)) => (n.trim().to_owned(), a.trim().parse::<f32>().ok()?.clamp(0., 100.) / 100.),
            None => (t.trim().to_owned(), 1.),
        };
        let c = match CORES.iter().find(|c| c.chave == nome) {
            Some(c) => *(c.em)(&mut self.cores),
            None => temas::de_hex(&nome).filter(|_| nome.starts_with('#'))?,
        };
        Some(c.opacity(a))
    }

    fn fundo(&mut self, d: &Dynamic) -> Option<Background> {
        let Some(l) = lista(d) else { return self.cor(d).map(Into::into) };
        let (a, b) = (self.cor(l.first()?)?, self.cor(l.get(1)?)?);
        Some(degrade(l.get(2).and_then(numero).unwrap_or(180.), [a, b]))
    }

    fn sombras(&mut self, d: &Dynamic) -> Option<Vec<BoxShadow>> {
        let l = lista(d).unwrap_or_else(|| vec![d.clone()]);
        ensure_len(&l, 6)?;
        l.iter()
            .map(|s| {
                let m = s.read_lock::<Map>()?;
                let n = |k: &str| m.get(k).and_then(numero).unwrap_or(0.);
                Some(BoxShadow {
                    color: self.cor(m.get("cor")?)?,
                    offset: point(px(n("x")), px(n("y"))),
                    blur_radius: px(n("desfoque").clamp(0., 200.)),
                    spread_radius: px(n("espalha")),
                    inset: m.get("dentro").is_some_and(|d| d.as_bool().unwrap_or(false)),
                })
            })
            .collect()
    }

    fn acoes(&mut self, d: &Dynamic) -> Option<Vec<Acao>> {
        let l = match lista(d) {
            Some(l) if l.first().is_some_and(Dynamic::is_array) => l,
            Some(l) => vec![l.into()],
            None if d.is_string() => vec![vec![d.clone()].into()],
            None => return d.is_unit().then(Vec::new),
        };
        ensure_len(&l, 8)?;
        let mut r = vec![];
        for a in &l {
            let a = lista(a)?;
            let nome = a.first().filter(|n| n.is_string())?.to_string();
            if !ACOES.iter().any(|(n, _)| *n == nome) {
                self.avisar(format!("não conheço a ação \"{nome}\""));
                continue;
            }
            r.push(Acao { nome, args: a[1..].iter().take(4).map(simples).collect::<Option<_>>()? });
        }
        Some(r)
    }

    fn visual(&mut self, m: &Map, dentro: bool) -> Visual {
        let mut v = Visual::default();
        let mut s = StyleRefinement::default();
        for (k, d) in m {
            // `()` é "não quero": deixa escrever `clique: if x { "sair" }`.
            if d.is_unit() {
                continue;
            }
            match self.regra(k, d, s.clone(), &mut v, m, dentro) {
                Some(novo) => s = novo,
                None if ESTILOS.contains(&k.as_str()) => {
                    let t: String = d.to_string().chars().take(60).collect();
                    self.avisar(format!("\"{k}\" não aceita {t}"));
                }
                None => self.avisar(format!("não conheço o estilo \"{k}\"")),
            }
        }
        // Uma forma pinta o próprio fundo; o retângulo da caixa ficaria sobrando nos cantos.
        if v.recorte.is_none() {
            if let Some(f) = v.fundo {
                s = s.bg(f);
            }
            if let Some(c) = v.borda {
                s = s.border_color(c);
                if !m.contains_key("borda_largura") && !dentro {
                    s = s.border_1();
                }
            }
        }
        v.refino = s;
        v
    }

    fn regra(&mut self, k: &str, d: &Dynamic, s: StyleRefinement, v: &mut Visual, m: &Map, dentro: bool) -> Option<StyleRefinement> {
        let tem = |k: &str| m.contains_key(k);
        let texto = || d.is_string().then(|| d.to_string());
        let sim = || d.as_bool().ok();
        // Um tamanho pedido em pontos é para valer, mesmo faltando espaço.
        let firme = |s: StyleRefinement| if numero(d).is_some() && !tem("encolhe") && !tem("cresce") { s.flex_shrink_0() } else { s };
        Some(match k {
            "largura" => firme(s.w(medida(d)?)),
            "altura" => firme(s.h(medida(d)?)),
            "largura_min" => s.min_w(medida(d)?),
            "largura_max" => s.max_w(medida(d)?),
            "altura_min" => s.min_h(medida(d)?),
            "altura_max" => s.max_h(medida(d)?),
            "cresce" => {
                let n = numero(d).or_else(|| sim().map(|b| if b { 1. } else { 0. }))?.max(0.);
                let s = s.flex_grow(n).flex_shrink_1().flex_basis(px(0.));
                // Sem isto um texto comprido empurraria os vizinhos para fora da janela.
                let s = if tem("largura_min") { s } else { s.min_w(px(0.)) };
                if tem("altura_min") { s } else { s.min_h(px(0.)) }
            }
            "encolhe" => s.flex_shrink(numero(d).or_else(|| sim().map(|b| if b { 1. } else { 0. }))?.max(0.)),
            "proporcao" => s.aspect_ratio(numero(d).filter(|n| *n > 0.01)?),
            "direcao" => match &*texto()? {
                "linha" => s.flex().flex_row(),
                "coluna" => s.flex().flex_col(),
                "linha_ao_contrario" => s.flex().flex_row_reverse(),
                "coluna_ao_contrario" => s.flex().flex_col_reverse(),
                _ => return None,
            },
            "alinha" => match &*texto()? {
                "inicio" => s.items_start(),
                "centro" => s.items_center(),
                "fim" => s.items_end(),
                "estica" => s.items_stretch(),
                "base" => s.items_baseline(),
                _ => return None,
            },
            "alinha_eu" => match &*texto()? {
                "inicio" => s.self_start(),
                "centro" => s.self_center(),
                "fim" => s.self_end(),
                "estica" => s.self_stretch(),
                _ => return None,
            },
            "distribui" => match &*texto()? {
                "inicio" => s.justify_start(),
                "centro" => s.justify_center(),
                "fim" => s.justify_end(),
                "entre" => s.justify_between(),
                "volta" => s.justify_around(),
                "igual" => s.justify_evenly(),
                _ => return None,
            },
            "quebra" => if sim()? { s.flex_wrap() } else { s.flex_nowrap() },
            "folga" => s.gap(definida(d)?),
            "folga_x" => s.gap_x(definida(d)?),
            "folga_y" => s.gap_y(definida(d)?),
            "dentro" => {
                let [a, b, c, e] = quatro(d, definida)?;
                s.pt(a).pr(b).pb(c).pl(e)
            }
            "fora" => {
                let [a, b, c, e] = quatro(d, medida)?;
                s.mt(a).mr(b).mb(c).ml(e)
            }
            "colunas" => s.grid().grid_cols(numero(d)?.clamp(1., 24.) as u16),
            "ocupa" => s.col_span(numero(d)?.clamp(1., 24.) as u16),
            "topo" => s.absolute().top(medida(d)?),
            "baixo" => s.absolute().bottom(medida(d)?),
            "esquerda" => s.absolute().left(medida(d)?),
            "direita" => s.absolute().right(medida(d)?),
            "fundo" => {
                v.fundo = Some(self.fundo(d)?);
                s
            }
            "borda" => {
                v.borda = Some(self.cor(d)?);
                if v.borda_largura == 0. {
                    v.borda_largura = 1.;
                }
                s
            }
            "borda_largura" => {
                let l = quatro(d, numero)?.map(|n| n.clamp(0., 200.));
                v.borda_largura = l[0];
                if tem("corte") || tem("forma") {
                    return Some(s);
                }
                let l = l.map(|n| AbsoluteLength::from(px(n)));
                s.border_t(l[0]).border_r(l[1]).border_b(l[2]).border_l(l[3])
            }
            "borda_tracejada" => if sim()? { s.border_dashed() } else { s },
            "cantos" => {
                let l = quatro(d, numero)?.map(|n| n.max(0.));
                v.cantos = Some(l[0]);
                let [a, b, c, e] = l.map(px);
                s.rounded_tl(a).rounded_tr(b).rounded_br(c).rounded_bl(e)
            }
            "corte" => {
                v.recorte = Some(Recorte::Cantos(quatro(d, numero)?.map(|n| n.max(0.))));
                s
            }
            "forma" => {
                let l = lista(d)?;
                let p: Vec<_> = l
                    .iter()
                    .map(|p| {
                        let p = lista(p)?;
                        Some((numero(p.first()?)? / 100., numero(p.get(1)?)? / 100.))
                    })
                    .collect::<Option<_>>()?;
                if !(3..=64).contains(&p.len()) {
                    return None;
                }
                v.recorte = Some(Recorte::Pontos(p));
                s
            }
            "sombra" => s.shadow(self.sombras(d)?),
            "brilho" => {
                let c = self.cor(d)?;
                let b = |cor, r| BoxShadow { color: cor, offset: point(px(0.), px(0.)), blur_radius: px(r), spread_radius: px(0.), inset: false };
                s.shadow(vec![b(c, 6.), b(c.opacity(0.5), 22.)])
            }
            "opacidade" => s.opacity(numero(d)?.clamp(0., 1.)),
            "cor" => {
                let c = self.cor(d)?;
                v.cor = Some(c);
                s.text_color(c)
            }
            "tamanho" => s.text_size(letra(numero(d)?.clamp(4., 200.))),
            "peso" => s.font_weight(FontWeight(numero(d)?.clamp(100., 900.))),
            "fonte" => s.font_family(texto()?.chars().take(60).collect::<String>()),
            "italico" => if sim()? { s.italic() } else { s.not_italic() },
            "sublinhado" => if sim()? { s.underline() } else { s.text_decoration_none() },
            "riscado" => if sim()? { s.line_through() } else { s },
            "espaco_linha" => s.line_height(relative(numero(d)?.clamp(0.5, 5.))),
            "texto" => s.text_align(match &*texto()? {
                "esquerda" => TextAlign::Left,
                "centro" => TextAlign::Center,
                "direita" => TextAlign::Right,
                _ => return None,
            }),
            "corta" => if sim()? { s.truncate() } else { s },
            "linhas" => s.line_clamp(numero(d)?.clamp(1., 100.) as usize),
            "esconde" => if sim()? { s.overflow_hidden() } else { s },
            "cursor" => match &*texto()? {
                "mao" => s.cursor_pointer(),
                "seta" => s.cursor_default(),
                _ => return None,
            },
            _ => {
                match k {
                    // Dentro de `passa` e de `aperta` só a aparência muda.
                    _ if dentro => return None,
                    "rola" => {
                        v.rola = match &*texto()? {
                            "y" => (false, true),
                            "x" => (true, false),
                            "xy" => (true, true),
                            _ => return None,
                        }
                    }
                    "no_fim" => v.no_fim = sim()?,
                    "lado" => v.lado = Some(numero(d)?.clamp(1., 2000.)),
                    "ajuste" => {
                        v.ajuste = Some(match &*texto()? {
                            "cobrir" => gpui::ObjectFit::Cover,
                            "caber" => gpui::ObjectFit::Contain,
                            "esticar" => gpui::ObjectFit::Fill,
                            _ => return None,
                        })
                    }
                    "cheio" => v.cheio = sim()?,
                    "arrasta" => v.arrasta = sim()?,
                    "clique" => v.clique = self.acoes(d)?,
                    "clique_duplo" => v.duplo = self.acoes(d)?,
                    "clique_direito" => v.direito = self.acoes(d)?,
                    "dica" => v.dica = Some(texto()?.chars().take(120).collect::<String>().into()),
                    "id" => v.id = Some(simples(d)?.to_string().chars().take(120).collect::<String>().into()),
                    "grupo" => v.grupo = sim()?,
                    "passa" | "aperta" | "passa_grupo" => {
                        let x = Some(Box::new(self.visual(&*d.read_lock::<Map>()?, true)));
                        match k {
                            "passa" => v.passa = x,
                            "aperta" => v.aperta = x,
                            _ => v.passa_grupo = x,
                        }
                    }
                    "anima" => {
                        let (nome, dura) = match d.read_lock::<Map>() {
                            Some(m) => (m.get("tipo")?.to_string(), m.get("dura").and_then(numero)),
                            None => (texto()?, None),
                        };
                        let (_, a, padrao) = MOVIMENTOS.iter().find(|(n, ..)| *n == nome)?;
                        v.anima = Some((*a, dura.map_or(*padrao, |d| d.clamp(50., 60_000.) as u64)));
                    }
                    _ => return None,
                }
                s
            }
        })
    }

    fn no(&mut self, d: &Dynamic, fundo: usize) -> Result<Option<No>> {
        if d.is_unit() || d.as_bool() == Ok(false) {
            return Ok(None);
        }
        self.nos += 1;
        ensure!(self.nos <= NOS_MAX, "o tema desenha coisas demais: passou de {NOS_MAX} partes");
        ensure!(fundo <= FUNDO_MAX, "caixas dentro de caixas demais: passou de {FUNDO_MAX}");
        let Some(m) = d.read_lock::<Map>() else {
            // Um texto solto vale como `texto(...)`.
            let t = simples(d).with_context(|| format!("não sei desenhar {}", d.type_name()))?;
            let t = t.as_str().map_or_else(|| t.to_string(), str::to_owned);
            return Ok(Some(No { tipo: Tipo::Texto(t.into()), v: Visual::default(), filhos: vec![] }));
        };
        let campo = |k: &str| m.get(k).map(|d| d.to_string()).unwrap_or_default();
        let a = campo("a");
        let tipo = match &*campo("no") {
            "caixa" => Tipo::Caixa,
            "texto" => Tipo::Texto(a.into()),
            "icone" => Tipo::Icone(a),
            "imagem" => Tipo::Imagem(a),
            "foto" => Tipo::Foto(a),
            "bicho" => Tipo::Bicho(a),
            "botao" => Tipo::Botao(a.into()),
            "quadro" => Tipo::Quadro(a, campo("b")),
            "video" => Tipo::Video(a, campo("b")),
            "campo" if CAMPOS.contains(&&*a) => Tipo::Campo(a),
            "campo" => bail!("não existe o campo \"{a}\". Use {}", CAMPOS.join(", ")),
            "peca" if PARTES.iter().chain(PEDACOS).any(|(n, _)| *n == a && !matches!(*n, "tela" | "fundo" | "quadro")) => Tipo::Peca(a),
            "peca" => bail!("não existe a peça \"{a}\""),
            _ => bail!("um mapa solto no lugar de uma caixa. Use caixa(#{{...}}, [...])"),
        };
        let vazio = Map::new();
        let e = m.get("estilo").and_then(|e| e.read_lock::<Map>());
        let v = self.visual(e.as_deref().unwrap_or(&vazio), false);
        let mut filhos = vec![];
        if let Some(f) = m.get("filhos") {
            for f in lista(f).unwrap_or_else(|| vec![f.clone()]) {
                // Listas dentro da lista entram em ordem: `[titulo, linhas, rodape]`.
                match lista(&f) {
                    Some(l) => {
                        for f in &l {
                            filhos.extend(self.no(f, fundo + 1)?);
                        }
                    }
                    None => filhos.extend(self.no(&f, fundo + 1)?),
                }
            }
        }
        Ok(Some(No { tipo, v, filhos }))
    }
}

fn ensure_len(l: &[Dynamic], max: usize) -> Option<()> {
    (l.len() <= max).then_some(())
}

// --- o motor ---

fn no(tipo: &str, a: Dynamic, estilo: Map, filhos: Array) -> Map {
    let mut m = Map::new();
    m.insert("no".into(), tipo.into());
    m.insert("a".into(), a);
    m.insert("estilo".into(), estilo.into());
    m.insert("filhos".into(), filhos.into());
    m
}

/// `linha` e `coluna` são caixas com os filhos já arrumados; o estilo de quem chama manda mais.
fn arrumada(base: &[(&str, &str)], e: Map, filhos: Array) -> Map {
    let mut m: Map = base.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    m.extend(e);
    no("caixa", Dynamic::UNIT, m, filhos)
}

const LINHA: &[(&str, &str)] = &[("direcao", "linha"), ("alinha", "centro")];
const COLUNA: &[(&str, &str)] = &[("direcao", "coluna")];

fn motor() -> Engine {
    let mut e = Engine::new_raw();
    e.register_global_module(rhai::packages::StandardPackage::new().as_shared_module());
    for s in ["eval", "import", "export"] {
        e.disable_symbol(s);
    }
    e.set_max_operations(3_000_000)
        .set_max_call_levels(24)
        .set_max_expr_depths(96, 64)
        .set_max_string_size(4 << 20)
        // O Rhai soma tudo o que está dentro: uma página com 300 salas passa de 10 mil.
        .set_max_array_size(200_000)
        .set_max_map_size(200_000)
        .set_max_variables(400)
        .set_max_functions(400);
    e.on_print(|t| motor::anota!("tema: {}", t.chars().take(200).collect::<String>()));
    e.on_debug(|t, _, p| motor::anota!("tema {p:?}: {}", t.chars().take(200).collect::<String>()));

    e.register_fn("caixa", |s: Map, f: Array| arrumada(&[], s, f));
    e.register_fn("caixa", |s: Map| arrumada(&[], s, vec![]));
    e.register_fn("linha", |s: Map, f: Array| arrumada(LINHA, s, f));
    e.register_fn("linha", |f: Array| arrumada(LINHA, Map::new(), f));
    e.register_fn("coluna", |s: Map, f: Array| arrumada(COLUNA, s, f));
    e.register_fn("coluna", |f: Array| arrumada(COLUNA, Map::new(), f));
    e.register_fn("espaco", || arrumada(&[], Map::from([("cresce".into(), true.into())]), vec![]));
    for (nome, tipo) in [("texto", "texto"), ("icone", "icone"), ("imagem", "imagem"), ("foto", "foto"), ("bicho", "bicho"), ("campo", "campo"), ("peca", "peca")] {
        e.register_fn(nome, move |a: Dynamic, s: Map| no(tipo, a, s, vec![]));
        e.register_fn(nome, move |a: Dynamic| no(tipo, a, Map::new(), vec![]));
    }
    e.register_fn("botao", |t: Dynamic, a: Dynamic, mut s: Map| {
        s.insert("clique".into(), a);
        no("botao", t, s, vec![])
    });
    e.register_fn("botao", |t: Dynamic, a: Dynamic| no("botao", t, Map::from([("clique".into(), a)]), vec![]));
    for tipo in ["quadro", "video"] {
        let par = move |id: Dynamic, canal: Dynamic, s: Map| {
            let mut m = no(tipo, id, s, vec![]);
            m.insert("b".into(), canal);
            m
        };
        e.register_fn(tipo, par);
        e.register_fn(tipo, move |id: Dynamic, canal: Dynamic| par(id, canal, Map::new()));
    }
    let junta = |l: &[Dynamic]| -> Array { l.to_vec() };
    e.register_fn("acao", move |n: Dynamic| junta(&[n]));
    e.register_fn("acao", move |n: Dynamic, a: Dynamic| junta(&[n, a]));
    e.register_fn("acao", move |n: Dynamic, a: Dynamic, b: Dynamic| junta(&[n, a, b]));
    // Um texto curto: cabe, ou termina com reticências.
    e.register_fn("curto", |t: &str, n: i64| {
        let n = n.clamp(1, 1000) as usize;
        if t.chars().count() <= n { t.to_owned() } else { t.chars().take(n - 1).collect::<String>() + "…" }
    });
    e
}

fn dinamico(v: &Value) -> Dynamic {
    match v {
        Value::Null => Dynamic::UNIT,
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => n.as_i64().map(Dynamic::from).unwrap_or_else(|| n.as_f64().unwrap_or(0.).into()),
        Value::String(s) => s.clone().into(),
        Value::Array(l) => l.iter().map(dinamico).collect::<Array>().into(),
        Value::Object(m) => m.iter().map(|(k, v)| (k.as_str().into(), dinamico(v))).collect::<Map>().into(),
    }
}

pub struct Roteiro {
    motor: Engine,
    ast: Option<AST>,
    funcoes: Vec<String>,
    comeco: Rc<RefCell<Instant>>,
    estado: Value,
    g: Dynamic,
    /// O que já foi desenhado com este estado. Vazio: a parte falhou, e vale a do app.
    feitos: HashMap<(String, String), Option<Rc<No>>>,
    pub figuras: HashMap<String, Figura>,
    /// O que impediu uma parte de aparecer.
    pub erros: Vec<String>,
    /// O que foi ignorado.
    pub avisos: Vec<String>,
    /// O que ficou escrito em `erros.txt`.
    pub contado: Option<String>,
}

/// O erro do Rhai em português claro, com a linha.
fn explicar(e: &rhai::EvalAltResult) -> String {
    use rhai::EvalAltResult::*;
    let onde = e.position().line().map(|l| format!("linha {l}: ")).unwrap_or_default();
    let que = match e.unwrap_inner() {
        ErrorTerminated(..) | ErrorTooManyOperations(..) => "o código demora demais para desenhar".into(),
        ErrorStackOverflow(..) => "uma função chama a si mesma sem parar".into(),
        ErrorVariableNotFound(n, _) => format!("não existe a variável {n}"),
        ErrorFunctionNotFound(n, _) => format!("não existe a função {n}"),
        ErrorDataRace(..) => "a lista e a função que a percorre usam a mesma variável. Guarde a lista antes: \
                              let salas = g.salas; salas.filter(|s| ... g.busca ...)"
            .into(),
        ErrorDataTooLarge(..) => "o código junta coisas demais".into(),
        ErrorDotExpr(t, _) if t.contains("type '()'") => {
            format!("não dá para ler '{}' de um valor vazio, ()", t.split('\'').nth(1).unwrap_or("?"))
        }
        ErrorPropertyNotFound(n, _) => format!("não existe {n}"),
        outro => outro.to_string(),
    };
    format!("{onde}{que}")
}

impl Roteiro {
    pub fn novo(p: Pacote) -> Self {
        let mut motor = motor();
        let comeco = Rc::new(RefCell::new(Instant::now()));
        let c = comeco.clone();
        motor.on_progress(move |n| (n % 256 == 0 && c.borrow().elapsed() > TEMPO).then_some(Dynamic::UNIT));
        let (mut erros, mut avisos) = (vec![], p.avisos);
        let ast = motor.compile(&p.codigo).map_err(|e| {
            let onde = e.position().line().map(|l| format!("linha {l}: ")).unwrap_or_default();
            erros.push(format!("{onde}{}", e.err_type()));
        });
        let mut funcoes = vec![];
        for f in ast.iter().flat_map(|a| a.iter_functions()) {
            let Some(parte) = f.name.strip_prefix("desenhar_") else { continue };
            let quer = if parte == "quadro" { 2 } else { 1 };
            if !PARTES.iter().any(|(n, _)| *n == parte) {
                avisos.push(format!("não existe a parte \"{parte}\", de {}", f.name));
            } else if f.params.len() != quer {
                erros.push(format!("{} precisa receber {}", f.name, if quer == 2 { "(g, q)" } else { "(g)" }));
            } else {
                funcoes.push(parte.to_owned());
            }
        }
        Self {
            motor,
            ast: ast.ok(),
            funcoes,
            comeco,
            estado: Value::Null,
            g: Dynamic::UNIT,
            feitos: HashMap::new(),
            figuras: p.figuras,
            erros,
            avisos,
            contado: None,
        }
    }

    pub fn tem(&self, parte: &str) -> bool {
        self.funcoes.iter().any(|f| f == parte)
    }

    /// Esquece o que foi desenhado: as cores mudaram.
    pub fn sujar(&mut self) {
        self.estado = Value::Null;
        self.feitos.clear();
    }

    /// O código só roda de novo quando algo que ele vê mudou: um vídeo a 60 quadros não o chama 60 vezes.
    pub fn ver(&mut self, estado: Value) {
        if self.estado != estado {
            self.g = dinamico(&estado).into_shared();
            self.estado = estado;
            self.feitos.clear();
        }
    }

    pub fn desenhar(&mut self, parte: &str, arg: Option<&Value>, cores: &Cores) -> Option<Rc<No>> {
        if !self.tem(parte) {
            return None;
        }
        let chave = (parte.to_owned(), arg.map(Value::to_string).unwrap_or_default());
        if let Some(f) = self.feitos.get(&chave) {
            return f.clone();
        }
        let r = self.rodar(parte, arg, cores);
        let r = match r {
            Ok(n) => Some(Rc::new(n)),
            Err(e) => {
                let e = format!("desenhar_{parte}, {e:#}");
                if self.erros.len() < 10 && !self.erros.contains(&e) {
                    self.erros.push(e);
                }
                None
            }
        };
        self.feitos.insert(chave, r.clone());
        r
    }

    fn rodar(&mut self, parte: &str, arg: Option<&Value>, cores: &Cores) -> Result<No> {
        let ast = self.ast.as_ref().context("o código não abriu")?;
        *self.comeco.borrow_mut() = Instant::now();
        let nome = format!("desenhar_{parte}");
        let g = self.g.clone();
        let mut s = Scope::new();
        // Um defeito do Rhai é um erro do tema, e não a queda do app.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match arg {
            Some(a) => self.motor.call_fn::<Dynamic>(&mut s, ast, nome, (g, dinamico(a))),
            None => self.motor.call_fn::<Dynamic>(&mut s, ast, nome, (g,)),
        }))
        .map_err(|_| anyhow::anyhow!("o código confundiu o interpretador; escreva essa parte de outro jeito"))?;
        let d = r.map_err(|e| anyhow::anyhow!(explicar(&e)))?;
        let mut l = Leitor { cores: *cores, avisos: &mut self.avisos, nos: 0 };
        // Nada devolvido é "não quero esta parte".
        Ok(l.no(&d, 0)?.unwrap_or_else(|| No { tipo: Tipo::Caixa, v: Visual::default(), filhos: vec![] }))
    }

    /// O texto de `erros.txt`.
    pub fn conta(&self) -> String {
        let mut s = String::new();
        for (t, l) in [("Erros", &self.erros), ("Avisos", &self.avisos)] {
            if !l.is_empty() {
                s += &format!("{t}:\n{}\n", l.iter().map(|x| format!("- {x}")).collect::<Vec<_>>().join("\n"));
            }
        }
        if s.is_empty() { "Tudo certo.\n".into() } else { s }
    }
}

thread_local! {
    /// Os ícones do tema em uso. Um com o nome de um ícone do app entra no lugar dele em toda parte.
    static ICONES: RefCell<HashMap<String, Arc<[u8]>>> = RefCell::default();
}

pub fn por_icones(i: HashMap<String, Arc<[u8]>>) {
    ICONES.with(|x| *x.borrow_mut() = i);
}

pub fn icone(nome: &str) -> Option<Arc<[u8]>> {
    ICONES.with(|x| x.borrow().get(nome).cloned())
}

// --- os que já vêm no app ---

pub struct Pronto {
    pub id: &'static str,
    pub arquivos: &'static [(&'static str, &'static [u8])],
}

impl Pronto {
    pub fn texto(&self, nome: &str) -> &'static str {
        self.arquivos.iter().find(|(n, _)| *n == nome).and_then(|(_, b)| std::str::from_utf8(b).ok()).unwrap_or_default()
    }
}

macro_rules! prontos {
    ($($id:literal [$($f:literal),* $(,)?])*) => {
        /// O primeiro é o modelo de quem vai escrever o seu.
        pub const PRONTOS: &[Pronto] = &[$(Pronto {
            id: $id,
            arquivos: &[$(($f, include_bytes!(concat!("../temas-prontos/", $id, "/", $f)))),*],
        }),*];
    };
}

prontos! {
    "modelo" ["tema.json", "tela.rhai"]
    "cyberpunk" [
        "tema.json", "tela.rhai", "icones/mic.svg", "icones/mic-mudo.svg", "icones/tela.svg", "icones/sair.svg",
        "icones/alvo.svg", "imagens/linhas.png", "imagens/cidade.svg", "fontes/PlacaNeon.ttf", "fontes/Rajdhani-Medium.ttf",
        "fontes/Rajdhani-Bold.ttf", "fontes/OFL-PlacaNeon.txt", "fontes/OFL-Rajdhani.txt",
    ]
    "mensageiro" ["tema.json", "tela.rhai", "icones/telefone.svg", "icones/desligar.svg", "icones/nuvem.svg"]
    "velho-oeste" [
        "tema.json", "tela.rhai", "icones/estrela.svg", "icones/estrela-cheia.svg", "icones/ferradura.svg", "imagens/papel.jpg",
        "imagens/noite.jpg", "imagens/traco.svg", "fontes/Rye-Regular.ttf", "fontes/CrimsonText-Regular.ttf",
        "fontes/CrimsonText-SemiBold.ttf", "fontes/OFL-Rye.txt", "fontes/OFL-CrimsonText.txt",
    ]
}

/// Escreve os arquivos de um tema em uma pasta nova.
pub fn gravar(pasta: &Path, arquivos: &[(impl AsRef<str>, impl AsRef<[u8]>)]) -> Result<()> {
    let nova = pasta.with_extension("novo");
    let _ = fs::remove_dir_all(&nova);
    for (n, b) in arquivos {
        ensure!(caminho_bom(n.as_ref()), "nome de arquivo inválido");
        let f = nova.join(n.as_ref());
        fs::create_dir_all(f.parent().context("pasta")?)?;
        fs::write(f, b.as_ref())?;
    }
    Ok(fs::rename(nova, pasta)?)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::temas::{GUIA_CODIGO, Tema};

    fn roteiro(codigo: &str) -> Roteiro {
        Roteiro::novo(Pacote { codigo: codigo.into(), ..Default::default() })
    }

    fn cores() -> Cores {
        crate::cores::paleta(true, 0)
    }

    /// O `g` de exemplo que está no guia.
    fn exemplo() -> Value {
        let t = GUIA_CODIGO.split("```json").nth(1).unwrap().split("```").next().unwrap();
        serde_json::from_str(t).unwrap()
    }

    #[test]
    fn desenha_o_que_o_codigo_pede() {
        let mut r = roteiro(
            r##"const COR = "destaque/50";
            fn cartao(s) { linha(#{fundo: global::COR, clique: acao("entrar", s.codigo)}, [texto(s.nome), if s.pessoas > 3 { icone("gente") }]) }
            fn desenhar_tela(g) { coluna(#{folga: 8, dentro: [4, "10%"]}, [ "oi", g.salas.map(|s| cartao(s)), espaco() ]) }"##,
        );
        r.ver(exemplo());
        let n = r.desenhar("tela", None, &cores()).unwrap_or_else(|| panic!("{:?}", r.erros));
        assert!(r.avisos.is_empty() && r.erros.is_empty(), "{:?} {:?}", r.avisos, r.erros);
        assert_eq!(n.filhos[0].tipo, Tipo::Texto("oi".into()));
        let salas = exemplo()["salas"].as_array().unwrap().len();
        assert_eq!(n.filhos.len(), salas + 2);
        assert_eq!(n.filhos[1].v.clique[0].nome, "entrar");
        assert!(n.filhos[1].v.refino.background.is_some());
        assert!(Rc::ptr_eq(&n, &r.desenhar("tela", None, &cores()).unwrap()), "com o mesmo estado, não roda de novo");
    }

    #[test]
    fn codigo_ruim_nao_trava_nem_sai_da_caixa() {
        for (codigo, quer) in [
            ("fn desenhar_tela(g) { loop {} }", "demora demais"),
            ("fn a(n) { a(n) } fn desenhar_tela(g) { a(1) }", "sem parar"),
            ("fn desenhar_tela(g) { linha(g.salas.map(|s| g.hora)) }", "Guarde a lista antes"),
            ("fn desenhar_tela(g) { x }", "linha 1: não existe a variável x"),
            ("fn desenhar_tela(g) { let l = []; loop { l.push(caixa(#{})); } }", "demais"),
            ("fn desenhar_tela(g) { let x = (); x.mic }", "linha 1: não dá para ler 'mic'"),
            ("fn desenhar_tela(g) { let c = caixa(#{}); for i in 0..60 { c = caixa(#{}, [c]); } c }", "caixas dentro"),
            ("fn desenhar_tela(g) { campo(\"senha\") }", "não existe o campo"),
            ("fn desenhar_tela(g) { #{a: 1} }", "mapa solto"),
            ("fn desenhar_tela(g) { peca(\"tela\") }", "não existe a peça"),
        ] {
            let mut r = roteiro(codigo);
            r.ver(exemplo());
            assert!(r.desenhar("tela", None, &cores()).is_none(), "{codigo}");
            assert!(r.erros.iter().any(|e| e.contains(quer)), "{codigo}: {:?}", r.erros);
        }
        for codigo in ["import \"x\" as y;", "eval(\"1\")", "fn desenhar_tela(g) {", "fn desenhar_tela() {}"] {
            let mut r = roteiro(codigo);
            assert!(!r.erros.is_empty() && r.desenhar("tela", None, &cores()).is_none(), "{codigo}");
        }
    }

    #[test]
    fn o_que_nao_entende_vira_aviso_e_o_resto_fica() {
        let mut r = roteiro(
            r##"fn desenhar_tela(g) { caixa(#{largura: 1.0/0.0, altura: 40, fundo: "azul", roda: 1, clique: "formatar", sombra: 3,
                passa: #{clique: "sair", cor: "#fff"}}) } fn desenhar_nada(g) { }"##,
        );
        r.ver(exemplo());
        let n = r.desenhar("tela", None, &cores()).unwrap();
        assert!(n.v.clique.is_empty() && n.v.refino.size.height.is_some() && n.v.refino.size.width.is_none());
        for k in ["largura", "fundo", "roda", "formatar", "sombra", "clique", "nada"] {
            assert!(r.avisos.iter().any(|a| a.contains(k)), "{k}: {:?}", r.avisos);
        }
        assert!(r.conta().contains("Avisos"));
    }

    /// O Rhai desiste do programa inteiro se achar um valor compartilhado dentro de uma lista.
    #[test]
    fn variavel_usada_por_uma_funcao_cabe_em_listas_e_mapas() {
        for corpo in [
            "let x = 1; let f = |a| a + x; let l = [x, [x]]; l.push(x); l += x; texto(l.len())",
            "let x = #{ a: 1 }; let f = |a| x.a + a; let m = #{ b: x }; m.c = x; m += #{ d: x }; let l = [m]; l.insert(0, x); texto(f.call(l.len()))",
            "let x = \"oi\"; let l = [1, 2].map(|a| x); l[0] = x; let k = l.map(|b| #{ x: x, b: b }); k[0].x = x; k[1] = x; texto(k.len())",
            "let l = [3, 1]; let f = |a| l.len() + a; l.push(l); let y = [l]; y += [l]; g.z = l; g.memoria.k = l; texto(f.call(1))",
            "let l = [1, 2]; let n = []; l.for_each(|a| n.push(a)); n.push(n); linha(#{ folga: n.len() }, [n.len(), \"a\"])",
            "let e = #{ folga: 2 }; let l = [1, 2].map(|a| linha(e, [a])); e.dentro = 3; linha(e, l)",
        ] {
            let mut r = roteiro(&format!("fn desenhar_tela(g) {{ {corpo} }}"));
            r.ver(exemplo());
            r.desenhar("tela", None, &cores());
            assert!(r.erros.is_empty(), "{corpo}: {:?}", r.erros);
        }
    }

    /// O que uma IA costuma responder: conversa em volta e cercas de código no meio.
    #[test]
    fn resposta_de_ia_vira_um_tema() {
        let ficha = PRONTOS[0].texto(FICHA);
        let resposta = format!(
            "Aqui está o seu tema:\n\n=== tema.json ===\n{ficha}\n=== tela.rhai ===\n```rhai\nfn desenhar_lateral(g) {{\n    \
             coluna(#{{ fundo: [\"#123\", \"#345\"] }}, [ icone(\"gato\"), texto(\"Olá, \" + g.eu.nome) ])\n}}\n```\n\n\
             === icones/gato.svg ===\n<svg viewBox=\"0 0 20 20\" xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M3 3h9v9z\"/></svg>\n\n\
             Espero que goste!\n"
        );
        let l = separar(&resposta).unwrap();
        assert_eq!(l.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["tema.json", "tela.rhai", "icones/gato.svg"]);
        assert!(Tema::ler(std::str::from_utf8(&l[0].1).unwrap()).is_ok());
        let p = std::env::temp_dir().join(format!("golive-ia-{}", std::process::id()));
        gravar(&p, &l).unwrap();
        let mut r = Roteiro::novo(Pacote::ler(&p).unwrap());
        r.ver(exemplo());
        assert!(r.desenhar("lateral", None, &cores()).is_some());
        assert_eq!(r.conta(), "Tudo certo.\n");
        std::fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn os_prontos_funcionam_em_todo_estado() {
        for p in PRONTOS {
            let (_, avisos) = Tema::ler(p.texto(FICHA)).unwrap();
            assert!(avisos.is_empty(), "{}: {avisos:?}", p.id);
            let onde = std::env::temp_dir().join(format!("golive-pronto-{}-{}", p.id, std::process::id()));
            gravar(&onde, p.arquivos).unwrap();
            let pacote = Pacote::ler(&onde).unwrap();
            assert!(pacote.avisos.is_empty(), "{}: {:?}", p.id, pacote.avisos);
            // Vai e volta inteiro pelo texto que se copia.
            let volta = separar(&juntar(&onde).unwrap()).unwrap();
            assert_eq!(volta.len(), p.arquivos.len(), "{}", p.id);
            for (n, b) in &volta {
                let era = p.arquivos.iter().find(|(x, _)| x == n).unwrap().1;
                // No Windows, o git troca o fim das linhas dos textos.
                let igual = match (std::str::from_utf8(b), std::str::from_utf8(era)) {
                    (Ok(b), Ok(era)) => b.trim_end().lines().eq(era.trim_end().lines()),
                    _ => b == era,
                };
                assert!(igual, "{}: {n}", p.id);
            }
            fs::remove_dir_all(&onde).unwrap();
            let mut r = Roteiro::novo(pacote);
            let mut casos = vec![];
            for pagina in ["inicio", "ajustes", "chamada"] {
                for chamada in [true, false] {
                    for cheio in [true, false] {
                        let mut g = exemplo();
                        g["pagina"] = pagina.into();
                        g["lateral_curta"] = cheio.into();
                        if !cheio {
                            for k in ["salas", "favoritas", "recentes"] {
                                g[k] = Value::Array(vec![]);
                            }
                            (g["atualizacao"], g["recado"], g["largura"]) = (Value::Null, Value::Null, 640.into());
                            g["salas_estado"] = "buscando".into();
                            for k in ["quadros", "mensagens", "fechadas"] {
                                g["chamada"][k] = Value::Array(vec![]);
                            }
                            g["chamada"]["entrou"] = false.into();
                        }
                        if !chamada {
                            if pagina == "chamada" {
                                continue;
                            }
                            g["chamada"] = Value::Null;
                        }
                        casos.push(g);
                    }
                }
            }
            // Um dia cheio: 300 salas e 100 mensagens têm de caber no tempo.
            for pagina in ["inicio", "chamada"] {
                let mut g = exemplo();
                g["pagina"] = pagina.into();
                g["salas"] = vec![g["salas"][0].clone(); 300].into();
                g["chamada"]["mensagens"] = vec![g["chamada"]["mensagens"][0].clone(); 100].into();
                casos.push(g);
            }
            for g in casos {
                let q = g["chamada"]["quadros"][0].clone();
                let na_sala = g["pagina"] == "chamada";
                r.ver(g);
                for (parte, _) in PARTES {
                    let so_na_sala = ["chamada", "topo", "palco", "quadro", "controles", "conversa"].contains(parte);
                    if r.tem(parte) && (na_sala || !so_na_sala) {
                        if *parte == "quadro" {
                            if !q.is_null() {
                                r.desenhar(parte, Some(&q), &cores());
                            }
                        } else {
                            r.desenhar(parte, None, &cores());
                        }
                    }
                }
                assert_eq!(r.conta(), "Tudo certo.\n", "{}", p.id);
            }
        }
    }

    #[test]
    fn o_guia_fala_de_tudo() {
        let tem = |k: &str| assert!(GUIA_CODIGO.contains(&format!("| `{k}` |")), "o guia não explica {k}");
        PARTES.iter().chain(PEDACOS).chain(ACOES).for_each(|(k, _)| tem(k));
        ESTILOS.iter().for_each(|k| tem(k));
        CAMPOS.iter().for_each(|k| tem(k));
        MOVIMENTOS.iter().for_each(|(k, ..)| tem(k));
        for t in GUIA_CODIGO.split("```rhai").skip(1) {
            let mut r = roteiro(t.split("```").next().unwrap());
            r.ver(exemplo());
            for (p, _) in PARTES.iter().filter(|(p, _)| *p != "quadro") {
                r.desenhar(p, None, &cores());
            }
            assert_eq!(r.conta(), "Tudo certo.\n", "exemplo do guia");
        }
    }

    #[test]
    fn um_tema_nao_escreve_fora_da_pasta_dele() {
        for n in ["../x.svg", "icones/../../x.svg", "/etc/x.svg", "C:x.svg", "icones/x.exe", "x.sh", ".x.svg", "fontes/a/b.ttf", "icones\\x.svg", "erros.txt/"] {
            assert!(!caminho_bom(n), "{n}");
        }
        assert!(separar("=== ../x.svg ===\na").is_err());
        assert!(separar("=== tema.json ===\n{}").is_err(), "falta o código");
        assert!(separar("{\"cores\": {}}").unwrap().is_empty(), "é um tema só de cores");
        let r = separar("Claro! Aqui está:\n\n**=== tema.json ===**\n```json\n{}\n```\n=== tela.rhai ===\n```rhai\nfn a() {}\n```\n").unwrap();
        assert_eq!(r[1], (CODIGO.to_owned(), b"fn a() {}\n".to_vec()));
    }

    #[test]
    fn desenho_e_fonte_de_estranho_passam_pela_conferencia() {
        assert!(svg_seguro(b"<svg xmlns='x'><path d='M0 0'/></svg>"));
        assert!(!svg_seguro(b"<svg><image href='/home/a/foto.png'/></svg>"));
        assert!(!svg_seguro(b"<!DOCTYPE x [<!ENTITY a 'b'>]><svg/>"));
        assert!(fonte_segura(include_bytes!("../arte/Outfit-Regular.ttf")).is_err(), "é a fonte do app");
        assert!(fonte_segura(b"nada").is_err());
        for b in [&b""[..], b"a", b"ab", b"abc", &[0, 255, 7, 128]] {
            assert_eq!(de_base64(&em_base64(b)).unwrap(), b);
        }
    }
}
