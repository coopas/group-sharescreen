//! Go Live Rust: aplicativo não oficial do Go Live.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod arte;
mod atualizar;
mod campo;
mod captcha;
mod cores;
mod guardado;
mod janela;
mod pacote;
mod perfil;
mod sala;
mod sons;
mod telas;

use gpui::{AppContext, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, px, size};
use motor::{
    api::{Api, OFICIAL},
    diario,
};
use sala::{Centro, Meios, Quadros};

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
    let queda = diario::abrir(&guardado::cache().join("diario"), env!("CARGO_PKG_VERSION"));
    if log::set_logger(&Registro).is_ok() {
        log::set_max_level(log::LevelFilter::Warn);
    }
    if let Ok(exe) = std::env::current_exe() {
        motor::placa::provar_fora(exe);
    }
    let sala = std::env::args().nth(1).filter(|a| !a.starts_with('-'));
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
    gpui_platform::application().with_assets(arte::Arte).run(move |cx| {
        if let Err(e) = cx.text_system().add_fonts(arte::fontes()) {
            motor::anota!("fonte: {e:#}");
        }
        campo::teclas(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        // Avisa a sala antes de fechar, para ninguém ficar como fantasma.
        cx.on_app_quit(move |_| {
            // Espera aqui mesmo: o GPUI não dá tempo certo para tarefa nenhuma terminar depois disto.
            let (pronto, saiu) = flume::bounded(1);
            let _ = sai.send(sala::Pedido::Fechar(pronto));
            let _ = saiu.recv_timeout(std::time::Duration::from_millis(1500));
            atualizar::ao_fechar();
            diario::fim();
            async {}
        })
        .detach();
        // Em tela pequena, deixa lugar para a barra do sistema e o título.
        let tela = cx.primary_display().map_or(size(px(1180.), px(760.)), |d| d.bounds().size);
        let tamanho = size(px(1180.).min(tela.width - px(40.)), px(760.).min(tela.height - px(110.)));
        let tamanho = Bounds::centered(None, tamanho, cx);
        let opcoes = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(tamanho)),
            window_min_size: Some(size(px(960.), px(600.))),
            titlebar: Some(TitlebarOptions { title: Some("Go Live Rust".into()), ..Default::default() }),
            window_decorations: Some(WindowDecorations::Server),
            app_id: Some("golive-rust".into()),
            ..Default::default()
        };
        let l = janela::Ligacoes { pede, avisos, quadros, toque, api, pasta: guardado::pasta(), sala, queda };
        let aberta = cx.open_window(opcoes, |window, cx| {
            let j = cx.new(|cx| janela::Janela::nova(l, window, cx));
            let f = j.read(cx).foco.clone();
            window.focus(&f, cx);
            j
        });
        cx.spawn(async move |cx| {
            if let Err(e) = aberta.await {
                motor::anota!("não consegui abrir a janela: {e:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
    Ok(())
}
