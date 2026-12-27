#[path = "../../tools/score.rs"]
mod score;

fn main() {
    // Position-independent image at base 0; the OS relocates it into the app arena.
    for a in ["-pie", "--no-dynamic-linker", "-N", "-z", "norelro", "-e", "app_main"] {
        println!("cargo:rustc-link-arg-bins={a}");
    }
    // music/NAME.txt -> NAME.mid
    println!("cargo:rerun-if-changed=../../tools/score.rs");
    println!("cargo:rerun-if-changed=music");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    for f in std::fs::read_dir("music").unwrap().map(|f| f.unwrap().path()).filter(|f| f.extension().is_some_and(|e| e == "txt")) {
        let file = score::midi(&std::fs::read_to_string(&f).unwrap()).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        std::fs::write(out.join(f.with_extension("mid").file_name().unwrap()), file).unwrap();
    }
}
