//! Mostra um canal para a sala inteira: abre, refaz e fecha a conexão de cada pessoa.

use crate::Trancar;
use crate::{
    adaptacao::{Adaptacao, Bits, Decisao, TURN_KBPS, alvo_kbps, fundo},
    computador::Escolha,
    conexao::{Estado, Ice},
    emissor::Emissor,
    encoder::{Codificador, CodificadorAudio, Fonte, FonteAudio, Previa},
    hub::Hub,
    niveis::{Codec, Nivel, escada, por_nome},
    placa::placa,
    proto::{Midia, Papel, Tipo},
    rede::Rede,
    sessao::{Evento, Sessao, Tempos},
};
use anyhow::Result;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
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
const AMOSTRA: Duration = Duration::from_secs(1);
const REFAZER_MIN: Duration = Duration::from_secs(2);
const REFAZER_MAX: Duration = Duration::from_secs(30);

pub struct Opcoes {
    pub canal: String,
    /// Vazio no microfone, que é só som.
    pub fonte: Option<Fonte>,
    pub som: Option<FonteAudio>,
    pub escolhido: Nivel,
    /// O máximo para cada pessoa. Vazio usa o do nível.
    pub teto_kbps: Option<u32>,
    pub texto: bool,
    pub codec: Codec,
    pub ice: Ice,
    pub tempos: Tempos,
    /// Quem já tinha pedido para não receber.
    pub parados: BTreeSet<String>,
}

pub struct Transmissao {
    s: Sessao,
    canal: String,
    codificador: Option<Arc<Codificador>>,
    som: Option<Arc<CodificadorAudio>>,
    vivos: Arc<AtomicUsize>,
    ligados: Arc<AtomicUsize>,
    parados: Arc<Mutex<BTreeSet<String>>>,
    /// Outra transmissão tomou o lugar desta: a sala não deve ver uma parada.
    trocada: Arc<AtomicBool>,
    fim: watch::Receiver<Option<String>>,
    tarefa: JoinHandle<()>,
}

impl Transmissao {
    pub fn abrir(s: Sessao, eventos: mpsc::Receiver<Evento>, o: Opcoes) -> Result<Self> {
        let escada = if o.fonte.is_some() {
            escada(placa()?.limitar(o.escolhido), o.texto)
        } else {
            vec![]
        };
        let hub = Hub::novo(escada.len());
        let codificador = o
            .fonte
            .map(|f| Codificador::com(o.codec, f, &escada, hub.clone()).map(Arc::new))
            .transpose()?;
        let hub_som = Hub::novo(1);
        let som = o
            .som
            .map(|f| CodificadorAudio::novo(f, o.canal != "mic", hub_som.clone()).map(Arc::new))
            .transpose()?;
        let (vivos, ligados) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let parados = Arc::new(Mutex::new(o.parados));
        let trocada = Arc::new(AtomicBool::new(false));
        let (acaba, fim) = watch::channel(None);
        s.mostrar(&o.canal, true);
        let (de_quem, qual) = (s.clone(), o.canal.clone());
        let sala = Sala {
            s,
            canal: o.canal,
            ice: o.ice,
            tempos: o.tempos,
            escada,
            hub,
            hub_som: som.is_some().then_some(hub_som),
            _som: som.clone(),
            texto: o.texto,
            teto_kbps: o.teto_kbps,
            codec: o.codec,
            bits: vec![],
            codificador: codificador.clone(),
            pessoas: BTreeMap::new(),
            ultima_oferta: None,
            rede: Rede::nova(),
            vivos: vivos.clone(),
            ligados: ligados.clone(),
            anuncio: false,
            parados: parados.clone(),
            trocada: trocada.clone(),
        };
        let tarefa = tokio::spawn(async move {
            let motivo = sala.rodar(eventos).await;
            let _ = acaba.send(Some(motivo));
        });
        Ok(Self {
            s: de_quem,
            canal: qual,
            codificador,
            som,
            vivos,
            ligados,
            parados,
            trocada,
            fim,
            tarefa,
        })
    }

