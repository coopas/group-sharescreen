//! Um app só por pessoa: abrir de novo traz a janela que já existe, mesmo escondida na bandeja.
//!
//! O primeiro fica ouvindo em um endereço que só este computador alcança; os outros entregam a sala do link e saem.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const LINHA_MAX: usize = 2048;
const RESPOSTA: Duration = Duration::from_secs(3);
const OUVI: &[u8] = b"ok";

/// `true`: este é o app, e `avisa` roda a cada outra abertura. `false`: já havia um, que recebeu a sala.
/// `espera` serve a quem foi reaberto por uma troca de versão, enquanto o velho termina de fechar.
pub fn chegar(sala: Option<&str>, espera: Duration, avisa: impl Fn(Option<String>) + Send + 'static) -> bool {
    chegar_em(&endereco(), sala, espera, avisa)
}

fn chegar_em(e: &Path, sala: Option<&str>, espera: Duration, avisa: impl Fn(Option<String>) + Send + 'static) -> bool {
    let ate = Instant::now() + espera;
    while let Some(mut c) = ligar(e) {
        if Instant::now() < ate {
            drop(c);
            std::thread::sleep(Duration::from_millis(100));
        } else if entregar(&mut c, sala) {
            return false;
        } else {
            break;
        }
    }
    if let Err(x) = ouvir(e, avisa) {
        // Sem isto o app funciona, só não reconhece a segunda abertura.
        crate::anota!("abertura única: {x}");
    }
    true
}

/// Um app travado aceita a ligação e não responde: aí vale abrir outro.
fn entregar(c: &mut Fio, sala: Option<&str>) -> bool {
    let linha: String = sala.unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
    c.write_all(linha.as_bytes()).is_ok() && c.write_all(b"\n").is_ok() && esperar_resposta(c)
}

fn linha_de(mut c: impl Read) -> Option<String> {
    let (mut l, mut b) = (vec![], [0]);
    while l.len() < LINHA_MAX {
        match c.read(&mut b) {
            Ok(1) if b[0] == b'\n' => return String::from_utf8(l).ok(),
            Ok(1) => l.push(b[0]),
            _ => return None,
        }
    }
    None
}

fn atender<F: Fn(Option<String>)>(mut c: impl Read + Write, avisa: &F) {
    let Some(l) = linha_de(&mut c) else { return };
    avisa(Some(l).filter(|l| !l.is_empty()));
    let _ = c.write_all(OUVI);
}

#[cfg(unix)]
use unix::*;
#[cfg(unix)]
mod unix {
    use super::*;
    use std::os::unix::net::{UnixListener, UnixStream};

    pub type Fio = UnixStream;

    pub fn endereco() -> PathBuf {
        let var = |v: &str| std::env::var_os(v).filter(|v| !v.is_empty()).map(PathBuf::from);
        // A pasta da sessão é só da pessoa; sem ela, a de cache também é.
        let pasta = var("XDG_RUNTIME_DIR").or_else(|| var("HOME").map(|h| h.join(".cache"))).unwrap_or_else(std::env::temp_dir);
        pasta.join("golive-rust.sock")
    }

    pub fn ligar(e: &Path) -> Option<Fio> {
        UnixStream::connect(e).ok()
    }

    pub fn esperar_resposta(c: &mut Fio) -> bool {
        let _ = c.set_read_timeout(Some(RESPOSTA));
        let mut b = [0; 2];
        c.read_exact(&mut b).is_ok() && b == OUVI
    }

    pub fn ouvir(e: &Path, avisa: impl Fn(Option<String>) + Send + 'static) -> std::io::Result<()> {
        // Sobra de uma queda: ninguém responde nele.
        let _ = std::fs::remove_file(e);
        let l = UnixListener::bind(e)?;
        std::fs::set_permissions(e, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        std::thread::Builder::new().name("abertura".into()).spawn(move || {
            for c in l.incoming().flatten() {
                let _ = c.set_read_timeout(Some(RESPOSTA));
                atender(c, &avisa);
            }
        })?;
        Ok(())
    }
}

#[cfg(windows)]
use janelas::*;
#[cfg(windows)]
mod janelas {
    use super::*;
    use std::{
        fs::{File, OpenOptions},
        os::windows::io::FromRawHandle,
    };
    use windows::{
        Win32::{
            Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE},
            Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
            System::Pipes::{
                ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
            },
            UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
        },
        core::HSTRING,
    };

    pub type Fio = File;

