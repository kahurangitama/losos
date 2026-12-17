use std::{env, fs, path::{Path, PathBuf}};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut memory = fs::read_to_string("memory.x").unwrap();
    if env::var_os("CARGO_FEATURE_LVGL").is_some() {
        // LVGL draws recursively and needs more stack
        memory = memory.replace("_stack_size = 32K;", "_stack_size = 64K;");
        // the last megabyte of PSRAM holds the copy of the firmware it executes from (see `ram_exec` in main.rs)
        memory = memory.replace("LENGTH = 0x00300000", "LENGTH = 0x00200000");
    }
    fs::write(out.join("memory.x"), memory).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg-bins=-Tlink.x");
    println!("cargo:rerun-if-changed=memory.x");
    println!("cargo:rerun-if-changed=src/pinmap.rs");
    if !Path::new("src/pinmap.rs").exists() {
        panic!("src/pinmap.rs is missing: it is generated from your own stock flash dump. Run `make pinmap` (see docs/BRINGUP.md).");
    }
}
