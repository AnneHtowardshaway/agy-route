#[cfg(windows)]
fn main() {
    println!("cargo:rerun-if-changed=assets/icons/app.ico");
    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/icons/app.ico");
    res.set("ProductName", "agy-route");
    res.set(
        "FileDescription",
        "agy-route - Antigravity Multi-Account & Proxy Isolation Router",
    );
    res.set("LegalCopyright", "Copyright (c) 2026");
    if let Err(e) = res.compile() {
        eprintln!("Failed to compile Windows resources: {e}");
    }
}

#[cfg(not(windows))]
fn main() {}
