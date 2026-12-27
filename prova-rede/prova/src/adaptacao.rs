//! Decide o que cada pessoa recebe conforme a internet dela. Sem relógio nem rede próprios.

use crate::niveis::{Nivel, cobre, por_nome};
use std::time::{Duration, Instant};

const CARENCIA: Duration = Duration::from_secs(8);
const PERDENDO: Duration = Duration::from_secs(4);
const PERDENDO_TEXTO: Duration = Duration::from_secs(8);
/// Medições seguidas abaixo da metade do necessário, sem sinal de melhora.
const SEM_BANDA: u32 = 3;
/// Sem pedido de imagem por este tempo, a perda acabou.
const LIMPO: Duration = Duration::from_secs(3);
/// Toda troca de nível faz o navegador pedir uma imagem; isso não é perda.
const ACOMODAR: Duration = Duration::from_secs(2);
const SUBIR: Duration = Duration::from_secs(15);
const SUBIR_MAX: Duration = Duration::from_secs(300);
/// O máximo que o site manda por uma conexão que passa por TURN.
pub const TURN_KBPS: u32 = 4000;
/// O maior valor que o site usa por conexão.
const TETO: u32 = 6000;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Decisao {
    pub nivel: usize,
    pub pausado: bool,
}

pub struct Adaptacao {
    escada: Vec<Nivel>,
    texto: bool,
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
    /// Quantas medições ruins seguidas, e a última delas.
    curta: (u32, u32),
    espera: Duration,
    subiu: Option<Instant>,
    trocou: Option<Instant>,
}

impl Adaptacao {
    pub fn nova(escada: Vec<Nivel>, texto: bool, agora: Instant) -> Self {
        Self {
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
        let teto = por_nome("1080p60").expect("nível da tabela");
        self.rota = if sim { cobre(&self.escada, teto) } else { 0 };
    }

    pub fn decisao(&self) -> Decisao {
        Decisao { nivel: self.pedido.max(self.limite).max(self.rota), pausado: self.parado }
    }

    /// Uma vez por segundo. `banda_kbps` é a estimativa, se houver; `perdeu` diz se chegou pedido de
    /// imagem desde a última.
    pub fn amostra(&mut self, agora: Instant, banda_kbps: Option<u32>, perdeu: bool) -> Decisao {
        if self.parado {
            (self.perda, self.folga) = (None, None);
            return self.decisao();
        }
        let acomodando = self.trocou.is_some_and(|t| agora.duration_since(t) < ACOMODAR);
        let cedo = agora.duration_since(self.inicio) < CARENCIA;
        if perdeu && !acomodando && !cedo {
            let desde = self.perda.map_or(agora, |(d, _)| d);
            self.perda = Some((desde, agora));
        } else if self.perda.is_some_and(|(_, u)| agora.duration_since(u) >= LIMPO) {
            self.perda = None;
        }

        let nivel = self.decisao().nivel;
        let limite_tempo = if self.texto { PERDENDO_TEXTO } else { PERDENDO };
        let perdendo = perdeu && self.perda.is_some_and(|(d, _)| agora.duration_since(d) >= limite_tempo);
        self.curta = match banda_kbps {
            Some(b) if b < self.escada[nivel].kbps / 2 && (self.curta.0 == 0 || b <= self.curta.1) => (self.curta.0 + 1, b),
            Some(b) if b < self.escada[nivel].kbps / 2 => (1, b),
            _ => (0, 0),
        };
        if perdendo || self.curta.0 >= SEM_BANDA {
            self.descer(nivel, banda_kbps, agora);
        } else if self.limite == 0
            || self.perda.is_some()
            || banda_kbps.is_some_and(|b| !cabe(self.escada[self.limite - 1], b))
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
            Some(b) => (nivel + 1..self.escada.len()).find(|i| cabe(self.escada[*i], b)).unwrap_or(self.escada.len() - 1),
            None => nivel + 1,
        }
        .min(self.fundo());
        if novo <= nivel {
            return;
        }
        // Só a queda que vem depois de uma subida diz que a subida foi cedo demais.
        if let Some(t) = self.subiu.take() {
            self.espera = if agora.duration_since(t) >= SUBIR_MAX { SUBIR } else { (self.espera * 2).min(SUBIR_MAX) };
        }
        self.limite = novo;
        self.trocou = Some(agora);
    }

