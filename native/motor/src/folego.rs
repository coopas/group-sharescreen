//! Percebe a imagem que parou de andar e diz como fazê-la voltar. Sem relógio nem rede próprios.
//!
//! O GStreamer pede uma imagem inteira uma vez só depois de uma perda. O pedido vai pela mesma rede que acabou de
//! falhar: se ele também se perde, a tela fica congelada até a pessoa fechar e abrir de novo.

use std::time::{Duration, Instant};

/// Chegam dados e nenhum quadro sai: tempo até pedir uma imagem inteira.
const PRESA: Duration = Duration::from_millis(700);
const INSISTIR: Duration = Duration::from_secs(1);
/// Pedir não resolveu: a conexão é refeita.
const SEM_JEITO: Duration = Duration::from_secs(8);
/// Não chega nada. Tela parada de alguns programas também é assim, por isso a pressa é menor.
const QUIETA: Duration = Duration::from_secs(3);
const REPETIR: Duration = Duration::from_secs(10);
const SUMIU: Duration = Duration::from_secs(12);
/// Imagem andando por este tempo apaga o que deu errado antes.
const FIRME: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acao {
    Nada,
    PedirImagem,
    /// Dizer de novo a quem transmite que estamos vendo.
    Redizer,
    Refazer,
}

pub struct Folego {
    pacotes: u64,
    quadros: u64,
    ouviu: Instant,
    /// O primeiro dado que chegou depois do último quadro.
    presa: Option<Instant>,
    andou: Instant,
    firme: Instant,
    pediu: Option<Instant>,
    sumicos: u32,
}

impl Folego {
    pub fn novo(agora: Instant) -> Self {
        Self { pacotes: 0, quadros: 0, ouviu: agora, presa: None, andou: agora, firme: agora, pediu: None, sumicos: 0 }
    }

    /// Conexão nova, com as contagens do zero. O que já deu errado continua contando.
    pub fn recomecar(&mut self, agora: Instant) {
        *self = Self { sumicos: self.sumicos, ..Self::novo(agora) };
    }

    /// Ainda chega alguma coisa.
    pub fn ouvindo(&self, agora: Instant) -> bool {
        agora.duration_since(self.ouviu) < QUIETA
    }

    /// `quer` é falso quando a falta de imagem é esperada: fora da vista, ou pausa de anúncio de quem transmite.
    pub fn olhar(&mut self, agora: Instant, pacotes: u64, quadros: u64, quer: bool) -> Acao {
        let ouve = std::mem::replace(&mut self.pacotes, pacotes) != pacotes;
        let anda = std::mem::replace(&mut self.quadros, quadros) != quadros;
        if !quer {
            self.recomecar(agora);
            (self.pacotes, self.quadros) = (pacotes, quadros);
            return Acao::Nada;
        }
        let ha = |t: Instant| agora.duration_since(t);
        if ouve {
            self.ouviu = agora;
        }
        if anda {
            if ha(self.andou) > QUIETA {
                self.firme = agora;
            }
            if ha(self.firme) > FIRME {
                self.sumicos = 0;
            }
            (self.andou, self.presa, self.pediu) = (agora, None, None);
            return Acao::Nada;
        }
        if ouve {
            self.presa.get_or_insert(agora);
        }
        let de_novo = |espera| self.pediu.is_none_or(|p| ha(p) >= espera);
        // Um resto de dados que chegou e parou é silêncio, não imagem presa.
        if let Some(p) = self.presa.filter(|_| ha(self.ouviu) < QUIETA) {
            if ha(p) >= SEM_JEITO {
                return Acao::Refazer;
            }
            if ha(p) >= PRESA && de_novo(INSISTIR) {
                self.pediu = Some(agora);
                return Acao::PedirImagem;
            }
            return Acao::Nada;
        }
        if ha(self.ouviu) >= SUMIU * (1 << self.sumicos.min(5)) {
            self.sumicos += 1;
            return Acao::Refazer;
        }
        if ha(self.ouviu) >= QUIETA && de_novo(REPETIR) {
            self.pediu = Some(agora);
            return Acao::Redizer;
        }
        Acao::Nada
    }
}

/// Quanto se espera por um pedaço da imagem que se perdeu, em ms. O reenvio leva pelo menos uma ida e volta: esperar
/// menos que isso joga fora o que já estava chegando e congela a imagem a cada perda. Medido com 0,5% de perda e 40 ms
/// de ida e volta: com 60 ms de espera, 10 s parados em cada 40; com 180, nenhum.
const ESPERAS: [u32; 4] = [100, 180, 260, 400];
/// Faltas que contam juntas, e a pausa entre um aumento e outro.
const JUNTAS: Duration = Duration::from_secs(30);
const ACOMODAR: Duration = Duration::from_secs(5);

/// A espera cresce conforme a distância e a rede de quem transmite. Vale para a chamada toda.
#[derive(Default)]
pub struct Espera {
    degrau: usize,
    vistas: u64,
    primeira: Option<Instant>,
    mudou: Option<Instant>,
}

impl Espera {
    pub fn ms(&self) -> u32 {
        ESPERAS[self.degrau]
    }

