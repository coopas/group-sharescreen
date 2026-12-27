use gstreamer as gst;
use prova::{encoder::*, hub::*, niveis::por_nome};
use std::time::{Duration, Instant};

/// Horário marcado e hora de chegada de cada quadro, no relógio comum.
fn colher(a: &Assinatura, tempo: Duration) -> Vec<(i64, i64, bool)> {
    let (fila, fim) = (a.receber(), Instant::now() + tempo);
    let mut v = vec![];
    while let Ok(q) = fila.recv_deadline(fim) {
        v.push((q.dados.pts().unwrap().mseconds() as i64, agora().mseconds() as i64, q.chave));
    }
    v
}

/// Cada quadro tem de chegar logo depois da hora marcada nele, mesmo que o codificador nasça tarde.
fn no_relogio(v: &[(i64, i64, bool)], quem: &str) {
    for (marcado, chegou, _) in &v[5..] {
        let atraso = chegou - marcado;
        assert!((0..150).contains(&atraso), "{quem}: marcado {marcado} ms, chegou {chegou} ms");
    }
}

#[test]
fn horario_do_quadro_e_o_do_relogio_comum() {
    gst::init().unwrap();
    agora();
    std::thread::sleep(Duration::from_millis(1500));
    let hub = Hub::novo(1);
    let c = Codificador::novo(Fonte::Teste, &[por_nome("1080p60").unwrap()], hub.clone()).unwrap();
    let a = hub.assinar(0);
    c.ativar(0, true).unwrap();
    let v = colher(&a, Duration::from_secs(1));
    assert!(v.len() > 40, "{} quadros", v.len());
    assert!(v[0].2, "o primeiro tem de ser quadro-chave");
    println!("vídeo {:?}", &v[v.len() - 3..]);
    no_relogio(&v, "vídeo");
}

#[test]
fn horario_do_som_e_o_do_relogio_comum() {
    gst::init().unwrap();
    agora();
    std::thread::sleep(Duration::from_millis(1500));
    let hub = Hub::novo(1);
    let _c = CodificadorAudio::novo(FonteAudio::Teste, true, hub.clone()).unwrap();
    let v = colher(&hub.assinar(0), Duration::from_secs(1));
    assert!(v.len() > 40, "{} pacotes", v.len());
    println!("som {:?}", &v[v.len() - 3..]);
    no_relogio(&v, "som");
}
