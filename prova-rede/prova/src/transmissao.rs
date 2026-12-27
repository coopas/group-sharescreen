//! Mostra um canal para a sala inteira: abre, refaz e fecha a conexão de cada pessoa.

use crate::{
    adaptacao::{Adaptacao, Decisao, alvo_kbps},
    emissor::{Emissor, Estado, Ice},
    encoder::{Codificador, CodificadorAudio, Fonte, FonteAudio},
    hub::Hub,
    niveis::{Nivel, escada, por_nome},
    proto::{Ligado, Midia, Papel, Tipo},
    sessao::{Evento, Sessao, Tempos},
};
use anyhow::Result;
use std::{
    collections::{BTreeMap, HashSet},
    net::IpAddr,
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
/// De quanto em quanto tempo conferir se o computador trocou de rede.
const ENDERECOS: Duration = Duration::from_millis(500);
const AMOSTRA: Duration = Duration::from_secs(1);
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
            texto: o.texto,
            kbps: vec![],
            codificador: codificador.clone(),
            pessoas: BTreeMap::new(),
            ultima_oferta: None,
            enderecos: (Instant::now(), enderecos()),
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
    Aberta(Aberta),
    /// A pessoa pediu para parar.
    Parada,
}

struct Aberta {
    e: Emissor,
    desde: Instant,
    /// O que já foi pedido ao envio. Vazio até a conexão ficar de pé.
    aplicado: Option<Decisao>,
    amostra: Instant,
    pedidos: u64,
    banda: Option<u32>,
}

struct Quem {
    vez: Vez,
    adaptacao: Adaptacao,
    pedido: Nivel,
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
    texto: bool,
    /// Bits que cada nível está usando.
    kbps: Vec<u32>,
    codificador: Arc<Codificador>,
    pessoas: BTreeMap<String, Quem>,
    ultima_oferta: Option<Instant>,
    enderecos: (Instant, HashSet<IpAddr>),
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
        let (escada, texto) = (&self.escada, self.texto);
        self.pessoas.entry(id).or_insert_with(|| Quem {
            vez: Vez::Fila(Instant::now()),
            adaptacao: Adaptacao::nova(escada.clone(), texto, Instant::now().into_std()),
            pedido: escada[0],
            falhas: 0,
        });
    }

    fn midia(&mut self, de: &str, m: Midia) {
        if m.channel != self.canal || m.role != Papel::Viewer {
            return;
        }
        let Some(q) = self.pessoas.get_mut(de) else { return };
        match m.kind {
            Tipo::Answer | Tipo::Ice => {
                if let Vez::Aberta(a) = &q.vez {
                    a.e.sinal(m);
                }
            }
            Tipo::Quality => {
                q.pedido = m.tier.as_deref().and_then(por_nome).unwrap_or(q.pedido);
                q.adaptacao.pedido(q.pedido, m.idle);
            }
            Tipo::Stop => q.vez = Vez::Parada,
            Tipo::Resume => q.vez = Vez::Fila(Instant::now()),
            Tipo::ReconnectRequest if !matches!(q.vez, Vez::Parada) => q.refazer(),
            _ => {}
        }
    }

    /// Refaz na hora as conexões presas a um endereço que sumiu: sozinhas, levariam 30 s para notar.
    fn trocou_de_rede(&mut self, agora: Instant) {
        if agora < self.enderecos.0 + ENDERECOS {
            return;
        }
        let antes = std::mem::replace(&mut self.enderecos, (agora, enderecos())).1;
        let sumiram: HashSet<_> = antes.difference(&self.enderecos.1).collect();
        if sumiram.is_empty() {
            return;
        }
        for q in self.pessoas.values_mut() {
            if let Vez::Aberta(a) = &q.vez
                && a.e.endereco().is_none_or(|e| sumiram.contains(&e))
            {
                q.vez = Vez::Fila(agora);
            }
        }
    }

    /// Leva cada pessoa ao estado certo e codifica só os níveis em uso.
    fn acertar(&mut self) -> Result<()> {
        let agora = Instant::now();
        self.trocou_de_rede(agora);
        for (id, q) in &mut self.pessoas {
            match &mut q.vez {
                Vez::Aberta(a) => match a.e.estado() {
                    Estado::Ligado => {
                        q.falhas = 0;
                        a.cuidar(&mut q.adaptacao, agora);
                    }
                    Estado::Conectando if agora < a.desde + self.tempos.conectar => {}
                    _ => q.refazer(),
                },
                Vez::Fila(quando) if agora >= *quando && self.ultima_oferta.is_none_or(|u| agora >= u + ENTRE_OFERTAS) => {
                    self.ultima_oferta = Some(agora);
                    let som = self.hub_som.as_ref().map(|h| h.assinar(0));
                    let e = Emissor::novo(&self.canal, id, self.s.clone(), self.ice.clone(), Some(self.hub.assinar(q.adaptacao.decisao().nivel)), som)?;
                    q.vez = Vez::Aberta(Aberta {
                        e,
                        desde: agora,
                        aplicado: None,
                        amostra: agora,
                        pedidos: 0,
                        banda: None,
                    });
                }
                _ => {}
            }
        }
        self.kbps.resize(self.escada.len(), 0);
        for (n, nivel) in self.escada.iter().enumerate() {
            self.codificador.ativar(n, self.hub.pessoas(n) > 0)?;
            let bandas: Vec<_> = self.pessoas.values().filter_map(|q| q.banda_em(n)).collect();
            let alvo = alvo_kbps(*nivel, &bandas);
            if alvo.abs_diff(self.kbps[n]) > self.kbps[n] / 10 {
                self.kbps[n] = alvo;
                self.codificador.kbps(n, alvo);
            }
        }
        self.vivos.store(self.pessoas.values().filter(|q| matches!(q.vez, Vez::Aberta(_))).count(), Relaxed);
        Ok(())
    }
}

fn enderecos() -> HashSet<IpAddr> {
    if_addrs::get_if_addrs().unwrap_or_default().into_iter().filter(|i| !i.is_loopback()).map(|i| i.ip()).collect()
}

impl Aberta {
    /// Mede a conexão e aplica o que a pessoa deve receber agora.
    fn cuidar(&mut self, ad: &mut Adaptacao, agora: Instant) {
        if self.aplicado.is_none() {
            ad.conectou(agora.into_std());
            (self.amostra, self.pedidos) = (agora, self.e.pedidos_de_imagem());
        } else if agora >= self.amostra + AMOSTRA {
            let pedidos = self.e.pedidos_de_imagem();
            self.banda = Some(self.e.banda_kbps());
            ad.amostra(agora.into_std(), self.banda, pedidos > self.pedidos);
            (self.amostra, self.pedidos) = (agora, pedidos);
        }
        let d = ad.decisao();
        if self.aplicado != Some(d) {
            self.e.mudar(d.nivel);
            self.e.pausar(d.pausado);
            self.aplicado = Some(d);
        }
    }
}

impl Quem {
    /// A banda desta pessoa, se ela recebe este nível agora.
    fn banda_em(&self, nivel: usize) -> Option<Option<u32>> {
        let Vez::Aberta(a) = &self.vez else { return None };
        a.aplicado.filter(|d| d.nivel == nivel && !d.pausado).map(|_| a.banda)
    }

    fn refazer(&mut self) {
        let espera = REFAZER_MIN.saturating_mul(1 << self.falhas.min(8)).min(REFAZER_MAX);
        self.falhas += 1;
        self.vez = Vez::Fila(Instant::now() + espera);
    }
}
