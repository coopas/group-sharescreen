mod comum;

use comum::{NAV, Navegador, SALA, UM_POR_VEZ, relatorio, s, servidor::Servidor};
use motor::{
    conexao::Ice,
    receptor::{Numeros, Plateia},
    saida::{Destino, Saida},
    sessao::*,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Duration};
use tokio::time::{Instant, sleep};

async fn assistir(serv: &Servidor, tempos: Tempos) -> Plateia {
    let config = Config {
        conta: None,
        confirmar: false,
        url: serv.url(),
        nome: "Prova Rust".into(),
        sala: SALA.into(),
        captcha: Arc::new(|| Box::pin(async { Ok("ficha".into()) })),
        tempos,
    };
    let (sessao, eventos) = Sessao::abrir(config).await.unwrap();
    Plateia::abrir(sessao, eventos, Ice::default(), tempos)
}

fn ver(p: &Plateia, canal: &str) -> Option<Numeros> {
    let id = p.pessoas().into_iter().find(|x| x.name == NAV)?.id;
    p.numeros(&id, canal)
}

/// Os números do canal, quando atenderem à condição.
async fn numeros(
    p: &Plateia,
    canal: &str,
    limite: Duration,
    f: impl Fn(&Numeros) -> bool,
) -> Numeros {
    let fim = Instant::now() + limite;
    loop {
        let n = ver(p, canal);
        if let Some(n) = n.clone().filter(&f) {
            return n;
        }
        assert!(Instant::now() < fim, "não chegou lá em {limite:?}: {n:?}");
        sleep(Duration::from_millis(50)).await;
    }
}

fn sinais(serv: &Servidor, tipo: &str) -> Vec<Value> {
    serv.recebidas("signal")
        .into_iter()
        .map(|v| v["data"].clone())
        .filter(|d| d["kind"] == tipo)
        .collect()
}