    pub fn recomecar(&mut self) {
        (self.vistas, self.primeira, self.mudou) = (0, None, None);
    }

    /// `faltas` é o total desde que a conexão abriu. Devolve a espera nova quando ela muda.
    pub fn olhar(&mut self, agora: Instant, faltas: u64) -> Option<u32> {
        let novas = faltas.saturating_sub(std::mem::replace(&mut self.vistas, faltas));
        if novas == 0 || self.mudou.is_some_and(|m| agora.duration_since(m) < ACOMODAR) {
            return None;
        }
        // Uma falta sozinha acontece em qualquer rede.
        let repetiu = self.primeira.is_some_and(|p| agora.duration_since(p) < JUNTAS);
        if !repetiu && novas == 1 {
            self.primeira = Some(agora);
            return None;
        }
        if self.degrau + 1 == ESPERAS.len() {
            return None;
        }
        self.degrau += 1;
        (self.mudou, self.primeira) = (Some(agora), None);
        Some(self.ms())
    }
}

#[cfg(test)]
mod testes {
    use super::{Acao::*, *};

    #[test]
    fn espera_cresce_so_com_faltas_repetidas() {
        let (t, mut e) = (Instant::now(), Espera::default());
        let em = |s| t + Duration::from_secs(s);
        assert_eq!(e.ms(), 100);
        assert_eq!(e.olhar(em(0), 1), None, "uma só");
        assert_eq!(e.olhar(em(40), 2), None, "outra, muito depois");
        assert_eq!(e.olhar(em(50), 3), Some(180));
        assert_eq!(e.olhar(em(54), 9), None, "ainda acomodando");
        assert_eq!(e.olhar(em(60), 11), Some(260));
        e.recomecar();
        assert_eq!((e.olhar(em(70), 0), e.ms()), (None, 260), "conexão nova já começa certa");
        assert_eq!(e.olhar(em(80), 5), Some(400));
        assert_eq!(e.olhar(em(90), 50), None, "tem um máximo");
    }

    struct Cena {
        f: Folego,
        t: Instant,
        pacotes: u64,
        quadros: u64,
    }

    impl Cena {
        fn nova() -> Self {
            let t = Instant::now();
            Self { f: Folego::novo(t), t, pacotes: 0, quadros: 0 }
        }

        /// Anda em passos de 100 ms e devolve quando cada coisa foi pedida, em ms.
        fn passa(&mut self, ms: u64, pacotes: u64, quadros: u64, quer: bool) -> Vec<(u64, Acao)> {
            let mut fez = vec![];
            for i in 1..=ms / 100 {
                self.t += Duration::from_millis(100);
                self.pacotes += pacotes;
                self.quadros += quadros;
                match self.f.olhar(self.t, self.pacotes, self.quadros, quer) {
                    Nada => {}
                    a => fez.push((i * 100, a)),
                }
            }
            fez
        }
    }

    #[test]
    fn imagem_andando_nao_pede_nada() {
        assert_eq!(Cena::nova().passa(60_000, 40, 6, true), []);
    }

    #[test]
    fn imagem_presa_insiste_e_depois_refaz() {
        let mut c = Cena::nova();
        c.passa(5_000, 40, 6, true);
        let fez = c.passa(8_100, 40, 0, true);
        assert_eq!(fez[..2], [(800, PedirImagem), (1_800, PedirImagem)]);
        assert_eq!(fez.last(), Some(&(8_100, Refazer)));
    }

    #[test]
    fn tela_parada_a_um_quadro_por_segundo_nao_e_travamento() {
        let mut c = Cena::nova();
        for _ in 0..60 {
            // O dado chega em um passo e o quadro sai no seguinte.
            assert_eq!(c.passa(100, 3, 0, true), []);
            assert_eq!(c.passa(100, 0, 1, true), []);
            assert_eq!(c.passa(800, 0, 0, true), []);
        }
    }

    #[test]
    fn silencio_lembra_quem_transmite_e_refaz_cada_vez_mais_devagar() {
        let mut c = Cena::nova();
        c.passa(5_000, 40, 6, true);
        assert_eq!(c.passa(12_000, 0, 0, true), [(3_000, Redizer), (12_000, Refazer)]);
        c.f.recomecar(c.t);
        c.passa(200, 40, 6, true);
        let fez = c.passa(24_000, 0, 0, true);
        assert_eq!(fez.last(), Some(&(24_000, Refazer)), "a segunda vez espera o dobro");
        c.f.recomecar(c.t);
        c.passa(30_000, 40, 6, true);
        assert_eq!(c.passa(12_000, 0, 0, true).last(), Some(&(12_000, Refazer)), "imagem firme perdoa");
    }

    #[test]
    fn fora_da_vista_ou_em_anuncio_nao_cobra() {
        let mut c = Cena::nova();
        c.passa(5_000, 40, 6, true);
        assert_eq!(c.passa(600_000, 0, 0, false), []);
        assert_eq!(c.passa(2_900, 0, 0, true), [], "ao voltar, a conta começa do zero");
    }
}
