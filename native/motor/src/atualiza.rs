//! Atualização pelas versões publicadas no repositório. Baixa, confere e troca os arquivos do jeito que o app
//! foi instalado. Quem decide a hora é o app: nunca no meio de uma chamada.

use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use ureq::Agent;

const REPOSITORIO: &str = "https://api.github.com/repos/coopas/group-sharescreen";
const ARQUIVOS: &str = "https://github.com/coopas/group-sharescreen/releases/download/";
pub const PAGINA: &str = "https://github.com/coopas/group-sharescreen/releases/latest";
const MAIOR: u64 = 400 << 20;
/// Depois disto a troca não está dando certo: a pessoa baixa à mão.
const TENTATIVAS: u32 = 3;
const EXE: &str = if cfg!(windows) { "golive-rust.exe" } else { "golive-rust" };
const TROCAR: &str = "--trocar";
/// Diz ao app novo que o velho ainda pode estar fechando.
pub const VOLTOU: &str = "--voltou";

/// O que fazer com o app depois da troca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Depois {
    #[default]
    Fechado,
    Aberto,
    /// Só o ícone na bandeja, como estava.
    Escondido,
}

impl Depois {
    fn numero(self) -> &'static str {
        match self {
            Depois::Fechado => "0",
            Depois::Aberto => "1",
            Depois::Escondido => "2",
        }
    }

    fn abrir(self, app: &Path) -> Result<()> {
        let mut c = Command::new(app);
        c.arg(VOLTOU);
        match self {
            Depois::Fechado => return Ok(()),
            Depois::Aberto => {}
            Depois::Escondido => drop(c.arg(crate::partida::ESCONDIDO)),
        }
        soltar(&mut c)
    }
}

