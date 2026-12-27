use std::{env, fs, path::PathBuf};
fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if env::var_os("CARGO_FEATURE_RAM_RESIDENT").is_some() ||
        env::var_os("CARGO_FEATURE_RAM_TRIAL").is_some() {
        let path = PathBuf::from(env::var_os("E281_RAM_PUBLIC").expect("use tools/e281 ram-resident or ram-build"));
        let key = fs::read(&path).expect("missing RAM trial verification key");
        assert_eq!(key.len(), 32);
        fs::write(out.join("ram.pub"), key).unwrap();
        println!("cargo:rerun-if-env-changed=E281_RAM_PUBLIC");
        println!("cargo:rerun-if-changed={}", path.display());
    }
    fs::copy("link.x", out.join("link.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=link.x");
    // Bluetooth controller blobs (local, see tools/bt_extract.py): zeros when not extracted.
    let dir = env::var_os("BT_BLOB_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("../../../build/bt"));
    for (n, len) in [("blob_a.bin", 0x37d4), ("blob_b.bin", 0x326c8)] {
        let p = dir.join(n);
        println!("cargo:rerun-if-changed={}", p.display());
        let blob = fs::read(&p).unwrap_or_else(|_| vec![0; len]);
        assert_eq!(blob.len(), len, "{}: not the blob of an E281", p.display());
        fs::write(out.join(n), blob).unwrap();
    }
    println!("cargo:rerun-if-env-changed=BT_BLOB_DIR");
    // DSP patch (local, see tools/dsp_extract.py): empty when not extracted. Like BT_BLOB_DIR, DSP_PATCH may name a missing file, to
    // leave the modem out of a RAM trial that would not fit.
    let p = env::var_os("DSP_PATCH").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("../../../build/dsp/patch.bin"));
    println!("cargo:rerun-if-env-changed=DSP_PATCH");
    println!("cargo:rerun-if-changed={}", p.display());
    fs::write(out.join("dsp_patch.bin"), fs::read(&p).unwrap_or_default()).unwrap();
}
