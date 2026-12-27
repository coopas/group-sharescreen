//! O app continua vivo com a janela fechada. No Wayland não há como esconder uma janela, então ela fecha mesmo, o que
//! também devolve a memória da placa, e outra nasce com tudo onde estava.

use crate::{
    bandeja::{self, Toque},
    janela::Janela,
};
use gpui::{
    AnyWindowHandle, App, AsyncApp, Bounds, Entity, Focusable, Global, SystemNotification, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};
use std::time::Duration;

/// Quanto espera a barra do sistema aparecer quando o app abre com o computador.
const BARRA: Duration = Duration::from_secs(20);

struct Vida {
    janela: Entity<Janela>,
    aberta: Option<AnyWindowHandle>,
    abrindo: bool,
}

impl Global for Vida {}

pub fn comecar(janela: Entity<Janela>, escondido: bool, cx: &mut App) {
    cx.set_global(Vida { janela, aberta: None, abrindo: false });
    cx.on_window_closed(|cx, _| fechou(cx)).detach();
    cx.on_system_notification_response(|_, cx| mostrar(cx));
    if !escondido {
        return mostrar(cx);
    }
    cx.spawn(async move |cx: &mut AsyncApp| {
        cx.background_executor().timer(BARRA).await;
        // Sem ícone, a janela é o único jeito de achar o app.
        cx.update(|cx| {
            if !bandeja::ha() {
                mostrar(cx);
            }
        });
    })
    .detach();
}

fn opcoes(antes: Option<WindowBounds>, cx: &App) -> WindowOptions {
    // Em tela pequena, deixa lugar para a barra do sistema e o título.
    let tela = cx.primary_display().map_or(size(px(1180.), px(760.)), |d| d.bounds().size);
    let tamanho = size(px(1180.).min(tela.width - px(40.)), px(760.).min(tela.height - px(110.)));
    WindowOptions {
        window_bounds: antes.or_else(|| Some(WindowBounds::Windowed(Bounds::centered(None, tamanho, cx)))),
        window_min_size: Some(size(px(960.), px(600.))),
        titlebar: Some(TitlebarOptions { title: Some("Go Live Rust".into()), ..Default::default() }),
        window_decorations: Some(WindowDecorations::Server),
        app_id: Some("golive-rust".into()),
        ..Default::default()
    }
}

/// Traz a janela para a frente, ou abre outra.
pub fn mostrar(cx: &mut App) {
    let v = cx.global_mut::<Vida>();
    if v.abrindo {
        return;
    }
    let (janela, aberta) = (v.janela.clone(), v.aberta);
    if aberta.is_some_and(|a| a.update(cx, |_, w, _| w.activate_window()).is_ok()) {
        return cx.activate(true);
    }
    cx.global_mut::<Vida>().abrindo = true;
    let opcoes = opcoes(janela.read(cx).medida, cx);
    let nasce = cx.open_window(opcoes, move |window, cx| {
        janela.update(cx, |j, cx| j.ligar(window, cx));
        let f = janela.focus_handle(cx);
        window.focus(&f, cx);
        janela
    });
    cx.spawn(async move |cx: &mut AsyncApp| {
        let nasceu = nasce.await;
        cx.update(|cx| {
            let v = cx.global_mut::<Vida>();
            v.abrindo = false;
            match nasceu {
                Ok(a) => v.aberta = Some(a.into()),
                Err(e) => {
                    motor::anota!("não consegui abrir a janela: {e:#}");
                    cx.quit();
                }
            }
        });
    })
    .detach();
    cx.activate(true);
}

/// Todo jeito de fechar a janela passa por aqui.
fn fechou(cx: &mut App) {
    if !cx.windows().is_empty() {
        return;
    }
    let v = cx.global_mut::<Vida>();
    v.aberta = None;
    let janela = v.janela.clone();
    let fica = janela.read(cx).g.fundo && bandeja::ha();
    if !fica {
        return cx.quit();
    }
    janela.update(cx, |j, cx| j.desligar(cx));
}

/// Para o que não daria para ver com a janela fechada.
pub fn avisar(titulo: &'static str, texto: String, cx: &App) {
    if !cx.has_global::<Vida>() {
        return;
    }
    cx.show_system_notification(SystemNotification {
        tag: "golive-rust".into(),
        title: titulo.into(),
        body: texto.into(),
        actions: vec![],
    });
}

pub fn tocou(t: Toque, cx: &mut App) {
    let janela = cx.global::<Vida>().janela.clone();
    match t {
        Toque::Abrir => mostrar(cx),
        Toque::Fechar => cx.quit(),
        Toque::Microfone => janela.update(cx, |j, cx| j.trocar_mic(cx)),
        Toque::Ouvir => janela.update(cx, |j, cx| j.trocar_surdo(cx)),
        Toque::SairDaSala => janela.update(cx, |j, cx| if j.ch.is_some() { j.sair(cx) }),
        Toque::Fundo => janela.update(cx, |j, cx| j.trocar_fundo(cx)),
        Toque::Partida => janela.update(cx, |j, cx| j.trocar_partida(cx)),
    }
}

/// Alguém abriu o app de novo, talvez por um link.
pub fn de_novo(sala: Option<String>, cx: &mut App) {
    mostrar(cx);
    if let Some(s) = sala {
        cx.global::<Vida>().janela.clone().update(cx, |j, cx| j.entrar_por(&s, cx));
    }
}