fn resposta(serv: &Servidor) -> String {
    sinais(serv, "answer").last().unwrap()["sdp"]["sdp"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn recebe_tela_do_chrome() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "&envia=screen");
    // O Chrome começa pequeno e aumenta conforme mede a rede.
    numeros(&p, "screen", s(30), |n| {
        n.largura == 1280 && n.energia_audio > 0.0
    })
    .await;
    let antes = ver(&p, "screen").unwrap();
    sleep(s(6)).await;
    let n = ver(&p, "screen").unwrap();
    let fps = (n.quadros - antes.quadros) as f64 / 6.0;
    println!("{fps:.1} quadros/s, {n:?}");
    assert!(fps >= 25.0, "{fps:.1} quadros/s");
    assert!(n.decodificador.starts_with("va"), "{n:?}");
    assert_eq!(n.canais, 2);

    // A oferta pediu estéreo, e o H.264 vem primeiro.
    let r = resposta(&serv);
    assert!(
        r.lines()
            .any(|l| l.starts_with("a=fmtp:") && l.contains("stereo=1")),
        "mono:\n{r}"
    );
    let m = r.lines().find(|l| l.starts_with("m=video")).unwrap();
    let primeiro = m.split(' ').nth(3).unwrap();
    assert!(
        r.contains(&format!("a=rtpmap:{primeiro} H264/90000")),
        "{m}\n{r}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn recebe_microfone() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "&envia=mic");
    let n = numeros(&p, "mic", s(20), |n| n.energia_audio > 0.0).await;
    println!("{n:?}");
    assert_eq!((n.canais, n.quadros), (1, 0));
    assert!(
        sinais(&serv, "quality").is_empty(),
        "microfone não tem qualidade de imagem"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn oferta_nova_descarta_a_antiga() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "&envia=screen");
    let antes = numeros(&p, "screen", s(20), |n| n.quadros > 60).await;
    serv.mandar(NAV, json!({"type":"teste","oferecer":true}));
    numeros(&p, "screen", s(5), |n| {
        n.quadros > 0 && n.quadros < antes.quadros
    })
    .await;
    assert_eq!(p.vivos(), 1);
    assert_eq!(sinais(&serv, "answer").len(), 2);
    assert!(sinais(&serv, "resume").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn reinicio_de_ice_do_site_recupera() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "&envia=screen");
    let antes = numeros(&p, "screen", s(20), |n| n.quadros > 60).await;
    let t0 = Instant::now();
    serv.mandar(
        NAV,
        json!({"type":"teste","oferecer":true,"iceRestart":true}),
    );
    numeros(&p, "screen", s(10), |n| {
        n.quadros > 0 && n.quadros < antes.quadros
    })
    .await;
    println!("voltou em {:?}", t0.elapsed());
    assert!(t0.elapsed() < s(5), "{:?}", t0.elapsed());
    assert_eq!((p.vivos(), sinais(&serv, "resume").len()), (1, 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn candidato_antes_da_oferta_e_guardado() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    serv.modo(|m| m.atrasar_oferta = true);
    let p = assistir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "&envia=screen");
    numeros(&p, "screen", s(20), |n| n.quadros > 10).await;
    assert!(
        sinais(&serv, "resume").is_empty(),
        "só ligou na segunda tentativa"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn qualidade_repetida() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(
        &serv,
        Tempos {
            repetir_qualidade: s(1),
            ..Tempos::default()
        },
    )
    .await;
    let _n = Navegador::abrir(&serv, NAV, "&envia=screen");
    numeros(&p, "screen", s(20), |n| n.quadros > 0).await;
    let n = sinais(&serv, "quality").len();
    assert!(n >= 1, "a primeira vai com a faixa nova");
    sleep(s(4)).await;
    let q = sinais(&serv, "quality");
    assert!((3..=5).contains(&(q.len() - n)), "{} em 4 s", q.len() - n);
    assert_eq!(
        (&q[0]["tier"], &q[0]["idle"]),
        (&json!("1080p60"), &Value::Null)
    );
    p.qualidade(
        &p.pessoas()[0].id,
        "screen",
        motor::niveis::por_nome("576p30").unwrap(),
        true,
    );
    sleep(Duration::from_millis(300)).await;
    let q = sinais(&serv, "quality");
    let ultimo = q.last().unwrap();
    assert_eq!(
        (&ultimo["tier"], &ultimo["idle"]),
        (&json!("576p30"), &json!(true)),
        "mudança vai na hora"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn sem_oferta_boa_pede_de_novo() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    serv.modo(|m| m.engolir_resposta = true);
    let p = assistir(
        &serv,
        Tempos {
            conectar: s(2),
            ..Tempos::default()
        },
    )
    .await;
    let _n = Navegador::abrir(&serv, NAV, "&envia=screen");
    while sinais(&serv, "resume").is_empty() {
        sleep(Duration::from_millis(50)).await;
    }
    serv.modo(|m| m.engolir_resposta = false);
    numeros(&p, "screen", s(20), |n| n.quadros > 10).await;
    assert_eq!(p.vivos(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn som_da_sala_passa_pela_mesa() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(&serv, Tempos::default()).await;
    let saida = Arc::new(Saida::nova(Destino::Nenhum).unwrap());
    p.tocar_em(saida.clone());
    let _n = Navegador::abrir(&serv, NAV, "&envia=mic");
    numeros(&p, "mic", s(20), |n| n.energia_audio > 1.0).await;
    sleep(s(1)).await;
    let antes = saida.energia();
    sleep(s(2)).await;
    // O tom da página tem energia constante: um segundo inteiro de som, sem buracos.
    let (na_mesa, por_s) = (saida.energia(), (saida.energia() - antes) / 2.0);
    println!("{na_mesa:.0} no total, {por_s:.0} por segundo");
    assert!(por_s > 1000.0, "{por_s}");
}

#[tokio::test(flavor = "multi_thread")]
async fn quem_transmite_sabe_a_banda_que_tem() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let _p = assistir(&serv, Tempos::default()).await;
    let _n = Navegador::abrir(&serv, NAV, "&envia=screen");
    // Sem a nossa medição o navegador sobe às cegas de 0,3 Mbps e passa 20 s mandando imagem borrada.
    let r = relatorio(&serv, NAV, s(8), |r| {
        r["envia_banda"].as_f64() > Some(1_500_000.0)
    })
    .await;
    println!(
        "{} bits/s, largura {}",
        r["envia_banda"], r["envia_largura"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_janela_recebe_a_imagem_no_tamanho_do_quadro() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(&serv, Tempos::default()).await;
    let vistas: Arc<std::sync::Mutex<Vec<(u32, u32, bool)>>> = Default::default();
    let v = vistas.clone();
    p.mostrar_em(Arc::new(move |_id, canal, i: motor::receptor::Imagem| {
        assert_eq!(canal, "screen");
        assert_eq!(i.bgra.len(), (i.largura * i.altura * 4) as usize);
        let cheia = i.bgra.chunks(4).any(|p| p[..3] != i.bgra[..3]);
        v.lock().unwrap().push((i.largura, i.altura, cheia));
    }));
    let _n = Navegador::abrir(&serv, NAV, "&envia=screen");
    numeros(&p, "screen", s(30), |n| n.largura == 1280).await;
    let id = p.pessoas().into_iter().find(|x| x.name == NAV).unwrap().id;
    p.tamanho(&id, "screen", 640, 640);
    sleep(s(1)).await;
    vistas.lock().unwrap().clear();
    sleep(s(4)).await;
    let v = vistas.lock().unwrap().clone();
    assert!(v.len() >= 90, "{} quadros em 4 s", v.len());
    assert_eq!(
        v.last(),
        Some(&(640, 360, true)),
        "cabe no quadro sem esticar"
    );
    p.tamanho(&id, "screen", 4000, 4000);
    sleep(s(1)).await;
    assert_eq!(
        vistas.lock().unwrap().last(),
        Some(&(1280, 720, true)),
        "nunca maior que o original"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn volume_muda_o_que_toca_e_nao_quem_fala() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(&serv, Tempos::default()).await;
    let saida = Arc::new(Saida::nova(Destino::Nenhum).unwrap());
    p.tocar_em(saida.clone());
    let _n = Navegador::abrir(&serv, NAV, "&envia=mic");
    numeros(&p, "mic", s(20), |n| n.energia_audio > 1.0).await;
    let id = p.pessoas().into_iter().find(|x| x.name == NAV).unwrap().id;
    p.volume(&id, "mic", 0.0);
    sleep(s(1)).await;
    let (tocou, falou) = (saida.energia(), ver(&p, "mic").unwrap().energia_audio);
    sleep(s(4)).await;
    assert_eq!(saida.energia(), tocou, "mudo não toca");
    assert!(
        ver(&p, "mic").unwrap().energia_audio > falou,
        "mas continua marcado como falando"
    );
    p.volume(&id, "mic", 1.0);
    sleep(s(4)).await;
    assert!(saida.energia() > tocou);
}

/// Cada oferta aceita custa uma conexão inteira: só entra o que o app mostra, de quem está na sala.
#[tokio::test(flavor = "multi_thread")]
async fn oferta_estranha_nao_abre_conexao() {
    let _um = UM_POR_VEZ.lock().await;
    let serv = Servidor::abrir("127.0.0.1", 0).await.unwrap();
    let p = assistir(&serv, Tempos::default()).await;
    let sdp = "v=0\r\no=- 1 1 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\n";
    for i in 0..60 {
        for (de, canal) in [("fantasma", "screen".to_owned()), ("fantasma", format!("canal-{i}"))] {
            serv.mandar(
                "Prova Rust",
                json!({"type":"signal","from":de,"data":{"channel":canal,"role":"broadcaster","kind":"offer","sdp":{"type":"offer","sdp":sdp}}}),
            );
        }
    }
    sleep(s(1)).await;
    assert_eq!(p.vivos(), 0);
}
