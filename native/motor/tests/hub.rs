use gstreamer as gst;
use motor::hub::*;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Quadro marcado com nível e número, para saber de onde veio.
fn q(nivel: u8, n: u8, chave: bool) -> Quadro {
    gst::init().unwrap();
    Quadro {
        dados: gst::Buffer::from_slice([nivel, n]),
        chave,
    }
}

fn chegou(a: &Assinatura) -> Vec<(u8, u8)> {
    a.receber()
        .try_iter()
        .map(|q| {
            let m = q.dados.map_readable().unwrap();
            (m[0], m[1])
        })
        .collect()
}

fn anota(h: &Hub) -> Arc<Mutex<Vec<usize>>> {
    let pedidos = Arc::new(Mutex::new(vec![]));
    let p = pedidos.clone();
    h.ao_pedir_chave(Box::new(move |n| p.lock().unwrap().push(n)));
    pedidos
}

#[test]
fn assinante_novo_so_recebe_a_partir_de_um_quadro_chave() {
    let h = Hub::novo(1);
    let a = h.assinar(0);
    h.publicar(0, q(0, 1, false));
    h.publicar(0, q(0, 2, true));
    h.publicar(0, q(0, 3, false));
    assert_eq!(chegou(&a), [(0, 2), (0, 3)]);
}

#[test]
fn troca_de_nivel_espera_a_chave_do_nivel_novo() {
    let h = Hub::novo(2);
    let a = h.assinar(0);
    h.publicar(0, q(0, 1, true));
    a.mudar(1);
    h.publicar(0, q(0, 2, false));
    h.publicar(1, q(1, 2, false));
    assert_eq!(a.atual(), 0);
    assert_eq!(chegou(&a), [(0, 1), (0, 2)]);
    h.publicar(1, q(1, 3, true));
    assert_eq!(a.atual(), 1);
    h.publicar(0, q(0, 3, true));
    h.publicar(1, q(1, 4, false));
    assert_eq!(chegou(&a), [(1, 3), (1, 4)]);
}

#[test]
fn desistir_da_troca_fica_no_nivel_atual() {
    let h = Hub::novo(2);
    let a = h.assinar(0);
    h.publicar(0, q(0, 1, true));
    a.mudar(1);
    a.mudar(0);
    h.publicar(1, q(1, 2, true));
    h.publicar(0, q(0, 2, false));
    assert_eq!(chegou(&a), [(0, 1), (0, 2)]);
}

#[test]
fn pausado_nao_recebe_e_volta_em_quadro_chave() {
    let h = Hub::novo(1);
    let a = h.assinar(0);
    h.publicar(0, q(0, 1, true));
    a.pausar(true);
    h.publicar(0, q(0, 2, true));
    a.pausar(false);
    h.publicar(0, q(0, 3, false));
    h.publicar(0, q(0, 4, true));
    assert_eq!(chegou(&a), [(0, 1), (0, 4)]);
}

#[test]
fn assinante_lento_perde_ate_a_proxima_chave() {
    let h = Hub::novo(1);
    let (lento, rapido) = (h.assinar(0), h.assinar(0));
    h.publicar(0, q(0, 0, true));
    let mut do_rapido = chegou(&rapido).len();
    for n in 1..130 {
        h.publicar(0, q(0, n, false));
        do_rapido += chegou(&rapido).len();
    }
    assert_eq!(do_rapido, 130, "o lento não pode atrasar os outros");
    let v = chegou(&lento);
    assert_eq!((v.len(), v[119]), (120, (0, 119)));
    h.publicar(0, q(0, 140, false));
    h.publicar(0, q(0, 141, true));
    h.publicar(0, q(0, 142, false));
    assert_eq!(chegou(&lento), [(0, 141), (0, 142)]);
}

#[test]
fn chave_nova_dispensa_o_que_ainda_esperava() {
    let h = Hub::novo(1);
    let a = h.assinar(0);
    for (n, chave) in [(0, true), (1, false), (2, false), (3, true), (4, false)] {
        h.publicar(0, q(0, n, chave));
    }
    assert_eq!(chegou(&a), [(0, 3), (0, 4)], "recomeça já do mais novo");
}

#[test]
fn som_nunca_e_dispensado() {
    // Todo pacote de som é uma "chave".
    let h = Hub::novo(1);
    let a = h.assinar(0);
    (0..5).for_each(|n| h.publicar(0, q(0, n, true)));
    assert_eq!(chegou(&a).len(), 5);
}

#[test]
fn assinar_mudar_e_voltar_pedem_chave() {
    let h = Hub::novo(3);
    let pedidos = anota(&h);
    let a = h.assinar(0);
    assert_eq!(*pedidos.lock().unwrap(), [0]);
    a.mudar(1);
    assert_eq!(*pedidos.lock().unwrap(), [0, 1]);
    a.pausar(true);
    a.mudar(2);
    assert_eq!(
        *pedidos.lock().unwrap(),
        [0, 1],
        "pausado não precisa de imagem"
    );
    a.pausar(false);
    assert_eq!(*pedidos.lock().unwrap(), [0, 1, 2]);
}

#[test]
fn quem_sai_deixa_de_contar() {
    let h = Hub::novo(1);
    let a = h.assinar(0);
    let fila = a.receber();
    drop(a);
    h.publicar(0, q(0, 1, true));
    assert!(fila.is_disconnected());
    assert_eq!(h.pessoas(0), 0);
}

#[test]
fn pedidos_de_chave_sao_espacados() {
    for (pessoas, espaco) in [(3, 1000), (4, 2500)] {
        let h = Hub::novo(1);
        let todos: Vec<_> = (0..pessoas).map(|_| h.assinar(0)).collect();
        h.publicar(0, q(0, 0, true));
        let pedidos = anota(&h);
        let t0 = Instant::now() + Duration::from_secs(60);
        let em = |ms: u64| t0 + Duration::from_millis(ms);
        for i in 0..10 {
            h.pedir_chave(0, em(i * 100));
        }
        assert_eq!(pedidos.lock().unwrap().len(), 1, "{pessoas} pessoas");
        h.publicar_em(0, q(0, 1, false), em(espaco - 10));
        assert_eq!(pedidos.lock().unwrap().len(), 1);
        h.publicar_em(0, q(0, 2, false), em(espaco));
        assert_eq!(
            pedidos.lock().unwrap().len(),
            2,
            "o pedido adiado se perdeu"
        );
        h.publicar_em(0, q(0, 3, true), em(espaco + 20));
        h.publicar_em(0, q(0, 4, false), em(espaco * 3));
        assert_eq!(
            pedidos.lock().unwrap().len(),
            2,
            "chave entregue encerra o pedido"
        );
        drop(todos);
    }
}

#[test]
fn chave_que_nao_veio_e_pedida_de_novo() {
    let h = Hub::novo(1);
    let pedidos = anota(&h);
    let _a = h.assinar(0);
    let t = Instant::now() + Duration::from_secs(5);
    h.publicar_em(0, q(0, 1, false), t);
    assert_eq!(pedidos.lock().unwrap().len(), 2);
}