    /// Até onde a falta de banda pode levar. Texto em 576p não se lê.
    fn fundo(&self) -> usize {
        let ultimo = self.escada.len() - 1;
        if self.texto { self.escada.iter().rposition(|n| n.altura >= 720).unwrap_or(ultimo) } else { ultimo }
    }
}

fn piso_kbps(n: Nivel) -> u32 {
    (n.kbps * 6 / 10).min(teto_kbps(n))
}

/// O quanto usar de uma banda estimada, com folga para som e retransmissão.
fn usar(banda: u32) -> u32 {
    (banda as u64 * 85 / 100) as u32
}

fn cabe(n: Nivel, banda: u32) -> bool {
    usar(banda) >= piso_kbps(n)
}

/// O maior valor que o site usa neste nível.
pub fn teto_kbps(n: Nivel) -> u32 {
    (2 * n.kbps).max(n.kbps * 6 / 9).min(TETO)
}

/// Bits do nível, seguindo a conexão mais fraca de quem está nele.
pub fn alvo_kbps(n: Nivel, bandas: &[Option<u32>]) -> u32 {
    let teto = teto_kbps(n);
    bandas.iter().flatten().map(|b| usar(*b)).min().map_or(teto, |a| a.clamp(piso_kbps(n), teto))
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
            let t0 = Instant::now();
            Self { a: Adaptacao::nova(escada(n("1080p60"), texto), texto, t0), t0, s: 0 }
        }

        fn passa(&mut self, segundos: u64, banda: Option<u32>, perdeu: bool) -> usize {
            (0..segundos).fold(0, |_, _| {
                self.s += 1;
                self.a.amostra(self.t0 + Duration::from_secs(self.s), banda, perdeu).nivel
            })
        }

        /// Quantos segundos até o nível ser este.
        fn ate(&mut self, nivel: usize, banda: Option<u32>, perdeu: bool) -> u64 {
            (1..=400).find(|_| self.passa(1, banda, perdeu) == nivel).expect("nunca chegou ao nível")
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
        assert_eq!(Cena::nova(false).passa(3, Some(1200), false), 2, "vai direto ao que cabe");
    }

    #[test]
    fn banda_baixa_que_esta_crescendo_nao_desce() {
        let mut c = Cena::nova(false);
        for b in (1000..5000).step_by(150) {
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
        assert_eq!(c.passa(120, Some(1400), false), 2, "720p precisa de 1500, e 1400 com folga dá 1190");
        assert_eq!(c.passa(17, Some(2000), false), 1);
    }

    #[test]
    fn subida_que_falha_dobra_a_espera_ate_5_min() {
        let mut c = Cena::nova(false);
        c.passa(20, None, false);
        for esperado in [15, 30, 60, 120, 240, 300, 300] {
            c.ate(1, None, true);
            let levou = c.ate(0, None, false);
            assert!((esperado..=esperado + 1).contains(&levou), "esperava {esperado} s, levou {levou} s");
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
        assert_eq!(c.passa(120, Some(100), true), 1);
        c.a.pedido(n("576p30"), false);
        assert_eq!(c.passa(1, None, false), 2, "miniatura pedida continua valendo");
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
        let mut a = Adaptacao::nova(escada(n("1440p60"), false), false, t0);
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
    fn parado_pausa_e_nao_conta_como_folga() {
        let mut c = Cena::nova(false);
        c.passa(20, None, false);
        c.ate(1, None, true);
        c.a.pedido(n("1080p60"), true);
        assert_eq!(c.a.amostra(c.t0 + Duration::from_secs(c.s + 1), None, false), Decisao { nivel: 1, pausado: true });
        assert_eq!(c.passa(60, None, false), 1, "sem enviar nada não dá para saber se melhorou");
        c.a.pedido(n("1080p60"), false);
        assert_eq!(c.passa(14, None, false), 1);
        assert_eq!(c.passa(2, None, false), 0);
    }

    #[test]
    fn teto_igual_ao_do_site() {
        assert_eq!(["1080p60", "720p60", "576p30"].map(|t| teto_kbps(n(t))), [6000, 5000, 2000]);
    }

    #[test]
    fn alvo_segue_o_mais_fraco() {
        let hd = n("1080p60");
        assert_eq!(alvo_kbps(hd, &[None]), 6000);
        assert_eq!(alvo_kbps(hd, &[None, Some(4000)]), 3400);
        assert_eq!(alvo_kbps(hd, &[None, Some(4000), Some(2000)]), 3000, "piso");
        assert_eq!(alvo_kbps(n("2160p60"), &[Some(2000)]), 6000, "o piso nunca passa do teto");
    }
}
