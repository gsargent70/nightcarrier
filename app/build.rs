//! On Windows, build the icon and version details into the `.exe`.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/nightcarrier.ico");
    #[cfg(windows)]
    windows_resources();
}

#[cfg(windows)]
fn windows_resources() {
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/nightcarrier.ico")
        .set("ProductName", "NightCarrier")
        .set("FileDescription", "NightCarrier")
        .set("LegalCopyright", "Apache-2.0");
    res.compile().expect("couldn't build the Windows resources");
}
