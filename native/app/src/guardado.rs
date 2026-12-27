//! O que fica no computador: nome, preferências, favoritas e recentes. A conta fica em um arquivo à
//! parte, que só o dono do computador lê.

use serde::{Deserialize, Serialize};
use motor::computador::Escolha;
use std::{
    collections::BTreeSet,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

const RECENTES: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guardado {
    pub nome: String,
    /// Vazio segue o sistema.
    pub escuro: Option<bool>,
    pub clara: usize,
    pub escura: usize,
    pub sons: bool,
    pub mic_ao_entrar: bool,
    /// Começar salas públicas, que aparecem na lista do Go Live.
    pub publica: bool,
    /// Ver a própria tela na chamada.
    pub previa: bool,
    pub envio: Envio,
    pub favoritas: Vec<String>,
    pub recentes: Vec<Recente>,
}

/// Como a tela vai para a sala.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Envio {
    pub altura: u32,
    pub fps: u32,
    /// O máximo para cada pessoa. Vazio usa o do nível.
    pub kbps: Option<u32>,
    /// Nitidez antes de movimento.
    pub texto: bool,
    pub cursor: bool,
    pub som: SomDaTela,
    /// Os programas escolhidos, guardados mesmo quando vai o som inteiro.
    pub apps: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SomDaTela {
    Tudo,
    Apps,
    Nenhum,
}

impl Default for Envio {
    fn default() -> Self {
        Self { altura: 1080, fps: 60, kbps: None, texto: false, cursor: true, som: SomDaTela::Tudo, apps: BTreeSet::new() }
    }
}

/// Uma predefinição: nome, para que serve, altura, quadros, nitidez.
pub struct Pronta {
    pub nome: &'static str,
    pub para: &'static str,
    altura: u32,
    fps: u32,
    texto: bool,
}

pub const PRONTAS: [Pronta; 5] = [
    Pronta { nome: "Jogo", para: "1080p a 60 quadros", altura: 1080, fps: 60, texto: false },
    Pronta { nome: "Filme", para: "1080p a 30 quadros", altura: 1080, fps: 30, texto: false },
    Pronta { nome: "Texto", para: "1080p, letras nítidas", altura: 1080, fps: 30, texto: true },
    Pronta { nome: "Leve", para: "720p, internet fraca", altura: 720, fps: 30, texto: false },
    Pronta { nome: "Máxima", para: "1440p a 60 quadros", altura: 1440, fps: 60, texto: false },
];

impl Envio {
    pub fn nivel(&self) -> String {
        format!("{}p{}", self.altura, self.fps)
    }

    pub fn usar(&mut self, p: &Pronta) {
        (self.altura, self.fps, self.texto, self.kbps) = (p.altura, p.fps, p.texto, None);
    }

    pub fn e(&self, p: &Pronta) -> bool {
        (self.altura, self.fps, self.texto, self.kbps) == (p.altura, p.fps, p.texto, None)
    }

    /// Troca altura ou quadros. 720p só existe até 60 quadros: o que não combina se ajusta.
    pub fn medida(&mut self, altura: u32, fps: u32) {
        (self.altura, self.fps) = (altura, if altura <= 720 { fps.min(60) } else { fps });
    }

    pub fn escolha(&self) -> Option<Escolha> {
        match self.som {
            SomDaTela::Tudo => Some(Escolha::Tudo),
            SomDaTela::Apps => Some(Escolha::So(self.apps.clone())),
            SomDaTela::Nenhum => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recente {
    pub sala: String,
    /// Segundos desde 1970.
    pub quando: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Conta {
    pub nome: String,
    pub token: String,
}

impl Default for Guardado {
    fn default() -> Self {
        Self {
            nome: String::new(),
            escuro: None,
            clara: 0,
            escura: 0,
            sons: true,
            mic_ao_entrar: true,
            publica: false,
            previa: true,
            envio: Envio::default(),
            favoritas: vec![],
            recentes: vec![],
        }
    }
}

impl Guardado {
    pub fn visitou(&mut self, sala: &str, quando: u64) {
        self.recentes.retain(|r| r.sala != sala);
        self.recentes.insert(0, Recente { sala: sala.into(), quando });
        self.recentes.truncate(RECENTES);
    }

    pub fn favoritar(&mut self, sala: &str) {
        match self.favoritas.iter().position(|f| f == sala) {
            Some(i) => drop(self.favoritas.remove(i)),
            None => self.favoritas.push(sala.into()),
        }
    }
}

fn pasta_em(no_windows: &str, var_linux: &str, no_linux: &str) -> PathBuf {
    let var = |v: &str| std::env::var_os(v).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        var(no_windows)
    } else {
        var(var_linux).or_else(|| var("HOME").map(|h| h.join(no_linux)))
    };
    base.unwrap_or_else(|| ".".into()).join("golive-rust")
}

pub fn pasta() -> PathBuf {
    pasta_em("APPDATA", "XDG_CONFIG_HOME", ".config")
}

/// O que dá para apagar sem perder nada.
pub fn cache() -> PathBuf {
    pasta_em("LOCALAPPDATA", "XDG_CACHE_HOME", ".cache")
}

/// Arquivo estragado ou de outra versão vira o padrão, sem impedir o app de abrir.
pub fn ler<T: for<'a> Deserialize<'a>>(pasta: &Path, nome: &str) -> Option<T> {
    serde_json::from_slice(&fs::read(pasta.join(nome)).ok()?).ok()
}

/// Escreve ao lado e troca de uma vez: faltar luz no meio não estraga o que já existia.
pub fn gravar(pasta: &Path, nome: &str, v: &impl Serialize) -> io::Result<()> {
    fs::create_dir_all(pasta)?;
    let novo = pasta.join(format!("{nome}.novo"));
    let _ = fs::remove_file(&novo);
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&novo)?;
    f.write_all(&serde_json::to_vec_pretty(v)?)?;
    f.sync_all()?;
    fs::rename(novo, pasta.join(nome))
}

pub fn apagar(pasta: &Path, nome: &str) {
    let _ = fs::remove_file(pasta.join(nome));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn toda_combinacao_da_tela_existe_no_motor() {
        let mut e = Envio::default();
        assert!(PRONTAS[0].nome == "Jogo" && e.e(&PRONTAS[0]), "começa em uma predefinição");
        for p in &PRONTAS {
            e.usar(p);
            assert!(e.e(p) && motor::niveis::por_nome(&e.nivel()).is_some(), "{}", p.nome);
        }
        for altura in [720, 1080, 1440, 2160] {
            for fps in [30, 60, 120] {
                e.medida(altura, fps);
                assert!(motor::niveis::por_nome(&e.nivel()).is_some(), "{}", e.nivel());
            }
        }
    }

    #[test]
    fn vai_e_volta_e_so_o_dono_le() {
        let p = std::env::temp_dir().join(format!("golive-guardado-{}", std::process::id()));
        let mut g = Guardado { nome: "Ana".into(), ..Default::default() };
        g.visitou("a", 1);
        g.visitou("b", 2);
        g.visitou("a", 3);
        g.favoritar("b");
        gravar(&p, "g.json", &g).unwrap();
        gravar(&p, "g.json", &g).unwrap();
        assert_eq!(ler::<Guardado>(&p, "g.json"), Some(g.clone()));
        assert_eq!(g.recentes.iter().map(|r| r.sala.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        g.favoritar("b");
        assert!(g.favoritas.is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(p.join("g.json")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        fs::write(p.join("g.json"), "{estragado").unwrap();
        assert_eq!(ler::<Guardado>(&p, "g.json"), None);
        fs::write(p.join("g.json"), r#"{"nome":"Bia","coisa":1}"#).unwrap();
        assert_eq!(ler::<Guardado>(&p, "g.json").unwrap().nome, "Bia");
        let _ = fs::remove_dir_all(p);
    }
}
