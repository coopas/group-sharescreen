//! Quanto este processo gasta.

use std::{
    collections::HashMap,
    fs::read_to_string,
    thread::sleep,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy)]
pub struct Medida {
    /// 100 = um núcleo inteiro.
    pub cpu_pct: f64,
    pub pss_mb: u64,
    /// O motor da placa de vídeo que este processo mais ocupou.
    pub gpu_pct: f64,
}

pub fn medir(segundos: u64) -> Medida {
    let (t, cpu, gpu) = (Instant::now(), cpu_segundos(), gpu_segundos());
    sleep(Duration::from_secs(segundos));
    let passou = t.elapsed().as_secs_f64();
    let mais = gpu_segundos()
        .into_iter()
        .map(|(m, v)| v - gpu.get(&m).unwrap_or(&0.0))
        .fold(0.0, f64::max);
    Medida {
        cpu_pct: (cpu_segundos() - cpu) / passou * 100.0,
        pss_mb: pss_mb(),
        gpu_pct: mais / passou * 100.0,
    }
}

fn cpu_segundos() -> f64 {
    let s = read_to_string("/proc/self/stat").unwrap_or_default();
    // O nome do programa pode ter espaço: conta depois do último parêntese.
    let campos: Vec<_> = s
        .rsplit(')')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    campos
        .iter()
        .skip(11)
        .take(2)
        .filter_map(|v| v.parse::<f64>().ok())
        .sum::<f64>()
        / 100.0
}

fn pss_mb() -> u64 {
    let s = read_to_string("/proc/self/smaps_rollup").unwrap_or_default();
    s.lines()
        .find_map(|l| {
            l.strip_prefix("Pss:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0)
        / 1024
}

/// Segundos de uso por motor. O mesmo cliente aparece em vários arquivos abertos: conta uma vez.
fn gpu_segundos() -> HashMap<String, f64> {
    let mut clientes = HashMap::new();
    for f in std::fs::read_dir("/proc/self/fdinfo")
        .into_iter()
        .flatten()
        .flatten()
    {
        let s = read_to_string(f.path()).unwrap_or_default();
        if let Some(id) = s.lines().find_map(|l| l.strip_prefix("drm-client-id:")) {
            clientes.insert(id.trim().to_owned(), s);
        }
    }
    let mut motores = HashMap::new();
    for l in clientes.values().flat_map(|s| s.lines()) {
        if let Some((motor, v)) = l
            .strip_prefix("drm-engine-")
            .and_then(|l| l.split_once(':'))
        {
            let ns: f64 = v.trim().trim_end_matches(" ns").parse().unwrap_or(0.0);
            *motores.entry(motor.to_owned()).or_default() += ns / 1e9;
        }
    }
    motores
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mede_um_nucleo_cheio() {
        let _so_eu = crate::VEZ.lock().unwrap_or_else(|e| e.into_inner());
        let fim = Instant::now() + Duration::from_millis(1300);
        let t = std::thread::spawn(move || while Instant::now() < fim {});
        let m = medir(1);
        t.join().unwrap();
        assert!((85.0..130.0).contains(&m.cpu_pct), "{m:?}");
        assert!(m.pss_mb > 0 && m.gpu_pct == 0.0, "{m:?}");
    }
}
