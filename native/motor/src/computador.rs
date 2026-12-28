//! O som que os outros programas tocam, sem o que este aqui toca: quem está na chamada não pode se
//! ouvir de volta. Vai tudo, menos os programas que a pessoa tirar, e ela pode trocar no meio.

use crate::Trancar;
use crate::{
    encoder::{acertar_relogio, agora},
    saida::Entrada,
};
use anyhow::{Context, Result};
use gst::prelude::*;
use gstreamer as gst;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, Weak},
};

#[cfg(target_os = "linux")]
use linux::{Vigia, captura, vigiar};
#[cfg(windows)]
use windows::{Vigia, captura, vigiar};

/// Os programas que têm som aberto agora, pelo nome que a pessoa reconhece, sem este aqui.
#[cfg(target_os = "linux")]
pub use linux::programas;
#[cfg(windows)]
pub use windows::programas;

/// De quem o som vai.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Escolha {
    #[default]
    Tudo,
    /// Tudo, menos estes. Vale também para o que eles tocarem depois, e quem começar a tocar entra sozinho.
    Menos(BTreeSet<String>),
    Nada,
}

impl Escolha {
    fn leva(&self, programa: &str) -> bool {
        match self {
            Self::Tudo => true,
            Self::Menos(s) => !s.contains(programa),
            Self::Nada => false,
        }
    }
}

/// Uma mesa em que cada programa que toca entra e sai. O silêncio de fundo mantém tudo andando.
pub fn fonte() -> String {
    "audiotestsrc is-live=true wave=silence samplesperbuffer=480 ! audio/x-raw,format=S16LE,rate=48000,channels=2 ! programas. \
     audiomixer name=programas latency=80000000 ! audio/x-raw,format=S16LE,rate=48000,channels=2"
        .into()
}

/// Um som aberto: de que programa é e como o sistema o encontra.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Aberto {
    programa: String,
    endereco: u64,
    /// Os processos que abriram este, do mais perto ao mais longe. Só no Windows, onde a captura de um programa
    /// leva junto o que ele abriu.
    acima: Vec<u64>,
}

struct Mesa {
    pipeline: gst::glib::WeakRef<gst::Pipeline>,
    escolha: Escolha,
    abertos: BTreeMap<u64, Aberto>,
    tocando: BTreeMap<u64, Programa>,
}

impl Mesa {
    /// Liga quem falta e desliga quem sobra.
    fn acertar(&mut self) {
        let querem = quem_vai(&self.abertos, &self.escolha);
        self.tocando.retain(|no, p| querem.get(no) == Some(&p.endereco));
        let Some(mesa) = self.pipeline.upgrade() else { return };
        for (no, endereco) in querem {
            if self.tocando.contains_key(&no) {
                continue;
            }
            match Programa::novo(&mesa, endereco) {
                Ok(p) => drop(self.tocando.insert(no, p)),
                Err(e) => crate::anota!("som do computador: {e:#}"),
            }
        }
    }
}

fn quem_vai(abertos: &BTreeMap<u64, Aberto>, e: &Escolha) -> BTreeMap<u64, u64> {
    // O Windows sabe tirar só este programa do som inteiro: uma captura basta.
    let tudo = match e {
        Escolha::Tudo => true,
        Escolha::Menos(s) => s.is_empty(),
        Escolha::Nada => false,
    };
    if cfg!(windows) && tudo {
        return [(0, 0)].into();
    }
    if cfg!(windows) {
        return sem_familia(abertos, e, std::process::id() as u64);
    }
    abertos
        .iter()
        .filter(|(_, a)| e.leva(&a.programa))
        .map(|(no, a)| (*no, a.endereco))
        .collect()
}

/// No Windows, capturar um programa captura também os que ele abriu. Quem abriu alguém que não pode ir, ou este app,
/// fica de fora inteiro: melhor faltar um som do que vazar o que a pessoa tirou. E quem já vai dentro de outro não
/// é capturado de novo, para não tocar em dobro.
fn sem_familia(abertos: &BTreeMap<u64, Aberto>, e: &Escolha, eu: u64) -> BTreeMap<u64, u64> {
    let mut proibidos: BTreeSet<u64> = nossos_pais(eu);
    for a in abertos.values().filter(|a| !e.leva(&a.programa)) {
        proibidos.insert(a.endereco);
        proibidos.extend(&a.acima);
    }
    let vai: BTreeMap<u64, u64> = abertos
        .iter()
        // O que este app abriu também é dele.
        .filter(|(_, a)| !proibidos.contains(&a.endereco) && !a.acima.contains(&eu))
        // Um programa aberto por outro que foi tirado é outro programa, e continua indo.
        .map(|(no, a)| (*no, a.endereco))
        .collect();
    let enderecos: BTreeSet<u64> = vai.values().copied().collect();
    vai.into_iter().filter(|(no, _)| !abertos[no].acima.iter().any(|p| enderecos.contains(p))).collect()
}

