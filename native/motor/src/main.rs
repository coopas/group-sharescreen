//! Prova de rede pelo terminal. Não mostra código de sala, token nem endereço de ninguém.

use anyhow::{Context, Result, bail};
use motor::{
    captura,
    conexao::Ice,
    encoder::{Fonte, FonteAudio},
    niveis::{Codec, por_nome},
    proto::Pessoa,
    receptor::Plateia,
    saida::{Destino, Saida},
    sessao::{Captcha, Config, Evento, Sessao, Tempos, repartir},
    transmissao::{self, Transmissao},
};
use std::{collections::HashMap, process::Stdio, sync::Arc, time::Duration};

const OFICIAL: &str = "wss://apigolive.nemtudo.me/ws";
/// Convidado não tem direito ao TURN do Go Live; só descobre o próprio endereço.
const STUN: &str = "stun://stun.l.google.com:19302";
const USO: &str = "uso: prova chamada|entrar|transmitir|assistir|falar --sala <nome> [--url <ws>] [--nome <nome>]
  transmitir: [--fonte tela|teste] [--som sistema|teste|nenhum] [--nivel 1080p60] [--texto sim] [--codec h264|av1]
  chamada: tudo de transmitir, e --voz sim (abre o microfone e toca a sala; --fonte nenhuma mostra só a voz)
  falar (toca som e abre o microfone): [--eco sim|nao]";

struct Opcoes {
    sala: String,
    url: String,
    nome: String,
    fonte: String,
    som: String,
    nivel: String,
    texto: bool,
    codec: Codec,
    eco: bool,
    voz: bool,
}

/// Os comandos de prova só entram na sala de prova; `chamada` é a pessoa entrando na sala que escolheu.
fn opcoes(mut args: impl Iterator<Item = String>, so_prova: bool) -> Result<Opcoes> {
    let (mut sala, mut url, mut nome) = (None, OFICIAL.to_owned(), "Prova Rust".to_owned());
    let (mut fonte, mut som, mut nivel, mut texto) = (
        "teste".to_owned(),
        "nenhum".to_owned(),
        "1080p60".to_owned(),
        false,
    );
    let (mut eco, mut voz, mut codec) = (true, false, Codec::H264);
    while let Some(a) = args.next() {
        let v = args.next().context(USO)?;
        match a.as_str() {
            "--sala" => sala = Some(v),
            "--url" => url = v,
            "--nome" => nome = v,
            "--fonte" => fonte = v,
            "--som" => som = v,
            "--nivel" => nivel = v,
            "--texto" => texto = v == "sim",
            "--codec" => {
                codec = match v.as_str() {
                    "h264" => Codec::H264,
                    "av1" => Codec::Av1,
                    _ => bail!(USO),
                }
            }
            "--eco" => eco = v == "sim",
            "--voz" => voz = v == "sim",
            _ => bail!(USO),
        }
    }
    let sala = sala.context(USO)?;
    if so_prova && url == OFICIAL && !sala.starts_with("priv-prova-rede-") {
        bail!("no servidor oficial, só em sala priv-prova-rede-NNNNNN");
    }
    Ok(Opcoes {
        sala,
        url,
        nome,
        fonte,
        som,
        nivel,
        texto,
        codec,
        eco,
        voz,
    })
}

/// Abre a janela oficial de captcha, que fica ao lado deste programa.
fn captcha() -> Captcha {
    Arc::new(|| {
        Box::pin(async {
            let janela = std::env::current_exe()?.with_file_name("golive-captcha");
            println!("abrindo a verificação do Go Live");
            let r = tokio::process::Command::new(janela)
                .args(["--action", "join_room", "--lang", "pt"])
                .stderr(Stdio::inherit())
                .kill_on_drop(true)
                .output()
                .await
                .context("golive-captcha não abriu; rode cargo build -p golive-captcha")?;
            if !r.status.success() {
                bail!("a verificação não terminou");
            }
            let v: serde_json::Value = serde_json::from_slice(&r.stdout)?;
            Ok(v["token"].as_str().context("sem token")?.to_owned())
        })
    })
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("chamada") => chamada(opcoes(args, false)?).await,
        Some("entrar") => entrar(opcoes(args, true)?).await,
        Some("transmitir") => transmitir(opcoes(args, true)?).await,
        Some("falar") => falar(opcoes(args, true)?).await,
        Some("assistir") => assistir(opcoes(args, true)?).await,
        _ => bail!(USO),
    }
}

