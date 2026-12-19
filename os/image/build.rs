//! Compiles TJpgDec (vendored by the music player) for whichever target the crate is built for.
use std::{env, fs, path::PathBuf, process::Command};

fn run(c: &mut Command) {
    let s = c.status().unwrap_or_else(|e| panic!("{c:?}: {e}"));
    assert!(s.success(), "{c:?} failed");
}

fn main() {
    let device = env::var("CARGO_CFG_TARGET_OS").unwrap() == "none";
    // On the phone the objects are position independent: apps need that, and the firmware does not mind.
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let (cc, ar) = if device { ("arm-none-eabi-gcc", "arm-none-eabi-ar") } else { ("cc", "ar") };
    let lib = out.join("libscimagejpeg.a");
    let _ = fs::remove_file(&lib);
    let vendor = "../../apps/music/vendor";
    let mut objs = vec![];
    for src in ["tjpgd/tjpgd.c", "glue/jpeg.c"] {
        let path = PathBuf::from(vendor).join(src);
        println!("cargo:rerun-if-changed={}", path.display());
        let o = out.join(path.file_stem().unwrap()).with_extension("o");
        let mut c = Command::new(cc);
        c.args(["-c", "-O2", "-w"]).arg(format!("-I{vendor}/tjpgd"));
        if device {
            c.args(["-marm", "-mcpu=arm926ej-s", "-mfloat-abi=soft", "-ffreestanding", "-fpie", "-fvisibility=hidden"]);
            c.args(["-ffunction-sections", "-fdata-sections"]).arg(format!("-I{vendor}/include"));
        }
        run(c.arg(&path).arg("-o").arg(&o));
        objs.push(o);
    }
    run(Command::new(ar).arg("crs").arg(&lib).args(&objs));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=scimagejpeg");
}
