//! The stones, surfaces and models of the scenes come from the generators of Emberdeep (`apps/ember/art`).
#[path = "../ember/art/shape.rs"]
mod shape;
#[path = "../ember/art/stone.rs"]
mod stone;

use std::fmt::Write;

/// Models that the scenes use.
const MODELS: [&str; 19] = [
    "LEG", "ARM", "SHOULDER", "PLATE", "HEAD", "HELM", "CAPE", "SHIELD", "SWORD", "WRAITH", "BRAZIER", "COLUMN", "PILLAR", "URN", "CHEST", "LID", "ROCK", "CRYSTALS", "LOG",
];
/// Kinds of stone: crypt and lava.
const PLACES: [usize; 2] = [0, 3];

fn main() {
    // Position-independent image at base 0; the OS relocates it into the app arena.
    for a in ["-pie", "--no-dynamic-linker", "-N", "-z", "norelro", "-e", "app_main"] {
        println!("cargo:rustc-link-arg-bins={a}");
    }
    println!("cargo:rerun-if-changed=../ember/art");
    println!("cargo:rerun-if-changed=build.rs");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    assert!(PLACES.iter().all(|p| *p < stone::PLACES));
    let (mut code, mut stones) = (String::new(), Vec::<u8>::new());
    writeln!(code, "pub const GLOWING: usize = {};\npub static SKINS: [[Skin; 2]; {}] = [", stone::GLOWING, PLACES.len()).unwrap();
    for place in PLACES {
        code.push('[');
        for part in 0..2 {
            let s = stone::skin(place, part);
            writeln!(code, "Skin {{ from: {}, wide: {}, high: {}, colours: {:?} }},", stones.len() / 2, s.wide.ilog2(), s.high.ilog2(), s.colours).unwrap();
            stones.extend(s.px.iter().flat_map(|p| p.to_le_bytes()));
        }
        code.push_str("],\n");
    }
    code.push_str("];\n");
    let details: Vec<u8> = (0..stone::DETAILS).flat_map(stone::detail).map(|d| d as u8).collect();
    let all = shape::all();
    for name in MODELS {
        let m = all.iter().find(|m| m.name == name).unwrap_or_else(|| panic!("no model {name}"));
        code.push_str(&m.code());
    }
    writeln!(code, "const STONES: usize = {};\nconst DETAILS: usize = {};", stones.len() / 2, stone::DETAILS).unwrap();
    std::fs::write(out.join("art.rs"), code).unwrap();
    std::fs::write(out.join("stone.bin"), stones).unwrap();
    std::fs::write(out.join("detail.bin"), details).unwrap();
}
