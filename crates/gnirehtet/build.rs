fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    embed_icon();
}

#[cfg(windows)]
fn embed_icon() {
    // Embeds the icon into gnirehtet.exe (only when building on Windows, where rc.exe lives).
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.compile().expect("failed to embed the icon");
    }
}

#[cfg(not(windows))]
fn embed_icon() {}
