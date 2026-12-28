//! O diário: o que deu errado, em um arquivo pequeno neste computador. Nada sai daqui sozinho.
//!
//! Cada abertura do app tem o seu arquivo, preso enquanto o app vive. Um arquivo solto e sem a linha do fim é
//! de um app que caiu: pânico, driver de vídeo ou memória estragada, todos deixam a mesma marca.

use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{Read, Seek, Write},
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const FIM: &str = "fim";
const ENTROU: &str = "entrou na sala";
const SAIU: &str = "saiu da sala";
/// Passou disto, só a queda ainda é anotada: um erro repetido não enche o disco.
const MAXIMO: usize = 200_000;
const GUARDADOS: usize = 6;

static ARQUIVO: OnceLock<File> = OnceLock::new();
static PASTA: OnceLock<std::path::PathBuf> = OnceLock::new();
static ESCRITO: AtomicUsize = AtomicUsize::new(0);
static ULTIMA: Mutex<String> = Mutex::new(String::new());

/// Anota no diário e no terminal. Diferente de `eprintln!`, nunca derruba o app se o terminal sumiu.
#[macro_export]
macro_rules! anota {
    ($($a:tt)*) => { $crate::diario::anotar(format_args!($($a)*)) };
}

/// Uma abertura anterior que terminou mal.
#[derive(Debug, Clone, PartialEq)]
pub struct Queda {
    pub relato: String,
    /// Estava em uma sala.
    pub na_sala: bool,
    /// Quando aquela abertura começou, em segundos desde 1970.
    pub desde: u64,
}

impl Queda {
    /// Vale contar à pessoa. Sair da sessão do computador com o app parado no início deixa a mesma marca.
    pub fn importa(&self) -> bool {
        self.na_sala || self.relato.contains("PÂNICO") || self.relato.contains("QUEDA")
    }
}

/// Abre o diário desta vez e diz se a última abertura caiu.
pub fn abrir(pasta: &Path, versao: &str) -> Option<Queda> {
    let queda = quedas(pasta, ligado_em());
    if let Some(f) = novo(pasta, versao) {
        let _ = ARQUIVO.set(f);
    }
    let _ = PASTA.set(pasta.into());
    std::panic::set_hook(Box::new(|p| {
        let linha = std::thread::current();
        let dito = p.payload_as_str().unwrap_or("sem texto");
        let onde = p.location().map(ToString::to_string).unwrap_or_default();
        sempre(&format!("PÂNICO em {} ({onde}): {dito}\n{}", linha.name().unwrap_or("?"), pilha()));
    }));
    #[cfg(windows)]
    janelas::vigiar();
    queda
}

/// Nenhuma outra janela do app está aberta.
pub fn sozinho() -> bool {
    PASTA.get().is_none_or(|p| so_um(p, std::process::id()))
}

fn so_um(pasta: &Path, eu: u32) -> bool {
    let meu = format!("-{eu}.txt");
    let nomes = fs::read_dir(pasta).into_iter().flatten().flatten().map(|e| e.path());
    nomes.filter(|n| !n.to_string_lossy().ends_with(&meu)).all(|n| {
        // Preso é de quem ainda vive.
        OpenOptions::new().read(true).write(true).open(n).map_or(true, |f| f.try_lock().is_ok())
    })
}

fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn novo(pasta: &Path, versao: &str) -> Option<File> {
    fs::create_dir_all(pasta).ok()?;
    let nome = pasta.join(format!("{}-{}.txt", agora(), std::process::id()));
    let mut o = OpenOptions::new();
    o.write(true).read(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(nome).ok()?;
    f.try_lock().ok()?;
    let base = base();
    let sistema = sistema();
    writeln!(f, "ligado {}\nGo Live Rust {versao}, {sistema}, base {base:#x}", ligado_em()).ok()?;
    Some(f)
}

/// Lê os diários soltos, separa a queda mais nova e apaga os velhos.
fn quedas(pasta: &Path, ligado: u64) -> Option<Queda> {
    let mut nomes: Vec<_> = fs::read_dir(pasta).ok()?.flatten().map(|e| e.path()).collect();
    nomes.retain(|n| n.extension().is_some_and(|e| e == "txt"));
    nomes.sort();
    let mut achada = None;
    let mut soltos = vec![];
    for n in nomes {
        let Ok(mut f) = OpenOptions::new().read(true).write(true).open(&n) else { continue };
        // Preso: é de outra janela do app, ainda aberta.
        if f.try_lock().is_err() {
            continue;
        }
        let mut b = vec![];
        let _ = f.read_to_end(&mut b);
        achada = queda_em(&String::from_utf8_lossy(&b), ligado);
        if let Some(q) = &mut achada {
            let nome = n.file_stem().unwrap_or_default().to_string_lossy();
            q.desde = nome.split('-').next().and_then(|s| s.parse().ok()).unwrap_or(0);
        }
        if achada.is_some() {
            // Contada uma vez só.
            let _ = f.seek(std::io::SeekFrom::End(0)).and_then(|_| writeln!(f, "queda vista\n{FIM}"));
        }
        soltos.push(n);
    }
    let sobra = soltos.len().saturating_sub(GUARDADOS);
    for n in &soltos[..sobra] {
        let _ = fs::remove_file(n);
    }
    achada
}

fn queda_em(texto: &str, ligado: u64) -> Option<Queda> {
    let linhas: Vec<&str> = texto.lines().collect();
    let antes: u64 = linhas.first()?.strip_prefix("ligado ")?.parse().ok()?;
    // O computador desligou com o app aberto: não foi queda.
    if antes.abs_diff(ligado) > 120 || linhas.last() == Some(&FIM) {
        return None;
    }
    let na_sala = linhas.iter().rev().find(|l| l.ends_with(ENTROU) || l.ends_with(SAIU)).is_some_and(|l| l.ends_with(ENTROU));
    let corte = linhas.len().saturating_sub(80).max(2);
    let relato = [linhas.get(1).copied().unwrap_or_default()].into_iter().chain(linhas.iter().skip(corte).copied());
    Some(Queda { relato: relato.collect::<Vec<_>>().join("\n"), na_sala, desde: 0 })
}

pub fn anotar(a: fmt::Arguments) {
    let t = limpo(&a.to_string());
    if let Ok(mut u) = ULTIMA.try_lock() {
        if *u == t {
            return;
        }
        t.clone_into(&mut u);
    }
    if ESCRITO.fetch_add(t.len(), Ordering::Relaxed) < MAXIMO {
        sempre(&t);
    }
}

fn sempre(t: &str) {
    let l = format!("{} {t}\n", hora());
    let _ = std::io::stderr().write_all(l.as_bytes());
    if let Some(mut f) = ARQUIVO.get() {
        let _ = f.write_all(l.as_bytes());
    }
}

pub fn sala(dentro: bool) {
    anotar(format_args!("{}", if dentro { ENTROU } else { SAIU }));
}

/// O app fechou porque a pessoa quis.
pub fn fim() {
    if let Some(mut f) = ARQUIVO.get() {
        let _ = f.write_all(format!("{FIM}\n").as_bytes());
    }
}

fn hora() -> String {
    let s = agora() % 86400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Tira endereços de rede, a pasta da pessoa e o que vem depois do `?` em links.
fn limpo(t: &str) -> String {
    let casa = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).ok().filter(|c| c.len() > 3);
    let t = casa.map_or_else(|| t.to_owned(), |c| t.replace(&c, "~"));
    let e_ip = |p: &str| {
        let p = p.trim_matches(|c: char| !c.is_ascii_hexdigit() && c != ':');
        let quatro = p.split(['.', ':']).take(4).filter(|n| n.parse::<u8>().is_ok()).count() == 4;
        quatro && p.matches('.').count() >= 3 || p.matches(':').count() >= 3 && p.chars().all(|c| c.is_ascii_hexdigit() || c == ':')
    };
    let pedaco = |p: &str| {
        let corpo = p.trim_end_matches(SEPARA);
        if e_ip(corpo) { format!("<endereço>{}", &p[corpo.len()..]) } else { p.to_owned() }
    };
    t.split_inclusive([' ', '\n'])
        .map(|p| match p.split_once("://") {
            Some((antes, depois)) => {
                let fim = &p[p.trim_end().len()..];
                format!("{antes}://{}{fim}", depois.trim_end().split(['/', '?', ':']).next().unwrap_or_default())
            }
            None => p.split_inclusive(SEPARA).map(pedaco).collect(),
        })
        .collect()
}

const SEPARA: [char; 6] = [' ', '\n', '=', '(', '[', ','];

/// Quando o computador ligou, em segundos desde 1970.
fn ligado_em() -> u64 {
    #[cfg(target_os = "linux")]
    {
        let s = fs::read_to_string("/proc/stat").unwrap_or_default();
        s.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok()).unwrap_or(0)
    }
    #[cfg(windows)]
    {
        agora() - unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000
    }
}

fn sistema() -> String {
    #[cfg(target_os = "linux")]
    {
        let l = fs::read_to_string("/proc/version").unwrap_or_default();
        format!("Linux {}", l.split(' ').nth(2).unwrap_or("?"))
    }
    #[cfg(windows)]
    {
        janelas::versao()
    }
}

