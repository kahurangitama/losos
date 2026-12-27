#[path = "tools/art.rs"]
mod art;
fn main() {
    println!("cargo:rerun-if-changed=tools/art.rs");
    let target = std::path::Path::new(&std::env::var_os("OUT_DIR").unwrap()).join("atlas.bin");
    std::fs::write(target, art::generate()).unwrap();
}
