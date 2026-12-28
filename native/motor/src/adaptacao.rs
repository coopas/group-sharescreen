//! Decide o que cada pessoa recebe conforme a internet dela. Sem relógio nem rede próprios.

use crate::niveis::{Codec, Nivel, cobre};
use std::time::{Duration, Instant};

const CARENCIA: Duration = Duration::from_secs(8);
const PERDENDO: Duration = Duration::from_secs(4);
const PERDENDO_TEXTO: Duration = Duration::from_secs(8);
/// Medições abaixo do necessário que não passaram da melhor delas.
const SEM_BANDA: u32 = 3;
/// Sem pedido de imagem por este tempo, a perda acabou.
const LIMPO: Duration = Duration::from_secs(3);
/// Toda troca de nível faz o navegador pedir uma imagem; isso não é perda.
const ACOMODAR: Duration = Duration::from_secs(2);
const SUBIR: Duration = Duration::from_secs(15);
const SUBIR_MAX: Duration = Duration::from_secs(300);
/// O máximo que o site manda por uma conexão que passa por TURN.
pub const TURN_KBPS: u32 = 4000;
/// Um aumento de bits que durou isto deu certo.
const FIRME: Duration = Duration::from_secs(60);
const DESCER_BITS: Duration = Duration::from_secs(2);
const SUBIR_BITS: Duration = Duration::from_secs(10);
const SUBIR_BITS_MAX: Duration = Duration::from_secs(120);
/// No último nível, abaixo disto não há imagem que preste.
const MINIMO: u32 = 300;
/// O máximo por conexão quando a pessoa não escolheu um.
const TETO: u32 = 6000;
/// O nível que recebe a escolha inteira; os menores, a parte deles. É a mesma conta do site.
const REFERENCIA: u32 = 9000;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Decisao {
    pub nivel: usize,
    pub pausado: bool,
}

pub struct Adaptacao {
    escada: Vec<Nivel>,
    texto: bool,
    codec: Codec,
    /// O máximo que quem transmite escolheu.
    maximo: Option<u32>,
    inicio: Instant,
    pedido: usize,
    parado: bool,
    /// O melhor nível para quem passa por TURN.
    rota: usize,
    /// O melhor nível que a conexão aguenta.
    limite: usize,
    /// Primeiro e último pedido de imagem da perda em curso.
    perda: Option<(Instant, Instant)>,
    folga: Option<Instant>,
    /// Quantas medições ruins sem melhora desde que a banda ficou curta, e a melhor delas.
    curta: (u32, u32),
    espera: Duration,
    subiu: Option<Instant>,
    trocou: Option<Instant>,
}

impl Adaptacao {
    pub fn nova(escada: Vec<Nivel>, texto: bool, codec: Codec, agora: Instant) -> Self {
        Self {
            codec,
            maximo: None,
            escada,
            texto,
            inicio: agora,
            pedido: 0,
            parado: false,
            rota: 0,
            limite: 0,
            perda: None,
            folga: None,
            curta: (0, 0),
            espera: SUBIR,
            subiu: None,
            trocou: None,
        }
    }

    pub fn com_maximo(self, maximo: Option<u32>) -> Self {
        Self { maximo, ..self }
    }

    /// A conexão acabou de ficar de pé. O que se sabia da internet da pessoa continua valendo.
    pub fn conectou(&mut self, agora: Instant) {
        self.inicio = agora;
        (self.perda, self.folga) = (None, None);
    }

    /// O que a pessoa pediu para ver. Vale na próxima `decisao`, sem esperar.
    pub fn pedido(&mut self, n: Nivel, parado: bool) {
        self.pedido = cobre(&self.escada, n);
        self.parado = parado;
    }

    /// O TURN é pago por quem mantém o serviço; o site não passa de 1080p60 por ele.
    pub fn por_turn(&mut self, sim: bool) {
        let cabe = |n: &Nivel| n.altura <= 1080 && n.fps <= 60;
        self.rota = if sim {
            self.escada.iter().position(cabe).unwrap_or(0)
        } else {
            0
        };
    }

    pub fn decisao(&self) -> Decisao {
        Decisao {
            nivel: self.pedido.max(self.limite).max(self.rota),
            pausado: self.parado,
        }
    }

