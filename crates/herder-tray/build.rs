//! Gives herder-ck.exe its icon and file details on Windows.

fn main() {
    println!("cargo:rerun-if-changed=assets/herder-ck.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/herder-ck.ico")
            .set("FileDescription", "herder-ck")
            .set("ProductName", "herder-ck")
            .set(
                "LegalCopyright",
                "herder by Tomas Achmedovas and contributors; Windows port by C. Karthikeshwar. Apache-2.0.",
            );
        if let Err(err) = resource.compile() {
            println!("cargo:warning=cannot embed the icon: {err}");
        }
    }
}
