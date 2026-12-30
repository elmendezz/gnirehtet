fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    embed_icon();
}

#[cfg(windows)]
fn embed_icon() {
    // Embebe el icono en gnirehtet.exe (solo compilando en Windows, donde está rc.exe).
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.compile().expect("no se pudo embeber el icono");
    }
}

#[cfg(not(windows))]
fn embed_icon() {}
