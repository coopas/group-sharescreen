//! Percebe quando o computador troca de rede. Sozinho, o `webrtcbin` leva 30 s para notar.

use std::{collections::HashSet, net::IpAddr, time::Duration};
use tokio::time::Instant;

const CADA: Duration = Duration::from_millis(500);

pub struct Rede {
    vista: Instant,
    enderecos: HashSet<IpAddr>,
}

impl Rede {
    pub fn nova() -> Self {
        Self {
            vista: Instant::now(),
            enderecos: enderecos(),
        }
    }

    /// Endereços deste computador que deixaram de existir desde a última vez.
    pub fn sumiram(&mut self, agora: Instant) -> HashSet<IpAddr> {
        if agora < self.vista + CADA {
            return HashSet::new();
        }
        self.vista = agora;
        let antes = std::mem::replace(&mut self.enderecos, enderecos());
        &antes - &self.enderecos
    }
}

fn enderecos() -> HashSet<IpAddr> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|i| !i.is_loopback())
        .map(|i| i.ip())
        .collect()
}
