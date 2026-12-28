//! O que mostrar: uma tela ou uma janela. Quem escolhe é sempre a pessoa.

#[cfg(target_os = "linux")]
pub use linux::{Alvo, Lembranca, escolher};
#[cfg(windows)]
pub use windows::{Alvo, Lembranca, escolher, opcoes};

/// Quem espera a pessoa parar pelo sistema. Soltar desiste de esperar e solta a captura: esquecido, ele a segurava, e
/// o sistema continuava gravando a tela depois de a transmissão parar.
pub struct Vigia(tokio::task::JoinHandle<()>);

impl Drop for Vigia {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Lembranca {
    pub fn vigiar(self, avisa: impl FnOnce() + Send + 'static) -> Vigia {
        Vigia(tokio::spawn(async move {
            self.fechar().await;
            avisa();
        }))
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use anyhow::{Context, Result};
    use ashpd::desktop::{
        PersistMode, Session,
        screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType},
    };
    use std::{
        os::fd::{AsRawFd, OwnedFd},
        sync::Arc,
        time::Duration,
    };

    /// O que a pessoa escolheu na janela do sistema.
    pub struct Alvo {
        fd: OwnedFd,
        escolha: Arc<Escolhida>,
    }

    struct Escolhida {
        no: u32,
        portal: Screencast,
        /// A captura termina quando a sessão fecha.
        sessao: Option<Session<Screencast>>,
        /// O último a soltar a captura pode ser uma linha do GStreamer, que não sabe fechar a sessão sozinha.
        onde: tokio::runtime::Handle,
    }

    impl Alvo {
        pub(crate) fn fonte(&self, repetir: Duration, _fps: u32, _cursor: bool) -> String {
            format!(
                "pipewiresrc fd={} path={} do-timestamp=true keepalive-time={}",
                self.fd.as_raw_fd(),
                self.escolha.no,
                repetir.as_millis()
            )
        }

        pub fn lembrar(&self) -> Lembranca {
            Lembranca(self.escolha.clone())
        }
    }

    /// A escolha da pessoa, para mostrar a mesma tela de novo sem perguntar.
    #[derive(Clone)]
    pub struct Lembranca(Arc<Escolhida>);

    impl Lembranca {
        /// Termina quando a pessoa manda parar pelo sistema.
        pub(super) async fn fechar(self) {
            use futures_util::StreamExt;
            if let Some(s) = &self.0.sessao
                && let Ok(mut fechou) = s.receive_closed().await
            {
                fechou.next().await;
                return;
            }
            std::future::pending().await
        }

        /// Cada captura precisa da sua ligação com o sistema.
        pub async fn abrir(self) -> Result<Alvo> {
            let sessao = self.0.sessao.as_ref().context("a captura já terminou")?;
            let fd = self.0.portal.open_pipe_wire_remote(sessao, Default::default()).await?;
            Ok(Alvo { fd, escolha: self.0 })
        }
    }

    impl Drop for Escolhida {
        /// Tira o aviso de "tela sendo compartilhada" do sistema.
        fn drop(&mut self) {
            if let Some(s) = self.sessao.take() {
                self.onde.spawn(async move { drop(s.close().await) });
            }
        }
    }

    pub async fn escolher(cursor: bool) -> Result<Alvo> {
        let portal = Screencast::new()
            .await
            .context("o sistema não oferece captura de tela")?;
        let sessao = portal.create_session(Default::default()).await?;
        // Nem todo sistema sabe esconder o cursor; aí ele aparece.
        let sabe = portal.available_cursor_modes().await.unwrap_or_default();
        let modo = if !cursor && sabe.contains(CursorMode::HIDDEN) { CursorMode::HIDDEN } else { CursorMode::EMBEDDED };
        let pedido = SelectSourcesOptions::default()
            .set_cursor_mode(modo)
            .set_sources(SourceType::MONITOR | SourceType::WINDOW)
            .set_multiple(false)
            .set_persist_mode(PersistMode::DoNot);
        portal.select_sources(&sessao, pedido).await?;
        let escolha = portal
            .start(&sessao, None, Default::default())
            .await?
            .response()
            .context("nenhuma tela escolhida")?;
        let no = escolha
            .streams()
            .first()
            .context("nenhuma tela escolhida")?
            .pipe_wire_node_id();
        Lembranca(Arc::new(Escolhida { no, portal, sessao: Some(sessao), onde: tokio::runtime::Handle::current() })).abrir().await
    }
}

#[cfg(all(test, target_os = "linux"))]
mod testes {
    use super::*;
    use std::{path::Path, time::Duration};

