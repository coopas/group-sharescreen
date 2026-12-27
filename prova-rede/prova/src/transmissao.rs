//! Mostra um canal para a sala inteira: abre, refaz e fecha a conexão de cada pessoa.

use crate::{
    emissor::{Emissor, Estado, Ice},
    encoder::{Codificador, CodificadorAudio, Fonte, FonteAudio},
    hub::Hub,
    niveis::{Nivel, cobre, escada, por_nome},
    proto::{Ligado, Midia, Papel, Tipo},
    sessao::{Evento, Sessao, Tempos},
};
use anyhow::Result;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{Instant, interval},
};

/// Tempos do site: ofertas espaçadas para não abrir trinta conexões no mesmo instante.
const ENTRE_OFERTAS: Duration = Duration::from_millis(150);
const REFAZER_MIN: Duration = Duration::from_secs(2);
const REFAZER_MAX: Duration = Duration::from_secs(30);

pub struct Opcoes {
    pub canal: String,
    pub fonte: Fonte,
    pub som: Option<FonteAudio>,
    pub escolhido: Nivel,
    pub texto: bool,
    pub ice: Ice,
    pub tempos: Tempos,
}

pub struct Transmissao {
    codificador: Arc<Codificador>,
    vivos: Arc<AtomicUsize>,
    fim: watch::Receiver<Option<String>>,
    tarefa: JoinHandle<()>,
}

impl Transmissao {
    pub fn abrir(s: Sessao, eventos: mpsc::Receiver<Evento>, o: Opcoes) -> Result<Self> {
        let escada = escada(o.escolhido, o.texto);
        let hub = Hub::novo(escada.len());
        let codificador = Arc::new(Codificador::novo(o.fonte, &escada, hub.clone())?);
        let hub_som = Hub::novo(1);
        let som = o.som.map(|f| CodificadorAudio::novo(f, o.canal != "mic", hub_som.clone())).transpose()?;
        let vivos = Arc::new(AtomicUsize::new(0));
        let (acaba, fim) = watch::channel(None);
        s.ligado(Ligado { screen: o.canal == "screen", camera: o.canal == "camera" });
        let sala = Sala {
            s,
            canal: o.canal,
            ice: o.ice,
            tempos: o.tempos,
            escada,
            hub,
            hub_som: som.is_some().then_some(hub_som),
            _som: som,
            codificador: codificador.clone(),
            pessoas: BTreeMap::new(),
            ultima_oferta: None,
            vivos: vivos.clone(),
        };
        let tarefa = tokio::spawn(async move {
            let motivo = sala.rodar(eventos).await;
            let _ = acaba.send(Some(motivo));
        });
        Ok(Self { codificador, vivos, fim, tarefa })
    }

    pub fn codificados(&self, nivel: usize) -> u64 {
        self.codificador.codificados(nivel)
    }

    /// Conexões abertas agora.
    pub fn vivos(&self) -> usize {
        self.vivos.load(Relaxed)
    }

    /// Espera a transmissão acabar sozinha e diz por quê.
    pub async fn fim(&mut self) -> String {
        match self.fim.wait_for(|f| f.is_some()).await {
            Ok(m) => m.clone().unwrap_or_default(),
            Err(_) => "interrompida".into(),
        }
    }
}

impl Drop for Transmissao {
    fn drop(&mut self) {
        self.tarefa.abort();
    }
}

enum Vez {
    /// Esperando a hora de receber uma oferta.
    Fila(Instant),
    Aberta { e: Emissor, desde: Instant },
    /// A pessoa pediu para parar.
    Parada,
}

struct Quem {
    vez: Vez,
    nivel: usize,
    falhas: u32,
}

struct Sala {
    s: Sessao,
    canal: String,
    ice: Ice,
    tempos: Tempos,
    escada: Vec<Nivel>,
    hub: Hub,
    hub_som: Option<Hub>,
    _som: Option<CodificadorAudio>,
    codificador: Arc<Codificador>,
    pessoas: BTreeMap<String, Quem>,
    ultima_oferta: Option<Instant>,
    vivos: Arc<AtomicUsize>,
}