    pub fn codificados(&self, nivel: usize) -> u64 {
        self.codificador
            .as_ref()
            .map_or(0, |c| c.codificados(nivel))
    }

    pub fn som_codificado(&self) -> u64 {
        self.som.as_ref().map_or(0, |s| s.codificados())
    }

    pub fn kbps(&self, nivel: usize) -> u32 {
        self.codificador.as_ref().map_or(0, |c| c.kbps_atual(nivel))
    }

    /// Conexões abertas agora.
    pub fn vivos(&self) -> usize {
        self.vivos.load(Relaxed)
    }

    /// Dessas, as que já estão de pé.
    pub fn ligados(&self) -> usize {
        self.ligados.load(Relaxed)
    }

    /// Para o som e avisa a sala, com as conexões de pé, como o site faz.
    pub fn calar(&self, sim: bool) {
        if let Some(som) = &self.som {
            som.calar(sim);
            self.s.mostrar(&self.canal, !sim);
        }
    }

    /// Outra vai ocupar o mesmo canal. Esta continua servindo quem já assiste até ser largada, e então some sem
    /// avisar a sala: quem assiste troca de imagem sem ver a tela sumir.
    pub fn dar_lugar(&self) {
        self.trocada.store(true, Relaxed);
    }

    /// Quem pediu para não receber, para a próxima transmissão respeitar.
    pub fn parados(&self) -> BTreeSet<String> {
        self.parados.trancar().clone()
    }

    /// Troca de quais programas o som do computador vai. Vazio é silêncio.
    pub fn escolher_som(&self, e: Option<Escolha>) {
        if let Some(som) = &self.som {
            som.escolher(e);
        }
    }

    /// Mostra a quem transmite o que está indo, no tamanho do quadro. Zero desliga.
    pub fn previa(&self, cabe: (u32, u32), ver: &Previa) {
        if let Some(c) = &self.codificador
            && let Err(e) = c.previa(cabe, ver)
        {
            crate::anota!("prévia: {e:#}");
        }
    }