    /// Precisa do portal de mentira: `dbus-run-session motor/tests/portal.sh`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "precisa do portal de mentira"]
    async fn parar_fecha_a_captura_do_sistema() {
        let marca = std::env::var("PORTAL_FECHOU").unwrap();
        let fechou = || Path::new(&marca).exists();
        let alvo = escolher(true).await.unwrap();
        let guardada = alvo.lembrar();
        let vigia = guardada.clone().vigiar(|| ());
        tokio::time::sleep(Duration::from_millis(300)).await;
        // Quem solta por último não é do tokio, como o GStreamer.
        std::thread::spawn(move || drop(alvo)).join().unwrap();
        drop(guardada);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!fechou(), "o vigia ainda segura a captura");
        drop(vigia);
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if fechou() {
                return;
            }
        }
        panic!("o sistema continuou capturando");
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "precisa do portal de mentira"]
    async fn a_ultima_ponta_fora_do_tokio_tambem_fecha() {
        let marca = std::env::var("PORTAL_FECHOU").unwrap();
        let alvo = escolher(true).await.unwrap();
        std::thread::spawn(move || drop(alvo)).join().unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(Path::new(&marca).exists(), "o sistema continuou capturando");
    }
}

#[cfg(windows)]
mod windows {
    use anyhow::{Context, Result};
    use std::time::Duration;
    use windows::{
        Win32::{
            Foundation::{HWND, LPARAM, TRUE},
            Graphics::{
                Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
                Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
            },
            System::Threading::GetCurrentProcessId,
            UI::WindowsAndMessaging::{
                EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
            },
        },
        core::BOOL,
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Alvo {
        Monitor(u64),
        Janela(u64),
    }

    impl Alvo {
        pub fn lembrar(&self) -> Lembranca {
            Lembranca(*self)
        }

        pub(crate) fn fonte(&self, _repetir: Duration, fps: u32, cursor: bool) -> String {
            // A captura do Windows repete a tela parada sozinha, no ritmo pedido.
            let que = match self {
                Alvo::Monitor(h) => format!("monitor-handle={h}"),
                Alvo::Janela(h) => format!("window-handle={h} capture-api=wgc"),
            };
            format!(
                "d3d11screencapturesrc {que} show-cursor={cursor} do-timestamp=true ! video/x-raw(memory:D3D11Memory),framerate={fps}/1"
            )
        }
    }

    #[derive(Clone)]
    pub struct Lembranca(Alvo);

    impl Lembranca {
        pub async fn abrir(self) -> Result<Alvo> {
            Ok(self.0)
        }

        /// Aqui quem avisa é a própria captura.
        pub(super) async fn fechar(self) {
            std::future::pending().await
        }
    }

    /// Telas primeiro, depois as janelas abertas, com o nome que a pessoa reconhece.
    pub fn opcoes() -> Vec<(String, Alvo)> {
        let mut telas: Vec<u64> = vec![];
        let mut janelas: Vec<(String, Alvo)> = vec![];
        // SAFETY: as duas chamadas usam o ponteiro só até voltarem, e os vetores vivem mais que elas.
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(tela), LPARAM(&raw mut telas as isize));
            let _ = EnumWindows(Some(janela), LPARAM(&raw mut janelas as isize));
        }
        let telas = telas
            .into_iter()
            .enumerate()
            .map(|(i, h)| (format!("Tela {}{}", i + 1, tamanho(h)), Alvo::Monitor(h)));
        telas.chain(janelas).collect()
    }

    fn tamanho(h: u64) -> String {
        let mut i = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `i` tem o tamanho declarado em `cbSize`.
        if !unsafe { GetMonitorInfoW(HMONITOR(h as *mut _), &mut i) }.as_bool() {
            return String::new();
        }
        let r = i.rcMonitor;
        format!(" ({}×{})", r.right - r.left, r.bottom - r.top)
    }

    unsafe extern "system" fn tela(
        h: HMONITOR,
        _: HDC,
        _: *mut windows::Win32::Foundation::RECT,
        p: LPARAM,
    ) -> BOOL {
        // SAFETY: `p` é o vetor de `opcoes`.
        unsafe { &mut *(p.0 as *mut Vec<u64>) }.push(h.0 as u64);
        TRUE
    }

    unsafe extern "system" fn janela(h: HWND, p: LPARAM) -> BOOL {
        let (mut titulo, mut dono, mut escondida) = ([0u16; 200], 0u32, 0u32);
        // SAFETY: todos os destinos são desta função e têm o tamanho informado.
        let n = unsafe {
            GetWindowThreadProcessId(h, Some(&mut dono));
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut escondida).cast(), 4);
            if !IsWindowVisible(h).as_bool()
                || IsIconic(h).as_bool()
                || escondida != 0
                || dono == GetCurrentProcessId()
            {
                return TRUE;
            }
            GetWindowTextW(h, &mut titulo)
        };
        if n > 0 {
            let nome = String::from_utf16_lossy(&titulo[..n as usize]);
            // SAFETY: `p` é o vetor de `opcoes`.
            unsafe { &mut *(p.0 as *mut Vec<(String, Alvo)>) }
                .push((nome, Alvo::Janela(h.0 as u64)));
        }
        TRUE
    }

    /// Sem janela para perguntar: a primeira tela.
    pub async fn escolher(_: bool) -> Result<Alvo> {
        opcoes()
            .into_iter()
            .next()
            .map(|(_, a)| a)
            .context("nenhuma tela encontrada")
    }
}
