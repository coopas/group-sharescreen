//! Um codificador que fecha o processo na prova não fecha o app: passa para o próximo.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;

#[test]
fn codificador_que_derruba_a_prova_e_pulado() {
    let f = std::env::temp_dir().join(format!("golive-provador-{}", std::process::id()));
    std::fs::write(&f, "#!/bin/sh\n[ \"$2\" = openh264enc ] && exit 0\nkill -SEGV $$\n").unwrap();
    std::fs::set_permissions(&f, PermissionsExt::from_mode(0o700)).unwrap();
    motor::placa::provar_fora(f.clone());
    assert_eq!(motor::placa::placa().unwrap().codificador, "openh264enc");
    // Pedir o que não funciona também não deixa a pessoa sem tela.
    motor::placa::preferir(Some("vah264enc".into()));
    assert_eq!(motor::placa::placa().unwrap().codificador, "openh264enc");
    std::fs::remove_file(f).unwrap();
}