    /// Por que parou sozinha, se parou.
    pub fn acabou(&self) -> Option<String> {
        self.fim.borrow().clone()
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

/// Recusar a conversa, por exemplo, não é motivo para parar a tela.
fn nega(canal: &str, permissao: &str) -> bool {
    match canal {
        "screen" => matches!(permissao, "screen" | "videoSource"),
        c => c == permissao,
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
    /// A pessoa avisou que a ponta dela passa por TURN.
    turn_la: bool,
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
    _som: Option<Arc<CodificadorAudio>>,
    texto: bool,
    teto_kbps: Option<u32>,
    codec: Codec,
    bits: Vec<Bits>,
    codificador: Option<Arc<Codificador>>,
    pessoas: BTreeMap<String, Quem>,
    ultima_oferta: Option<Instant>,
    rede: Rede,
    vivos: Arc<AtomicUsize>,
    ligados: Arc<AtomicUsize>,
    /// Pausa de anúncio: ninguém recebe imagem; o som segue.
    anuncio: bool,
    parados: Arc<Mutex<BTreeSet<String>>>,
    trocada: Arc<AtomicBool>,
}

impl Drop for Sala {
    /// Parou de mostrar: apaga o indicador na sala e a imagem congelada em quem assistia.
    fn drop(&mut self) {
        if self.trocada.load(Relaxed) {
            return;
        }
        self.s.mostrar(&self.canal, false);
        for id in self.pessoas.keys() {
            self.s
                .enviar(id, Midia::nova(&self.canal, Papel::Broadcaster, Tipo::Stop));
        }
    }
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
                    Some(Evento::Saiu(id)) => {
                        self.parados.trancar().remove(&id);
                        self.pessoas.remove(&id);
                    }
                    Some(Evento::Midia { de, dado }) => self.midia(&de, dado),
                    Some(Evento::PararVideo(m)) if self.codificador.is_some() => return m,
                    Some(Evento::Recusado(m)) => return m,
                    // Sem a permissão certa a sala não nos mostra: o que foi recusado para, o resto segue.
                    Some(Evento::Negado(p)) if nega(&self.canal, &p) => return format!("permissao:{p}"),
                    Some(Evento::Anuncio(sim)) => self.anuncio = sim,
                    Some(_) => {}
                    None => return "sessão encerrada".into(),
                },
            }
            if let Err(e) = self.acertar() {
                return format!("{e:#}");
            }
        }
    }

    fn chegou(&mut self, id: String) {
        let (escada, texto, codec, maximo) = (&self.escada, self.texto, self.codec, self.teto_kbps);
        let parada = self.parados.trancar().contains(&id);
        self.pessoas.entry(id).or_insert_with(|| Quem {
            vez: if parada { Vez::Parada } else { Vez::Fila(Instant::now()) },
            adaptacao: Adaptacao::nova(escada.clone(), texto, codec, Instant::now().into_std()).com_maximo(maximo),
            pedido: escada
                .first()
                .copied()
                .unwrap_or(por_nome("1080p60").expect("nível da tabela")),
            falhas: 0,
        });
    }

    fn midia(&mut self, de: &str, m: Midia) {
        // Depois da troca, as respostas são para a transmissão nova.
        if self.trocada.load(Relaxed) || m.channel != self.canal || m.role != Papel::Viewer {
            return;
        }
        let Some(q) = self.pessoas.get_mut(de) else {
            return;
        };
        match m.kind {
            Tipo::Answer | Tipo::Ice => {
                if let Vez::Aberta(a) = &q.vez {
                    a.e.sinal(m);
                }
            }
            Tipo::Quality if self.codificador.is_some() => {
                q.pedido = m.tier.as_deref().and_then(por_nome).unwrap_or(q.pedido);
                q.adaptacao.pedido(q.pedido, m.idle);
            }
            Tipo::Route => {
                if let Vez::Aberta(a) = &mut q.vez {
                    a.turn_la = m.cloudflare == Some(true);
                }
            }
            Tipo::Stop => {
                q.vez = Vez::Parada;
                self.parados.trancar().insert(de.into());
            }
            Tipo::Resume => {
                q.vez = Vez::Fila(Instant::now());
                self.parados.trancar().remove(de);
            }
            Tipo::ReconnectRequest if !matches!(q.vez, Vez::Parada) => q.refazer(),
            _ => {}
        }
    }

    /// Refaz na hora as conexões presas a um endereço que sumiu.
    fn trocou_de_rede(&mut self, agora: Instant) {
        let sumiram = self.rede.sumiram(agora);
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
        // De saída: segue como está para quem ainda não passou para a nova, sem abrir nem refazer nada.
        if self.trocada.load(Relaxed) {
            anyhow::ensure!(!self.anuncio, "pausa de anúncio");
            return Ok(());
        }
        let parou = match (&self.codificador, &self._som) {
            (Some(c), _) => c.parou(),
            // O som é a transmissão inteira; na tela, a imagem segue sem ele.
            (None, Some(s)) => s.parou(),
            _ => None,
        };
        if let Some(m) = parou {
            anyhow::bail!(m);
        }
        let agora = Instant::now();
        self.trocou_de_rede(agora);
        for (id, q) in &mut self.pessoas {
            match &mut q.vez {
                Vez::Aberta(a) if a.e.quebrou() => q.refazer(),
                Vez::Aberta(a) => match a.e.estado() {
                    Estado::Ligado => {
                        q.falhas = 0;
                        if self.codificador.is_some() {
                            a.cuidar(&mut q.adaptacao, self.anuncio, agora);
                        }
                    }
                    Estado::Conectando if agora < a.desde + self.tempos.conectar => {}
                    _ => q.refazer(),
                },
                Vez::Fila(quando)
                    if agora >= *quando
                        && self
                            .ultima_oferta
                            .is_none_or(|u| agora >= u + ENTRE_OFERTAS) =>
                {
                    self.ultima_oferta = Some(agora);
                    let som = self.hub_som.as_ref().map(|h| h.assinar(0));
                    let imagem = self
                        .codificador
                        .is_some()
                        .then(|| (self.codec, self.hub.assinar(q.adaptacao.decisao().nivel)));
                    let e = Emissor::novo(
                        &self.canal,
                        id,
                        self.s.clone(),
                        self.ice.clone(),
                        imagem,
                        som,
                    )?;
                    q.vez = Vez::Aberta(Aberta {
                        e,
                        desde: agora,
                        aplicado: None,
                        amostra: agora,
                        pedidos: 0,
                        banda: None,
                        turn_la: false,
                    });
                }
                _ => {}
            }
        }
        self.bits
            .resize(self.escada.len(), Bits::novo(agora.into_std()));
        for ((n, nivel), codificador) in self
            .escada
            .iter()
            .enumerate()
            .zip(self.codificador.iter().cycle())
        {
            let tem_gente = self.hub.pessoas(n) > 0;
            codificador.ativar(n, tem_gente)?;
            if !tem_gente {
                // Quem vier depois não herda o valor de quem saiu.
                self.bits[n] = Bits::novo(agora.into_std());
                continue;
            }
            let bandas: Vec<_> = self
                .pessoas
                .values()
                .filter_map(|q| q.banda_em(n).flatten())
                .collect();
            let alvo = alvo_kbps(
                *nivel,
                self.codec,
                self.teto_kbps,
                n >= fundo(&self.escada, self.texto),
                &bandas,
            );
            if let Some(alvo) = alvo
                && self.bits[n].seguir(alvo, agora.into_std())
            {
                codificador.kbps(n, alvo);
            }
        }
        let abertas = || {
            self.pessoas.values().filter_map(|q| {
                if let Vez::Aberta(a) = &q.vez {
                    Some(a)
                } else {
                    None
                }
            })
        };
        self.vivos.store(abertas().count(), Relaxed);
        self.ligados.store(
            abertas().filter(|a| a.e.estado() == Estado::Ligado).count(),
            Relaxed,
        );
        Ok(())
    }
}

