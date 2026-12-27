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
    // Só dá para ligar depois do primeiro quadro da fonte.
    while c.codificados(0) == 0 {
        c.ativar(0, true).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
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

#[test]
fn tres_niveis_ao_mesmo_tempo() {
    gst::init().unwrap();
    let escada = prova::niveis::escada(por_nome("1080p60").unwrap(), false);
    let hub = Hub::novo(escada.len());
    let c = Codificador::novo(Fonte::Teste, &escada, hub.clone()).unwrap();
    let ouvintes: Vec<_> = (0..escada.len()).map(|n| hub.assinar(n)).collect();
    let fim = Instant::now() + Duration::from_secs(1);
    while Instant::now() < fim {
        (0..escada.len()).for_each(|n| c.ativar(n, true).unwrap());
        std::thread::sleep(Duration::from_millis(50));
    }
    let antes: Vec<_> = (0..escada.len()).map(|n| c.codificados(n)).collect();
    std::thread::sleep(Duration::from_secs(2));
    drop(ouvintes);
    for (n, nivel) in escada.iter().enumerate() {
        let por_s = (c.codificados(n) - antes[n]) as f64 / 2.0;
        println!("{nivel:?}: {por_s} por segundo");
        assert!((por_s - nivel.fps as f64).abs() <= nivel.fps as f64 * 0.1, "{nivel:?}: {por_s} por segundo");
    }
}

#[test]
fn nivel_baixo_que_entra_depois_tem_30_quadros() {
    gst::init().unwrap();
    let escada = prova::niveis::escada(por_nome("1080p60").unwrap(), false);
    let hub = Hub::novo(escada.len());
    let c = Codificador::novo(Fonte::Teste, &escada, hub.clone()).unwrap();
    let _a = hub.assinar(0);
    std::thread::sleep(Duration::from_millis(300));
    c.ativar(0, true).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let _b = hub.assinar(2);
    c.ativar(2, true).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    let antes = c.codificados(2);
    std::thread::sleep(Duration::from_secs(2));
    let por_s = (c.codificados(2) - antes) as f64 / 2.0;
    assert!((27.0..=33.0).contains(&por_s), "{por_s} por segundo");
}

/// Níveis ligam e desligam a chamada inteira; um ramo mal fechado derruba o programa mais tarde.
#[test]
fn ligar_e_desligar_muitas_vezes_fecha_limpo() {
    gst::init().unwrap();
    let falhas = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let conta = falhas.clone();
    gst::glib::log_set_default_handler(move |dominio, grau, texto| {
        if matches!(grau, gst::glib::LogLevel::Error | gst::glib::LogLevel::Critical) {
            eprintln!("{dominio:?}: {texto}");
            conta.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    });
    let escada = prova::niveis::escada(por_nome("1080p60").unwrap(), false);
    for vez in 0..12 {
        let c = Codificador::novo(Fonte::Teste, &escada, Hub::novo(escada.len())).unwrap();
        for passo in 0..6 {
            (0..escada.len()).for_each(|n| c.ativar(n, (passo + n) % 2 == 0).unwrap());
            std::thread::sleep(Duration::from_millis(20 + 7 * vez));
        }
    }
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(falhas.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn arquivo_repete_sem_parar_e_no_horario() {
    let a = std::env::temp_dir().join(format!("prova-{}.h264", std::process::id()));
    let feito = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=s=1920x1080:r=60:d=1", "-c:v", "libx264", "-preset", "ultrafast", "-bf", "0", "-f", "h264"])
        .arg(&a)
        .status()
        .unwrap();
    assert!(feito.success());
    let hub = Hub::novo(1);
    let c = Codificador::novo(Fonte::Arquivo(a.clone()), &[por_nome("1080p60").unwrap()], hub.clone()).unwrap();
    let saida = hub.assinar(0);
    while c.codificados(0) == 0 {
        c.ativar(0, true).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    let v = colher(&saida, Duration::from_secs(5));
    let _ = std::fs::remove_file(a);
    // Um segundo de arquivo, cinco voltas.
    assert!(v.len() > 280, "{} quadros", v.len());
    assert!(v.windows(2).all(|w| w[1].0 > w[0].0), "o horário voltou");
    no_relogio(&v, "arquivo");
}
