//! Quanto tempo a janela espera.

use std::time::{Duration, Instant};

const LIMITE: Duration = Duration::from_secs(120);
/// O desafio tenta de novo sozinho dentro da página; fechar no primeiro erro cortava isso.
const RECUPERAR: Duration = Duration::from_secs(20);

pub struct Prazo {
    limite: Instant,
    erro: Option<(String, Instant)>,
}

impl Prazo {
    pub fn novo(agora: Instant) -> Self {
        Self {
            limite: agora + LIMITE,
            erro: None,
        }
    }

    pub fn erro(&mut self, codigo: String, agora: Instant) {
        let desde = self.erro.take().map_or(agora, |(_, d)| d);
        self.erro = Some((codigo, desde));
    }

    /// A pessoa precisa de tempo para clicar.
    pub fn interativo(&mut self) {
        self.erro = None;
    }

    pub fn fim(&self) -> Instant {
        self.erro
            .as_ref()
            .map_or(self.limite, |(_, d)| (*d + RECUPERAR).min(self.limite))
    }

    pub fn motivo(&self) -> Option<&str> {
        self.erro.as_ref().map(|(c, _)| c.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn erro_da_a_pagina_20_s_para_se_recuperar() {
        let t0 = Instant::now();
        let mut p = Prazo::novo(t0);
        assert_eq!(p.fim(), t0 + s(120));
        p.erro("600010".into(), t0 + s(5));
        assert_eq!(p.fim(), t0 + s(25));
        assert_eq!(p.motivo(), Some("600010"));
        p.erro("600010".into(), t0 + s(20));
        assert_eq!(p.fim(), t0 + s(25), "erros seguidos não esticam a espera");
    }

    #[test]
    fn pedido_de_clique_devolve_o_tempo_todo() {
        let t0 = Instant::now();
        let mut p = Prazo::novo(t0);
        p.erro("600010".into(), t0 + s(5));
        p.interativo();
        assert_eq!(p.fim(), t0 + s(120));
        assert_eq!(p.motivo(), None);
    }

    #[test]
    fn nunca_passa_do_limite_total() {
        let t0 = Instant::now();
        let mut p = Prazo::novo(t0);
        p.erro("600010".into(), t0 + s(110));
        assert_eq!(p.fim(), t0 + s(120));
    }
}