    /// Uma vez por segundo. `banda_kbps` é a estimativa, se houver; `perdeu` diz se chegou pedido de
    /// imagem desde a última.
    pub fn amostra(&mut self, agora: Instant, banda_kbps: Option<u32>, perdeu: bool) -> Decisao {
        if self.parado {
            (self.perda, self.folga) = (None, None);
            return self.decisao();
        }
        let acomodando = self
            .trocou
            .is_some_and(|t| agora.duration_since(t) < ACOMODAR);
        let cedo = agora.duration_since(self.inicio) < CARENCIA;
        if perdeu && !acomodando && !cedo {
            let desde = self.perda.map_or(agora, |(d, _)| d);
            self.perda = Some((desde, agora));
        } else if self
            .perda
            .is_some_and(|(_, u)| agora.duration_since(u) >= LIMPO)
        {
            self.perda = None;
        }

        let nivel = self.decisao().nivel;
        let limite_tempo = if self.texto { PERDENDO_TEXTO } else { PERDENDO };
        let perdendo = perdeu
            && self
                .perda
                .is_some_and(|(d, _)| agora.duration_since(d) >= limite_tempo);
        let falta = falta_kbps(self.escada[nivel], self.codec, self.maximo);
        self.curta = match banda_kbps {
            // Subir um pouco depois de cair não é melhora: em rede estreita a estimativa oscila assim sem parar.
            Some(b) if b < falta && self.curta.0 > 0 && b > self.curta.1 => (self.curta.0, b),
            Some(b) if b < falta => (self.curta.0 + 1, b.max(self.curta.1)),
            _ => (0, 0),
        };
        if perdendo || self.curta.0 >= SEM_BANDA {
            self.descer(nivel, banda_kbps, agora);
        } else if self.limite == 0
            || self.perda.is_some()
            || banda_kbps.is_some_and(|b| !cabe(self.escada[self.limite - 1], self.codec, self.maximo, b))
        {
            self.folga = None;
        } else if agora.duration_since(*self.folga.get_or_insert(agora)) >= self.espera {
            self.limite -= 1;
            (self.subiu, self.trocou, self.folga) = (Some(agora), Some(agora), None);
        }
        self.decisao()
    }

    fn descer(&mut self, nivel: usize, banda: Option<u32>, agora: Instant) {
        (self.perda, self.folga, self.curta) = (None, None, (0, 0));
        let novo = match banda {
            Some(b) => (nivel + 1..self.escada.len())
                .find(|i| cabe(self.escada[*i], self.codec, self.maximo, b))
                .unwrap_or(self.escada.len() - 1),
            None => nivel + 1,
        }
        .min(fundo(&self.escada, self.texto));
        if novo <= nivel {
            return;
        }
        // Só a queda que vem depois de uma subida diz que a subida foi cedo demais.
        if let Some(t) = self.subiu.take() {
            self.espera = if agora.duration_since(t) >= SUBIR_MAX {
                SUBIR
            } else {
                (self.espera * 2).min(SUBIR_MAX)
            };
        }
        self.limite = novo;
        self.trocou = Some(agora);
    }
}

/// Até onde a falta de banda pode levar. Texto em 576p não se lê.
pub fn fundo(escada: &[Nivel], texto: bool) -> usize {
    let ultimo = escada.len().saturating_sub(1);
    if texto {
        escada
            .iter()
            .rposition(|n| n.altura >= 720)
            .unwrap_or(ultimo)
    } else {
        ultimo
    }
}

/// O mínimo para o nível valer a pena. Medido na RX 7600: o H.264 dela nem obedece a menos que isto,
/// e o AV1 com 900 kbps em 1080p60 ainda dá 39 dB em vídeo e 47 em texto.
fn piso_kbps(n: Nivel, codec: Codec, maximo: Option<u32>) -> u32 {
    let parte = match codec {
        Codec::H264 => 60,
        Codec::Av1 => 18,
    };
    (n.kbps * parte / 100).min(teto_kbps(n, maximo))
}

/// Com menos banda que isto a pessoa sai do nível. Um pouco abaixo do piso, para não ficar entrando e saindo.
fn falta_kbps(n: Nivel, codec: Codec, maximo: Option<u32>) -> u32 {
    piso_kbps(n, codec, maximo) * 5 / 6
}

