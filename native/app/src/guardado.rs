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
const VOLUMES: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guardado {
    pub nome: String,
    /// Vazio segue o sistema.
    pub escuro: Option<bool>,
    pub clara: usize,
    pub escura: usize,
    /// O arquivo do tema da pessoa em uso. Vazio usa a paleta.
    pub tema: Option<String>,
    /// A versão que abriu por último, para contar quando ela muda.
    pub versao: String,
    pub sons: bool,
    pub mic_ao_entrar: bool,
    /// Passar sempre pelo servidor do Go Live. Só conta com o recurso do plano; o ajuste fica se o plano acabar.
    pub pelo_servidor: bool,
    /// Começar salas públicas, que aparecem na lista do Go Live.
    pub publica: bool,
    /// Ver a própria tela na chamada.
    pub previa: bool,
    /// Na grade, só telas, câmeras e arquivos: quem está só ouvindo vai para uma faixa.
    pub so_transmissoes: bool,
    /// Continuar na bandeja quando a janela fecha.
    pub fundo: bool,
    /// Já contou uma vez que o app continua na bandeja.
    pub contou_fundo: bool,
    /// Buscar e instalar versões novas sozinho.
    pub atualizar: bool,
    /// O som que a pessoa escolheu para cada transmissão de cada um.
    pub volumes: Vec<Volume>,
    pub envio: Envio,
    /// Quem codifica a tela. Vazio deixa o app escolher.
    pub codificador: Option<String>,
    pub favoritas: Vec<String>,
    pub recentes: Vec<Recente>,
    /// Guardar as salas em que entrou.
    pub lembrar_salas: bool,
    /// A sala de agora, para voltar a ela depois de uma queda. Vazia fora de chamada.
    pub ultima: Option<String>,
    /// A barra da esquerda só com os ícones.
    pub lateral_curta: bool,
    /// A versão em que um driver de vídeo derrubou o app: nela, a imagem dos outros chega pelo processador.
    pub sem_placa: String,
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
    /// Os programas que não vão no som. Guardados mesmo quando a tela vai muda.
    pub fora: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SomDaTela {
    /// Tudo o que toca, menos o que está em `Envio::fora`.
    Tudo,
    /// Até a 0.2 dava para escolher só alguns apps ("apps"). Quem usava começa sem som: virar "tudo" mostraria à sala
    /// o que a pessoa não escolheu mostrar.
    #[serde(alias = "apps")]
    Nenhum,
}

impl Default for Envio {
    fn default() -> Self {
        Self { altura: 1080, fps: 60, kbps: None, texto: false, cursor: true, som: SomDaTela::Tudo, fora: BTreeSet::new() }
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

/// O que faz parte do Go Live Pro, com o nome que o servidor dá.
pub const PRO_1440: &str = "quality_1440p";
pub const PRO_4K: &str = "quality_2160p";
pub const PRO_120: &str = "fps_120";
/// Impedir conexões diretas.
pub const PRO_SERVIDOR: &str = "force_relay";
pub const PRO_TAXA: &str = "bitrate_maximo";
/// Até aqui a taxa é de todos.
const TAXA_LIVRE: u32 = 8000;

pub fn plano_da_altura(altura: u32) -> Option<&'static str> {
    match altura {
        0..=1080 => None,
        1081..=1440 => Some(PRO_1440),
        _ => Some(PRO_4K),
    }
}

pub fn plano_dos_quadros(fps: u32) -> Option<&'static str> {
    (fps > 60).then_some(PRO_120)
}

pub fn plano_da_taxa(kbps: u32) -> Option<&'static str> {
    (kbps > TAXA_LIVRE).then_some(PRO_TAXA)
}

impl Pronta {
    pub fn plano(&self) -> Option<&'static str> {
        plano_da_altura(self.altura).or(plano_dos_quadros(self.fps))
    }
}

impl Envio {
    /// O que o plano da conta permite. O resto desce para o maior que é de todos.
    pub fn no_plano(&self, tem: impl Fn(&str) -> bool) -> Self {
        let livre = |p: Option<&str>| p.is_none_or(&tem);
        let mut e = self.clone();
        if !livre(plano_da_altura(e.altura)) {
            e.altura = if tem(PRO_1440) { 1440 } else { 1080 };
        }
        if !livre(plano_dos_quadros(e.fps)) {
            e.fps = 60;
        }
        if e.kbps.is_some_and(|k| !livre(plano_da_taxa(k))) {
            e.kbps = Some(TAXA_LIVRE);
        }
        e
    }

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
            SomDaTela::Tudo if self.fora.is_empty() => Some(Escolha::Tudo),
            SomDaTela::Tudo => Some(Escolha::Menos(self.fora.clone())),
            SomDaTela::Nenhum => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    /// A conta de quem transmite, que não muda de uma sala para outra.
    pub de: String,
    pub canal: String,
    pub som: Som,
}

/// O volume volta ao que era quando o mudo sai.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Som {
    pub volume: f64,
    pub mudo: bool,
}

impl Default for Som {
    fn default() -> Self {
        Self { volume: 1., mudo: false }
    }
}

impl Som {
    pub fn vale(self) -> f64 {
        if self.mudo { 0. } else { self.volume.clamp(0., 3.) }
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
            tema: None,
            versao: String::new(),
            sons: true,
            mic_ao_entrar: false,
            pelo_servidor: false,
            publica: false,
            previa: true,
            so_transmissoes: false,
            fundo: true,
            contou_fundo: false,
            atualizar: true,
            volumes: vec![],
            envio: Envio::default(),
            codificador: None,
            favoritas: vec![],
            recentes: vec![],
            lembrar_salas: true,
            ultima: None,
            lateral_curta: false,
            sem_placa: String::new(),
        }
    }
}

