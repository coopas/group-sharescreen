//! Espaça os pacotes de uma pessoa. Um quadro inteiro tem uns 100 KB: de uma vez, estoura a fila de uma
//! internet fraca, perde pacotes e faz o navegador pedir outro quadro inteiro.

use std::time::{Duration, Instant};

/// Quanto a mais que a estimativa, em centésimos. Em internet fraca, só o bastante para recuperar o atraso de um
/// quadro inteiro. Nas outras, o mesmo que os navegadores: a estimativa cai enquanto se envia pouco, e no ritmo dela
/// uma mudança brusca de imagem viraria uma parada.
fn folga(kbps: u32) -> u64 {
    if kbps < 2_500 { 115 } else { 250 }
}

/// Esperas menores que isto se acumulam até valer a pena acordar.
const PASSO: Duration = Duration::from_millis(1);

#[derive(Default)]
pub struct Espaco {
    /// Quando o próximo pacote pode sair.
    livre: Option<Instant>,
}

impl Espaco {
    /// Quanto esperar antes de mandar `bytes`, com a conexão aguentando `kbps`.
    pub fn espera(&mut self, agora: Instant, bytes: usize, kbps: u32) -> Duration {
        let sai = self.livre.map_or(agora, |l| l.max(agora));
        // Bits por kbps dão milissegundos; a folga vem em centésimos.
        self.livre = Some(
            sai + Duration::from_micros(
                bytes as u64 * 8 * 1000 * 100 / (kbps.max(1) as u64 * folga(kbps)),
            ),
        );
        let falta = sai - agora;
        if falta < PASSO { Duration::ZERO } else { falta }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Manda tudo o que pode, esperando quando mandado, e diz em quanto tempo o último saiu.
    fn mandar(e: &mut Espaco, t: &mut Instant, bytes: usize, kbps: u32) -> Duration {
        let zero = *t;
        for _ in 0..bytes / 1250 {
            *t += e.espera(*t, 1250, kbps);
        }
        *t - zero
    }

    #[test]
    fn quadro_inteiro_sai_no_ritmo_da_rede() {
        let (mut e, mut t) = (Espaco::default(), Instant::now());
        // 100 KB a 1000 kbps, com 15% de folga: 696 ms.
        let levou = mandar(&mut e, &mut t, 100_000, 1000).as_millis();
        assert!((680..=700).contains(&levou), "{levou} ms");
    }

    /// A tela mudou de repente logo depois de um tempo parada: seis quadros grandes seguidos, com a estimativa
    /// ainda baixa. A 1,15 vez a imagem parava quase um segundo.
    #[test]
    fn mudanca_brusca_nao_congela_em_internet_boa() {
        let (mut e, mut t) = (Espaco::default(), Instant::now());
        for _ in 0..6 {
            let levou = mandar(&mut e, &mut t, 82_500, 3_200).as_millis();
            assert!(levou < 100, "{levou} ms em um quadro");
        }
    }

    #[test]
    fn quadro_comum_nao_espera() {
        let (mut e, mut t) = (Espaco::default(), Instant::now());
        for _ in 0..60 {
            t += Duration::from_millis(16);
            assert!(mandar(&mut e, &mut t, 2_500, 2000) < Duration::from_millis(16));
        }
    }

    #[test]
    fn silencio_nao_vira_direito_a_rajada() {
        let (mut e, mut t) = (Espaco::default(), Instant::now());
        mandar(&mut e, &mut t, 10_000, 1000);
        t += Duration::from_secs(5);
        assert!(mandar(&mut e, &mut t, 100_000, 1000) > Duration::from_millis(500));
    }
}
