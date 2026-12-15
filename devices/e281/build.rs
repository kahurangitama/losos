use std::{env, fs, path::{Path, PathBuf}};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("memory.x", out.join("memory.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg-bins=-Tlink.x");
    println!("cargo:rerun-if-changed=memory.x");
    println!("cargo:rerun-if-changed=src/pinmap.rs");
    if !Path::new("src/pinmap.rs").exists() {
        panic!("src/pinmap.rs is missing: it is generated from your own stock flash dump. Run `make pinmap` (see docs/BRINGUP.md).");
    }
}