fn base() -> usize {
    #[cfg(windows)]
    {
        janelas::base()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

fn pilha() -> String {
    #[cfg(windows)]
    {
        janelas::pilha()
    }
    #[cfg(not(windows))]
    {
        std::backtrace::Backtrace::force_capture().to_string()
    }
}

/// O que o próprio Windows anotou de uma queda que aconteceu depois de `desde`: sem esse limite, quem fechou o app à
/// força recebia como novidade uma queda de horas antes. Vê também as que não passam pelo app, como memória
/// estragada. Demora: chame fora da linha da janela.
#[cfg(windows)]
pub fn do_windows(desde: u64) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let s = std::process::Command::new("wevtutil")
        .args(["qe", "Application", "/c:12", "/rd:true", "/f:xml"])
        .arg(format!(
            "/q:*[System[Provider[@Name='Application Error'] and TimeCreated[timediff(@SystemTime) <= {}]]]",
            agora().saturating_sub(desde).min(86400) * 1000
        ))
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    evento(&String::from_utf8_lossy(&s.stdout))
}

/// Módulo, código e lugar da queda mais nova do app. O resto do registro não interessa.
#[cfg_attr(not(windows), allow(dead_code))]
fn evento(xml: &str) -> Option<String> {
    xml.split("<Event ").find_map(|e| {
        let d: Vec<&str> = e
            .split("<Data")
            .skip(1)
            .filter_map(|p| p.split_once('>')?.1.split_once('<').map(|(v, _)| v))
            .collect();
        if !d.first()?.to_lowercase().starts_with("golive-rust") {
            return None;
        }
        Some(format!("Windows: módulo {} {}, código {}, lugar {}", d.get(3)?, d.get(4)?, d.get(6)?, d.get(7)?))
    })
}

/// Os erros que o GStreamer só conta para si, como os do driver de vídeo.
pub fn ouvir_gstreamer() {
    use gstreamer as gst;
    if std::env::var_os("GST_DEBUG").is_some() || gst::init().is_err() {
        return;
    }
    gst::log::remove_default_log_function();
    gst::log::set_default_threshold(gst::DebugLevel::Error);
    gst::log::add_log_function(|c, nivel, _, funcao, linha, _, m| {
        let m = m.get().unwrap_or_default();
        // Acontece uma vez por segundo em toda chamada, sem efeito nenhum, e enchia o diário.
        if nivel == gst::DebugLevel::Error && !m.contains("generated empty RTCP messages") {
            anotar(format_args!("gst {} {funcao}:{linha}: {m}", c.name()));
        }
    });
}

#[cfg(windows)]
mod janelas {
    use windows::{
        Win32::{
            Foundation::HMODULE,
            System::{
                Diagnostics::Debug::{EXCEPTION_POINTERS, RtlCaptureStackBackTrace, SetUnhandledExceptionFilter},
                LibraryLoader::{
                    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, GetModuleFileNameW,
                    GetModuleHandleExW, GetModuleHandleW,
                },
                Recovery::{RESTART_NO_PATCH, RESTART_NO_REBOOT, RegisterApplicationRestart},
            },
        },
        core::{PCWSTR, w},
    };

    pub fn base() -> usize {
        unsafe { GetModuleHandleW(None) }.map_or(0, |m| m.0 as usize)
    }

    pub fn versao() -> String {
        use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
        let (mut b, mut n) = ([0u16; 32], 64u32);
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
                w!("CurrentBuildNumber"),
                RRF_RT_REG_SZ,
                None,
                Some(b.as_mut_ptr().cast()),
                Some(&mut n),
            )
        };
        let t = String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1).min(32)]);
        format!("Windows {}", if r.is_ok() { t } else { "?".into() })
    }

    /// `nvEncodeAPI64.dll+0x1234`: com o arquivo de símbolos da versão, vira a linha do código.
    fn lugar(e: usize) -> String {
        let mut m = HMODULE::default();
        let como = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if unsafe { GetModuleHandleExW(como, PCWSTR(e as *const u16), &mut m) }.is_err() {
            return format!("?+{e:#x}");
        }
        let mut b = [0u16; 512];
        let n = unsafe { GetModuleFileNameW(Some(m), &mut b) } as usize;
        let nome = String::from_utf16_lossy(&b[..n]);
        format!("{}+{:#x}", nome.rsplit('\\').next().unwrap_or("?"), e - m.0 as usize)
    }

    pub fn pilha() -> String {
        let mut q = [std::ptr::null_mut(); 48];
        let n = unsafe { RtlCaptureStackBackTrace(0, &mut q, None) } as usize;
        q[..n].iter().map(|e| format!("  {}", lugar(*e as usize))).collect::<Vec<_>>().join("\n")
    }

    unsafe extern "system" fn caiu(p: *const EXCEPTION_POINTERS) -> i32 {
        if let Some(r) = unsafe { p.as_ref().and_then(|p| p.ExceptionRecord.as_ref()) } {
            let nome = std::thread::current().name().map(str::to_owned).unwrap_or_default();
            super::sempre(&format!("QUEDA {:#x} em {} ({nome})", r.ExceptionCode.0, lugar(r.ExceptionAddress as usize)));
            super::sempre(&pilha());
        }
        // Segue para o Windows, que também anota e reabre.
        0
    }

    pub fn vigiar() {
        unsafe {
            SetUnhandledExceptionFilter(Some(caiu));
            // O Windows reabre o app que caiu depois de um minuto de uso.
            let _ = RegisterApplicationRestart(w!("--voltou"), RESTART_NO_PATCH | RESTART_NO_REBOOT);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta(n: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("golive-diario-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn sabe_se_ha_outra_janela() {
        let p = std::env::temp_dir().join(format!("golive-so-{}", std::process::id()));
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("1-10.txt"), "a").unwrap();
        let outra = File::create(p.join("2-20.txt")).unwrap();
        outra.try_lock().unwrap();
        assert!(!so_um(&p, 10), "a 20 está aberta");
        assert!(so_um(&p, 20), "a 10 já fechou");
        drop(outra);
        // Um processo que outro teste abra agora mesmo leva a trava junto até começar.
        let fim = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !so_um(&p, 10) {
            assert!(std::time::Instant::now() < fim);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn so_quem_caiu_conta_e_uma_vez() {
        let p = pasta("queda");
        fs::write(p.join("1-1.txt"), "ligado 1000\nGo Live Rust 1\n10:00:00 entrou na sala\n10:00:01 saiu da sala\nfim\n").unwrap();
        assert_eq!(quedas(&p, 1000), None, "fechou direito");
        fs::write(p.join("2-1.txt"), "ligado 1000\nGo Live Rust 1\n10:00:00 entrou na sala\n10:00:05 tela no ar\n").unwrap();
        let q = quedas(&p, 1010).expect("caiu");
        assert!(q.desde == 0 || q.desde < agora() + 1, "{q:?}");
        assert!(q.na_sala && q.relato.starts_with("Go Live Rust 1\n") && q.relato.ends_with("tela no ar"), "{q:?}");
        assert_eq!(quedas(&p, 1010), None, "só uma vez");
        fs::write(p.join("3-1.txt"), "ligado 1000\nGo Live Rust 1\n10:00:00 entrou na sala\n").unwrap();
        assert_eq!(quedas(&p, 9000), None, "o computador é que desligou");
        fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn o_app_que_ainda_esta_aberto_nao_caiu() {
        let p = pasta("aberto");
        let f = novo(&p, "1").unwrap();
        assert_eq!(quedas(&p, ligado_em()), None);
        drop(f);
        // Um programa aberto por outro teste neste instante segura uma cópia do arquivo até começar a rodar.
        let solto = (0..100).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            quedas(&p, ligado_em()).is_some()
        });
        assert!(solto);
        fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn os_velhos_vao_embora() {
        let p = pasta("velhos");
        for i in 0..20 {
            fs::write(p.join(format!("{}-1.txt", 100 + i)), "ligado 1\nx\nfim\n").unwrap();
        }
        quedas(&p, 1);
        assert_eq!(fs::read_dir(&p).unwrap().count(), GUARDADOS);
        assert!(p.join("119-1.txt").exists());
        fs::remove_dir_all(p).unwrap();
    }

    #[test]
    fn nada_particular_vai_para_o_diario() {
        assert_eq!(limpo("ice 192.168.0.10:5000 falhou"), "ice <endereço> falhou");
        assert_eq!(limpo("de 2804:14d:1:2::9 agora"), "de <endereço> agora");
        assert_eq!(limpo("GET https://a.b/watch/priv-x?t=1 deu 500"), "GET https://a.b deu 500");
        assert_eq!(limpo("codificador nvh264enc: não há (1.28.10)"), "codificador nvh264enc: não há (1.28.10)");
        if let Ok(h) = std::env::var("HOME") {
            assert_eq!(limpo(&format!("{h}/x falhou")), "~/x falhou");
        }
    }

    #[test]
    fn le_o_registro_do_windows() {
        let e = |app: &str| {
            format!(
                "<Event xmlns='x'><EventData><Data Name='AppName'>{app}</Data><Data>0.1.1</Data><Data>6</Data>\
                 <Data>nvEncodeAPI64.dll</Data><Data>32.0.15</Data><Data>6</Data><Data>c0000005</Data><Data>0001f3a0</Data></EventData></Event>"
            )
        };
        assert_eq!(evento(&e("outro.exe")), None);
        assert_eq!(
            evento(&(e("outro.exe") + &e("golive-rust.exe"))).as_deref(),
            Some("Windows: módulo nvEncodeAPI64.dll 32.0.15, código c0000005, lugar 0001f3a0")
        );
        assert_eq!(evento(""), None);
    }
}
