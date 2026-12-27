//! Prova de rede pelo terminal. Não mostra código de sala, token nem endereço de ninguém.

use anyhow::{Context, Result, bail};
use prova::{
    proto::Pessoa,
    sessao::{Captcha, Config, Evento, Sessao, Tempos},
};
use std::{collections::HashMap, process::Stdio, sync::Arc};

const OFICIAL: &str = "wss://apigolive.nemtudo.me/ws";
const USO: &str = "uso: prova entrar --sala <nome> [--url <ws>] [--nome <nome>]";

struct Opcoes {
    sala: String,
    url: String,
    nome: String,
}

fn opcoes(mut args: impl Iterator<Item = String>) -> Result<Opcoes> {
    let (mut sala, mut url, mut nome) = (None, OFICIAL.to_owned(), "Prova Rust".to_owned());
    while let Some(a) = args.next() {
        let v = args.next().context(USO)?;
        match a.as_str() {
            "--sala" => sala = Some(v),
            "--url" => url = v,
            "--nome" => nome = v,
            _ => bail!(USO),
        }
    }
    let sala = sala.context(USO)?;
    if url == OFICIAL && !sala.starts_with("priv-prova-rede-") {
        bail!("no servidor oficial, só em sala priv-prova-rede-NNNNNN");
    }
    Ok(Opcoes { sala, url, nome })
}

/// Abre a janela oficial de captcha, que fica ao lado deste programa.
fn captcha() -> Captcha {
    Arc::new(|| {
        Box::pin(async {
            let janela = std::env::current_exe()?.with_file_name("golive-captcha");
            println!("abrindo a verificação do Go Live");
            let r = tokio::process::Command::new(janela)
                .args(["--action", "join_room", "--lang", "pt"])
                .stderr(Stdio::inherit())
                .kill_on_drop(true)
                .output()
                .await
                .context("golive-captcha não abriu; rode cargo build -p golive-captcha")?;
            if !r.status.success() {
                bail!("a verificação não terminou");
            }
            let v: serde_json::Value = serde_json::from_slice(&r.stdout)?;
            Ok(v["token"].as_str().context("sem token")?.to_owned())
        })
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("entrar") => entrar(opcoes(args)?).await,
        _ => bail!(USO),
    }
}

/// Moderador do site não aparece para a sala; aqui também não.
fn aparece(p: &Pessoa) -> bool {
    p.role.as_deref() != Some("moderator")
}

async fn entrar(o: Opcoes) -> Result<()> {
    let (s, mut eventos) =
        Sessao::abrir(Config { url: o.url, nome: o.nome, sala: o.sala, captcha: captcha(), tempos: Tempos::default() }).await?;
    let mut nomes = HashMap::new();
    loop {
        let e = tokio::select! {
            e = eventos.recv() => e,
            _ = tokio::signal::ctrl_c() => {
                s.sair().await;
                println!("saí da sala");
                return Ok(());
            }
        };
        match e.context("a sessão acabou")? {
            Evento::Entrou { pessoas, .. } => {
                nomes = pessoas.into_iter().filter(aparece).map(|p| (p.id, p.name)).collect();
                println!("entrei; pessoas na sala: {}", nomes.len());
            }
            Evento::Chegou(p) if aparece(&p) => {
                println!("chegou: {}", p.name);
                nomes.insert(p.id, p.name);
            }
            Evento::Saiu(id) => {
                if let Some(n) = nomes.remove(&id) {
                    println!("saiu: {n}");
                }
            }
            Evento::Caiu => println!("a conexão caiu; tentando voltar"),
            Evento::Esperando { motivo, espera } => {
                println!("não conectou ({motivo}); tento de novo em {} s", espera.as_secs())
            }
            Evento::PararVideo(m) => println!("o servidor mandou parar o vídeo: {m}"),
            Evento::Recusado(m) => bail!("o servidor recusou: {m}"),
            Evento::Chegou(_) | Evento::Midia { .. } => {}
        }
    }
}
