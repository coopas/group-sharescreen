//! Pessoas simuladas, em processo separado de quem está sendo medido. Só se ligam a ele.
//!
//! Cada pessoa é uma lista separada por `+`: `mic`, `tela=arquivo`, `camera=arquivo`, `ve`, `ve=720p60`.

use anyhow::{Context, Result, bail};
use motor::{
    conexao::Ice,
    encoder::{Fonte, FonteAudio},
    niveis::por_nome,
    receptor::Plateia,
    sessao::*,
    transmissao::{Opcoes, Transmissao},
};
use std::{sync::Arc, time::Duration};
use tokio::sync::mpsc;

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [url, sala, alvo, pessoas @ ..] = a.as_slice() else {
        bail!("uso: gente <url> <sala> <alvo> <pessoa>...")
    };
    let mut enviam = vec![];
    let mut veem = vec![];
    for (i, pessoa) in pessoas.iter().enumerate() {
        let config = Config {
            conta: None,
            confirmar: false,
            url: url.clone(),
            nome: format!("Gente {i}"),
            sala: sala.clone(),
            captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
            tempos: Tempos::default(),
        };
        let (s, eventos) = Sessao::abrir(config).await?;
        let partes: Vec<_> = pessoa
            .split('+')
            .map(|p| p.split_once('=').unwrap_or((p, "")))
            .collect();
        for ((papel, valor), eventos) in partes
            .iter()
            .zip(repartir(so_de(eventos, alvo.clone()), partes.len()))
        {
            let (canal, fonte, som, nivel) = match *papel {
                "ve" => {
                    let nivel = if valor.is_empty() {
                        None
                    } else {
                        Some(por_nome(valor).context("nível desconhecido")?)
                    };
                    veem.push((
                        Plateia::abrir(s.clone(), eventos, Ice::default(), Tempos::default()),
                        nivel,
                    ));
                    continue;
                }
                "mic" => ("mic", None, Some(FonteAudio::Teste), "1080p60"),
                "tela" => (
                    "screen",
                    Some(Fonte::Pronta(valor.into())),
                    Some(FonteAudio::Teste),
                    "1080p60",
                ),
                "camera" => ("camera", Some(Fonte::Pronta(valor.into())), None, "720p30"),
                _ => bail!("papel desconhecido: {papel}"),
            };
            let o = Opcoes {
                canal: canal.into(),
                fonte,
                som,
                escolhido: por_nome(nivel).expect("nível da tabela"),
                teto_kbps: None,
                texto: false,
                codec: Default::default(),
                ice: Ice::default(),
                tempos: Tempos::default(),
                parados: Default::default(),
            };
            enviam.push(Transmissao::abrir(s.clone(), eventos, o)?);
        }
    }
    loop {
        for (p, nivel) in &veem {
            for x in p.pessoas() {
                if let Some(n) = nivel {
                    p.qualidade(&x.id, "screen", *n, false);
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

/// Só deixa passar o que é do alvo. Sem isso, elas também se ligariam entre si.
fn so_de(mut de: mpsc::Receiver<Evento>, alvo: String) -> mpsc::Receiver<Evento> {
    let (para, saida) = mpsc::channel(256);
    tokio::spawn(async move {
        while let Some(e) = de.recv().await {
            let e = match e {
                Evento::Entrou { eu, pessoas } => Evento::Entrou {
                    eu,
                    pessoas: pessoas.into_iter().filter(|p| p.name == alvo).collect(),
                },
                Evento::Chegou(p) if p.name != alvo => continue,
                e => e,
            };
            if para.send(e).await.is_err() {
                return;
            }
        }
    });
    saida
}
