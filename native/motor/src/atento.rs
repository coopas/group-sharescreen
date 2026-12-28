//! Durante a chamada, pede ao Windows que não deixe o app em segundo plano mais lento. Com um jogo na frente, o
//! sistema atrasa os temporizadores e dá menos processador a quem ficou atrás, e a chamada engasga nos dois lados.

/// Vale enquanto existir.
pub struct Atento(());

impl Atento {
    pub fn novo() -> Self {
        #[cfg(windows)]
        janelas::ligar(true);
        Self(())
    }
}

impl Drop for Atento {
    fn drop(&mut self) {
        #[cfg(windows)]
        janelas::ligar(false);
    }
}

#[cfg(windows)]
mod janelas {
    use windows::Win32::{
        Media::{timeBeginPeriod, timeEndPeriod},
        System::Threading::{
            ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, NORMAL_PRIORITY_CLASS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
            PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetPriorityClass, SetProcessInformation,
        },
    };

    pub fn ligar(sim: bool) {
        let tudo = PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
        // Controlar e não ligar quer dizer "nunca"; não controlar devolve a decisão ao Windows.
        let mut e = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: if sim { tudo } else { 0 },
            StateMask: 0,
        };
        // SAFETY: vale só para este processo, e `e` tem o tamanho informado. Windows antigo recusa e segue igual.
        unsafe {
            let eu = GetCurrentProcess();
            let _ = SetProcessInformation(eu, ProcessPowerThrottling, (&raw mut e).cast(), size_of_val(&e) as u32);
            let _ = SetPriorityClass(eu, if sim { ABOVE_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS });
            if sim { timeBeginPeriod(1) } else { timeEndPeriod(1) };
        }
    }
}

#[cfg(all(test, windows))]
mod testes {
    use std::time::{Duration, Instant};

    /// Sem isto, cada espera curta vira 15 ms ou mais.
    #[tokio::test]
    async fn esperas_curtas_sao_curtas_na_chamada() {
        async fn dez() -> Duration {
            let t = Instant::now();
            for _ in 0..10 {
                tokio::time::sleep(Duration::from_millis(4)).await;
            }
            t.elapsed() / 10
        }
        let antes = dez().await;
        let _a = super::Atento::novo();
        let depois = dez().await;
        println!("4 ms viram {antes:?} fora da chamada e {depois:?} nela");
        assert!(depois < Duration::from_millis(9), "{depois:?}");
        let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        use std::os::windows::io::AsRawSocket;
        use windows::Win32::Networking::WinSock::{SO_RCVBUF, SOCKET, SOL_SOCKET, getsockopt};
        let (mut v, mut n) = (0i32, 4i32);
        // SAFETY: `v` tem os 4 bytes informados em `n`.
        unsafe { getsockopt(SOCKET(s.as_raw_socket() as usize), SOL_SOCKET, SO_RCVBUF, windows::core::PSTR((&raw mut v).cast()), &mut n) };
        println!("o Windows guarda {v} bytes por soquete de fábrica");
    }
}