fn config(o: &Opcoes) -> Config {
    Config {
        url: o.url.clone(),
        nome: o.nome.clone(),
        sala: o.sala.clone(),
        captcha: captcha(),
        tempos: Tempos::default(),
        conta: None,
        confirmar: false,
    }
}

/// Tela e voz na mesma entrada na sala.
async fn chamada(o: Opcoes) -> Result<()> {
    let tela = o.fonte != "nenhuma";
    if !tela && !o.voz {
        bail!("nada para enviar: escolha a tela, a voz ou as duas");
    }
    if o.voz && o.som == "sistema" {
        // O som do computador inclui a voz dos amigos: eles se ouviriam de volta.
        bail!("com a voz ligada, o som do computador fica desligado");
    }
    let imagem = if tela {
        Some(fonte_e_som(&o).await?)
    } else {
        None
    };
    // Antes do microfone, que procura nela o que foi tocado.
    let saida = if o.voz {
        Some(Arc::new(Saida::nova(Destino::Alto)?))
    } else {
        None
    };
    let (s, eventos) = Sessao::abrir(config(&o)).await?;
    let mut partes = repartir(eventos, 1 + tela as usize + 2 * o.voz as usize).into_iter();
    let mut parte = || partes.next().expect("uma parte para cada uso");
    let (mut novas, mut nomes) = (parte(), HashMap::new());
    let mut video = match imagem {
        Some((fonte, som)) => Some(Transmissao::abrir(
            s.clone(),
            parte(),
            envio(&o, "screen", Some(fonte), som)?,
        )?),
        None => None,
    };
    let (mut voz, mut _plateia) = (None, None);
    if let Some(saida) = saida {
        let p = Plateia::abrir(s.clone(), parte(), ice(), Tempos::default());
        p.tocar_em(saida);
        _plateia = Some(p);
        voz = Some(Transmissao::abrir(
            s.clone(),
            parte(),
            envio(&o, "mic", None, Some(FonteAudio::Microfone { eco: o.eco }))?,
        )?);
    }
    let r = loop {
        tokio::select! {
            e = novas.recv() => {
                let r = e.context("a sessão acabou").and_then(|e| narrar(e, &mut nomes));
                if r.is_err() {
                    break r;
                }
                continue;
            }
            _ = acabou(&mut video) => video = None,
            _ = acabou(&mut voz) => voz = None,
            _ = tokio::signal::ctrl_c() => break Ok(()),
        }
        if video.is_none() && voz.is_none() {
            break Err(anyhow::anyhow!("não sobrou nada para enviar"));
        }
    };
    s.sair().await;
    r
}

async fn acabou(t: &mut Option<Transmissao>) -> String {
    match t {
        Some(t) => t.fim().await,
        None => std::future::pending().await,
    }
}

/// Os motivos do servidor, para quem está usando.
fn explicar(motivo: &str) -> &str {
    match motivo {
        "limite-de-convidado" => {
            "acabou o tempo de transmissão de convidado. Entre com sua conta no site oficial"
        }
        m => m,
    }
}

fn ice() -> Ice {
    Ice {
        stun: Some(STUN.into()),
        ..Default::default()
    }
}

fn envio(
    o: &Opcoes,
    canal: &str,
    fonte: Option<Fonte>,
    som: Option<FonteAudio>,
) -> Result<transmissao::Opcoes> {
    Ok(transmissao::Opcoes {
        canal: canal.into(),
        fonte,
        som,
        escolhido: por_nome(&o.nivel).context("nível desconhecido")?,
        teto_kbps: None,
        texto: o.texto,
        codec: o.codec,
        ice: ice(),
        tempos: Tempos::default(),
        parados: Default::default(),
    })
}

async fn fonte_e_som(o: &Opcoes) -> Result<(Fonte, Option<FonteAudio>)> {
    let fonte = match o.fonte.as_str() {
        "teste" => Fonte::Teste,
        // Antes de entrar na sala: quem desiste de escolher não chega a aparecer.
        "tela" => {
            println!("escolha a tela na janela do sistema");
            Fonte::Tela {
                alvo: captura::escolher(true).await?,
                cursor: true,
            }
        }
        _ => bail!(USO),
    };
    let som = match o.som.as_str() {
        "nenhum" => None,
        "teste" => Some(FonteAudio::Teste),
        "sistema" => Some(FonteAudio::Sistema(Default::default())),
        _ => bail!(USO),
    };
    Ok((fonte, som))
}

