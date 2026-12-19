use std::{env, fs, path::PathBuf};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("link.x", out.join("link.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=link.x");
    // Bluetooth controller blobs (local, see tools/bt_extract.py): empty when not extracted.
    let dir = env::var_os("BT_BLOB_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("../../../build/bt"));
    for n in ["blob_a.bin", "blob_b.bin"] {
        let p = dir.join(n);
        println!("cargo:rerun-if-changed={}", p.display());
        fs::write(out.join(n), fs::read(&p).unwrap_or_default()).unwrap();
    }
    println!("cargo:rerun-if-env-changed=BT_BLOB_DIR");
}