impl Sala {
    async fn rodar(mut self, mut eventos: mpsc::Receiver<Evento>) -> String {
        let mut passo = interval(Duration::from_millis(50));
        loop {
            tokio::select! {
                _ = passo.tick() => {}
                e = eventos.recv() => match e {
                    Some(Evento::Entrou { pessoas, .. }) => {
                        let na_sala: Vec<_> = pessoas.into_iter().map(|p| p.id).collect();
                        self.pessoas.retain(|id, _| na_sala.contains(id));
                        // Quem já tem conexão continua nela: a mídia não passa pelo servidor.
                        na_sala.into_iter().for_each(|id| self.chegou(id));
                    }
                    Some(Evento::Chegou(p)) => {
                        self.pessoas.remove(&p.id);
                        self.chegou(p.id);
                    }
                    Some(Evento::Saiu(id)) => drop(self.pessoas.remove(&id)),
                    Some(Evento::Midia { de, dado }) => self.midia(&de, dado),
                    Some(Evento::PararVideo(m)) => {
                        self.s.ligado(Ligado::default());
                        return m;
                    }
                    Some(Evento::Recusado(m)) => return m,
                    Some(Evento::Caiu | Evento::Esperando { .. }) => {}
                    None => return "sessão encerrada".into(),
                },
            }
            if let Err(e) = self.acertar() {
                self.s.ligado(Ligado::default());
                return format!("{e:#}");
            }
        }
    }

    fn chegou(&mut self, id: String) {
        self.pessoas.entry(id).or_insert_with(|| Quem { vez: Vez::Fila(Instant::now()), nivel: 0, falhas: 0 });
    }

    fn midia(&mut self, de: &str, m: Midia) {
        if m.channel != self.canal || m.role != Papel::Viewer {
            return;
        }
        let Some(q) = self.pessoas.get_mut(de) else { return };
        match m.kind {
            Tipo::Answer | Tipo::Ice => {
                if let Vez::Aberta { e, .. } = &q.vez {
                    e.sinal(m);
                }
            }
            Tipo::Quality => {
                if let Some(n) = m.tier.as_deref().and_then(por_nome) {
                    q.nivel = cobre(&self.escada, n);
                    if let Vez::Aberta { e, .. } = &q.vez {
                        e.mudar(q.nivel);
                    }
                }
            }
            Tipo::Stop => q.vez = Vez::Parada,
            Tipo::Resume => q.vez = Vez::Fila(Instant::now()),
            Tipo::ReconnectRequest if !matches!(q.vez, Vez::Parada) => q.refazer(),
            _ => {}
        }
    }

    /// Leva cada pessoa ao estado certo e codifica só os níveis em uso.
    fn acertar(&mut self) -> Result<()> {
        let agora = Instant::now();
        for (id, q) in &mut self.pessoas {
            match &q.vez {
                Vez::Aberta { e, desde } => match e.estado() {
                    Estado::Ligado => q.falhas = 0,
                    Estado::Conectando if agora < *desde + self.tempos.conectar => {}
                    _ => q.refazer(),
                },
                Vez::Fila(quando) if agora >= *quando && self.ultima_oferta.is_none_or(|u| agora >= u + ENTRE_OFERTAS) => {
                    self.ultima_oferta = Some(agora);
                    let som = self.hub_som.as_ref().map(|h| h.assinar(0));
                    let e = Emissor::novo(&self.canal, id, self.s.clone(), self.ice.clone(), Some(self.hub.assinar(q.nivel)), som)?;
                    q.vez = Vez::Aberta { e, desde: agora };
                }
                _ => {}
            }
        }
        for n in 0..self.escada.len() {
            self.codificador.ativar(n, self.hub.pessoas(n) > 0)?;
        }
        self.vivos.store(self.pessoas.values().filter(|q| matches!(q.vez, Vez::Aberta { .. })).count(), Relaxed);
        Ok(())
    }
}

impl Quem {
    fn refazer(&mut self) {
        let espera = REFAZER_MIN.saturating_mul(1 << self.falhas.min(8)).min(REFAZER_MAX);
        self.falhas += 1;
        self.vez = Vez::Fila(Instant::now() + espera);
    }
}
