//! Temas feitos pela pessoa: um arquivo JSON por tema, em `temas/`, ao lado das preferências.
//!
//! `CORES` e `MEDIDAS` dizem tudo o que um tema muda. O arquivo, o editor e os avisos saem delas, e um teste confere
//! que o guia (docs/temas.md) fala de cada uma.

use crate::cores::{self, Cores, contraste};
use anyhow::{Context as _, Result, ensure};
use gpui::{Hsla, Pixels, RenderImage, Rgba, SharedString, px};
use serde_json::{Map, Value, json};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

/// O guia completo, para pessoas e para IAs.
pub const GUIA: &str = include_str!("../../docs/temas.md");
/// O guia de quem refaz a interface com código.
pub const GUIA_CODIGO: &str = include_str!("../../docs/temas-com-codigo.md");
const FORMATO: u64 = 1;
const ARQUIVO_MAX: u64 = 256 << 10;
const IMAGEM_MAX: u64 = 30 << 20;
/// Maior que isto não se vê diferença atrás da janela.
const IMAGEM_LADO: u32 = 1920;
pub const NOME_MAX: usize = 40;
const FONTE_MAX: usize = 60;
pub const FONTE: &str = "Outfit";

pub struct Cor {
    pub chave: &'static str,
    pub nome: &'static str,
    pub grupo: &'static str,
    pub para: &'static str,
    pub em: fn(&mut Cores) -> &mut Hsla,
}

macro_rules! cores {
    ($($grupo:literal { $($chave:literal $nome:literal $para:literal => $($campo:ident)+ $([$i:literal])?;)* })*) => {
        pub const CORES: &[Cor] = &[$($(
            Cor { chave: $chave, nome: $nome, grupo: $grupo, para: $para, em: |c| &mut c.$($campo)+ $([$i])? },
        )*)*];
    };
}

cores! {
    "Fundos" {
        "fundo_1" "Janela, em cima" "O fundo da janela inteira, onde o degradê começa." => fundo[0];
        "fundo_2" "Janela, embaixo" "Onde o degradê da janela termina." => fundo[1];
        "painel_1" "Barra lateral" "A barra da esquerda, onde o degradê começa." => painel[0];
        "painel_2" "Barra lateral, fim" "Onde o degradê da barra termina." => painel[1];
        "folha_1" "Página" "A página do meio e os diálogos, onde o degradê começa." => folha[0];
        "folha_2" "Página, fim" "Onde o degradê da página termina." => folha[1];
        "cartao" "Cartões" "Blocos dos ajustes, botões claros e a conversa." => cartao;
        "ficha" "Fichas" "Fundo discreto de itens e do que está sob o mouse. Costuma ser quase transparente." => ficha;
        "campo" "Campos" "Onde se escreve." => campo;
    }
    "Textos e linhas" {
        "tinta" "Texto" "O texto principal." => tinta;
        "suave" "Texto suave" "Ícones e textos de apoio." => suave;
        "fraca" "Texto fraco" "Explicações e detalhes. Ainda precisa ser lido." => fraca;
        "linha" "Linhas" "Os traços que separam itens de uma lista." => linha;
        "borda" "Bordas" "O contorno de cartões, campos e botões." => borda;
    }
    "Destaque" {
        "destaque" "Destaque" "O botão principal, chaves ligadas e réguas." => destaque;
        "no_destaque" "Texto no destaque" "O que se escreve em cima do destaque." => no_destaque;
        "destaque_leve" "Destaque leve" "O item escolhido e botões secundários." => destaque_leve;
        "destaque_texto" "Texto de destaque" "Links, ícones ativos e o texto sobre o destaque leve." => destaque_texto;
        "mata" "Segunda cor" "Fundo de parte dos retratos e quadros de pessoas." => mata;
        "noite" "Terceira cor" "Fundo de outra parte dos retratos e quadros." => noite;
    }
    "Avisos" {
        "ok" "Tudo certo" "O ponto de conectado." => ok;
        "perigo" "Perigo" "Sair, mudo e erros." => perigo;
        "fala" "Quem fala" "A borda de quem está falando." => fala;
    }
    "Vídeos" {
        "video" "Atrás do vídeo" "O que sobra em volta da imagem." => video;
        "sobre_video" "Etiquetas" "O fundo dos nomes e botões em cima dos vídeos." => sobre_video;
        "texto_video" "Texto das etiquetas" "Nomes e ícones em cima dos vídeos." => texto_video;
        "alerta_video" "Alerta no vídeo" "O botão de mudo e o de fechar em cima dos vídeos." => alerta_video;
    }
    "Profundidade" {
        "sombra" "Sombra" "A sombra dos painéis e cartões." => sombra;
        "veu" "Véu" "Cobre a janela atrás de um diálogo." => veu;
    }
}

