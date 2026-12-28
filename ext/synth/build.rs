fn main() {
    // Position-independent image at base 0; the OS relocates it into the memory for extensions.
    for a in ["-pie", "--no-dynamic-linker", "-N", "-z", "norelro", "-e", "ext_main"] {
        println!("cargo:rustc-link-arg-bins={a}");
    }
}
