//! Gives the Windows program its icon and version.

fn main() {
    println!("cargo::rerun-if-changed=assets/penguin.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new()
        .set_icon("assets/penguin.ico")
        .set("ProductName", "Penguin Notes")
        .set("FileDescription", "Penguin Notes")
        .compile()
        .expect("the icon is added to the program");
}
