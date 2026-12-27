//! Entrega cada quadro já codificado a todos que assistem naquele nível.
//! É o que permite codificar uma vez só, com qualquer número de pessoas.

use gstreamer as gst;
use std::{
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// Dois segundos a 60 quadros: o tempo de um quadro inteiro escoar numa internet fraca, com sobra.
const FILA: usize = 120;
/// Um quadro-chave pesa muitas vezes um comum e vai para todos do nível.
const ESPACO: Duration = Duration::from_millis(1000);
const ESPACO_MUITOS: Duration = Duration::from_millis(2500);
const MUITOS: usize = 4;

#[derive(Clone)]
pub struct Quadro {
    /// H.264 com um quadro inteiro, ou um pacote Opus.
    pub dados: gst::Buffer,
    /// Dá para começar a assistir por aqui.
    pub chave: bool,
}

type PedeChave = Arc<dyn Fn(usize) + Send + Sync>;

struct Pessoa {
    id: u64,
    atual: usize,
    /// Nível para onde vai assim que ele tiver um quadro-chave.
    alvo: Option<usize>,
    pausada: bool,
    espera_chave: bool,
    fila: flume::Sender<Quadro>,
    /// O outro lado da fila, para tirar dela o que envelheceu.
    velhos: flume::Receiver<Quadro>,
    /// Já recebeu quadro que depende de outro. Som nunca recebe.
    dependentes: bool,
}

impl Pessoa {
    /// De qual nível ela precisa de um quadro-chave agora.
    fn falta(&self) -> Option<usize> {
        if self.pausada {
            None
        } else {
            self.alvo.or(self.espera_chave.then_some(self.atual))
        }
    }
}

#[derive(Default, Clone)]
struct Chave {
    ultimo: Option<Instant>,
    adiado: bool,
}

struct Dentro {
    pessoas: Vec<Pessoa>,
    chaves: Vec<Chave>,
    pede: Option<PedeChave>,
    proximo: u64,
}

impl Dentro {
    /// Decide se o pedido sai agora. Se for cedo, fica adiado e sai em `publicar`.
    fn pedir(&mut self, nivel: usize, agora: Instant) -> Option<PedeChave> {
        let muitos = self.pessoas.iter().filter(|p| p.atual == nivel).count() >= MUITOS;
        let espaco = if muitos { ESPACO_MUITOS } else { ESPACO };
        let c = &mut self.chaves[nivel];
        if c.ultimo
            .is_some_and(|u| agora.saturating_duration_since(u) < espaco)
        {
            c.adiado = true;
            return None;
        }
        *c = Chave {
            ultimo: Some(agora),
            adiado: false,
        };
        self.pede.clone()
    }
}

#[derive(Clone)]
pub struct Hub(Arc<Mutex<Dentro>>);

impl Hub {
    pub fn novo(niveis: usize) -> Self {
        Self(Arc::new(Mutex::new(Dentro {
            pessoas: vec![],
            chaves: vec![Chave::default(); niveis],
            pede: None,
            proximo: 0,
        })))
    }

    fn tranca(&self) -> MutexGuard<'_, Dentro> {
        self.0.lock().unwrap()
    }

    pub fn ao_pedir_chave(&self, f: Box<dyn Fn(usize) + Send + Sync>) {
        self.tranca().pede = Some(f.into());
    }

    pub fn pedir_chave(&self, nivel: usize, agora: Instant) {
        // A chamada fica fora da tranca: quem codifica pode publicar de dentro dela.
        let pede = self.tranca().pedir(nivel, agora);
        if let Some(f) = pede {
            f(nivel);
        }
    }

    /// Quantas pessoas estão neste nível ou indo para ele, sem contar as pausadas.
    pub fn pessoas(&self, nivel: usize) -> usize {
        self.tranca()
            .pessoas
            .iter()
            .filter(|p| !p.pausada && (p.atual == nivel || p.alvo == Some(nivel)))
            .count()
    }

    pub fn assinar(&self, nivel: usize) -> Assinatura {
        let (fila, recebe) = flume::bounded(FILA);
        let id = {
            let mut d = self.tranca();
            d.proximo += 1;
            let id = d.proximo;
            d.pessoas.push(Pessoa {
                id,
                atual: nivel,
                alvo: None,
                pausada: false,
                espera_chave: true,
                fila,
                velhos: recebe.clone(),
                dependentes: false,
            });
            id
        };
        self.pedir_chave(nivel, Instant::now());
        Assinatura {
            hub: self.clone(),
            id,
            recebe,
        }
    }

    pub fn publicar(&self, nivel: usize, q: Quadro) {
        self.publicar_em(nivel, q, Instant::now());
    }

    pub fn publicar_em(&self, nivel: usize, q: Quadro, agora: Instant) {
        let pede = {
            let mut d = self.tranca();
            for p in d.pessoas.iter_mut().filter(|p| !p.pausada) {
                if q.chave && p.alvo == Some(nivel) {
                    p.atual = nivel;
                    p.alvo = None;
                    p.espera_chave = false;
                } else if p.atual != nivel || (p.espera_chave && !q.chave) {
                    continue;
                }
                if q.chave && std::mem::take(&mut p.dependentes) {
                    // Daqui dá para recomeçar: o que ainda esperava só atrasaria a pessoa.
                    p.velhos.drain();
                }
                p.dependentes |= !q.chave;
                // Fila cheia: larga este e recomeça limpo na próxima chave, sem segurar os outros.
                p.espera_chave = p.fila.try_send(q.clone()).is_err();
            }
            if q.chave {
                d.chaves[nivel].adiado = false;
            }
            let falta =
                d.chaves[nivel].adiado || d.pessoas.iter().any(|p| p.falta() == Some(nivel));
            if falta { d.pedir(nivel, agora) } else { None }
        };
        if let Some(f) = pede {
            f(nivel);
        }
    }
}

/// O lugar de uma pessoa no distribuidor. Soltar é sair.
pub struct Assinatura {
    hub: Hub,
    id: u64,
    recebe: flume::Receiver<Quadro>,
}

impl Assinatura {
    /// Altera a pessoa e pede a chave que passou a faltar.
    fn alterar(&self, f: impl FnOnce(&mut Pessoa)) {
        let falta = {
            let mut d = self.hub.tranca();
            let p = d
                .pessoas
                .iter_mut()
                .find(|p| p.id == self.id)
                .expect("assinatura viva está na lista");
            f(p);
            p.falta()
        };
        if let Some(n) = falta {
            self.hub.pedir_chave(n, Instant::now());
        }
    }

    pub fn mudar(&self, nivel: usize) {
        self.alterar(|p| p.alvo = (nivel != p.atual).then_some(nivel));
    }

    pub fn pausar(&self, sim: bool) {
        self.alterar(|p| {
            p.espera_chave |= sim;
            p.pausada = sim;
        });
    }

    /// Quem assiste perdeu imagem e precisa recomeçar.
    pub fn pedir_chave(&self) {
        self.hub.pedir_chave(self.atual(), Instant::now());
    }

    pub fn atual(&self) -> usize {
        self.hub
            .tranca()
            .pessoas
            .iter()
            .find(|p| p.id == self.id)
            .map_or(0, |p| p.atual)
    }

    pub fn receber(&self) -> flume::Receiver<Quadro> {
        self.recebe.clone()
    }
}

impl Drop for Assinatura {
    fn drop(&mut self) {
        self.hub.tranca().pessoas.retain(|p| p.id != self.id);
    }
}
