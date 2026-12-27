//! Sons curtos da interface, feitos na hora: nada para baixar e nada tocando no resto do tempo.

use std::{sync::OnceLock, time::Duration};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Som {
    Toque,
    Liga,
    Desliga,
    Entrou,
    Saiu,
    Mensagem,
}

const TAXA: f32 = 48_000.;

/// Notas em Hz e quando cada uma começa, em segundos.
fn notas(s: Som) -> &'static [(f32, f32)] {
    match s {
        Som::Toque => &[(660., 0.)],
        Som::Liga => &[(523., 0.), (784., 0.06)],
        Som::Desliga => &[(784., 0.), (523., 0.06)],
        Som::Entrou => &[(523., 0.), (659., 0.07), (784., 0.14)],
        Som::Saiu => &[(659., 0.), (494., 0.08)],
        Som::Mensagem => &[(880., 0.), (1175., 0.05)],
    }
}

fn desenhar(s: Som) -> Vec<u8> {
    let (dura, volume) = if s == Som::Toque { (0.05, 0.05) } else { (0.16, 0.08) };
    let n = notas(s);
    let total = ((n[n.len() - 1].1 + dura) * TAXA) as usize;
    let mut som = vec![0f32; total];
    for (f, inicio) in n {
        let i0 = (inicio * TAXA) as usize;
        for (i, a) in som[i0..].iter_mut().take((dura * TAXA) as usize).enumerate() {
            let t = i as f32 / TAXA;
            // Sobe em 3 ms e some: começo ou fim seco estala.
            let forca = (t / 0.003).min(1.) * (1. - t / dura).powi(3);
            *a += (std::f32::consts::TAU * f * t).sin() * forca * volume;
        }
    }
    som.iter().flat_map(|a| ((a.clamp(-1., 1.) * 32767.) as i16).to_le_bytes()).collect()
}

/// Toca sem segurar quem chamou. Um som por vez: cliques seguidos não empilham.
pub fn tocar(s: Som) {
    static FILA: OnceLock<flume::Sender<Som>> = OnceLock::new();
    if std::env::var_os("GOLIVE_MUDO").is_some() {
        return;
    }
    let fila = FILA.get_or_init(|| {
        let (manda, recebe) = flume::bounded(1);
        std::thread::spawn(move || {
            for s in recebe {
                let som = desenhar(s);
                let dura = Duration::from_secs_f32(som.len() as f32 / 2. / TAXA + 0.12);
                if motor::saida::tocar_uma_vez(som, dura).is_err() {
                    return;
                }
            }
        });
        manda
    });
    let _ = fila.try_send(s);
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn baixinho_e_sem_estalo() {
        for s in [Som::Toque, Som::Liga, Som::Desliga, Som::Entrou, Som::Saiu, Som::Mensagem] {
            let v: Vec<i16> = desenhar(s).as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
            let pico = v.iter().map(|x| x.unsigned_abs()).max().unwrap();
            assert!((800..7000).contains(&pico), "{s:?}: {pico}");
            assert!(v[0].unsigned_abs() < 200 && v[v.len() - 1].unsigned_abs() < 200, "{s:?}");
            assert!(v.len() < 20_000, "{s:?}: curto");
        }
    }
}
