fn main() {
    println!("cargo::rerun-if-changed=../pacotes/windows/icone.ico");
    // O ícone e o nome que o Windows mostra.
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../pacotes/windows/icone.ico").set("ProductName", "Go Live Rust").set("FileDescription", "Go Live Rust");
        r.compile().expect("recursos do Windows");
    }
}
