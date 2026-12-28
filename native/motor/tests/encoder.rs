use gstreamer as gst;
use motor::{
    encoder::*,
    hub::*,
    niveis::{Codec, por_nome},
};
use std::time::{Duration, Instant};

/// A placa é uma só: codificando tudo ao mesmo tempo, nenhum teste mede nada.
static PLACA: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Horário marcado e hora de chegada de cada quadro, no relógio comum.
fn colher(a: &Assinatura, tempo: Duration) -> Vec<(i64, i64, bool)> {
    let (fila, fim) = (a.receber(), Instant::now() + tempo);
    let mut v = vec![];
    while let Ok(q) = fila.recv_deadline(fim) {
        v.push((
            q.dados.pts().unwrap().mseconds() as i64,
            agora().mseconds() as i64,
            q.chave,
        ));
    }
    v
}

/// Cada quadro tem de chegar logo depois da hora marcada nele, mesmo que o codificador nasça tarde.
fn no_relogio(v: &[(i64, i64, bool)], quem: &str) {
    for (marcado, chegou, _) in &v[5..] {
        let atraso = chegou - marcado;
        assert!(
            (0..150).contains(&atraso),
            "{quem}: marcado {marcado} ms, chegou {chegou} ms"
        );
    }
}

#[test]
fn horario_do_quadro_e_o_do_relogio_comum() {
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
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
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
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
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
    gst::init().unwrap();
    let escada = motor::niveis::escada(por_nome("1080p60").unwrap(), false);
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
        assert!(
            (por_s - nivel.fps as f64).abs() <= nivel.fps as f64 * 0.1,
            "{nivel:?}: {por_s} por segundo"
        );
    }
}

#[test]
fn nivel_baixo_que_entra_depois_tem_30_quadros() {
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
    gst::init().unwrap();
    let escada = motor::niveis::escada(por_nome("1080p60").unwrap(), false);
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
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
    gst::init().unwrap();
    let falhas = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let conta = falhas.clone();
    gst::glib::log_set_default_handler(move |dominio, grau, texto| {
        if matches!(
            grau,
            gst::glib::LogLevel::Error | gst::glib::LogLevel::Critical
        ) {
            eprintln!("{dominio:?}: {texto}");
            conta.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    });
    let escada = motor::niveis::escada(por_nome("1080p60").unwrap(), false);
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
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
    let a = std::env::temp_dir().join(format!("prova-{}.h264", std::process::id()));
    let feito = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=1920x1080:r=60:d=1",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-bf",
            "0",
            "-f",
            "h264",
        ])
        .arg(&a)
        .status()
        .unwrap();
    assert!(feito.success());
    let hub = Hub::novo(1);
    let c = Codificador::novo(
        Fonte::Arquivo(a.clone()),
        &[por_nome("1080p60").unwrap()],
        hub.clone(),
    )
    .unwrap();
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

/// O H.264 desta placa não desce de uns 2,2 Mbps em 1080p60. É por isso que o AV1 existe aqui.
#[test]
fn av1_obedece_a_poucos_bits_e_nao_atrasa() {
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
    gst::init().unwrap();
    let hub = Hub::novo(1);
    let c = Codificador::com(
        Codec::Av1,
        Fonte::Teste,
        &[por_nome("1080p60").unwrap()],
        hub.clone(),
    )
    .unwrap();
    let saida = hub.assinar(0);
    c.kbps(0, 900);
    while c.codificados(0) == 0 {
        c.ativar(0, true).unwrap();
        std::thread::sleep(Duration::from_millis(10));
    }
    colher(&saida, Duration::from_secs(3));
    let fila = saida.receber();
    while fila.try_recv().is_ok() {}
    c.pedir_chave(0);
    let (mut bits, mut horas, mut chaves, mut atraso) = (0, vec![], 0, 0);
    let fim = Instant::now() + Duration::from_secs(4);
    while Instant::now() < fim {
        let Ok(q) = fila.recv_timeout(Duration::from_millis(200)) else {
            continue;
        };
        let t = q.dados.pts().unwrap();
        atraso = atraso.max(agora().saturating_sub(t).mseconds());
        bits += q.dados.size() * 8;
        chaves += q.chave as u32;
        horas.push(t);
        let m = q.dados.map_readable().unwrap();
        // Unidade temporal do AV1: começa pelo separador, que nenhum quadro H.264 tem.
        assert_eq!(m[..2], [0x12, 0x00], "não é AV1");
    }
    println!(
        "{} kbps, {} quadros, atraso até {atraso} ms",
        bits / 4000,
        horas.len()
    );
    assert!(bits / 4000 < 1300, "{} kbps", bits / 4000);
    assert!(horas.len() > 220, "{} quadros", horas.len());
    assert!(horas.is_sorted(), "quadros fora de ordem");
    assert_eq!(chaves, 1, "uma imagem inteira, a que foi pedida");
    assert!(atraso < 60, "{atraso} ms");
}

