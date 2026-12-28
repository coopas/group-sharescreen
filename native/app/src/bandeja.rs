//! O ícone perto do relógio: mantém o app vivo com a janela fechada e dá um jeito de fechar de vez.

use flume::{Receiver, Sender};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toque {
    Abrir,
    Microfone,
    Ouvir,
    SairDaSala,
    Fundo,
    Partida,
    Fechar,
}

/// O que o menu mostra.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Estado {
    /// Só que está em uma: o código de sala privada apareceria na tela que está sendo mostrada.
    pub na_sala: bool,
    pub mic: bool,
    pub surdo: bool,
    /// Continuar aberto ao fechar a janela.
    pub fundo: bool,
    /// Abrir com o computador.
    pub partida: bool,
}

/// Uma linha do menu. Sem toque é um risco entre grupos; com `marca`, liga e desliga.
struct Linha {
    nome: &'static str,
    toque: Option<Toque>,
    marca: Option<bool>,
}

impl Estado {
    fn menu(&self) -> Vec<Linha> {
        let l = |nome, toque| Linha { nome, toque: Some(toque), marca: None };
        let m = |nome, toque, v| Linha { nome, toque: Some(toque), marca: Some(v) };
        let risco = || Linha { nome: "", toque: None, marca: None };
        let mut v = vec![l("Abrir o Go Live Rust", Toque::Abrir), risco()];
        if self.na_sala {
            v.extend([
                m("Microfone ligado", Toque::Microfone, self.mic),
                m("Ouvindo as vozes", Toque::Ouvir, !self.surdo),
                l("Sair da sala", Toque::SairDaSala),
                risco(),
            ]);
        }
        v.extend([
            m("Continuar aqui ao fechar a janela", Toque::Fundo, self.fundo),
            m("Abrir com o computador", Toque::Partida, self.partida),
            risco(),
            l("Fechar de vez", Toque::Fechar),
        ]);
        v
    }

    fn dica(&self) -> &'static str {
        match (self.na_sala, self.mic) {
            (false, _) => "Go Live Rust",
            (_, true) => "Go Live Rust: em chamada, microfone ligado",
            _ => "Go Live Rust: em chamada, microfone desligado",
        }
    }

    /// Em chamada, uma bolinha diz de longe se o microfone está aberto.
    fn icone(&self, lado: u32) -> image::RgbaImage {
        let mut i = crate::arte::icone(lado);
        if self.na_sala {
            let cor = if self.mic { [46, 204, 113, 255] } else { [231, 76, 60, 255] };
            let (r, l) = (lado as f32 * 0.24, lado as f32);
            for (x, y, p) in i.enumerate_pixels_mut() {
                let d = ((x as f32 + 0.5 - (l - r)).powi(2) + (y as f32 + 0.5 - (l - r)).powi(2)).sqrt();
                if d <= r {
                    p.0 = if d > r * 0.76 { [255, 255, 255, 255] } else { cor };
                }
            }
        }
        i
    }
}

static HA: AtomicBool = AtomicBool::new(false);

/// O ícone está à vista? Sem ele, fechar a janela tem de fechar o app.
pub fn ha() -> bool {
    HA.load(Ordering::Relaxed)
}

pub struct Bandeja {
    diz: Option<Sender<Estado>>,
    linha: Option<std::thread::JoinHandle<()>>,
    ultimo: Estado,
}

impl Bandeja {
    pub fn nova(toca: Sender<Toque>, comeco: Estado) -> Self {
        let (diz, ouve) = flume::unbounded();
        let linha = std::thread::Builder::new().name("bandeja".into()).spawn(move || {
            if let Err(e) = sistema::rodar(comeco, toca, ouve) {
                motor::anota!("sem ícone na bandeja: {e}");
            }
            HA.store(false, Ordering::Relaxed);
        });
        Self { diz: Some(diz), linha: linha.ok(), ultimo: comeco }
    }

    pub fn mostrar(&mut self, e: Estado) {
        if e != self.ultimo {
            self.ultimo = e;
            if let Some(d) = &self.diz {
                let _ = d.send(e);
            }
        }
    }
}

