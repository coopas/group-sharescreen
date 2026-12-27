//! Níveis de qualidade, com os valores de lib/videoQuality.ts.

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Nivel {
    pub largura: u32,
    pub altura: u32,
    pub fps: u32,
    pub kbps: u32,
}

impl Nivel {
    pub fn nome(self) -> String {
        format!("{}p{}", self.altura, self.fps)
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Codec {
    #[default]
    H264,
    /// Precisa de muito menos bits, e nem toda placa tem.
    Av1,
}

impl Codec {
    /// Como os quadros andam entre o codificador e o envio.
    pub fn formato(self) -> &'static str {
        match self {
            Self::H264 => "video/x-h264,stream-format=byte-stream,alignment=au",
            Self::Av1 => "video/x-av1,parsed=(boolean)true,stream-format=obu-stream,alignment=tu",
        }
    }
}

const fn nivel(largura: u32, altura: u32, fps: u32, kbps: u32) -> Nivel {
    Nivel {
        largura,
        altura,
        fps,
        kbps,
    }
}

/// Nível pelo nome que viaja na mensagem `quality`.
pub fn por_nome(tier: &str) -> Option<Nivel> {
    Some(match tier {
        "2160p120" => nivel(3840, 2160, 120, 32000),
        "2160p60" => nivel(3840, 2160, 60, 18000),
        "1440p120" => nivel(2560, 1440, 120, 16000),
        "2160p30" => nivel(3840, 2160, 30, 10000),
        "1080p120" => nivel(1920, 1080, 120, 9500),
        "1440p60" => nivel(2560, 1440, 60, 9000),
        "1080p60" => nivel(1920, 1080, 60, 5000),
        "1440p30" => nivel(2560, 1440, 30, 4500),
        "1080p30" => nivel(1920, 1080, 30, 3000),
        "720p60" => nivel(1280, 720, 60, 2500),
        "720p30" => nivel(1280, 720, 30, 1500),
        "576p30" => nivel(1024, 576, 30, 1000),
        "576p15" => nivel(1024, 576, 15, 600),
        _ => return None,
    })
}

/// Os níveis que valem a pena codificar para esta transmissão, do maior para o menor.
/// Texto perde quadros antes de perder nitidez.
pub fn escada(escolhido: Nivel, texto: bool) -> Vec<Nivel> {
    if texto {
        let abaixo = |n: &Nivel| n.fps == 30 && n.altura <= escolhido.altura && *n != escolhido;
        let menores = ["2160p30", "1440p30", "1080p30", "720p30", "576p30"]
            .into_iter()
            .filter_map(por_nome)
            .filter(abaixo);
        return [escolhido].into_iter().chain(menores).collect();
    }
    let meio = |altura: u32| {
        let fps = if escolhido.fps >= 60 { 60 } else { 30 };
        por_nome(&format!("{altura}p{fps}")).expect("degrau do meio existe na tabela")
    };
    let mut e = vec![escolhido];
    if escolhido.altura > 1080 {
        e.push(meio(1080));
    }
    if escolhido.altura == 1080 {
        e.push(meio(720));
    }
    if escolhido.altura > 576 {
        e.push(por_nome("576p30").expect("degrau de baixo existe na tabela"));
    }
    e
}

/// A escada com o máximo que a pessoa escolheu. O teto de cada nível é o dobro do valor da tabela.
pub fn com_teto(mut escada: Vec<Nivel>, teto: Option<u32>) -> Vec<Nivel> {
    if let Some(t) = teto {
        let meio = (t / 2).max(1);
        for (i, n) in escada.iter_mut().enumerate() {
            n.kbps = if i == 0 { meio } else { n.kbps.min(meio) };
        }
    }
    escada
}

/// Tamanho da imagem dentro do nível: mesma proporção, sem aumentar, lados pares para o H.264.
pub fn encaixar((l, a): (u32, u32), n: Nivel) -> (u32, u32) {
    let f = (n.largura as f64 / l as f64)
        .min(n.altura as f64 / a as f64)
        .min(1.0);
    let par = |v: u32| (((v as f64 * f).round() as u32) & !1).max(2);
    (par(l), par(a))
}

/// O nível que atende o pedido: a menor imagem que serve e, nela, o menor ritmo que serve.
/// Pedido maior que tudo recebe o maior.
pub fn cobre(escada: &[Nivel], pedido: Nivel) -> usize {
    let Some(menor) = escada.iter().rev().find(|n| n.altura >= pedido.altura) else {
        return 0;
    };
    let mut iguais = escada
        .iter()
        .enumerate()
        .filter(|(_, n)| n.altura == menor.altura);
    let maior = iguais.clone().next().map_or(0, |(i, _)| i);
    iguais
        .rfind(|(_, n)| n.fps >= pedido.fps)
        .map_or(maior, |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(t: &str) -> Nivel {
        por_nome(t).unwrap()
    }

    #[test]
    fn teto_da_pessoa_vale_em_todos_os_niveis() {
        let kbps = |t| com_teto(escada(n("1080p60"), false), t).iter().map(|n| n.kbps).collect::<Vec<_>>();
        assert_eq!(kbps(None), [5000, 2500, 1000]);
        assert_eq!(kbps(Some(3000)), [1500, 1500, 1000]);
        assert_eq!(kbps(Some(16000)), [8000, 2500, 1000]);
    }

    #[test]
    fn tabela_igual_a_do_site() {
        // Lida do próprio site: se ele mudar um valor, isto falha.
        let ts = include_str!("../../../lib/videoQuality.ts");
        let mut lidos = 0;
        for l in ts
            .lines()
            .filter(|l| l.trim_start().starts_with("{ tier: \""))
        {
            let campo = |c: &str| -> u32 {
                let r = l.split(&format!("{c}: ")).nth(1).unwrap();
                r[..r.find(|c: char| !c.is_ascii_digit()).unwrap()]
                    .parse()
                    .unwrap()
            };
            let nome = l.split('"').nth(1).unwrap();
            let esperado = Nivel {
                largura: campo("width"),
                altura: campo("height"),
                fps: campo("frameRate"),
                kbps: campo("baseKbps"),
            };
            assert_eq!(por_nome(nome), Some(esperado), "{nome}");
            lidos += 1;
        }
        assert_eq!(lidos, 13);
        assert_eq!(por_nome("480p30"), None);
    }

    #[test]
    fn escada_de_niveis() {
        assert_eq!(
            escada(n("1080p60"), false),
            [n("1080p60"), n("720p60"), n("576p30")]
        );
        assert_eq!(
            escada(n("1440p60"), false),
            [n("1440p60"), n("1080p60"), n("576p30")]
        );
        // Texto perde quadros antes de perder nitidez.
        assert_eq!(
            escada(n("1080p60"), true),
            [n("1080p60"), n("1080p30"), n("720p30"), n("576p30")]
        );
        assert_eq!(
            escada(n("1440p60"), true),
            [
                n("1440p60"),
                n("1440p30"),
                n("1080p30"),
                n("720p30"),
                n("576p30")
            ]
        );
        assert_eq!(
            escada(n("1080p30"), true),
            [n("1080p30"), n("720p30"), n("576p30")]
        );
        assert_eq!(escada(n("720p30"), false), [n("720p30"), n("576p30")]);
    }

    #[test]
    fn imagem_cabe_no_nivel_sem_esticar() {
        let hd = n("1080p60");
        assert_eq!(encaixar((1920, 1080), hd), (1920, 1080));
        assert_eq!(encaixar((2560, 1440), hd), (1920, 1080));
        assert_eq!(encaixar((3440, 1440), hd), (1920, 804), "ultralarga");
        assert_eq!(encaixar((1080, 1920), hd), (608, 1080), "tela em pé");
        assert_eq!(encaixar((1366, 768), hd), (1366, 768), "nunca aumenta");
        assert_eq!(encaixar((1367, 769), hd), (1366, 768), "lados sempre pares");
        assert_eq!(encaixar((1920, 1080), n("576p30")), (1024, 576));
    }

    #[test]
    fn miniatura_recebe_30_quadros() {
        let e = escada(n("1080p60"), false);
        assert_eq!(e[cobre(&e, n("576p30"))].fps, 30);
        assert_eq!(cobre(&e, n("720p60")), 1);
        assert_eq!(cobre(&e, n("1080p120")), 0);
        assert_eq!(cobre(&e, n("2160p120")), 0);
        let e = escada(n("1080p60"), true);
        assert_eq!(
            [n("1080p60"), n("1080p30"), n("720p60"), n("576p30")].map(|p| cobre(&e, p)),
            [0, 1, 2, 3]
        );
    }
}
