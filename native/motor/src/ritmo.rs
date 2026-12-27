//! Limita quadros por segundo. O `videorate` do GStreamer guarda dívida: depois de um tempo parado,
//! ou para quem entra tarde, ele deixa passar tudo até compensar.

pub struct Ritmo {
    intervalo: u64,
    proximo: u64,
}

impl Ritmo {
    pub fn novo(fps: u32) -> Self {
        Self {
            intervalo: 1_000_000_000 / fps as u64,
            proximo: 0,
        }
    }

    /// Diz se o quadro com este horário, em nanossegundos, segue adiante.
    pub fn passa(&mut self, hora: u64) -> bool {
        // Um terço de folga: a captura treme, mas o dobro do ritmo ainda precisa ser cortado.
        if hora + self.intervalo / 3 < self.proximo {
            return false;
        }
        let seguinte = self.proximo + self.intervalo;
        self.proximo = if hora < seguinte {
            seguinte
        } else {
            hora + self.intervalo
        };
        true
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    const S: u64 = 1_000_000_000;

    /// Quantos passam de uma fonte a `de` quadros/s durante `segundos`, a partir de `inicio`.
    fn conta(r: &mut Ritmo, de: u64, inicio: u64, segundos: u64, tremor: u64) -> u64 {
        (0..de * segundos)
            .filter(|i| {
                let t = inicio + i * S / de;
                r.passa(if i % 2 == 0 {
                    t + tremor
                } else {
                    t.saturating_sub(tremor)
                })
            })
            .count() as u64
    }

    #[test]
    fn corta_para_o_ritmo_pedido() {
        assert_eq!(conta(&mut Ritmo::novo(30), 60, 0, 10, 0), 300);
        assert_eq!(conta(&mut Ritmo::novo(60), 60, 0, 10, 0), 600);
        assert_eq!(
            conta(&mut Ritmo::novo(60), 30, 0, 10, 0),
            300,
            "não inventa quadro"
        );
        let n = conta(&mut Ritmo::novo(60), 144, 0, 10, 0);
        assert!((590..=601).contains(&n), "{n}");
    }

    #[test]
    fn tremor_da_captura_nao_perde_quadro() {
        assert_eq!(conta(&mut Ritmo::novo(60), 60, 0, 10, 2_000_000), 600);
    }

    #[test]
    fn quem_entra_tarde_ou_volta_de_pausa_nao_acumula() {
        let mut r = Ritmo::novo(30);
        assert_eq!(
            conta(&mut r, 60, 3600 * S, 10, 0),
            300,
            "entrou depois de uma hora"
        );
        assert_eq!(
            conta(&mut r, 60, 7200 * S, 10, 0),
            300,
            "tela ficou parada uma hora"
        );
    }
}