impl Drop for Bandeja {
    /// Tira o ícone. No Windows, quem só morre deixa o desenho lá até o mouse passar por cima.
    fn drop(&mut self) {
        self.diz = None;
        if let Some(l) = self.linha.take() {
            let ate = std::time::Instant::now() + std::time::Duration::from_millis(500);
            while !l.is_finished() && std::time::Instant::now() < ate {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod sistema {
    use super::*;
    use ksni::{Icon, MenuItem, ToolTip, Tray, TrayMethods, menu};

    #[derive(Clone)]
    struct Icone {
        e: Estado,
        toca: Sender<Toque>,
    }

    impl Icone {
        fn tocar(&self, t: Toque) {
            let _ = self.toca.send(t);
        }
    }

    fn pontos(i: image::RgbaImage) -> Icon {
        let (width, height) = (i.width() as i32, i.height() as i32);
        Icon { width, height, data: i.pixels().flat_map(|p| [p[3], p[0], p[1], p[2]]).collect() }
    }

    impl Tray for Icone {
        fn id(&self) -> String {
            "golive-rust".into()
        }
        fn title(&self) -> String {
            "Go Live Rust".into()
        }
        fn category(&self) -> ksni::Category {
            ksni::Category::Communications
        }
        fn icon_pixmap(&self) -> Vec<Icon> {
            [22, 32, 48].map(|l| pontos(self.e.icone(l))).into()
        }
        fn tool_tip(&self) -> ToolTip {
            ToolTip { title: self.e.dica().into(), ..Default::default() }
        }
        fn activate(&mut self, _: i32, _: i32, _: Option<String>) {
            self.tocar(Toque::Abrir);
        }
        fn menu(&self) -> Vec<MenuItem<Self>> {
            let linha = |l: Linha| {
                let Some(t) = l.toque else { return MenuItem::Separator };
                let label = l.nome.into();
                match l.marca {
                    Some(checked) => {
                        let activate = Box::new(move |i: &mut Self, _| i.tocar(t));
                        menu::CheckmarkItem { label, checked, activate, ..Default::default() }.into()
                    }
                    None => menu::StandardItem { label, activate: Box::new(move |i: &mut Self, _| i.tocar(t)), ..Default::default() }.into(),
                }
            };
            self.e.menu().into_iter().map(linha).collect()
        }
        fn tray_available(&self) {
            HA.store(true, Ordering::Relaxed);
        }
        fn tray_unavailable(&self, _: ksni::Error) -> bool {
            HA.store(false, Ordering::Relaxed);
            // O painel pode voltar.
            true
        }
    }

    pub fn rodar(e: Estado, toca: Sender<Toque>, ouve: Receiver<Estado>) -> anyhow::Result<()> {
        tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(async {
            let i = Icone { e, toca };
            let quem = match i.clone().spawn().await {
                Ok(q) => {
                    HA.store(true, Ordering::Relaxed);
                    q
                }
                // A barra pode aparecer depois do app, quando ele abre com o computador.
                Err(ksni::Error::NoWatcher | ksni::Error::NoHost) => i.assume_sni_available(true).spawn().await?,
                Err(e) => return Err(e.into()),
            };
            while let Ok(e) = ouve.recv_async().await {
                quem.update(|i| i.e = e).await;
            }
            quem.shutdown().await;
            Ok(())
        })
    }
}

#[cfg(windows)]
mod sistema {
    use super::*;
    use std::time::Duration;
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
        menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem},
    };
    use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage};

    const TOQUES: [Toque; 7] = [
        Toque::Abrir,
        Toque::Microfone,
        Toque::Ouvir,
        Toque::SairDaSala,
        Toque::Fundo,
        Toque::Partida,
        Toque::Fechar,
    ];

    fn desenho(e: &Estado) -> anyhow::Result<Icon> {
        let i = e.icone(32);
        Ok(Icon::from_rgba(i.into_raw(), 32, 32)?)
    }

    fn menu(e: &Estado) -> anyhow::Result<Box<Menu>> {
        let m = Menu::new();
        for l in e.menu() {
            let id = l.toque.map(|t| format!("{t:?}")).unwrap_or_default();
            match (l.toque, l.marca) {
                (None, _) => m.append(&PredefinedMenuItem::separator())?,
                (_, Some(v)) => m.append(&CheckMenuItem::with_id(id, l.nome, true, v, None))?,
                _ => m.append(&MenuItem::with_id(id, l.nome, true, None))?,
            }
        }
        Ok(Box::new(m))
    }

    pub fn rodar(e: Estado, toca: Sender<Toque>, ouve: Receiver<Estado>) -> anyhow::Result<()> {
        let t = toca.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            if let Some(q) = TOQUES.into_iter().find(|t| e.id.as_ref() == format!("{t:?}")) {
                let _ = t.send(q);
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                let _ = toca.send(Toque::Abrir);
            }
        }));
        let icone = TrayIconBuilder::new()
            .with_icon(desenho(&e)?)
            .with_tooltip(e.dica())
            .with_menu(menu(&e)?)
            .with_menu_on_left_click(false)
            .build()?;
        HA.store(true, Ordering::Relaxed);
        loop {
            // O ícone vive de mensagens do Windows entregues à linha que o criou.
            let mut m = MSG::default();
            // SAFETY: a estrutura é nossa e só esta linha a usa.
            while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            match ouve.recv_timeout(Duration::from_millis(50)) {
                Ok(e) => {
                    icone.set_icon(Some(desenho(&e)?))?;
                    icone.set_tooltip(Some(e.dica()))?;
                    icone.set_menu(Some(menu(&e)?));
                }
                Err(flume::RecvTimeoutError::Timeout) => {}
                Err(flume::RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_menu_acompanha_a_chamada() {
        let nomes = |e: &Estado| e.menu().into_iter().filter_map(|l| l.toque).collect::<Vec<_>>();
        let fora = Estado { fundo: true, ..Default::default() };
        assert_eq!(nomes(&fora), [Toque::Abrir, Toque::Fundo, Toque::Partida, Toque::Fechar]);
        let dentro = Estado { na_sala: true, mic: true, ..fora };
        assert_eq!(nomes(&dentro).len(), 7);
        assert_eq!(dentro.dica(), "Go Live Rust: em chamada, microfone ligado");
        assert_ne!(dentro.icone(32), Estado::default().icone(32), "a bolinha aparece na chamada");
    }
}