/// Quem abriu este app, e ele mesmo.
fn nossos_pais(eu: u64) -> BTreeSet<u64> {
    #[cfg(windows)]
    let acima = windows::acima(eu, &windows::pais());
    #[cfg(not(windows))]
    let acima: Vec<u64> = vec![];
    acima.into_iter().chain([eu]).collect()
}

/// Acompanha quem começa e para de tocar, até ser solto.
pub struct Ouvinte {
    mesa: Arc<Mutex<Mesa>>,
    _vigia: Vigia,
}

impl Ouvinte {
    pub fn novo(p: &gst::Pipeline, escolha: Escolha) -> Result<Self> {
        let mesa = Arc::new(Mutex::new(Mesa {
            pipeline: p.downgrade(),
            escolha,
            abertos: BTreeMap::new(),
            tocando: BTreeMap::new(),
        }));
        mesa.trancar().acertar();
        let vigia = vigiar(Arc::downgrade(&mesa))?;
        Ok(Self { mesa, _vigia: vigia })
    }

    /// Troca de quem vai o som, sem parar a transmissão.
    pub fn escolher(&self, e: Escolha) {
        let mut m = self.mesa.trancar();
        m.escolha = e;
        m.acertar();
    }
}

/// Falso quando a mesa já fechou.
fn mudou(mesa: &Weak<Mutex<Mesa>>, f: impl FnOnce(&mut BTreeMap<u64, Aberto>)) -> bool {
    let Some(m) = mesa.upgrade() else { return false };
    let mut m = m.trancar();
    f(&mut m.abertos);
    m.acertar();
    true
}

/// Põe os pedaços de som em fila, um colado no outro. Pela hora em que chegam, que oscila, a mesa
/// cortaria um pouco de cada.
#[derive(Default)]
struct Fila {
    proximo: Option<u64>,
}

/// Quanto o som pode se afastar da hora de chegada antes de recomeçar a fila.
const DESVIO: u64 = 60_000_000;

impl Fila {
    fn hora(&mut self, chegou: u64, dura: u64) -> u64 {
        let certo = self
            .proximo
            .filter(|p| p.abs_diff(chegou) < DESVIO)
            .unwrap_or(chegou);
        self.proximo = Some(certo + dura);
        certo
    }
}

/// A captura de um programa, em um pipeline só dela: se falhar, os outros nem percebem.
struct Programa {
    endereco: u64,
    captura: gst::Pipeline,
    /// Fecha depois da captura, que ainda pode estar entregando som.
    _entrada: Arc<Entrada>,
}

impl Programa {
    fn novo(mesa: &gst::Pipeline, endereco: u64) -> Result<Self> {
        let entrada = Arc::new(Entrada::nova(mesa, "programas", 2)?);
        let captura = gst::parse::launch(&format!(
            "{} ! queue max-size-time=200000000 leaky=downstream ! audioconvert ! audioresample \
             ! audio/x-raw,format=S16LE,rate=48000,channels=2,layout=interleaved ! fakesink name=fim sync=false",
            captura(endereco)
        ))?
        .downcast::<gst::Pipeline>()
        .map_err(|_| anyhow::anyhow!("não é um pipeline"))?;
        acertar_relogio(&captura);
        let fim = captura
            .by_name("fim")
            .and_then(|f| f.static_pad("sink"))
            .context("fim")?;
        let (e, fila) = (Arc::downgrade(&entrada), Mutex::new(Fila::default()));
        fim.add_probe(gst::PadProbeType::BUFFER, move |_, i| {
            if let Some((b, e)) = i.buffer().zip(e.upgrade()) {
                let mut b = b.to_owned();
                let (chegou, dura) = (
                    agora().nseconds(),
                    b.size() as u64 / 4 * 1_000_000_000 / 48_000,
                );
                let quando = fila.trancar().hora(chegou, dura);
                let m = b.make_mut();
                m.set_pts(gst::ClockTime::from_nseconds(quando));
                m.set_duration(gst::ClockTime::from_nseconds(dura));
                m.unset_flags(gst::BufferFlags::DISCONT);
                e.tocar(b);
            }
            gst::PadProbeReturn::Ok
        });
        let c = captura.clone();
        // Ligar espera o PipeWire responder; quem acompanha a lista não pode parar por isso.
        std::thread::spawn(move || {
            let _ = c.set_state(gst::State::Playing);
        });
        Ok(Self {
            endereco,
            captura,
            _entrada: entrada,
        })
    }
}