/// O quanto usar de uma banda estimada, com folga para som e retransmissão.
fn usar(banda: u32) -> u32 {
    (banda as u64 * 85 / 100) as u32
}

fn cabe(n: Nivel, codec: Codec, maximo: Option<u32>, banda: u32) -> bool {
    usar(banda) >= piso_kbps(n, codec, maximo)
}

/// O máximo deste nível. A escolha da pessoa muda só isto: o quanto o nível precisa não depende dela.
pub fn teto_kbps(n: Nivel, maximo: Option<u32>) -> u32 {
    let m = maximo.unwrap_or(TETO);
    let parte = (m as u64 * n.kbps as u64 / REFERENCIA as u64) as u32;
    m.min((2 * n.kbps).max(parte))
}

/// Bits do nível, seguindo a conexão mais fraca de quem está nele, sem passar do que ela leva.
/// Vazio enquanto não há ninguém medido: não há o que seguir.
///
/// Quem tem banda tão curta que vai sair do nível não conta, senão por alguns segundos a imagem de todos cairia
/// por causa dele. No `ultimo` não há para onde sair.
pub fn alvo_kbps(n: Nivel, codec: Codec, maximo: Option<u32>, ultimo: bool, bandas: &[u32]) -> Option<u32> {
    let teto = teto_kbps(n, maximo);
    let falta = if ultimo { 0 } else { falta_kbps(n, codec, maximo) };
    let fica = bandas.iter().filter(|b| **b >= falta).min();
    let b = fica.or(bandas.iter().max())?;
    Some(usar(*b).clamp(MINIMO.min(teto), teto))
}

/// Os bits de um nível. Cada mudança custa um quadro inteiro a todos dele: só quando compensa.
#[derive(Copy, Clone)]
pub struct Bits {
    pub kbps: u32,
    desde: Instant,
    subiu: bool,
    espera: Duration,
}

impl Bits {
    pub fn novo(agora: Instant) -> Self {
        Self {
            kbps: 0,
            desde: agora,
            subiu: false,
            espera: SUBIR_BITS,
        }
    }

