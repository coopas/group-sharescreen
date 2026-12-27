//! O servidor de mentira dos testes, sozinho em um processo.

#[path = "../../tests/comum/servidor.rs"]
mod servidor;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut porta, mut endereco) = (0, "127.0.0.1".to_owned());
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let v = args.next().ok_or("falta o valor")?;
        match a.as_str() {
            "--porta" => porta = v.parse()?,
            "--endereco" => endereco = v,
            _ => return Err("uso: servidor-falso [--porta N] [--endereco IP]".into()),
        }
    }
    let s = servidor::Servidor::abrir(&endereco, porta).await?;
    println!("{}", s.porta);
    std::future::pending().await
}