/// Como o app foi parar neste computador, que é como ele se atualiza.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Jeito {
    /// Windows, pelo instalador.
    Instalador,
    /// Windows, da pasta que veio no zip.
    Zip(PathBuf),
    AppImage(PathBuf),
    /// Linux, do `.tar.gz`.
    Pasta(PathBuf),
    /// Do sistema: quem instala é o gerenciador de pacotes, com a senha da pessoa.
    Pacote(Gerente),
    /// Um dos outros, em uma pasta que só o administrador muda.
    ComSenha(Box<Jeito>),
    /// Não há como trocar daqui: só avisa.
    AMao,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gerente {
    Deb,
    Rpm,
    Arch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nova {
    pub versao: String,
    pub nome: String,
    url: String,
    tamanho: u64,
    sha256: String,
}

fn da_para_escrever(pasta: &Path) -> bool {
    let p = pasta.join(format!(".golive-{}", std::process::id()));
    File::create(&p).is_ok_and(|_| fs::remove_file(&p).is_ok())
}

/// Vazio quando o app foi compilado da fonte: quem compila atualiza pelo Git.
pub fn jeito() -> Option<Jeito> {
    let exe = std::env::current_exe().ok()?;
    // Herdada de outro AppImage que abriu este app, a variável não diz nada sobre ele.
    let imagem = std::env::var_os("APPDIR").filter(|d| exe.starts_with(d)).and(std::env::var_os("APPIMAGE"));
    jeito_de(&exe, imagem.map(PathBuf::from))
}

fn existe(p: &str) -> bool {
    Path::new(p).exists()
}

/// Quem instalou o app nas pastas do sistema.
fn gerente(raiz: &Path) -> Option<Gerente> {
    if !cfg!(target_os = "linux") || raiz != Path::new("/usr/lib/golive-rust") {
        return None;
    }
    let do_arch = |a: fs::DirEntry| a.file_name().to_string_lossy().starts_with("golive-rust");
    if existe("/var/lib/dpkg/info/golive-rust.list") {
        Some(Gerente::Deb)
    } else if fs::read_dir("/var/lib/pacman/local").is_ok_and(|l| l.flatten().any(do_arch)) {
        Some(Gerente::Arch)
    } else {
        existe("/usr/bin/rpm").then_some(Gerente::Rpm)
    }
}

/// Quem já é administrador não precisa de senha.
fn administrador() -> bool {
    da_para_escrever(Path::new("/usr"))
}

/// Há como pedir a senha da pessoa.
fn pede_senha() -> bool {
    cfg!(windows) || existe("/usr/bin/pkexec") || administrador()
}

fn jeito_de(exe: &Path, imagem: Option<PathBuf>) -> Option<Jeito> {
    let raiz = exe.parent()?.parent()?;
    if !raiz.join("lib/gstreamer-1.0").is_dir() {
        return None;
    }
    if raiz.join("unins000.exe").exists() {
        return Some(Jeito::Instalador);
    }
    let (onde, j) = match imagem {
        Some(i) => (i.parent()?.to_owned(), Jeito::AppImage(i)),
        None if cfg!(windows) => (raiz.to_owned(), Jeito::Zip(raiz.into())),
        None => (raiz.parent()?.to_owned(), Jeito::Pasta(raiz.into())),
    };
    let j = match gerente(raiz) {
        Some(g) if matches!(j, Jeito::Pasta(_)) => Jeito::Pacote(g),
        _ if da_para_escrever(&onde) => return Some(j),
        _ => Jeito::ComSenha(j.into()),
    };
    Some(if pede_senha() { j } else { Jeito::AMao })
}

fn numeros(v: &str) -> Option<[u32; 3]> {
    let n: Vec<u32> = v.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
    n.try_into().ok()
}

impl Jeito {
    /// A troca abre um pedido de senha: só quando a pessoa toca no botão.
    pub fn com_senha(&self) -> bool {
        matches!(self, Jeito::Pacote(_) | Jeito::ComSenha(_))
    }

    fn arquivo(&self, v: &str) -> Option<String> {
        Some(match self {
            Jeito::Instalador => format!("Go_Live_Rust-{v}-windows-x64-instalador.exe"),
            Jeito::Zip(_) => format!("Go_Live_Rust-{v}-windows-x64.zip"),
            Jeito::AppImage(_) => format!("Go_Live_Rust-{v}-x86_64.AppImage"),
            Jeito::Pasta(_) => format!("golive-rust-{v}-linux-x86_64.tar.gz"),
            Jeito::Pacote(Gerente::Deb) => format!("golive-rust_{v}_amd64.deb"),
            Jeito::Pacote(Gerente::Rpm) => format!("golive-rust-{v}-1.x86_64.rpm"),
            Jeito::Pacote(Gerente::Arch) => format!("golive-rust-bin-{v}-1-x86_64.pkg.tar.zst"),
            Jeito::ComSenha(j) => return j.arquivo(v),
            Jeito::AMao => return None,
        })
    }
}

/// A versão publicada, se for mais nova. `AMao` recebe só o número.
fn escolher(v: &Value, jeito: &Jeito, atual: &str, de: &str) -> Option<Nova> {
    let versao = v["tag_name"].as_str()?.strip_prefix("rust-v")?;
    if numeros(versao)? <= numeros(atual)? {
        return None;
    }
    let mut nova = Nova { versao: versao.into(), nome: String::new(), url: String::new(), tamanho: 0, sha256: String::new() };
    let Some(nome) = jeito.arquivo(versao) else { return Some(nova) };
    let a = v["assets"].as_array()?.iter().find(|a| a["name"] == nome.as_str())?;
    nova.url = a["browser_download_url"].as_str().filter(|u| u.starts_with(de))?.into();
    nova.tamanho = a["size"].as_u64().filter(|t| (1..=MAIOR).contains(t))?;
    nova.sha256 = a["digest"].as_str()?.strip_prefix("sha256:").filter(|s| s.len() == 64)?.to_lowercase();
    nova.nome = nome;
    Some(nova)
}

fn agente() -> Agent {
    Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(1800)))
        .user_agent(concat!("golive-rust/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

pub fn procurar(jeito: &Jeito) -> Result<Option<Nova>> {
    // Só nos testes, contra um servidor local.
    if let Some(de) = std::env::var("GOLIVE_ATUALIZA").ok().filter(|_| std::env::var_os("GOLIVE_TESTE").is_some()) {
        return procurar_em(&de, &de, jeito, env!("CARGO_PKG_VERSION"));
    }
    procurar_em(REPOSITORIO, ARQUIVOS, jeito, env!("CARGO_PKG_VERSION"))
}

fn procurar_em(repo: &str, de: &str, jeito: &Jeito, atual: &str) -> Result<Option<Nova>> {
    let v: Value = agente().get(format!("{repo}/releases/latest")).call()?.body_mut().read_json()?;
    Ok(escolher(&v, jeito, atual, de))
}

fn resumo(f: &Path) -> Result<String> {
    let (mut f, mut h, mut b) = (File::open(f)?, Sha256::new(), vec![0; 1 << 16]);
    loop {
        match f.read(&mut b)? {
            0 => return Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect()),
            n => h.update(&b[..n]),
        }
    }
}

/// Baixa para `pasta` e confere. O que já está lá e confere não é baixado de novo.
pub fn baixar(n: &Nova, pasta: &Path) -> Result<PathBuf> {
    let pronto = pasta.join(&n.nome);
    if resumo(&pronto).is_ok_and(|r| r == n.sha256) {
        return Ok(pronto);
    }
    // Sobras de versões passadas.
    let _ = fs::remove_dir_all(pasta);
    fs::create_dir_all(pasta)?;
    let parte = pasta.join("baixando");
    let mut r = agente().get(&n.url).call()?;
    let mut f = File::create(&parte)?;
    let leu = std::io::copy(&mut r.body_mut().as_reader().take(n.tamanho + 1), &mut f)?;
    f.sync_all()?;
    drop(f);
    if leu != n.tamanho || resumo(&parte)? != n.sha256 {
        let _ = fs::remove_file(&parte);
        bail!("o arquivo da versão {} não confere", n.versao);
    }
    fs::rename(&parte, &pronto)?;
    Ok(pronto)
}

fn tentativas(pasta: &Path, versao: &str) -> u32 {
    let t = fs::read_to_string(pasta.join("tentativas")).unwrap_or_default();
    t.split_once(' ').filter(|(v, _)| *v == versao).and_then(|(_, n)| n.trim().parse().ok()).unwrap_or(0)
}

/// Falso quando nem o pedido da pessoa resolveu: aí ela baixa à mão.
pub fn ainda_vale(pasta: &Path, versao: &str, jeito: &Jeito) -> bool {
    tentativas(pasta, versao) < if jeito.com_senha() { TENTATIVAS } else { 2 * TENTATIVAS }
}

/// Conta mais uma tentativa e diz quantas já houve. Chame logo antes de `aplicar`.
pub fn mais_uma(pasta: &Path, versao: &str) -> u32 {
    let n = tentativas(pasta, versao);
    let _ = fs::write(pasta.join("tentativas"), format!("{versao} {}", n + 1));
    n
}

/// Sozinha a troca não está dando certo.
pub fn cansou(tentativas: u32) -> bool {
    tentativas >= TENTATIVAS
}

fn extrair(arquivo: &Path, em: &Path) -> Result<()> {
    let _ = fs::remove_dir_all(em);
    fs::create_dir_all(em)?;
    // O do Windows também abre zip.
    let tar = if cfg!(windows) { r"C:\Windows\System32\tar.exe" } else { "tar" };
    let mut c = Command::new(tar);
    c.arg("-xf").arg(arquivo).arg("-C").arg(em).stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    ensure!(c.status()?.success(), "não consegui abrir o pacote");
    Ok(())
}

/// Programa que continua depois que este fechar.
fn soltar(c: &mut Command) -> Result<()> {
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(c, 0);
    c.spawn()?;
    Ok(())
}

/// Abre de novo a versão que já está instalada.
pub fn reabrir(jeito: &Jeito, depois: Depois) -> Result<()> {
    match jeito {
        Jeito::AppImage(i) => depois.abrir(i),
        _ => depois.abrir(&std::env::current_exe()?),
    }
}

/// O app novo, onde o pacote foi aberto.
fn dentro_de(em: &Path) -> Result<PathBuf> {
    let raizes = fs::read_dir(em)?.flatten().map(|d| d.path().join("golive-rust"));
    raizes.chain([em.to_owned()]).find(|d| d.join("bin").join(EXE).is_file()).context("pacote sem o app")
}

/// O comando que instala o pacote do sistema.
fn instalar(g: Gerente, arquivo: &Path) -> Vec<std::ffi::OsString> {
    let partes: &[&str] = match g {
        // Espera a vez, se o sistema estiver se atualizando.
        Gerente::Deb => &["apt-get", "-o", "DPkg::Lock::Timeout=120", "install", "-y"],
        Gerente::Arch => &["pacman", "-U", "--noconfirm"],
        Gerente::Rpm if existe("/usr/bin/dnf") => &["dnf", "install", "-y"],
        Gerente::Rpm if existe("/usr/bin/zypper") => &["zypper", "-n", "--no-gpg-checks", "install", "--allow-unsigned-rpm"],
        Gerente::Rpm => &["rpm", "-U"],
    };
    partes.iter().map(Into::into).chain([arquivo.into()]).collect()
}

/// Faz como administrador e abre o app de novo, sem ser administrador. Negada a senha, volta a versão de antes.
#[cfg(unix)]
fn com_senha(faz: Vec<std::ffi::OsString>, app: &Path, depois: Depois) -> Result<()> {
    let mut c = Command::new("/bin/sh");
    c.args(["-c", r#"app=$1 modo=$2; shift 2; "$@"
case $modo in 1) exec "$app" --voltou;; 2) exec "$app" --voltou --escondido;; esac"#, "sh"]);
    c.arg(app).arg(depois.numero());
    if !administrador() {
        c.arg("/usr/bin/pkexec");
    }
    soltar(c.args(faz))
}

#[cfg(windows)]
fn com_senha(faz: Vec<std::ffi::OsString>, app: &Path, depois: Depois) -> Result<()> {
    let [exe, _, raiz, _] = &faz[..] else { bail!("troca desconhecida") };
    let mut c = Command::new("powershell.exe");
    c.args(["-NoProfile", "-NonInteractive", "-Command", concat!(
        "Start-Process -FilePath $env:GOLIVE_NOVO -ArgumentList ('--trocar \"{0}\" 0' -f $env:GOLIVE_RAIZ) -Verb RunAs -Wait;",
        "if ($env:GOLIVE_MODO -eq '1') { Start-Process -FilePath $env:GOLIVE_APP -ArgumentList '--voltou' };",
        "if ($env:GOLIVE_MODO -eq '2') { Start-Process -FilePath $env:GOLIVE_APP -ArgumentList '--voltou --escondido' }",
    )]);
    c.env("GOLIVE_NOVO", exe).env("GOLIVE_RAIZ", raiz).env("GOLIVE_APP", app).env("GOLIVE_MODO", depois.numero());
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    soltar(&mut c)
}

/// Troca a versão. Chame com o app já fechando. `mostrar` abre o instalador à vista: em silêncio não funcionou.
pub fn aplicar(jeito: &Jeito, arquivo: &Path, depois: Depois, mostrar: bool) -> Result<()> {
    let abre = match jeito {
        Jeito::Pacote(g) => return com_senha(instalar(*g, arquivo), &std::env::current_exe()?, depois),
        Jeito::ComSenha(j) => {
            let (faz, app) = match &**j {
                Jeito::AppImage(i) => (["install", "-m755"].map(Into::into).into_iter().chain([arquivo.into(), i.into()]).collect(), i.clone()),
                Jeito::Pasta(raiz) | Jeito::Zip(raiz) => {
                    let nova = arquivo.with_file_name("nova");
                    extrair(arquivo, &nova)?;
                    let exe = dentro_de(&nova)?.join("bin").join(EXE);
                    (vec![exe.into(), TROCAR.into(), raiz.into(), "0".into()], raiz.join("bin").join(EXE))
                }
                _ => bail!("não há o que trocar"),
            };
            return com_senha(faz, &app, depois);
        }
        Jeito::Instalador if mostrar => return soltar(&mut Command::new(arquivo)),
        Jeito::Instalador => {
            let mut c = Command::new(arquivo);
            c.args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/CLOSEAPPLICATIONS", "/NORESTARTAPPLICATIONS"]);
            c.arg(format!("/REABRIR={}", depois.numero()));
            return soltar(&mut c);
        }
        Jeito::Zip(raiz) => {
            let nova = arquivo.with_file_name("nova");
            extrair(arquivo, &nova)?;
            let mut c = Command::new(nova.join("bin").join(EXE));
            c.arg(TROCAR).arg(raiz).arg(depois.numero());
            return soltar(&mut c);
        }
        Jeito::AppImage(i) => {
            let nova = i.with_extension("nova");
            fs::copy(arquivo, &nova)?;
            #[cfg(unix)]
            fs::set_permissions(&nova, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
            File::open(&nova)?.sync_all()?;
            fs::rename(nova, i)?;
            i.clone()
        }
        Jeito::Pasta(raiz) => {
            let pai = raiz.parent().context("pasta do app")?;
            let em = pai.join(".golive-rust-nova");
            extrair(arquivo, &em)?;
            let r = dentro_de(&em).and_then(|n| trocar_pasta(&n, raiz));
            let _ = fs::remove_dir_all(&em);
            r?;
            raiz.join("bin").join(EXE)
        }
        Jeito::AMao => bail!("não há como trocar daqui"),
    };
    depois.abrir(&abre)
}

fn trocar_pasta(nova: &Path, raiz: &Path) -> Result<()> {
    let velha = raiz.with_file_name(".golive-rust-velha");
    let _ = fs::remove_dir_all(&velha);
    fs::rename(raiz, &velha)?;
    if let Err(e) = fs::rename(nova, raiz) {
        fs::rename(&velha, raiz)?;
        return Err(e.into());
    }
    let _ = fs::remove_dir_all(velha);
    Ok(())
}

fn copiar(de: &Path, para: &Path) -> std::io::Result<()> {
    fs::create_dir_all(para)?;
    for e in fs::read_dir(de)? {
        let e = e?;
        let p = para.join(e.file_name());
        if e.file_type()?.is_dir() { copiar(&e.path(), &p)? } else { fs::copy(e.path(), p).map(drop)? }
    }
    Ok(())
}

/// No Windows um programa aberto não troca os próprios arquivos: a versão nova, da pasta onde foi aberta,
/// espera a velha fechar e se copia para o lugar dela. Chame no começo do programa.
pub fn sou_a_troca(mut args: impl Iterator<Item = String>) -> Option<Result<()>> {
    if args.next()? != TROCAR {
        return None;
    }
    let raiz = PathBuf::from(args.next()?);
    let depois = match args.next().as_deref() {
        Some("1") => Depois::Aberto,
        Some("2") => Depois::Escondido,
        _ => Depois::Fechado,
    };
    let nova = std::env::current_exe().ok()?.parent()?.parent()?.to_owned();
    Some(trocar_no_lugar(&nova, &raiz, Duration::from_secs(60)).and_then(|()| depois.abrir(&raiz.join("bin").join(EXE))))
}

fn trocar_no_lugar(nova: &Path, raiz: &Path, espera: Duration) -> Result<()> {
    ensure!(raiz.join("bin").join(EXE).is_file(), "não é a pasta do app");
    let partes = ["bin", "lib", "libexec"];
    let velha = |p: &str| raiz.join(format!("{p}.velho"));
    let volta = || {
        for p in partes.iter().filter(|p| velha(p).exists()) {
            let _ = fs::remove_dir_all(raiz.join(p));
            let _ = fs::rename(velha(p), raiz.join(p));
        }
    };
    let ate = std::time::Instant::now() + espera;
    let mover = || -> std::io::Result<()> {
        for p in partes.iter().filter(|p| raiz.join(p).exists() && !velha(p).exists()) {
            fs::rename(raiz.join(p), velha(p))?;
        }
        Ok(())
    };
    for p in partes {
        let _ = fs::remove_dir_all(velha(p));
    }
    // Enquanto o app velho não fecha, o Windows segura os arquivos.
    while let Err(e) = mover() {
        if std::time::Instant::now() > ate {
            volta();
            return Err(e.into());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    if let Err(e) = copiar(nova, raiz) {
        volta();
        return Err(e.into());
    }
    for p in partes {
        let _ = fs::remove_dir_all(velha(p));
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;
    use crate::de_mentira::servidor;
    use std::io::Write;

    fn pasta(n: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("golive-atualiza-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn por(f: &Path, t: &str) {
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        File::create(f).unwrap().write_all(t.as_bytes()).unwrap();
    }

    fn publicada(de: &str, tag: &str, corpo: &[u8]) -> Value {
        let sha: String = Sha256::digest(corpo).iter().map(|b| format!("{b:02x}")).collect();
        let v = tag.trim_start_matches("rust-v");
        let nome = format!("Go_Live_Rust-{v}-x86_64.AppImage");
        json!({"tag_name": tag, "assets": [
            {"name": nome, "size": corpo.len(), "digest": format!("sha256:{sha}"), "browser_download_url": format!("{de}/{nome}")}]})
    }

    #[test]
    fn so_vai_para_frente() {
        let j = Jeito::AppImage("/x/a".into());
        let v = |tag, atual| escolher(&publicada("https://certo", tag, b"abc"), &j, atual, "https://certo/").map(|n| n.versao);
        assert_eq!(v("rust-v0.2.0", "0.1.1").as_deref(), Some("0.2.0"));
        assert_eq!(v("rust-v0.10.0", "0.9.9").as_deref(), Some("0.10.0"));
        assert_eq!(v("rust-v0.2.0", "0.2.0"), None);
        assert_eq!(v("rust-v0.1.9", "0.2.0"), None);
        assert_eq!(v("v9.0.0", "0.2.0"), None, "é do projeto original");
        assert_eq!(v("rust-v0.3.0-teste", "0.2.0"), None);
        let de_fora = escolher(&publicada("https://outro", "rust-v1.0.0", b"abc"), &j, "0.2.0", "https://certo/");
        assert_eq!(de_fora, None, "o arquivo tem que ser do repositório");
        let s = escolher(&publicada("https://certo", "rust-v1.0.0", b"abc"), &Jeito::AMao, "0.2.0", "x").unwrap();
        assert!(s.versao == "1.0.0" && s.nome.is_empty());
    }

    #[test]
    fn baixa_confere_e_nao_baixa_de_novo() {
        let p = pasta("baixa");
        let bom = servidor(|eu, p| {
            let c = if p.contains("/latest ") { publicada(eu, "rust-v9.0.0", b"novo app").to_string().into() } else { b"novo app".to_vec() };
            (200, c)
        });
        let j = Jeito::AppImage("/x/a".into());
        let n = procurar_em(&bom, &bom, &j, "0.2.0").unwrap().unwrap();
        let f = baixar(&n, &p).unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"novo app");
        assert_eq!(baixar(&Nova { url: "http://127.0.0.1:9/".into(), ..n.clone() }, &p).unwrap(), f, "já estava aqui");
        for ruim in [&b"outro ap"[..], b"novo app e mais", b"nov"] {
            let _ = fs::remove_file(&f);
            let mau = servidor(move |_, _| (200, ruim.to_vec()));
            assert!(baixar(&Nova { url: mau, ..n.clone() }, &p).is_err());
            assert!(!f.exists() && fs::read_dir(&p).unwrap().count() == 0);
        }
        fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn desiste_do_que_nao_da_certo() {
        let p = pasta("tenta");
        let (normal, senha) = (Jeito::Instalador, Jeito::Pacote(Gerente::Deb));
        let r: Vec<_> = (0..7)
            .map(|_| {
                let v = (ainda_vale(&p, "0.3.0", &normal), ainda_vale(&p, "0.3.0", &senha));
                (cansou(mais_uma(&p, "0.3.0")), v.0, v.1)
            })
            .collect();
        assert_eq!(r[..3], [(false, true, true); 3]);
        assert_eq!(r[3..6], [(true, true, false); 3], "sozinho parou, mas o botão ainda tenta");
        assert_eq!(r[6], (true, false, false));
        assert_eq!(mais_uma(&p, "0.3.1"), 0, "outra versão recomeça");
        fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn cada_instalacao_tem_o_seu_jeito() {
        let p = pasta("jeito");
        let exe = p.join("casa/golive-rust/bin").join(EXE);
        por(&exe, "x");
        assert_eq!(jeito_de(&exe, None), None, "compilado da fonte");
        fs::create_dir_all(p.join("casa/golive-rust/lib/gstreamer-1.0")).unwrap();
        let raiz = p.join("casa/golive-rust");
        assert_eq!(jeito_de(&exe, None), Some(if cfg!(windows) { Jeito::Zip(raiz.clone()) } else { Jeito::Pasta(raiz.clone()) }));
        let i = p.join("casa/App.AppImage");
        assert_eq!(jeito_de(&exe, Some(i.clone())), Some(Jeito::AppImage(i)));
        por(&raiz.join("unins000.exe"), "x");
        assert_eq!(jeito_de(&exe, None), Some(Jeito::Instalador));
        fs::remove_dir_all(p).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn troca_appimage_e_pasta() {
        let p = pasta("troca");
        let i = p.join("App.AppImage");
        por(&i, "velho");
        por(&p.join("baixado"), "novo");
        aplicar(&Jeito::AppImage(i.clone()), &p.join("baixado"), Depois::Fechado, false).unwrap();
        assert_eq!(fs::read_to_string(&i).unwrap(), "novo");
        assert_ne!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&i).unwrap().permissions()) & 0o100, 0);

        let raiz = p.join("lib/golive-rust");
        por(&raiz.join("bin").join(EXE), "velho");
        por(&raiz.join("lib/sobrou.so"), "velho");
        por(&p.join("monta/golive-rust-9/golive-rust/bin").join(EXE), "novo");
        let t = p.join("novo.tar.gz");
        assert!(Command::new("tar").arg("-czf").arg(&t).arg("-C").arg(p.join("monta")).arg("golive-rust-9").status().unwrap().success());
        aplicar(&Jeito::Pasta(raiz.clone()), &t, Depois::Fechado, false).unwrap();
        assert_eq!(fs::read_to_string(raiz.join("bin").join(EXE)).unwrap(), "novo");
        assert!(!raiz.join("lib").exists(), "nada da versão velha fica");
        assert_eq!(fs::read_dir(p.join("lib")).unwrap().count(), 1, "nem sobras ao lado");
        por(&t, "não é um pacote");
        assert!(aplicar(&Jeito::Pasta(raiz.clone()), &t, Depois::Fechado, false).is_err());
        assert_eq!(fs::read_to_string(raiz.join("bin").join(EXE)).unwrap(), "novo", "pacote ruim não estraga o app");
        fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn pacote_do_sistema_baixa_o_arquivo_dele() {
        let nome = |j: Jeito| j.arquivo("0.4.0").unwrap();
        assert_eq!(nome(Jeito::Pacote(Gerente::Deb)), "golive-rust_0.4.0_amd64.deb");
        assert_eq!(nome(Jeito::Pacote(Gerente::Rpm)), "golive-rust-0.4.0-1.x86_64.rpm");
        assert_eq!(nome(Jeito::Pacote(Gerente::Arch)), "golive-rust-bin-0.4.0-1-x86_64.pkg.tar.zst");
        let zip = Jeito::ComSenha(Jeito::Zip("C:/x".into()).into());
        assert!(zip.com_senha() && nome(zip).ends_with("windows-x64.zip"));
        assert_eq!(gerente(Path::new("/home/x/.local/lib/golive-rust")), None);
        let i = instalar(Gerente::Arch, Path::new("/a b/c.zst"));
        assert_eq!(i.last().unwrap(), "/a b/c.zst", "o caminho vai inteiro, sem passar por um shell");
    }

    #[test]
    fn troca_no_lugar_ou_volta_tudo() {
        let p = pasta("lugar");
        let (nova, raiz) = (p.join("nova"), p.join("app"));
        por(&raiz.join("bin").join(EXE), "velho");
        por(&raiz.join("lib/velha.dll"), "velho");
        assert!(trocar_no_lugar(&nova, &raiz, Duration::ZERO).is_err());
        assert_eq!(fs::read_to_string(raiz.join("bin").join(EXE)).unwrap(), "velho", "voltou");
        por(&nova.join("bin").join(EXE), "novo");
        por(&nova.join("lib/nova.dll"), "novo");
        trocar_no_lugar(&nova, &raiz, Duration::ZERO).unwrap();
        assert_eq!(fs::read_to_string(raiz.join("bin").join(EXE)).unwrap(), "novo");
        assert!(raiz.join("lib/nova.dll").exists() && !raiz.join("lib/velha.dll").exists() && !raiz.join("bin.velho").exists());
        assert!(trocar_no_lugar(&nova, &p.join("outra"), Duration::ZERO).is_err(), "só mexe na pasta do app");
        fs::remove_dir_all(p).unwrap();
    }
}