pub struct Medida {
    pub chave: &'static str,
    pub nome: &'static str,
    pub para: &'static str,
    pub de: f32,
    pub ate: f32,
    pub passo: f32,
    /// Como o valor aparece: em %, em graus ou em pontos.
    pub unidade: &'static str,
    pub em: fn(&mut Estilo) -> &mut f32,
}

const fn m(
    chave: &'static str,
    nome: &'static str,
    para: &'static str,
    faixa: (f32, f32, f32),
    unidade: &'static str,
    em: fn(&mut Estilo) -> &mut f32,
) -> Medida {
    Medida { chave, nome, para, de: faixa.0, ate: faixa.1, passo: faixa.2, unidade, em }
}

pub const MEDIDAS: &[Medida] = &[
    m("cantos", "Cantos", "0 deixa tudo reto; 1 é o normal; 2 é bem redondo.", (0., 2., 0.05), "%", |e| &mut e.cantos),
    m("texto", "Tamanho do texto", "1 é o normal.", (0.85, 1.3, 0.05), "%", |e| &mut e.texto),
    m("sombra", "Sombra", "0 tira a sombra; 1 é o normal.", (0., 2., 0.05), "%", |e| &mut e.sombra),
    m("movimento", "Movimento", "Quanto duram as animações. 0 desliga.", (0., 2., 0.05), "%", |e| &mut e.movimento),
    m("angulo_fundo", "Degradê da janela", "A direção do degradê, em graus.", (0., 360., 5.), "°", |e| &mut e.angulo_fundo),
    m("angulo_painel", "Degradê da barra", "A direção do degradê, em graus.", (0., 360., 5.), "°", |e| &mut e.angulo_painel),
    m("angulo_folha", "Degradê da página", "A direção do degradê, em graus.", (0., 360., 5.), "°", |e| &mut e.angulo_folha),
    m("imagem_opacidade", "Força da imagem", "Quanto a imagem de fundo aparece.", (0., 1., 0.05), "%", |e| &mut e.imagem_opacidade),
    m("imagem_desfoque", "Desfoque da imagem", "0 é nítida.", (0., 40., 1.), "", |e| &mut e.imagem_desfoque),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Estilo {
    pub fonte: SharedString,
    pub cantos: f32,
    pub texto: f32,
    pub sombra: f32,
    pub movimento: f32,
    pub angulo_fundo: f32,
    pub angulo_painel: f32,
    pub angulo_folha: f32,
    /// O nome de um arquivo da pasta de temas.
    pub imagem: Option<String>,
    pub imagem_opacidade: f32,
    pub imagem_desfoque: f32,
}

impl Default for Estilo {
    fn default() -> Self {
        Self {
            fonte: FONTE.into(),
            cantos: 1.,
            texto: 1.,
            sombra: 1.,
            movimento: 1.,
            angulo_fundo: 180.,
            angulo_painel: 155.,
            angulo_folha: 135.,
            imagem: None,
            imagem_opacidade: 0.5,
            imagem_desfoque: 0.,
        }
    }
}

thread_local! {
    /// Só a janela desenha, e sempre na mesma linha de execução.
    static AGORA: RefCell<Estilo> = RefCell::default();
}

pub fn vestir(e: Estilo) {
    AGORA.with(|a| *a.borrow_mut() = e);
}

pub fn estilo<T>(f: impl FnOnce(&Estilo) -> T) -> T {
    AGORA.with(|e| f(&e.borrow()))
}

pub fn canto(v: f32) -> Pixels {
    px(v * estilo(|e| e.cantos))
}

pub fn letra(v: f32) -> Pixels {
    px(v * estilo(|e| e.texto))
}

/// A duração de uma animação. Nunca zero: o GPUI divide por ela.
pub fn dura(ms: u64) -> Duration {
    Duration::from_millis(((ms as f32 * estilo(|e| e.movimento)) as u64).max(1))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tema {
    pub nome: String,
    pub autor: String,
    pub escuro: bool,
    pub cores: Cores,
    pub estilo: Estilo,
}

pub fn em_hex(c: Hsla) -> String {
    let c: Rgba = c.into();
    let b = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let s = format!("#{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b));
    if b(c.a) == 255 { s } else { format!("{s}{:02x}", b(c.a)) }
}

/// #rgb, #rrggbb ou #rrggbbaa, com ou sem o #.
pub fn de_hex(t: &str) -> Option<Hsla> {
    let t = t.trim().trim_start_matches('#');
    if !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let t = match t.len() {
        3 => t.chars().flat_map(|c| [c, c]).chain("ff".chars()).collect(),
        6 => format!("{t}ff"),
        8 => t.to_owned(),
        _ => return None,
    };
    Some(gpui::rgba(u32::from_str_radix(&t, 16).ok()?).into())
}

/// Só um nome de arquivo da pasta de temas: um tema de outra pessoa não escolhe o que o app abre no computador, nem
/// faz o Windows procurar em um endereço de rede.
fn so_o_nome(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 120
        && !n.starts_with('.')
        && n.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        && [".png", ".jpg", ".jpeg", ".webp"].iter().any(|f| n.to_lowercase().ends_with(f))
}

fn curto(t: &str, max: usize) -> String {
    t.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_owned()
}

impl Tema {
    /// Lê um tema escrito à mão, por outra pessoa ou por uma IA. O que falta vem da paleta de fábrica, e o que não se
    /// entende vira aviso, sem perder o resto.
    pub fn ler(texto: &str) -> Result<(Self, Vec<String>)> {
        // IAs costumam pôr o JSON no meio de uma resposta.
        let i = texto.find('{').context("Não achei um tema aí. Ele começa com { e termina com }.")?;
        let f = texto.rfind('}').filter(|f| *f > i).context("O tema está cortado: falta o } do fim.")?;
        let v: Value = serde_json::from_str(&texto[i..=f])
            .map_err(|e| anyhow::anyhow!("O tema tem um erro de escrita na linha {}, coluna {}.", e.line(), e.column()))?;
        let o = v.as_object().context("Não achei um tema aí.")?;
        ensure!(o.contains_key("cores") || o.contains_key("estilo"), "Falta a parte \"cores\" do tema.");
        ensure!(
            o.get("formato").and_then(Value::as_u64).unwrap_or(FORMATO) <= FORMATO,
            "Este tema é de uma versão mais nova do app. Atualize e tente de novo."
        );
        let mut avisos = vec![];
        for k in o.keys().filter(|k| !["formato", "nome", "autor", "base", "cores", "estilo"].contains(&k.as_str())) {
            avisos.push(format!("não conheço \"{k}\""));
        }
        let texto = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default();
        let escuro = match texto("base") {
            "escuro" => true,
            "claro" => false,
            _ => {
                avisos.push("\"base\" precisa ser \"claro\" ou \"escuro\"; usei \"escuro\"".into());
                true
            }
        };
        let vazio = Map::new();
        let parte = |k: &str| o.get(k).and_then(Value::as_object).unwrap_or(&vazio);
        let mut cores = cores::paleta(escuro, 0);
        for (k, v) in parte("cores") {
            match (CORES.iter().find(|c| c.chave == k), v.as_str().and_then(de_hex)) {
                (Some(c), Some(v)) => *(c.em)(&mut cores) = v,
                (Some(_), None) => avisos.push(format!("a cor \"{k}\" não está no formato #rrggbb")),
                (None, _) => avisos.push(format!("não conheço a cor \"{k}\"")),
            }
        }
        let mut estilo = Estilo::default();
        for (k, v) in parte("estilo") {
            match (k.as_str(), v) {
                ("fonte", Value::String(f)) if !curto(f, FONTE_MAX).is_empty() => estilo.fonte = curto(f, FONTE_MAX).into(),
                ("imagem", Value::Null) => {}
                ("imagem", Value::String(i)) if i.is_empty() => {}
                ("imagem", Value::String(i)) if so_o_nome(i) => estilo.imagem = Some(i.clone()),
                ("imagem", _) => avisos.push("\"imagem\" é só o nome de um PNG, JPG ou WebP da pasta de temas".into()),
                _ => match (MEDIDAS.iter().find(|m| m.chave == k), v.as_f64()) {
                    (Some(m), Some(v)) => {
                        let v = v as f32;
                        *(m.em)(&mut estilo) = v.clamp(m.de, m.ate);
                        if !(m.de..=m.ate).contains(&v) {
                            avisos.push(format!("\"{k}\" vai de {} a {}", m.de, m.ate));
                        }
                    }
                    (Some(_), None) => avisos.push(format!("\"{k}\" precisa ser um número")),
                    (None, _) => avisos.push(format!("não conheço \"{k}\" no estilo")),
                },
            }
        }
        let nome = Some(curto(texto("nome"), NOME_MAX)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Sem nome".into());
        Ok((Self { nome, autor: curto(texto("autor"), NOME_MAX), escuro, cores, estilo }, avisos))
    }

    pub fn escrever(&self) -> String {
        let (mut c, mut e) = (self.cores, self.estilo.clone());
        let cores: Map<_, _> = CORES.iter().map(|x| (x.chave.into(), em_hex(*(x.em)(&mut c)).into())).collect();
        let mut estilo = Map::new();
        estilo.insert("fonte".into(), e.fonte.to_string().into());
        for x in MEDIDAS {
            // Sem o resto que a conta em f32 deixa: 0.85, e não 0.8500000238.
            estilo.insert(x.chave.into(), json!((f64::from(*(x.em)(&mut e)) * 100.).round() / 100.));
        }
        estilo.insert("imagem".into(), json!(e.imagem));
        let v = json!({
            "formato": FORMATO,
            "nome": self.nome,
            "autor": self.autor,
            "base": if self.escuro { "escuro" } else { "claro" },
            "cores": cores,
            "estilo": estilo,
        });
        serde_json::to_string_pretty(&v).unwrap_or_default()
    }

    /// O que vai ficar difícil de ler. Só avisa: quem decide é a pessoa.
    pub fn dificeis(&self) -> Vec<String> {
        let c = &self.cores;
        // O que é transparente mostra o que está atrás.
        let sobre = |a: Hsla, b: Hsla| b.blend(a);
        let folha = sobre(c.folha[1], c.fundo[1]);
        let cartao = sobre(c.cartao, folha);
        [
            ("Texto na página", c.tinta, folha),
            ("Texto na barra lateral", c.tinta, sobre(c.painel[1], c.fundo[1])),
            ("Texto nos cartões", c.tinta, cartao),
            ("Texto nos campos", c.tinta, sobre(c.campo, cartao)),
            ("Texto fraco na página", c.fraca, folha),
            ("Texto fraco nos cartões", c.fraca, cartao),
            ("Texto no botão principal", c.no_destaque, sobre(c.destaque, folha)),
            ("Texto de destaque", c.destaque_texto, sobre(c.destaque_leve, folha)),
        ]
        .into_iter()
        .map(|(n, t, f)| (n, contraste(sobre(t, f), f)))
        .filter(|(_, v)| *v < 4.5)
        .map(|(n, v)| format!("{n}: {v:.1}").replace('.', ","))
        .collect()
    }
}

pub fn pasta(base: &Path) -> PathBuf {
    base.join("temas")
}

/// Nome de arquivo que qualquer sistema aceita.
fn apelido(nome: &str) -> String {
    let mut s = String::new();
    for c in nome.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ô' | 'õ' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_ascii_alphanumeric() => c,
            _ => '-',
        };
        if c != '-' || !(s.is_empty() || s.ends_with('-')) {
            s.push(c);
        }
    }
    let s = s.trim_matches('-').to_owned();
    // O Windows não aceita arquivo com nome de aparelho.
    let aparelho = matches!(&s[..], "con" | "prn" | "aux" | "nul")
        || s.len() == 4 && (s.starts_with("com") || s.starts_with("lpt"));
    if s.is_empty() || aparelho { format!("tema-{s}").trim_matches('-').to_owned() } else { s }
}

/// Um apelido que nenhum outro tema usa.
pub fn apelido_livre(base: &Path, nome: &str) -> String {
    let a = apelido(nome);
    let livre = |a: &String| !pasta(base).join(format!("{a}.json")).exists() && !pasta(base).join(a).exists();
    std::iter::once(a.clone()).chain((2..).map(|n| format!("{a}-{n}"))).find(livre).unwrap_or(a)
}

/// A pasta de um tema com código. Vazio quando ele é um arquivo só.
pub fn pasta_de(base: &Path, id: &str) -> Option<PathBuf> {
    id.strip_suffix("/tema").map(|n| pasta(base).join(n))
}

/// O nome de um tema que mora em uma pasta.
pub fn id_da_pasta(nome: &str) -> String {
    format!("{nome}/tema")
}

/// Os arquivos `.json` e as pastas com `tema.json`.
fn fichas(base: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(pasta(base))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|a| {
            let f = a.path();
            let nome = a.file_name().to_str()?.to_owned();
            if f.is_dir() {
                let f = f.join("tema.json");
                return (!nome.ends_with(".novo") && f.is_file()).then(|| (id_da_pasta(&nome), f));
            }
            Some((nome.strip_suffix(".json")?.to_owned(), f))
        })
        .collect()
}

/// Todos os temas da pasta, em ordem de nome, e o que não deu para ler.
pub fn todos(base: &Path) -> (Vec<(String, Tema)>, Vec<String>) {
    let (mut l, mut erros) = (vec![], vec![]);
    for (id, f) in fichas(base) {
        let lido = fs::metadata(&f)
            .map_err(anyhow::Error::from)
            .and_then(|m| {
                ensure!(m.len() <= ARQUIVO_MAX, "O arquivo é grande demais para um tema.");
                Ok(fs::read_to_string(&f)?)
            })
            .and_then(|t| Tema::ler(&t));
        match lido {
            Ok((t, avisos)) => {
                erros.extend(avisos.into_iter().map(|a| format!("{id}: {a}")));
                l.push((id, t));
            }
            Err(e) => erros.push(format!("{id}: {e:#}")),
        }
    }
    l.sort_by_key(|(id, t)| (t.nome.to_lowercase(), id.clone()));
    (l, erros)
}

/// Muda quando qualquer arquivo da pasta muda, até dentro das pastas dos temas.
pub fn marca_da_pasta(base: &Path) -> BTreeSet<(PathBuf, u64, Option<SystemTime>)> {
    fn olhar(p: &Path, fundo: usize, l: &mut BTreeSet<(PathBuf, u64, Option<SystemTime>)>) {
        for a in fs::read_dir(p).into_iter().flatten().flatten() {
            let Ok(m) = a.metadata() else { continue };
            if m.is_dir() && fundo < 2 {
                olhar(&a.path(), fundo + 1, l);
            // Quem escreve os erros é o próprio app.
            } else if m.is_file() && a.file_name() != crate::roteiro::ERROS && l.len() < 5000 {
                l.insert((a.path(), m.len(), m.modified().ok()));
            }
        }
    }
    let mut l = BTreeSet::new();
    olhar(&pasta(base), 0, &mut l);
    l
}

/// Cria a pasta com o guia dentro: quem abrir com uma IA já tem as regras ali.
pub fn preparar(base: &Path) -> Result<PathBuf> {
    let p = pasta(base);
    fs::create_dir_all(&p)?;
    for (nome, texto) in [("LEIA-ME.md", GUIA), ("LEIA-ME-CODIGO.md", GUIA_CODIGO)] {
        let guia = p.join(nome);
        if fs::read_to_string(&guia).ok().as_deref() != Some(texto) {
            fs::write(guia, texto)?;
        }
    }
    Ok(p)
}

pub fn gravar(base: &Path, id: &str, t: &Tema) -> Result<()> {
    let p = preparar(base)?;
    // Ao lado e troca de uma vez: um corte no meio não estraga o tema que já existia.
    let novo = p.join(format!("{id}.novo"));
    fs::write(&novo, t.escrever())?;
    Ok(fs::rename(novo, p.join(format!("{id}.json")))?)
}

const COPIADA: &str = "fundo-";

pub fn apagar(base: &Path, id: &str) -> Result<()> {
    match pasta_de(base, id) {
        Some(p) => fs::remove_dir_all(p)?,
        None => fs::remove_file(pasta(base).join(format!("{id}.json")))?,
    }
    limpar_imagens(base);
    Ok(())
}

/// Tira as imagens que o app copiou e nenhum tema usa mais. As que a pessoa pôs na pasta ficam. Com um tema que não
/// deu para ler, nada sai: pode ser ele que usa.
pub fn limpar_imagens(base: &Path) {
    let arquivos = fs::read_dir(pasta(base)).into_iter().flatten().flatten();
    let nomes: Vec<String> = arquivos.map(|a| a.file_name().to_string_lossy().into_owned()).collect();
    let (temas, _) = todos(base);
    if temas.len() != fichas(base).len() {
        return;
    }
    let usadas: BTreeSet<_> = temas.into_iter().filter_map(|(_, t)| t.estilo.imagem).collect();
    for n in nomes.iter().filter(|n| n.starts_with(COPIADA) && so_o_nome(n) && !usadas.contains(*n)) {
        let _ = fs::remove_file(pasta(base).join(n));
    }
}

/// Copia a imagem escolhida para a pasta: o tema continua inteiro se a original sair do lugar.
pub fn trazer_imagem(base: &Path, de: &Path) -> Result<String> {
    ensure!(fs::metadata(de)?.len() <= IMAGEM_MAX, "a imagem passa de 30 MB");
    let b = fs::read(de)?;
    crate::perfil::abrir_imagem(&b).context("não consegui abrir essa imagem")?;
    let tipo = match image::guess_format(&b)? {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::WebP => "webp",
        _ => anyhow::bail!("use uma imagem PNG, JPG ou WebP"),
    };
    let marca = b.iter().fold(0xcbf2_9ce4_8422_2325u64, |a, b| (a ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3));
    let nome = format!("{COPIADA}{marca:016x}.{tipo}");
    fs::write(preparar(base)?.join(&nome), b)?;
    Ok(nome)
}

/// A imagem de fundo pronta para desenhar.
pub fn imagem(base: &Path, id: &str, nome: &str, desfoque: f32) -> Result<Arc<RenderImage>> {
    ensure!(so_o_nome(nome), "nome de imagem inválido");
    // A do próprio tema vale mais que a da pasta de todos.
    let dele = pasta_de(base, id).map(|p| p.join("imagens").join(nome)).filter(|f| f.is_file());
    let f = dele.unwrap_or_else(|| pasta(base).join(nome));
    ensure!(fs::metadata(&f)?.len() <= IMAGEM_MAX, "a imagem passa de 30 MB");
    pronta(&fs::read(f)?, desfoque)
}

pub fn pronta(b: &[u8], desfoque: f32) -> Result<Arc<RenderImage>> {
    let i = crate::perfil::abrir_imagem(b)?;
    let i = if i.width().max(i.height()) > IMAGEM_LADO {
        i.resize(IMAGEM_LADO, IMAGEM_LADO, image::imageops::FilterType::Triangle)
    } else {
        i
    };
    let mut i = if desfoque >= 1. { i.fast_blur(desfoque) } else { i }.into_rgba8();
    // O GPUI desenha em BGRA.
    i.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Ok(Arc::new(RenderImage::new(vec![image::Frame::new(i)])))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn base() -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
        static N: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!("golive-temas-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)))
    }

    #[test]
    fn vai_e_volta_igual() {
        for escuro in [false, true] {
            let mut t = Tema { nome: "Açaí".into(), autor: "Eu".into(), escuro, cores: cores::paleta(escuro, 3), estilo: Estilo::default() };
            t.estilo.cantos = 0.35;
            t.estilo.imagem = Some("minha foto.png".into());
            let (l, avisos) = Tema::ler(&t.escrever()).unwrap();
            assert!(avisos.is_empty(), "{avisos:?}");
            assert_eq!(l.escrever(), t.escrever());
        }
    }

    #[test]
    fn o_guia_fala_de_tudo_e_o_exemplo_dele_funciona() {
        for k in CORES.iter().map(|c| c.chave).chain(MEDIDAS.iter().map(|m| m.chave)).chain(["fonte", "imagem"]) {
            assert!(GUIA.contains(&format!("| `{k}` |")), "o guia não explica {k}");
        }
        let exemplo = GUIA.split("```json").nth(1).and_then(|e| e.split("```").next()).unwrap();
        let (t, avisos) = Tema::ler(exemplo).unwrap();
        assert!(avisos.is_empty(), "{avisos:?}");
        assert!(t.dificeis().is_empty(), "{:?}", t.dificeis());
        for c in CORES {
            assert!(exemplo.contains(&format!("\"{}\"", c.chave)), "o exemplo não tem {}", c.chave);
        }
        for m in MEDIDAS {
            assert!(GUIA.contains(&format!("| {} a {} |", m.de, m.ate)), "a faixa de {} mudou", m.chave);
        }
    }

    #[test]
    fn entende_a_resposta_de_uma_ia() {
        let (t, avisos) = Tema::ler("Claro! Aqui está:\n```json\n{\"nome\":\"Mar\",\"base\":\"claro\",\"cores\":{\"destaque\":\"#06c\"}}\n```\nGostou?").unwrap();
        assert_eq!((t.nome.as_str(), t.escuro, avisos.len()), ("Mar", false, 0));
        assert_eq!(em_hex(t.cores.destaque), "#0066cc");
        assert_eq!(t.cores.tinta, cores::paleta(false, 0).tinta, "o que falta vem da paleta");
    }

    #[test]
    fn erro_e_dito_sem_perder_o_resto() {
        let (t, a) = Tema::ler(r##"{"base":"escuro","cores":{"destaque":"azul","tinta":"#ffffff","botao":"#000"},"estilo":{"cantos":9,"imagem":"\\\\servidor\\a.png"}}"##).unwrap();
        assert_eq!(a.len(), 4, "{a:?}");
        assert_eq!((em_hex(t.cores.tinta).as_str(), t.estilo.cantos, t.estilo.imagem), ("#ffffff", 2., None));
        for ruim in ["", "oi", "{", "{}", "[1]", r#"{"cores":{"#, r#"{"formato":99,"cores":{}}"#] {
            assert!(Tema::ler(ruim).is_err(), "{ruim}");
        }
    }

    #[test]
    fn imagem_so_da_pasta_de_temas() {
        for ruim in ["../conta.json", "/etc/a.png", "C:\\a.png", "\\\\x\\a.png", "a/b.png", ".png", "", "a.svg", "c:a.png"] {
            assert!(!so_o_nome(ruim), "{ruim}");
        }
        assert!(so_o_nome("Minha foto.JPG"));
    }

    #[test]
    fn cada_tema_no_seu_arquivo() {
        let b = base();
        let t = Tema { nome: "Pôr do Sol!".into(), autor: String::new(), escuro: true, cores: cores::paleta(true, 0), estilo: Estilo::default() };
        for esperado in ["por-do-sol", "por-do-sol-2"] {
            let id = apelido_livre(&b, &t.nome);
            assert_eq!(id, esperado);
            gravar(&b, &id, &t).unwrap();
        }
        assert_eq!((apelido("NUL"), apelido("com1"), apelido("日本")), ("tema-nul".into(), "tema-com1".into(), "tema".into()));
        fs::write(pasta(&b).join("ruim.json"), "{").unwrap();
        let (l, erros) = todos(&b);
        assert_eq!((l.len(), erros.len()), (2, 1));
        assert!(pasta(&b).join("LEIA-ME.md").exists());
        let antes = marca_da_pasta(&b);
        apagar(&b, "por-do-sol").unwrap();
        assert!(todos(&b).0.len() == 1 && marca_da_pasta(&b) != antes);
        fs::remove_dir_all(b).unwrap();
    }

    #[test]
    fn imagem_vai_para_a_pasta_e_sai_com_o_tema() {
        let b = base();
        fs::create_dir_all(&b).unwrap();
        let foto = b.join("foto.png");
        image::RgbaImage::from_fn(300, 200, |x, _| image::Rgba([x as u8, 0, 0, 255])).save(&foto).unwrap();
        let nome = trazer_imagem(&b, &foto).unwrap();
        assert_eq!(imagem(&b, "", &nome, 5.).unwrap().size(0).width.0, 300);
        let mut t = Tema { nome: "A".into(), autor: String::new(), escuro: true, cores: cores::paleta(true, 0), estilo: Estilo::default() };
        t.estilo.imagem = Some(nome.clone());
        gravar(&b, "a", &t).unwrap();
        gravar(&b, "b", &t).unwrap();
        apagar(&b, "a").unwrap();
        assert!(pasta(&b).join(&nome).exists(), "o outro tema ainda usa");
        apagar(&b, "b").unwrap();
        assert!(!pasta(&b).join(&nome).exists());
        assert!(foto.exists(), "a original fica");
        fs::write(&foto, "texto").unwrap();
        assert!(trazer_imagem(&b, &foto).is_err());
        fs::remove_dir_all(b).unwrap();
    }

    #[test]
    fn avisa_o_que_nao_se_le() {
        let mut t = Tema { nome: String::new(), autor: String::new(), escuro: true, cores: cores::paleta(true, 0), estilo: Estilo::default() };
        assert!(t.dificeis().is_empty(), "{:?}", t.dificeis());
        t.cores.tinta = t.cores.folha[1];
        assert!(t.dificeis().iter().any(|d| d.starts_with("Texto na página")));
    }
}
