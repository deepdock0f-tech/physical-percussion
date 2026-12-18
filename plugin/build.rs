// On macOS the linker writes the dylib's own absolute build path (which contains the user name)
// into the binary as its install name. A plug-in is loaded by path, so a fixed relative name works.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-cdylib-link-arg=-Wl,-install_name,@rpath/phys_percussion.dylib");
    }
}
