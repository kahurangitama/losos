#[path = "../../tools/score.rs"]
mod score;
#[path = "art/shape.rs"]
mod shape;
#[path = "art/stone.rs"]
mod stone;

use std::fmt::Write;

fn main() {
    // Position-independent image at base 0; the OS relocates it into the app arena.
    for a in ["-pie", "--no-dynamic-linker", "-N", "-z", "norelro", "-e", "app_main"] {
        println!("cargo:rustc-link-arg-bins={a}");
    }
    // music/NAME.txt -> NAME.mid
    println!("cargo:rerun-if-changed=../../tools/score.rs");
    println!("cargo:rerun-if-changed=music");
    println!("cargo:rerun-if-changed=art");
    println!("cargo:rerun-if-changed=build.rs");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    for f in std::fs::read_dir("music").unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "txt")) {
        let file = score::midi(&std::fs::read_to_string(&f).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        std::fs::write(out.join(f.with_extension("mid").file_name().unwrap()), file).unwrap();
    }
    art(&out);
}

/// The stones, the surfaces and the models: `art.rs` with the lists and `stone.bin`, `detail.bin` with the pixels.
fn art(out: &std::path::Path) {
    let (mut code, mut stones, mut details) = (String::new(), Vec::<u8>::new(), Vec::<u8>::new());
    writeln!(code, "pub const GLOWING: usize = {};\npub static SKINS: [[Skin; 3]; {}] = [", stone::GLOWING, stone::PLACES).unwrap();
    for place in 0..stone::PLACES {
        code.push('[');
        for part in 0..3 {
            let s = stone::skin(place, part);
            writeln!(code, "Skin {{ from: {}, wide: {}, high: {}, colours: {:?} }},", stones.len() / 2, s.wide.ilog2(), s.high.ilog2(), s.colours).unwrap();
            stones.extend(s.px.iter().flat_map(|p| p.to_le_bytes()));
        }
        code.push_str("],\n");
    }
    code.push_str("];\n");
    (0..stone::DETAILS).for_each(|n| details.extend(stone::detail(n).iter().map(|d| *d as u8)));
    for m in shape::all() {
        write!(code, "pub static {}: Solid = Solid {{ slots: {:?}, rad: {}, verts: &[", m.name, m.slots, m.rad).unwrap();
        m.verts.iter().for_each(|(p, n, uv)| write!(code, "Vert{{p:{p:?},n:{n:?},uv:{uv:?}}},").unwrap());
        writeln!(code, "], tris: &{:?} }};", m.tris).unwrap();
    }
    writeln!(code, "const STONES: usize = {};\nconst DETAILS: usize = {};", stones.len() / 2, stone::DETAILS).unwrap();
    std::fs::write(out.join("art.rs"), code).unwrap();
    std::fs::write(out.join("stone.bin"), stones).unwrap();
    std::fs::write(out.join("detail.bin"), details).unwrap();
}