    pub fn endereco() -> PathBuf {
        // Os nomes valem para o computador inteiro: cada pessoa tem o seu.
        let quem: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_alphanumeric()).collect();
        format!(r"\\.\pipe\golive-rust-{quem}").into()
    }

    pub fn ligar(e: &Path) -> Option<Fio> {
        // O Windows só deixa vir para a frente quem a janela da vez autorizou, e a da vez é esta.
        // SAFETY: sem ponteiros.
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        let ate = Instant::now() + RESPOSTA;
        loop {
            match OpenOptions::new().read(true).write(true).open(e) {
                // Há um app, atendendo outra abertura.
                Err(x) if x.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) && Instant::now() < ate => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                r => return r.ok(),
            }
        }
    }

    pub fn esperar_resposta(c: &mut Fio) -> bool {
        // A leitura do cano não tem prazo: ela fica em outra linha, que morre com este programa.
        let Ok(mut c) = c.try_clone() else { return false };
        let (pronto, veio) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0; 2];
            let _ = pronto.send(c.read_exact(&mut b).is_ok() && b == OUVI);
        });
        veio.recv_timeout(RESPOSTA).unwrap_or(false)
    }

    fn cano(nome: &HSTRING, primeiro: bool) -> std::io::Result<File> {
        let modo = if primeiro { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
        let tipo = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // SAFETY: o nome vive durante a chamada, e o resultado é conferido antes de virar arquivo.
        unsafe {
            let h = CreateNamedPipeW(nome, modo, tipo, 4, 4096, 4096, 0, None);
            if h == INVALID_HANDLE_VALUE { Err(std::io::Error::last_os_error()) } else { Ok(File::from_raw_handle(h.0)) }
        }
    }

    pub fn ouvir(e: &Path, avisa: impl Fn(Option<String>) + Send + 'static) -> std::io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        let nome = HSTRING::from(e);
        let mut agora = cano(&nome, true)?;
        std::thread::Builder::new().name("abertura".into()).spawn(move || {
            loop {
                // SAFETY: o cano é nosso e continua aberto.
                let ligou = unsafe { ConnectNamedPipe(windows::Win32::Foundation::HANDLE(agora.as_raw_handle()), None) };
                let veio = ligou.is_ok() || ligou.is_err_and(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult());
                // O próximo nasce antes de atender este: sempre há alguém ouvindo.
                let Ok(proximo) = cano(&nome, false) else { return };
                let c = std::mem::replace(&mut agora, proximo);
                if veio {
                    atender(&c, &avisa);
                    let _ = c.sync_all();
                } else {
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::mpsc::channel;

    fn nome(n: &str) -> PathBuf {
        let n = format!("golive-unico-{n}-{}", std::process::id());
        if cfg!(windows) { format!(r"\\.\pipe\{n}").into() } else { std::env::temp_dir().join(n) }
    }

    #[test]
    fn a_segunda_abertura_entrega_a_sala_e_sai() {
        let (e, z) = (nome("a"), Duration::ZERO);
        let (diz, ouve) = channel();
        assert!(chegar_em(&e, None, z, move |s| diz.send(s).unwrap()));
        assert!(!chegar_em(&e, Some("estudo\n-rust"), z, |_| panic!("não é o primeiro")));
        assert!(!chegar_em(&e, None, z, |_| panic!("não é o primeiro")));
        let prazo = Duration::from_secs(2);
        assert_eq!(ouve.recv_timeout(prazo).unwrap().as_deref(), Some("estudo-rust"));
        assert_eq!(ouve.recv_timeout(prazo).unwrap(), None);
        // Quem clica várias vezes no ícone.
        let juntas: Vec<_> = (0..8).map(|_| std::thread::spawn({ let e = e.clone(); move || chegar_em(&e, Some("x"), z, |_| {}) })).collect();
        assert!(juntas.into_iter().all(|j| !j.join().unwrap()), "nenhuma vira um segundo app");
        let _ = std::fs::remove_file(e);
    }

    #[cfg(unix)]
    #[test]
    fn sobra_de_uma_queda_e_app_travado_nao_impedem_de_abrir() {
        let e = nome("b");
        drop(std::os::unix::net::UnixListener::bind(&e).unwrap());
        assert!(e.exists() && chegar_em(&e, None, Duration::ZERO, |_| {}));
        let travado = nome("c");
        let _calado = std::os::unix::net::UnixListener::bind(&travado).unwrap();
        assert!(chegar_em(&travado, None, Duration::ZERO, |_| {}));
        let _ = (std::fs::remove_file(e), std::fs::remove_file(travado));
    }
}