impl Guardado {
    pub fn visitou(&mut self, sala: &str, quando: u64) {
        self.ultima = Some(sala.into());
        if !self.lembrar_salas {
            return;
        }
        self.recentes.retain(|r| r.sala != sala);
        self.recentes.insert(0, Recente { sala: sala.into(), quando });
        self.recentes.truncate(RECENTES);
    }

    pub fn som_de(&self, de: &str, canal: &str) -> Som {
        self.volumes.iter().find(|v| v.de == de && v.canal == canal).map(|v| v.som).unwrap_or_default()
    }

    /// O normal não precisa ser lembrado.
    pub fn lembrar_som(&mut self, de: &str, canal: &str, som: Som) {
        self.volumes.retain(|v| v.de != de || v.canal != canal);
        if som != Som::default() {
            self.volumes.insert(0, Volume { de: de.into(), canal: canal.into(), som });
            self.volumes.truncate(VOLUMES);
        }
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

/// Sem poder tirar o arquivo, tenta ao menos esvaziar. Não existir já é o que se quer.
pub fn apagar(pasta: &Path, nome: &str) -> io::Result<()> {
    let f = pasta.join(nome);
    match fs::remove_file(&f) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => fs::OpenOptions::new().write(true).truncate(true).open(f).map(drop).map_err(|_| e),
        _ => Ok(()),
    }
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
    fn quem_escolhia_so_alguns_apps_nao_passa_a_mandar_tudo() {
        let velho: Envio = serde_json::from_str(r#"{"altura":1080,"som":"apps","apps":["Jogo"]}"#).unwrap();
        assert_eq!(velho.escolha(), None);
        let mut e = Envio::default();
        assert_eq!(e.escolha(), Some(Escolha::Tudo), "de fábrica vai tudo");
        e.fora.insert("Discord".into());
        assert_eq!(e.escolha(), Some(Escolha::Menos(["Discord".to_owned()].into())));
    }

    #[test]
    fn sair_da_conta_diz_quando_o_arquivo_ficou() {
        let p = std::env::temp_dir().join(format!("golive-conta-{}", std::process::id()));
        assert!(apagar(&p, "conta.json").is_ok(), "o que não existe já está apagado");
        // Uma pasta com coisa dentro, no lugar do arquivo, não sai nem esvazia.
        fs::create_dir_all(p.join("conta.json/x")).unwrap();
        assert!(apagar(&p, "conta.json").is_err());
        fs::remove_dir_all(p.join("conta.json")).unwrap();
        gravar(&p, "conta.json", &Conta { nome: "a".into(), token: "segredo".into() }).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let modo = |m| fs::set_permissions(&p, fs::Permissions::from_mode(m)).unwrap();
            modo(0o500);
            assert!(apagar(&p, "conta.json").is_ok());
            modo(0o700);
            assert_eq!(ler::<Conta>(&p, "conta.json"), None, "sem poder tirar, esvazia");
        }
        assert!(apagar(&p, "conta.json").is_ok());
        let _ = fs::remove_dir_all(p);
    }

    #[test]
    fn o_que_e_do_pro_so_vai_com_o_pro() {
        let e = Envio { altura: 2160, fps: 120, kbps: Some(16_000), ..Envio::default() };
        let livre = e.no_plano(|_| false);
        assert_eq!((livre.nivel().as_str(), livre.kbps), ("1080p60", Some(8000)));
        assert_eq!(e.no_plano(|p| p == PRO_1440).nivel(), "1440p60");
        assert_eq!(e.no_plano(|_| true), e);
        let comum = Envio::default();
        assert_eq!(comum.no_plano(|_| false), comum);
        assert_eq!(PRONTAS.iter().filter(|p| p.plano().is_some()).map(|p| p.nome).collect::<Vec<_>>(), ["Máxima"]);
    }

    #[test]
    fn o_som_de_cada_transmissao_e_lembrado() {
        let mut g = Guardado::default();
        assert_eq!(g.som_de("u1", "screen").vale(), 1.);
        g.lembrar_som("u1", "screen", Som { volume: 1.5, mudo: true });
        assert_eq!((g.som_de("u1", "screen").vale(), g.som_de("u1", "mic").vale()), (0., 1.), "a voz não muda junto");
        g.lembrar_som("u1", "screen", Som { volume: 1.5, mudo: false });
        assert_eq!((g.som_de("u1", "screen").vale(), g.volumes.len()), (1.5, 1), "volta ao volume de antes");
        g.lembrar_som("u1", "screen", Som::default());
        assert!(g.volumes.is_empty());
        (0..300).for_each(|i| g.lembrar_som(&i.to_string(), "mic", Som { volume: 0.5, mudo: false }));
        assert_eq!((g.volumes.len(), g.som_de("299", "mic").volume), (VOLUMES, 0.5));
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
        assert_eq!(g.ultima.as_deref(), Some("a"));
        g.recentes.clear();
        g.lembrar_salas = false;
        g.visitou("c", 4);
        assert!(g.recentes.is_empty(), "quem não quer histórico não tem");
        assert_eq!(g.ultima.as_deref(), Some("c"), "voltar depois de uma queda não depende do histórico");
        fs::write(p.join("g.json"), "{estragado").unwrap();
        assert_eq!(ler::<Guardado>(&p, "g.json"), None);
        fs::write(p.join("g.json"), r#"{"nome":"Bia","coisa":1}"#).unwrap();
        assert_eq!(ler::<Guardado>(&p, "g.json").unwrap().nome, "Bia");
        let _ = fs::remove_dir_all(p);
    }
}
