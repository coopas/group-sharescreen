//! O que fica no computador: nome, preferências, favoritas e recentes. A conta fica em um arquivo à
//! parte, que só o dono do computador lê.

use serde::{Deserialize, Serialize};
use std::{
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
    pub nivel: String,
    pub texto: bool,
    pub som_da_tela: bool,
    pub favoritas: Vec<String>,
    pub recentes: Vec<Recente>,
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
            nivel: "1080p60".into(),
            texto: false,
            som_da_tela: true,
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

pub fn pasta() -> PathBuf {
    let var = |v: &str| std::env::var_os(v).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        var("APPDATA")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    };
    base.unwrap_or_else(|| ".".into()).join("golive-rust")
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
