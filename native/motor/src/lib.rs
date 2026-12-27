pub mod adaptacao;
pub mod anuncio;
pub mod api;
pub mod captura;
pub mod computador;
pub mod conexao;
pub mod emissor;
pub mod encoder;
mod espaco;
pub mod hub;
pub mod links;
#[cfg(target_os = "linux")]
pub mod medidor;
pub mod niveis;
pub mod placa;
pub mod proto;
pub mod receptor;
pub mod rede;
pub mod ritmo;
pub mod saida;
pub mod sessao;
pub mod transmissao;

/// Quem mede o processo inteiro não pode dividir a vez com quem codifica.
#[cfg(test)]
pub(crate) static VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());
