fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "none" {
        // Position-independent image at base 0; the OS relocates it into the app arena.
        for a in ["-pie", "--no-dynamic-linker", "-N", "-z", "norelro", "-e", "app_main"] {
            println!("cargo:rustc-link-arg-bins={a}");
        }
    }
}
