//! Go Live Rust: aplicativo não oficial do Go Live.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod arte;
mod atualizar;
mod bandeja;
mod campo;
mod captcha;
mod cores;
mod editor;
mod guardado;
mod janela;
mod no_tema;
mod pacote;
mod perfil;
mod roteiro;
mod sala;
mod sons;
mod telas;
mod temas;
mod vida;

use gpui::{AppContext, AsyncApp, QuitMode};
use motor::{
    api::{Api, OFICIAL},
    diario,
};
use sala::{Centro, Meios, Quadros};
use std::time::Duration;

/// Os erros do desenho vão para o mesmo diário.
struct Registro;

impl log::Log for Registro {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            motor::anota!("{} {}: {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

fn main() -> anyhow::Result<()> {
    if let Some(r) = motor::atualiza::sou_a_troca(std::env::args().skip(1)) {
        return r;
    }
    pacote::preparar(&guardado::cache());
    if let Some(c) = motor::placa::sou_a_prova(std::env::args().skip(1)) {
        std::process::exit(c.into());
    }
    let sala = std::env::args().nth(1).filter(|a| !a.starts_with('-'));
    let pediu = |o: &str| std::env::args().skip(1).any(|a| a == o);
    // Quem voltou de uma troca de versão espera a velha terminar de fechar.
    let espera = Duration::from_secs(if pediu(motor::atualiza::VOLTOU) { 10 } else { 0 });
    let (abre, aberturas) = flume::unbounded();
    if !motor::unico::chegar(sala.as_deref(), espera, move |s| drop(abre.send(s))) {
        return Ok(());
    }
    let escondido = pediu(motor::partida::ESCONDIDO);
    let queda = diario::abrir(&guardado::cache().join("diario"), env!("CARGO_PKG_VERSION"));
    if log::set_logger(&Registro).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    if let Ok(exe) = std::env::current_exe() {
        motor::placa::provar_fora(exe);
    }
    // Só para desenvolver contra um servidor local; quem baixa o app nunca precisa disto.
    let teste = std::env::var_os("GOLIVE_TESTE").is_some();
    let ws = std::env::var("GOLIVE_URL").ok().filter(|_| teste).unwrap_or_else(|| OFICIAL.into());
    let api = Api::nova(&ws);

    let (pede, pedidos) = flume::unbounded();
    let (avisa, avisos) = flume::unbounded();
    let (quadros, toque) = Quadros::novo();
    let captcha = if teste { std::sync::Arc::new(|| Box::pin(async { Ok("teste".into()) }) as _) } else { captcha::da_sala() };
    let meios = Meios { ws, captcha, mudo: teste, teste, video: std::env::var_os("GOLIVE_VIDEO").map(Into::into) };
    let centro = Centro::novo(meios, avisa, quadros.clone());
    std::thread::Builder::new().name("chamada".into()).spawn(move || {
        diario::ouvir_gstreamer();
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio")
            .block_on(centro.rodar(pedidos))
    })?;

    let sai = pede.clone();
    gpui_platform::application().with_assets(arte::Arte).with_quit_mode(QuitMode::Explicit).run(move |cx| {
        if let Err(e) = cx.text_system().add_fonts(arte::fontes()) {
            motor::anota!("fonte: {e:#}");
        }
        campo::teclas(cx);
        // Avisa a sala antes de fechar, para ninguém ficar como fantasma.
        cx.on_app_quit(move |_| {
            // Espera aqui mesmo: o GPUI não dá tempo certo para tarefa nenhuma terminar depois disto.
            let (pronto, saiu) = flume::bounded(1);
            let _ = sai.send(sala::Pedido::Fechar(pronto));
            let _ = saiu.recv_timeout(Duration::from_millis(1500));
            atualizar::ao_fechar();
            diario::fim();
            async {}
        })
        .detach();
        let (toca, toques) = flume::unbounded();
        let l = janela::Ligacoes { pede, avisos, quadros, toque, api, pasta: guardado::pasta(), sala, queda, toca };
        let j = cx.new(|cx| janela::Janela::nova(l, cx));
        vida::comecar(j, escondido, cx);
        cx.spawn(async move |cx: &mut AsyncApp| {
            while let Ok(t) = toques.recv_async().await {
                cx.update(|cx| vida::tocou(t, cx));
            }
        })
        .detach();
        cx.spawn(async move |cx: &mut AsyncApp| {
            while let Ok(s) = aberturas.recv_async().await {
                cx.update(|cx| vida::de_novo(s, cx));
            }
        })
        .detach();
    });
    Ok(())
}