async fn transmitir(o: Opcoes) -> Result<()> {
    let (fonte, som) = fonte_e_som(&o).await?;
    let (s, eventos) = Sessao::abrir(config(&o)).await?;
    let mut t = Transmissao::abrir(s.clone(), eventos, envio(&o, "screen", Some(fonte), som)?)?;
    let mut antes = usize::MAX;
    loop {
        let n = t.vivos();
        if n != antes {
            println!("conexões abertas: {n}");
            antes = n;
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            m = t.fim() => {
                s.sair().await;
                bail!("a transmissão parou: {m}");
            }
            _ = tokio::signal::ctrl_c() => {
                s.sair().await;
                println!("saí da sala");
                return Ok(());
            }
        }
    }
}

/// Conversa de verdade: abre o microfone e toca a sala na caixa de som.
async fn falar(o: Opcoes) -> Result<()> {
    // Antes do microfone, que procura nela o que foi tocado.
    let saida = Arc::new(Saida::nova(Destino::Alto)?);
    let (s, eventos) = Sessao::abrir(config(&o)).await?;
    let [a, b]: [_; 2] = repartir(eventos, 2).try_into().expect("duas partes");
    let p = Plateia::abrir(s.clone(), a, ice(), Tempos::default());
    p.tocar_em(saida);
    let mut t = Transmissao::abrir(
        s.clone(),
        b,
        envio(&o, "mic", None, Some(FonteAudio::Microfone { eco: o.eco }))?,
    )?;
    println!("microfone aberto; Ctrl+C sai");
    let r = tokio::select! {
        m = t.fim() => Err(anyhow::anyhow!("o microfone parou: {m}")),
        _ = tokio::signal::ctrl_c() => Ok(()),
    };
    s.sair().await;
    r
}

/// Recebe tudo o que a sala mostra e só conta: nada aparece nem toca neste computador.
async fn assistir(o: Opcoes) -> Result<()> {
    let (s, eventos) = Sessao::abrir(config(&o)).await?;
    let p = Plateia::abrir(s.clone(), eventos, ice(), Tempos::default());
    let mut antes: HashMap<(String, &str), (u64, f64)> = HashMap::new();
    let fim = tokio::signal::ctrl_c();
    tokio::pin!(fim);
    loop {
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            _ = &mut fim => {
                s.sair().await;
                println!("saí da sala");
                return Ok(());
            }
        }
        for x in p.pessoas().iter().filter(|x| x.aparece()) {
            for canal in ["screen", "camera", "mic"] {
                let Some(n) = p.numeros(&x.id, canal) else {
                    continue;
                };
                let a = antes
                    .insert((x.id.clone(), canal), (n.quadros, n.energia_audio))
                    .unwrap_or_default();
                let som = (n.energia_audio - a.1).max(0.0).sqrt();
                println!(
                    "{} {canal}: {} quadros/s, largura {}, som {som:.1}",
                    x.name,
                    n.quadros.saturating_sub(a.0),
                    n.largura
                );
            }
        }
    }
}

async fn entrar(o: Opcoes) -> Result<()> {
    let (s, mut eventos) = Sessao::abrir(config(&o)).await?;
    let mut nomes = HashMap::new();
    loop {
        let e = tokio::select! {
            e = eventos.recv() => e,
            _ = tokio::signal::ctrl_c() => {
                s.sair().await;
                println!("saí da sala");
                return Ok(());
            }
        };
        narrar(e.context("a sessão acabou")?, &mut nomes)?;
    }
}

/// Conta no terminal o que acontece na sala.
fn narrar(e: Evento, nomes: &mut HashMap<String, String>) -> Result<()> {
    match e {
        Evento::Entrou { pessoas, .. } => {
            *nomes = pessoas
                .into_iter()
                .filter(Pessoa::aparece)
                .map(|p| (p.id, p.name))
                .collect();
            println!("entrei; pessoas na sala: {}", nomes.len());
        }
        Evento::Chegou(p) if p.aparece() => {
            println!("chegou: {}", p.name);
            nomes.insert(p.id, p.name);
        }
        Evento::Saiu(id) => {
            if let Some(n) = nomes.remove(&id) {
                println!("saiu: {n}");
            }
        }
        Evento::Caiu => println!("a conexão caiu; tentando voltar"),
        Evento::Esperando { motivo, espera } => {
            println!(
                "não conectou ({motivo}); tento de novo em {} s",
                espera.as_secs()
            )
        }
        Evento::Negado(p) => println!("a sala não permite: {p}"),
        Evento::PararVideo(m) => println!("a tela parou: {}", explicar(&m)),
        Evento::Recusado(m) => bail!("o servidor recusou: {m}"),
        Evento::Anuncio(true) => {
            println!("a tela pausou para um anúncio, que este programa não mostra: use o app")
        }
        _ => {}
    }
    Ok(())
}
