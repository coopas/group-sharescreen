pub mod adaptacao;
pub mod anuncio;
pub mod api;
pub mod atento;
pub mod atualiza;
pub mod captura;
pub mod computador;
pub mod conexao;
pub mod diario;
pub mod emissor;
pub mod encoder;
mod espaco;
mod folego;
pub mod hub;
pub mod links;
#[cfg(target_os = "linux")]
pub mod medidor;
pub mod niveis;
pub mod partida;
pub mod placa;
pub mod proto;
pub mod receptor;
pub mod rede;
pub mod ritmo;
pub mod saida;
pub mod saude;
pub mod sessao;
pub mod transmissao;
pub mod unico;

/// Quem mede o processo inteiro não pode dividir a vez com quem codifica.
#[cfg(test)]
pub(crate) static VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Um pânico com a tranca na mão não pode derrubar as outras linhas: dentro do GStreamer isso fecha o app.
pub(crate) trait Trancar<T> {
    fn trancar(&self) -> std::sync::MutexGuard<'_, T>;
}

impl<T> Trancar<T> for std::sync::Mutex<T> {
    fn trancar(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
pub(crate) mod de_mentira {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        time::Duration,
    };

    /// Servidor HTTP local: recebe o próprio endereço e o pedido inteiro, devolve o código e o corpo.
    pub fn servidor(responde: impl Fn(&str, &str) -> (u16, Vec<u8>) + Send + 'static) -> String {
        let t = TcpListener::bind("127.0.0.1:0").unwrap();
        let eu = format!("http://{}", t.local_addr().unwrap());
        let base = eu.clone();
        std::thread::spawn(move || {
            for mut c in t.incoming().flatten() {
                let _ = c.set_read_timeout(Some(Duration::from_millis(80)));
                let (mut tudo, mut b) = (vec![], [0; 4096]);
                while let Ok(n @ 1..) = c.read(&mut b) {
                    tudo.extend_from_slice(&b[..n]);
                }
                let (codigo, corpo) = responde(&base, &String::from_utf8_lossy(&tudo));
                let _ = write!(c, "HTTP/1.1 {codigo} x\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", corpo.len());
                let _ = c.write_all(&corpo);
            }
        });
        eu
    }
}
