//! Mede uma linha da tabela de metas e imprime: cpu% memóriaMB placa% e o que passou por aqui.
//! Uso: medir <fonte|um|seis|assistir|quatro> <segundos> <tela.h264> <camera.h264>

use anyhow::{Context, Result, bail, ensure};
use motor::{
    conexao::Ice,
    encoder::{Codificador, Fonte, FonteAudio},
    hub::Hub,
    medidor::medir,
    niveis::por_nome,
    receptor::Plateia,
    saida::{Destino, Saida},
    sessao::*,
    transmissao::{Opcoes, Transmissao},
};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};
use tokio::time::sleep;

const EU: &str = "Medido";
const SALA: &str = "medida";
const AQUECER: Duration = Duration::from_secs(10);

struct Filho(Child);

impl Drop for Filho {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn ao_lado(nome: &str) -> Result<Command> {
    Ok(Command::new(std::env::current_exe()?.with_file_name(nome)))
}

#[tokio::main]
async fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [caso, segundos, tela, camera] = a.as_slice() else {
        bail!("uso: medir <caso> <segundos> <tela> <camera>")
    };
    let segundos: u64 = segundos.parse()?;
    if caso == "fonte" {
        let _c = Codificador::novo(
            Fonte::Arquivo(tela.into()),
            &[por_nome("1080p60").expect("nível")],
            Hub::novo(1),
        )?;
        sleep(AQUECER).await;
        mostrar(caso, segundos, String::new).await;
        return Ok(());
    }
    // Cada linha: o que as outras pessoas fazem e o que eu faço.
    let (t, c) = (format!("tela={tela}"), format!("camera={camera}"));
    let (gente, eu): (Vec<String>, &[&str]) = match caso.as_str() {
        "um" => (vec!["ve".into()], &["screen"]),
        "seis" => (
            ["1080p60", "1080p60", "720p60", "720p60", "576p30", "576p30"]
                .map(|n| format!("ve={n}"))
                .into(),
            &["screen"],
        ),
        "assistir" => (vec![format!("{t}+{c}"), c.clone(), c.clone()], &["ve"]),
        "quatro" => (
            vec![
                format!("ve+mic+{t}+{c}"),
                format!("ve+mic+{c}"),
                format!("ve+mic+{c}"),
            ],
            &["screen", "camera", "mic", "ve"],
        ),
        _ => bail!("caso desconhecido"),
    };
    let mut servidor = Filho(ao_lado("servidor-falso")?.stdout(Stdio::piped()).spawn()?);
    let mut porta = String::new();
    BufReader::new(servidor.0.stdout.take().context("sem saída")?).read_line(&mut porta)?;
    let url = format!("ws://127.0.0.1:{}/ws", porta.trim());

    let config = Config {
        conta: None,
        confirmar: false,
        url: url.clone(),
        nome: EU.into(),
        sala: SALA.into(),
        captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
        tempos: Tempos::default(),
    };
    let (s, eventos) = Sessao::abrir(config).await?;
    let saida = Arc::new(Saida::nova(Destino::Nenhum)?);
    let mut plateia = None;
    let mut envios = vec![];
    for (papel, eventos) in eu.iter().zip(repartir(eventos, eu.len())) {
        let (fonte, som, nivel) = match *papel {
            "ve" => {
                let p = Plateia::abrir(s.clone(), eventos, Ice::default(), Tempos::default());
                p.tocar_em(saida.clone());
                plateia = Some(p);
                continue;
            }
            "mic" => (None, Some(FonteAudio::TesteVoz), "1080p60"),
            "camera" => (Some(Fonte::Arquivo(camera.into())), None, "720p30"),
            _ => (
                Some(Fonte::Arquivo(tela.into())),
                Some(FonteAudio::Teste),
                "1080p60",
            ),
        };
        let o = Opcoes {
            canal: (*papel).into(),
            fonte,
            som,
            escolhido: por_nome(nivel).expect("nível da tabela"),
            teto_kbps: None,
            texto: false,
            codec: Default::default(),
            ice: Ice::default(),
            tempos: Tempos::default(),
            parados: Default::default(),
        };
        envios.push((*papel, Transmissao::abrir(s.clone(), eventos, o)?));
    }
    let _gente = Filho(
        ao_lado("gente")?
            .args([url.as_str(), SALA, EU])
            .args(&gente)
            .spawn()?,
    );
    sleep(AQUECER).await;

    let passou = || {
        let mut v: Vec<(String, u64)> = vec![];
        for (canal, t) in &envios {
            v.extend(
                (0..3)
                    .map(|n| (format!("envia {canal}/{n}"), t.codificados(n)))
                    .filter(|x| x.1 > 0),
            );
            v.push((format!("som {canal}"), t.som_codificado()));
        }
        if let Some(p) = &plateia {
            for x in p.pessoas() {
                for canal in ["screen", "camera"] {
                    if let Some(n) = p.numeros(&x.id, canal) {
                        v.push((format!("recebe {canal} {}", x.name), n.quadros));
                    }
                }
            }
        }
        v
    };
    let antes: std::collections::HashMap<_, _> = passou().into_iter().collect();
    let ligados = envios.iter().map(|e| e.1.ligados()).sum::<usize>()
        + plateia.as_ref().map_or(0, |p| p.ligados());
    let certo = match caso.as_str() {
        "um" => 1,
        "seis" => 6,
        "assistir" => 4,
        _ => 3 * 3 + 7,
    };
    ensure!(ligados == certo, "{ligados} ligações, eram {certo}");
    mostrar(caso, segundos, || {
        let mut v: Vec<_> = passou()
            .into_iter()
            .map(|(k, n)| (n - antes.get(&k).unwrap_or(&0), k))
            .filter(|x| x.0 > 0)
            .collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        v.iter()
            .map(|(n, k)| format!("{k} {:.0}/s", *n as f64 / segundos as f64))
            .collect::<Vec<_>>()
            .join(", ")
    })
    .await;
    Ok(())
}

async fn mostrar(caso: &str, segundos: u64, passou: impl FnOnce() -> String) {
    let m = tokio::task::spawn_blocking(move || medir(segundos))
        .await
        .expect("medidor");
    println!(
        "{caso} {:.1} {} {:.1} {}",
        m.cpu_pct,
        m.pss_mb,
        m.gpu_pct,
        passou()
    );
}