impl Drop for Programa {
    fn drop(&mut self) {
        let c = self.captura.clone();
        std::thread::spawn(move || {
            let _ = c.set_state(gst::State::Null);
        });
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{
        io::BufReader,
        process::{Child, Command, Stdio},
    };

    pub fn captura(serie: u64) -> String {
        format!("pipewiresrc target-object={serie} do-timestamp=true stream-properties=p,node.dont-reconnect=true,node.dont-fallback=true")
    }

    fn pw_dump() -> Command {
        // O app baixado traz o seu, para funcionar em quem só tem a biblioteca do PipeWire.
        let junto = std::env::current_exe().ok().map(|e| e.with_file_name("pw-dump")).filter(|p| p.is_file());
        let mut c = Command::new(junto.unwrap_or_else(|| "pw-dump".into()));
        c.arg("--no-colors").stderr(Stdio::null());
        c
    }

    pub fn programas() -> Vec<String> {
        let Ok(r) = pw_dump().output() else { return vec![] };
        let lista: Vec<serde_json::Value> = serde_json::from_slice(&r.stdout).unwrap_or_default();
        let nomes: BTreeSet<_> = lista.iter().filter_map(|o| som_de(o, std::process::id())).collect();
        nomes.into_iter().collect()
    }

    pub struct Vigia(Child);

    impl Drop for Vigia {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub fn vigiar(mesa: Weak<Mutex<Mesa>>) -> Result<Vigia> {
        let mut filho = pw_dump()
            .arg("--monitor")
            .stdout(Stdio::piped())
            .spawn()
            .context("o som do computador precisa do PipeWire (pw-dump não abriu)")?;
        let lido = BufReader::new(filho.stdout.take().context("pw-dump")?);
        std::thread::spawn(move || {
            let listas = serde_json::Deserializer::from_reader(lido).into_iter::<Vec<serde_json::Value>>();
            for lista in listas.map_while(Result::ok) {
                let de_pe = mudou(&mesa, |abertos| {
                    for o in lista {
                        match mudanca(&o, std::process::id()) {
                            Some(Mudanca::Toca(no, a)) => drop(abertos.insert(no, a)),
                            Some(Mudanca::Parou(no)) => drop(abertos.remove(&no)),
                            None => {}
                        }
                    }
                });
                if !de_pe {
                    break;
                }
            }
        });
        Ok(Vigia(filho))
    }

    #[derive(Debug, PartialEq)]
    enum Mudanca {
        Toca(u64, Aberto),
        Parou(u64),
    }

    fn numero(v: &serde_json::Value) -> Option<u64> {
        v.as_u64().or_else(|| v.as_str()?.parse().ok())
    }

    /// O programa dono deste som, se for som de outro programa.
    fn som_de(o: &serde_json::Value, eu: u32) -> Option<String> {
        let p = &o["info"]["props"];
        let nosso = numero(&p["application.process.id"]) == Some(eu as u64);
        (p["media.class"] == "Stream/Output/Audio" && !nosso).then(|| nome(p))
    }

    /// O nome que a pessoa reconhece. Alguns programas se apresentam com o nome da biblioteca de som.
    fn nome(p: &serde_json::Value) -> String {
        let t = |c: &str| p[c].as_str().map(str::trim).filter(|t| !t.is_empty());
        let app = t("application.name");
        if let Some(dentro) = app.and_then(|a| a.strip_prefix("ALSA plug-in [")) {
            return dentro.trim_end_matches(']').into();
        }
        let binario = t("application.process.binary");
        let generico = |a: &&str| ["WEBRTC VoiceEngine", "Chromium", "Playback", "audio-src"].contains(a);
        app.filter(|a| binario.is_none() || !generico(a))
            .or(binario)
            .or(t("node.name"))
            .unwrap_or("Sem nome")
            .into()
    }

    fn mudanca(o: &serde_json::Value, eu: u32) -> Option<Mudanca> {
        let no = o["id"].as_u64()?;
        if o["info"].is_null() {
            return Some(Mudanca::Parou(no));
        }
        let programa = som_de(o, eu)?;
        // Programa aberto e calado prenderia a captura esperando som.
        if o["info"]["state"] != "running" {
            return Some(Mudanca::Parou(no));
        }
        let endereco = numero(&o["info"]["props"]["object.serial"])?;
        Some(Mudanca::Toca(no, Aberto { programa, endereco, acima: vec![] }))
    }

    #[cfg(test)]
    mod testes {
        use super::*;
        use serde_json::json;

        #[test]
        fn so_quem_toca_e_nao_somos_nos() {
            let o = |classe: &str, pid| json!({"id":7,"info":{"state":"running","props":{"media.class":classe,"object.serial":99,"application.process.id":pid,"application.name":"Jogo"}}});
            let jogo = Aberto { programa: "Jogo".into(), endereco: 99, acima: vec![] };
            assert_eq!(mudanca(&o("Stream/Output/Audio", 1), 5), Some(Mudanca::Toca(7, jogo)));
            assert_eq!(mudanca(&o("Stream/Output/Audio", 5), 5), None, "a própria chamada");
            assert_eq!(mudanca(&o("Stream/Input/Audio", 1), 5), None, "quem grava não toca");
            let mut calado = o("Stream/Output/Audio", 1);
            calado["info"]["state"] = json!("idle");
            assert_eq!(mudanca(&calado, 5), Some(Mudanca::Parou(7)));
            assert_eq!(mudanca(&json!({"id":7,"info":null}), 5), Some(Mudanca::Parou(7)));
        }

        #[test]
        fn nome_que_a_pessoa_reconhece() {
            let n = |app: &str, bin: &str| nome(&json!({"application.name":app,"application.process.binary":bin,"node.name":"no"}));
            assert_eq!(n("Zen", "zen-bin"), "Zen");
            assert_eq!(n("WEBRTC VoiceEngine", "Discord"), "Discord");
            assert_eq!(n("Chromium", "slack"), "slack");
            assert_eq!(n("Chromium", ""), "Chromium");
            assert_eq!(n("ALSA plug-in [mpv]", "mpv"), "mpv");
            assert_eq!(n("", ""), "no");
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::*;
    use ::windows::{
        Win32::{
            Foundation::CloseHandle,
            Media::Audio::{
                AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2, IAudioSessionManager2,
                IMMDeviceEnumerator, MMDeviceEnumerator, eRender,
            },
            System::{
                Diagnostics::ToolHelp::{
                    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
                },
                Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
                Threading::{
                    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
                },
            },
        },
        core::{Interface, PWSTR},
    };
    use std::time::Duration;

    /// O zero é o som inteiro sem este processo e os filhos dele, que o próprio Windows separa.
    pub fn captura(processo: u64) -> String {
        let (modo, alvo) = match processo {
            0 => ("exclude", std::process::id() as u64),
            p => ("include", p),
        };
        format!(
            "wasapi2src loopback=true loopback-mode={modo}-process-tree loopback-target-pid={alvo} low-latency=true do-timestamp=true"
        )
    }

    pub fn programas() -> Vec<String> {
        let nomes: BTreeSet<_> = sessoes().unwrap_or_default().into_values().map(|a| a.programa).collect();
        nomes.into_iter().collect()
    }

    pub struct Vigia;

    pub fn vigiar(mesa: Weak<Mutex<Mesa>>) -> Result<Vigia> {
        std::thread::spawn(move || {
            while mesa.strong_count() > 0 {
                if let Ok(agora) = sessoes()
                    && !mudou(&mesa, |abertos| *abertos = agora)
                {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        Ok(Vigia)
    }

    /// Quem abriu cada processo.
    pub fn pais() -> BTreeMap<u64, u64> {
        let mut pais = BTreeMap::new();
        // SAFETY: `p` tem o tamanho declarado, e a lista é fechada aqui mesmo.
        unsafe {
            let Ok(lista) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return pais };
            let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut ha = Process32FirstW(lista, &mut p).is_ok();
            while ha {
                pais.insert(p.th32ProcessID as u64, p.th32ParentProcessID as u64);
                ha = Process32NextW(lista, &mut p).is_ok();
            }
            let _ = CloseHandle(lista);
        }
        pais
    }

    /// O Windows reaproveita números, então a corrente pode dar voltas: cada um conta uma vez.
    pub fn acima(processo: u64, pais: &BTreeMap<u64, u64>) -> Vec<u64> {
        let mut v = vec![];
        let mut atual = processo;
        while let Some(p) = pais.get(&atual).copied().filter(|p| *p != 0 && *p != processo && !v.contains(p)) {
            v.push(p);
            atual = p;
        }
        v
    }

    fn sessoes() -> Result<BTreeMap<u64, Aberto>> {
        let mut abertos = BTreeMap::new();
        let pais = pais();
        // SAFETY: chamadas COM comuns; cada interface se libera sozinha ao sair de escopo.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let aparelhos: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let saidas = aparelhos.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..saidas.GetCount()? {
                let Ok(m) = saidas.Item(i)?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let lista = m.GetSessionEnumerator()?;
                for j in 0..lista.GetCount()? {
                    let Ok(s) = lista.GetSession(j).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    let (Ok(estado), Ok(p)) = (s.GetState(), s.GetProcessId()) else { continue };
                    if estado == AudioSessionStateExpired || p == 0 || p == std::process::id() {
                        continue;
                    }
                    if let Some(programa) = nome(p) {
                        let acima = acima(p as u64, &pais);
                        abertos.insert(p as u64, Aberto { programa, endereco: p as u64, acima });
                    }
                }
            }
        }
        Ok(abertos)
    }

    fn nome(processo: u32) -> Option<String> {
        let (mut texto, mut n) = ([0u16; 1024], 1024u32);
        // SAFETY: `texto` tem o tamanho informado em `n`, e o processo é fechado aqui mesmo.
        unsafe {
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, processo).ok()?;
            let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(texto.as_mut_ptr()), &mut n);
            let _ = CloseHandle(p);
            r.ok()?;
        }
        let caminho = String::from_utf16_lossy(&texto[..n as usize]);
        let arquivo = caminho.rsplit('\\').next()?;
        let nome = arquivo.strip_suffix(".exe").unwrap_or(arquivo);
        let mut letras = nome.chars();
        Some(letras.next()?.to_uppercase().chain(letras).collect())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn som_em_fila_sem_buraco() {
        let mut f = Fila::default();
        assert_eq!(f.hora(1_000, 20), 1_000);
        assert_eq!(f.hora(1_035, 20), 1_020, "chegou tarde, mas continua colado");
        assert_eq!(f.hora(1_030, 20), 1_040);
        let depois = 1_060 + 2 * DESVIO;
        assert_eq!(f.hora(depois, 20), depois, "ficou calado: recomeça");
    }

    fn aberto(p: &str, endereco: u64, acima: &[u64]) -> Aberto {
        Aberto { programa: p.into(), endereco, acima: acima.into() }
    }

    fn menos(n: &[&str]) -> Escolha {
        Escolha::Menos(n.iter().map(|n| (*n).into()).collect())
    }

    #[test]
    fn vai_tudo_menos_quem_foi_tirado() {
        let abertos = [(1, aberto("Jogo", 11, &[])), (2, aberto("Discord", 12, &[])), (3, aberto("Jogo", 13, &[]))].into();
        assert_eq!(quem_vai(&abertos, &menos(&["Discord"])), [(1, 11), (3, 13)].into());
        assert!(quem_vai(&abertos, &Escolha::Nada).is_empty());
        for tudo in [Escolha::Tudo, menos(&[])] {
            assert_eq!(quem_vai(&abertos, &tudo).len(), if cfg!(windows) { 1 } else { 3 });
        }
    }

    #[test]
    fn quem_foi_tirado_nao_vaza_por_quem_o_abriu() {
        // O Explorer (5) abriu o jogo, o Discord e este app (900).
        let abertos = [
            (5, aberto("Explorer", 5, &[1])),
            (11, aberto("Jogo", 11, &[5, 1])),
            (12, aberto("Discord", 12, &[5, 1])),
            (13, aberto("Jogo", 13, &[11, 5, 1])),
            (14, aberto("Verificação", 14, &[900, 5, 1])),
        ]
        .into();
        let vai = sem_familia(&abertos, &menos(&["Discord"]), 900);
        assert_eq!(vai, [(11, 11)].into(), "o 13 já vai dentro do 11, e o Explorer levaria o Discord junto");
        // Tirar quem abriu não tira o que foi aberto por ele.
        assert_eq!(sem_familia(&abertos, &menos(&["Explorer"]), 900), [(11, 11), (12, 12)].into());
        assert!(sem_familia(&abertos, &Escolha::Nada, 900).is_empty());
    }
}