/// Nesta placa, mexer nos bits custa um quadro inteiro. Repetir o mesmo valor não pode custar nada.
#[test]
fn repetir_os_mesmos_bits_nao_gera_quadro_inteiro() {
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
    gst::init().unwrap();
    for codec in [Codec::H264, Codec::Av1] {
        let hub = Hub::novo(1);
        let c = Codificador::com(
            codec,
            Fonte::Teste,
            &[por_nome("1080p60").unwrap()],
            hub.clone(),
        )
        .unwrap();
        let saida = hub.assinar(0);
        while c.codificados(0) == 0 {
            c.ativar(0, true).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        colher(&saida, Duration::from_secs(3));
        c.kbps(0, 4000);
        colher(&saida, Duration::from_secs(1));
        c.kbps(0, 4000);
        assert_eq!(
            colher(&saida, Duration::from_secs(1))
                .iter()
                .filter(|q| q.2)
                .count(),
            0,
            "{codec:?}"
        );
    }
}

/// O que mudou enquanto o codificador aquecia vale depois. Antes, 900 ficava só anotado e ele seguia em 1500.
#[test]
fn bits_pedidos_no_aquecimento_valem_depois() {
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
    gst::init().unwrap();
    for (nasce, pede) in [(1500, 900), (600, 1200), (900, 900), (5000, 5000)] {
        let hub = Hub::novo(1);
        let c = Codificador::novo(Fonte::Teste, &[por_nome("720p30").unwrap()], hub.clone()).unwrap();
        let _saida = hub.assinar(0);
        c.kbps(0, nasce);
        while c.codificados(0) == 0 {
            c.ativar(0, true).unwrap();
            std::thread::sleep(Duration::from_millis(10));
        }
        c.kbps(0, pede);
        assert_eq!(c.kbps_aplicado(0), Some(nasce.min(1500)), "ainda aquecendo");
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(c.kbps_aplicado(0), Some(pede), "{nasce} e depois {pede}");
    }
}

/// Quem mostra a tela vê o que está indo, no tamanho do quadro, sem gastar com o que não aparece.
#[test]
fn previa_segue_o_quadro_e_para_fora_da_vista() {
    let _so_eu = PLACA.lock().unwrap_or_else(|e| e.into_inner());
    gst::init().unwrap();
    let c = Codificador::novo(Fonte::Teste, &[por_nome("1080p60").unwrap()], Hub::novo(1)).unwrap();
    let vistos = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let v = vistos.clone();
    let ver: Previa = std::sync::Arc::new(move |i| {
        assert_eq!(i.bgra.len(), (i.largura * i.altura * 4) as usize);
        // As barras de teste têm cor: tudo preto seria imagem perdida no caminho.
        let clara = i.bgra.chunks(4).any(|p| p[..3].iter().any(|c| *c > 100));
        v.lock().unwrap().push((i.largura, i.altura, clara));
    });
    let colher = |t| {
        vistos.lock().unwrap().clear();
        std::thread::sleep(Duration::from_millis(t));
        std::mem::take(&mut *vistos.lock().unwrap())
    };
    for _ in 0..200 {
        c.previa((640, 640), &ver).unwrap();
        colher(10);
    }
    let q = colher(2000);
    assert!((24..=34).contains(&q.len()), "{} quadros em 2 s", q.len());
    assert!(q.iter().all(|q| *q == (640, 360, true)), "{:?}", q.last());

    c.previa((320, 180), &ver).unwrap();
    colher(500);
    assert_eq!(colher(500).last(), Some(&(320, 180, true)));

    c.previa((0, 0), &ver).unwrap();
    colher(300);
    assert_eq!(colher(500), vec![], "fora da vista não custa nada");

    c.previa((320, 180), &ver).unwrap();
    colher(500);
    assert!(!colher(500).is_empty(), "e volta");
}
