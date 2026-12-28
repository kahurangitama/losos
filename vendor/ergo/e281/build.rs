/// Apps inside the firmware, for a phone without a card. Also in the Makefile.
const BUNDLED: [&str; 0] = [];

use std::{env, fs, path::{Path, PathBuf}};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for part in ["map.x", "cold.x"] {
        fs::copy(part, out.join(part)).unwrap();
        println!("cargo:rerun-if-changed={part}");
    }
    let memory = fs::read_to_string("memory.x").unwrap() + &fs::read_to_string("layout.x").unwrap();
    fs::write(out.join("memory.x"), memory).unwrap();
    // The packages of the apps that are in the firmware (`make bundled`), and the list of them for `main.rs`.
    let (mut code, mut list) = (String::new(), String::new());
    for (i, app) in BUNDLED.iter().enumerate() {
        let from = Path::new("../../../build/apps").join(format!("{app}.cvr"));
        let from = fs::canonicalize(&from).unwrap_or_else(|_| panic!("{} is missing: run `make bundled`", from.display()));
        println!("cargo:rerun-if-changed={}", from.display());
        let size = fs::metadata(&from).unwrap().len();
        code += &format!("#[link_section = \".rodata.bundled_app\"]\nstatic APP{i}: [u8; {size}] = *include_bytes!({from:?});\n");
        list += &format!("&APP{i}, ");
    }
    fs::write(out.join("bundled.rs"), format!("{code}static BUNDLED: &[&[u8]] = &[{list}];\n")).unwrap();
    println!("cargo:rerun-if-changed=layout.x");
    println!("cargo:rustc-link-arg-bins=--enable-non-contiguous-regions");
    // Version string of the boot splash: "<workspace version>[-<OS_TAG>].<build number, 4 digits>". The build number is the
    // counter `tools/next_build.sh` keeps in `.build_number`; the tag is the environment variable OS_TAG (the Makefile sets
    // `emu` for emulator images and passes TAG=... for the others).
    let build: u32 = fs::read_to_string("../../../.build_number").ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    let tag = env::var("OS_TAG").unwrap_or_default();
    let tag = tag.trim();
    let tag = if tag.is_empty() { String::new() } else { format!("-{tag}") };
    println!("cargo:rustc-env=OS_VERSION={}{tag}.{build:04}", env::var("CARGO_PKG_VERSION").unwrap());
    println!("cargo:rerun-if-changed=../../../.build_number");
    println!("cargo:rerun-if-env-changed=OS_TAG");
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rustc-link-arg-bin=e281=-Tmap.x");
    // what apps are promised (`ARENA` in tools/mkapp); the bring-up commands need some of it
    let least = if env::var_os("CARGO_FEATURE_LAB").is_some() { "1M" } else { "2M" };
    println!("cargo:rustc-link-arg-bin=e281=--defsym=_arena_least={least}");
    println!("cargo:rustc-link-arg-bin=bringup=-Tlink.x");
    println!("cargo:rerun-if-changed=memory.x");
    println!("cargo:rerun-if-changed=src/pinmap.rs");
    if !Path::new("src/pinmap.rs").exists() {
        panic!("src/pinmap.rs is missing: it is generated from your own stock flash dump. Run `make pinmap` (see docs/BRINGUP.md).");
    }
}
