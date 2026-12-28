fn main() {
    // Position-independent image at base 0; the OS relocates it into the app arena.
    for a in ["-pie", "--no-dynamic-linker", "-N", "-z", "norelro", "-e", "app_main"] {
        println!("cargo:rustc-link-arg-bins={a}");
    }
}