impl Aberta {
    /// Mede a conexão e aplica o que a pessoa deve receber agora.
    fn cuidar(&mut self, ad: &mut Adaptacao, anuncio: bool, agora: Instant) {
        if self.aplicado.is_none() {
            ad.conectou(agora.into_std());
            self.e.alargar();
            (self.amostra, self.pedidos) = (agora, self.e.pedidos_de_imagem());
        } else if agora >= self.amostra + AMOSTRA {
            let pedidos = self.e.pedidos_de_imagem();
            let turn = self.turn_la || self.e.por_turn();
            ad.por_turn(turn);
            self.banda = Some(
                self.e
                    .banda_kbps()
                    .min(if turn { TURN_KBPS } else { u32::MAX }),
            );
            ad.amostra(agora.into_std(), self.banda, pedidos > self.pedidos);
            (self.amostra, self.pedidos) = (agora, pedidos);
        }
        let mut d = ad.decisao();
        d.pausado |= anuncio;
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
        let Vez::Aberta(a) = &self.vez else {
            return None;
        };
        a.aplicado
            .filter(|d| d.nivel == nivel && !d.pausado)
            .map(|_| a.banda)
    }

    fn refazer(&mut self) {
        let espera = REFAZER_MIN
            .saturating_mul(1 << self.falhas.min(8))
            .min(REFAZER_MAX);
        self.falhas += 1;
        self.vez = Vez::Fila(Instant::now() + espera);
    }
}
