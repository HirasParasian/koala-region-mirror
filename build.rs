fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/app.ico", "1");
        res.set("ProductName", "KoalaRegionMirror");
        res.set("FileDescription", "Borderless Picture-in-Picture & Region Mirror");
        res.compile().expect("Failed to compile Windows resources");
    }
}
