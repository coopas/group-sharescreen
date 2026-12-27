//! Pergunta ao sistema qual tela ou janela mostrar. Quem escolhe é sempre a pessoa, na janela do sistema.

use anyhow::{Context, Result};
use ashpd::desktop::{
    PersistMode,
    screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType},
};
use std::os::fd::OwnedFd;

/// Devolve a ligação com o PipeWire e o número da imagem escolhida.
pub async fn escolher() -> Result<(OwnedFd, u32)> {
    let portal = Screencast::new().await.context("o sistema não oferece captura de tela")?;
    let sessao = portal.create_session(Default::default()).await?;
    let pedido = SelectSourcesOptions::default()
        .set_cursor_mode(CursorMode::EMBEDDED)
        .set_sources(SourceType::MONITOR | SourceType::WINDOW)
        .set_multiple(false)
        .set_persist_mode(PersistMode::DoNot);
    portal.select_sources(&sessao, pedido).await?;
    let escolha = portal.start(&sessao, None, Default::default()).await?.response().context("nenhuma tela escolhida")?;
    let no = escolha.streams().first().context("nenhuma tela escolhida")?.pipe_wire_node_id();
    let fd = portal.open_pipe_wire_remote(&sessao, Default::default()).await?;
    // A captura termina quando a sessão fecha; aqui ela vale enquanto o programa viver.
    std::mem::forget(sessao);
    Ok((fd, no))
}
