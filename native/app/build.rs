fn main() {
    println!("cargo::rerun-if-changed=../pacotes/windows/icone.ico");
    // O Windows dá 1 MB à janela, e um tema com muitas caixas dentro de caixas precisa de mais. No Linux já são 8.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo::rustc-link-arg-bins=/STACK:8388608");
    }
    // O ícone e o nome que o Windows mostra.
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../pacotes/windows/icone.ico").set("ProductName", "Go Live Rust").set("FileDescription", "Go Live Rust");
        r.compile().expect("recursos do Windows");
    }
}
