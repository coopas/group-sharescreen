//! Pessoas simuladas para o teste de carga: cada uma abre o microfone e ouve só quem está sendo medido.

use anyhow::Result;
use prova::{
    conexao::Ice,
    encoder::FonteAudio,
    niveis::por_nome,
    receptor::Plateia,
    sessao::*,
    transmissao::{Opcoes, Transmissao},
};
use std::sync::Arc;
use tokio::sync::mpsc;

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [url, sala, alvo, quantas] = a.as_slice() else { anyhow::bail!("uso: gente <url> <sala> <alvo> <quantas>") };
    // Trinta pessoas não apertam "entrar" juntas, e o prazo curto do site valeria para todas.
    let mut vivas = vec![];
    for i in 0..quantas.parse()? {
        let config = Config {
            url: url.clone(),
            nome: format!("Gente {i}"),
            sala: sala.clone(),
            captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
            tempos: Tempos::default(),
        };
        let (s, eventos) = Sessao::abrir(config).await?;
        let [a, b] = repartir(so_de(eventos, alvo.clone()), 2).try_into().expect("duas partes");
        let o = Opcoes {
            canal: "mic".into(),
            fonte: None,
            som: Some(FonteAudio::Teste),
            escolhido: por_nome("1080p60").expect("nível da tabela"),
            texto: false,
            ice: Ice::default(),
            tempos: Tempos::default(),
        };
        vivas.push((Transmissao::abrir(s.clone(), a, o)?, Plateia::abrir(s, b, Ice::default(), Tempos::default())));
    }
    std::future::pending().await
}

/// Só deixa passar o que é do alvo. Sem isso, as trinta também se ligariam entre si.
fn so_de(mut de: mpsc::Receiver<Evento>, alvo: String) -> mpsc::Receiver<Evento> {
    let (para, saida) = mpsc::channel(256);
    tokio::spawn(async move {
        while let Some(e) = de.recv().await {
            let e = match e {
                Evento::Entrou { eu, pessoas } => Evento::Entrou { eu, pessoas: pessoas.into_iter().filter(|p| p.name == alvo).collect() },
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
