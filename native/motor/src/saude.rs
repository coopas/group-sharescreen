//! Como a imagem de alguém está chegando, e de que lado está o problema quando ela vem ruim.

use crate::receptor::Numeros;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lado {
    /// Está tudo certo.
    Bem,
    /// Pedaços se perdem no caminho.
    Rede,
    /// Chega tudo, mas pequeno ou com poucos quadros: é assim que sai de lá.
    Envio,
    /// Chega tudo, e este computador não consegue mostrar no mesmo ritmo.
    Aqui,
    /// Nada chega.
    Nada,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Saude {
    pub altura: u32,
    pub quadros: f32,
    pub mbps: f32,
    pub faltas: u64,
    pub decodificador: String,
    pub lado: Lado,
}

/// O que mudou entre duas contagens. `quer` é a altura do quadro na janela.
/// Vazio quando não dá para comparar: a conexão é outra, ou ainda não veio imagem.
pub fn comparar(antes: &Numeros, agora: &Numeros, passou: Duration, quer: u32) -> Option<Saude> {
    let s = passou.as_secs_f32();
    if s < 1. || agora.altura == 0 || agora.pacotes < antes.pacotes || agora.quadros < antes.quadros {
        return None;
    }
    let chegaram = (agora.chegaram - antes.chegaram) as f32 / s;
    let quadros = (agora.quadros - antes.quadros) as f32 / s;
    let mbps = (agora.bytes - antes.bytes) as f32 * 8. / s / 1e6;
    let faltas = agora.perdidos - antes.perdidos;
    // Quem transmite só manda o maior nível que cabe no quadro: pequeno é bem menos que o pedido.
    let pequena = (agora.altura as f32) < quer.min(1080) as f32 * 0.6;
    let lado = if agora.pacotes == antes.pacotes {
        Lado::Nada
    } else if faltas as f32 / s > 0.2 {
        Lado::Rede
    } else if chegaram > 12. && quadros < chegaram * 0.8 {
        Lado::Aqui
    } else if pequena || quadros < 12. {
        Lado::Envio
    } else {
        Lado::Bem
    };
    Some(Saude { altura: agora.altura, quadros, mbps, faltas, decodificador: agora.decodificador.clone(), lado })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn n(quadros: u64, chegaram: u64, altura: u32, pacotes: u64, perdidos: u64) -> Numeros {
        Numeros { quadros, chegaram, altura, pacotes, perdidos, bytes: pacotes * 1200, ..Default::default() }
    }

    #[test]
    fn diz_de_que_lado_esta_o_problema() {
        let zero = n(100, 100, 1080, 1000, 0);
        let lado = |agora: Numeros| comparar(&zero, &agora, Duration::from_secs(10), 1000).unwrap().lado;
        assert_eq!(lado(n(700, 700, 1080, 9000, 1)), Lado::Bem, "uma falta em 10 s é normal");
        assert_eq!(lado(n(600, 650, 1080, 9000, 12)), Lado::Rede);
        assert_eq!(lado(n(350, 700, 1080, 9000, 0)), Lado::Aqui);
        assert_eq!(lado(n(400, 400, 432, 2000, 0)), Lado::Envio);
        assert_eq!(lado(n(150, 150, 1080, 1100, 0)), Lado::Envio);
        assert_eq!(lado(n(100, 100, 1080, 1000, 0)), Lado::Nada);
    }

    #[test]
    fn conexao_refeita_nao_se_compara() {
        let (a, b) = (n(100, 100, 1080, 1000, 0), n(5, 5, 1080, 50, 0));
        assert_eq!(comparar(&a, &b, Duration::from_secs(10), 1000), None);
        assert_eq!(comparar(&n(0, 0, 0, 0, 0), &n(0, 0, 0, 50, 0), Duration::from_secs(10), 1000), None);
    }
}