    /// Aproxima do alvo e diz se mudou.
    pub fn seguir(&mut self, alvo: u32, agora: Instant) -> bool {
        let (atual, novo, passou) = (
            self.kbps as u64,
            alvo as u64,
            agora.duration_since(self.desde),
        );
        let desce = novo * 100 <= atual * 85 && passou >= DESCER_BITS;
        // Uma diferença menor também vale, se a rede já provou que está firme.
        let firme = novo * 100 >= atual * 110 && passou >= FIRME.max(self.espera);
        let sobe = firme || novo * 100 >= atual * 130 && passou >= self.espera;
        if atual != 0 && !desce && !sobe {
            return false;
        }
        if desce && self.subiu {
            self.espera = if passou >= FIRME {
                SUBIR_BITS
            } else {
                (self.espera * 2).min(SUBIR_BITS_MAX)
            };
        }
        (self.kbps, self.desde, self.subiu) = (alvo, agora, atual != 0 && sobe);
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::niveis::{escada, por_nome};

    fn n(t: &str) -> Nivel {
        por_nome(t).unwrap()
    }

    /// Uma pessoa simulada, com uma amostra por segundo.
    struct Cena {
        a: Adaptacao,
        t0: Instant,
        s: u64,
    }

    impl Cena {
        fn nova(texto: bool) -> Self {
            Self::com(texto, Codec::H264)
        }

        fn com(texto: bool, codec: Codec) -> Self {
            let t0 = Instant::now();
            Self {
                a: Adaptacao::nova(escada(n("1080p60"), texto), texto, codec, t0),
                t0,
                s: 0,
            }
        }

        fn passa(&mut self, segundos: u64, banda: Option<u32>, perdeu: bool) -> usize {
            (0..segundos).fold(0, |_, _| {
                self.s += 1;
                self.a
                    .amostra(self.t0 + Duration::from_secs(self.s), banda, perdeu)
                    .nivel
            })
        }

        /// Quantos segundos até o nível ser este.
        fn ate(&mut self, nivel: usize, banda: Option<u32>, perdeu: bool) -> u64 {
            (1..=400)
                .find(|_| self.passa(1, banda, perdeu) == nivel)
                .expect("nunca chegou ao nível")
        }
    }

    #[test]
    fn nao_desce_nos_primeiros_8_s() {
        assert_eq!(Cena::nova(false).passa(7, None, true), 0);
    }

    #[test]
    fn desce_com_4_s_de_quadros_perdidos() {
        for (texto, espera) in [(false, 4), (true, 8)] {
            let mut c = Cena::nova(texto);
            c.passa(20, None, false);
            assert_eq!(c.passa(espera, None, true), 0, "cedo demais");
            assert_eq!(c.passa(1, None, true), 1);
        }
    }

    #[test]
    fn pedidos_de_imagem_espacados_tambem_contam() {
        // O navegador não pede imagem todo segundo, mesmo com a rede ruim o tempo todo.
        let mut c = Cena::nova(false);
        c.passa(20, None, false);
        for _ in 0..3 {
            c.passa(1, None, true);
            c.passa(1, None, false);
        }
        assert_eq!(c.passa(1, None, true), 1);
    }

    #[test]
    fn uma_perda_isolada_nao_desce() {
        let mut c = Cena::nova(false);
        for _ in 0..20 {
            assert_eq!(c.passa(1, None, true), 0);
            assert_eq!(c.passa(4, None, false), 0);
        }
    }

    #[test]
    fn desce_em_3_s_com_banda_abaixo_da_metade() {
        // Vale desde o começo: insistir seriam 10 s de imagem travada para quem tem internet ruim.
        let mut c = Cena::nova(false);
        assert_eq!(c.passa(2, Some(2400), false), 0);
        assert_eq!(c.passa(1, Some(2400), false), 1);
        assert_eq!(Cena::nova(false).passa(30, Some(2600), false), 0);
        assert_eq!(
            Cena::nova(false).passa(3, Some(1200), false),
            2,
            "vai direto ao que cabe"
        );
    }

    #[test]
    fn banda_baixa_que_esta_crescendo_nao_desce() {
        let mut c = Cena::nova(false);
        for b in (1000..5000).step_by(150) {
            assert_eq!(c.passa(1, Some(b), false), 0, "{b} kbps");
        }
    }

    #[test]
    fn banda_baixa_em_dente_de_serra_desce() {
        // Medido em uma rede de 1,5 Mbps: a estimativa sobe um pouco, cai de novo e nunca chega ao necessário.
        let mut c = Cena::nova(false);
        let medidas = [1100, 643, 782, 951, 1092, 1179, 1273, 1136];
        assert!(medidas.iter().any(|b| c.passa(1, Some(*b), false) > 0));
    }

    #[test]
    fn um_tropeco_que_se_recupera_nao_desce() {
        let mut c = Cena::nova(false);
        for b in [8000, 1500, 1620, 1750, 1890, 2040, 2200, 2380, 2570] {
            assert_eq!(c.passa(1, Some(b), false), 0, "{b} kbps");
        }
    }

    #[test]
    fn sobe_so_depois_de_15_s_de_folga() {
        let mut c = Cena::nova(false);
        c.passa(20, None, false);
        c.ate(1, None, true);
        assert_eq!(c.passa(14, None, false), 1);
        assert_eq!(c.passa(2, None, false), 0);
    }

    #[test]
    fn nao_tenta_subir_ao_que_a_banda_nao_aguenta() {
        let mut c = Cena::nova(false);
        c.passa(20, None, false);
        assert_eq!(c.passa(3, Some(1400), false), 2);
        assert_eq!(
            c.passa(120, Some(1400), false),
            2,
            "720p precisa de 1500, e 1400 com folga dá 1190"
        );
        assert_eq!(c.passa(17, Some(2000), false), 1);
    }

    #[test]
    fn subida_que_falha_dobra_a_espera_ate_5_min() {
        let mut c = Cena::nova(false);
        c.passa(20, None, false);
        for esperado in [15, 30, 60, 120, 240, 300, 300] {
            c.ate(1, None, true);
            let levou = c.ate(0, None, false);
            assert!(
                (esperado..=esperado + 1).contains(&levou),
                "esperava {esperado} s, levou {levou} s"
            );
        }
    }

    #[test]
    fn subida_que_deu_certo_esquece_as_falhas() {
        let mut c = Cena::nova(false);
        c.passa(20, None, false);
        for _ in 0..3 {
            c.ate(1, None, true);
            c.ate(0, None, false);
        }
        c.passa(301, None, false);
        c.ate(1, None, true);
        assert!(c.ate(0, None, false) <= 16);
    }

    #[test]
    fn texto_nao_passa_de_720p_por_falta_de_banda() {
        let mut c = Cena::nova(true);
        assert_eq!(c.passa(120, Some(100), true), 2, "720p30");
        c.a.pedido(n("576p30"), false);
        assert_eq!(
            c.passa(1, None, false),
            3,
            "miniatura pedida continua valendo"
        );
    }

    #[test]
    fn pedido_maior_vale_na_hora() {
        let mut c = Cena::nova(false);
        c.a.pedido(n("576p30"), false);
        assert_eq!(c.passa(1, None, false), 2);
        c.a.pedido(n("1080p60"), false);
        assert_eq!(c.passa(1, None, false), 0);
    }

    #[test]
    fn por_turn_nao_passa_de_1080p60() {
        let t0 = Instant::now();
        let mut a = Adaptacao::nova(escada(n("1440p60"), false), false, Codec::H264, t0);
        assert_eq!(a.decisao().nivel, 0);
        a.por_turn(true);
        assert_eq!(a.decisao().nivel, 1, "1080p60");
        a.pedido(n("576p30"), false);
        assert_eq!(a.decisao().nivel, 2);
        a.pedido(n("1440p60"), false);
        a.por_turn(false);
        assert_eq!(a.decisao().nivel, 0);
    }

    #[test]
    fn por_turn_nao_passa_de_60_quadros() {
        for texto in [false, true] {
            let e = escada(n("1080p120"), texto);
            let mut a = Adaptacao::nova(e.clone(), texto, Codec::H264, Instant::now());
            a.por_turn(true);
            let foi = e[a.decisao().nivel];
            assert!(foi.fps <= 60 && foi.altura <= 1080, "{foi:?}");
        }
    }

    #[test]
    fn texto_perde_quadros_antes_de_perder_nitidez() {
        let mut c = Cena::nova(true);
        c.passa(20, None, false);
        assert_eq!(c.passa(3, Some(2400), false), 1, "1080p30");
        assert_eq!(c.passa(3, Some(1300), false), 2, "720p30");
    }

    #[test]
    fn av1_fica_em_1080p_com_pouca_banda() {
        for texto in [false, true] {
            assert_eq!(Cena::com(texto, Codec::Av1).passa(60, Some(1100), false), 0);
        }
        assert_ne!(Cena::com(false, Codec::Av1).passa(3, Some(700), false), 0);
    }

    #[test]
    fn parado_pausa_e_nao_conta_como_folga() {
        let mut c = Cena::nova(false);
        c.passa(20, None, false);
        c.ate(1, None, true);
        c.a.pedido(n("1080p60"), true);
        assert_eq!(
            c.a.amostra(c.t0 + Duration::from_secs(c.s + 1), None, false),
            Decisao {
                nivel: 1,
                pausado: true
            }
        );
        assert_eq!(
            c.passa(60, None, false),
            1,
            "sem enviar nada não dá para saber se melhorou"
        );
        c.a.pedido(n("1080p60"), false);
        assert_eq!(c.passa(14, None, false), 1);
        assert_eq!(c.passa(2, None, false), 0);
    }

    #[test]
    fn teto_segue_a_conta_do_site() {
        let teto = |m| ["1080p60", "720p60", "576p30"].map(|t| teto_kbps(n(t), m));
        assert_eq!(teto(None), [6000, 5000, 2000]);
        assert_eq!(teto(Some(3000)), [3000, 3000, 2000]);
        assert_eq!(teto(Some(8000)), [8000, 5000, 2000]);
        assert_eq!(teto(Some(16000)), [10000, 5000, 2000]);
        assert_eq!(teto_kbps(n("1440p60"), Some(16000)), 16000);
    }

    /// Quem escolhia 16 Mbps caía para 720p com a mesma internet que dava 1080p no automático.
    #[test]
    fn um_maximo_mais_alto_nunca_piora_a_imagem() {
        for banda in (400..12_000).step_by(100) {
            let roda = |m| {
                let t = Instant::now();
                let mut a = Adaptacao::nova(escada(n("1080p60"), false), false, Codec::H264, t).com_maximo(m);
                let d = (1..=30).fold(a.decisao(), |_, s| a.amostra(t + Duration::from_secs(s), Some(banda), false));
                let nivel = d.nivel;
                (nivel, alvo_kbps(a.escada[nivel], Codec::H264, m, nivel == 2, &[banda]).unwrap())
            };
            let (auto, seis) = (roda(None), roda(Some(6000)));
            assert_eq!(auto, seis, "{banda}");
            for m in [8000, 16000] {
                let alto = roda(Some(m));
                assert!(alto.0 <= auto.0 && alto.1 >= auto.1, "{banda}: {alto:?} com {m}, {auto:?} no automático");
            }
        }
    }

    #[test]
    fn o_alvo_nunca_passa_do_que_a_rede_leva() {
        for m in [None, Some(3000), Some(6000), Some(8000), Some(16000)] {
            for b in [2499, 2500, 2999, 3000, 3530, 6000, 20000] {
                let a = alvo_kbps(n("1080p60"), Codec::H264, m, false, &[b]).unwrap();
                assert!(a <= usar(b), "{a} com {b} kbps e máximo {m:?}");
            }
        }
    }

    #[test]
    fn alvo_segue_o_mais_fraco_que_fica() {
        let h264 = |t, b: &[_]| alvo_kbps(n(t), Codec::H264, None, false, b);
        assert_eq!(h264("1080p60", &[]), None, "sem medida, nada muda");
        assert_eq!(h264("1080p60", &[9000]), Some(6000));
        assert_eq!(h264("1080p60", &[9000, 4000]), Some(3400));
        assert_eq!(h264("1080p60", &[9000, 4000, 1000]), Some(3400), "quem está saindo não derruba os outros");
        assert_eq!(h264("1080p60", &[1000]), Some(850), "sozinho, segue a rede dele até sair");
    }

    /// Bits já em `kbps`, e uma função que tenta outro alvo tantos segundos depois da última mudança.
    fn bits(kbps: u32) -> (Bits, Instant) {
        let t = Instant::now();
        let mut b = Bits::novo(t);
        assert!(b.seguir(kbps, t), "o primeiro valor vale na hora");
        (b, t)
    }

    #[test]
    fn bits_mudam_so_quando_compensa() {
        let s = Duration::from_secs;
        let muda = |de, para, depois| {
            let (mut b, t) = bits(de);
            b.seguir(para, t + s(depois))
        };
        assert!(muda(2000, 1600, 2));
        assert!(!muda(2000, 1600, 1), "acabou de mudar");
        assert!(!muda(2000, 1800, 60), "pouca diferença");
        assert!(muda(1000, 1300, 10));
        assert!(!muda(1000, 1300, 9), "subir pode esperar");
        assert!(!muda(5000, 6000, 59), "pouca diferença");
        assert!(muda(5000, 6000, 60), "em rede firme, chega ao máximo");
        assert!(!muda(5000, 5400, 600), "não vale um quadro inteiro");
    }

    #[test]
    fn aumento_de_bits_que_falha_dobra_a_espera() {
        let s = Duration::from_secs;
        let (mut b, mut t) = bits(1000);
        for espera in [10, 20, 40, 80, 120, 120] {
            assert!(!b.seguir(3000, t + s(espera - 1)), "{espera}");
            t += s(espera);
            assert!(b.seguir(3000, t), "{espera}");
            t += s(3);
            assert!(b.seguir(1000, t));
        }
        // Um aumento que durou apaga as falhas.
        t += s(120);
        assert!(b.seguir(3000, t));
        t += s(61);
        assert!(b.seguir(1000, t));
        assert!(b.seguir(3000, t + s(10)));
    }

    #[test]
    fn ultimo_nivel_acompanha_a_rede() {
        // Dali não se desce mais: mandar além do que a rede leva só congela a imagem.
        let alvo = |b| alvo_kbps(n("576p30"), Codec::H264, None, true, &[b]).unwrap();
        assert_eq!(alvo(1000), 850);
        assert_eq!(alvo(500), 425);
        assert_eq!(alvo(100), 300);
    }
}
