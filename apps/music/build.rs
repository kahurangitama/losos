//! Compiles the vendored C decoders (Helix MP3 + AAC, TJpgDec) for whichever target the crate is built for:
//! arm-none-eabi-gcc for the phone, the system compiler for host tests.
use std::{env, fs, path::PathBuf, process::Command};

fn run(c: &mut Command) {
    let s = c.status().unwrap_or_else(|e| panic!("{c:?}: {e}"));
    assert!(s.success(), "{c:?} failed");
}

fn main() {
    let device = env::var("CARGO_CFG_TARGET_OS").unwrap() == "none";
    if device {
        // Position-independent image at base 0; the OS relocates it into the app arena.
        for a in ["-pie", "--no-dynamic-linker", "-N", "-z", "norelro", "-e", "app_main"] {
            println!("cargo:rustc-link-arg-bins={a}");
        }
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let (cc, ar) = if device { ("arm-none-eabi-gcc", "arm-none-eabi-ar") } else { ("cc", "ar") };
    let lib = out.join("libmusiccodecs.a");
    let _ = fs::remove_file(&lib);
    let mut objs = vec![];
    for dir in ["libhelix-mp3", "libhelix-aac", "tjpgd", "glue"] {
        let dir_path = PathBuf::from("vendor").join(dir);
        println!("cargo:rerun-if-changed={}", dir_path.display());
        for f in fs::read_dir(&dir_path).unwrap() {
            let f = f.unwrap().path();
            if f.extension().map_or(true, |e| e != "c") {
                continue;
            }
            let o = out.join(format!("{dir}-{}.o", f.file_stem().unwrap().to_str().unwrap()));
            let mut c = Command::new(cc);
            c.args(["-c", "-O2", "-w", "-DESP_PLATFORM", "-Ivendor", "-Ivendor/utils", "-Ivendor/tjpgd", "-Ivendor/compat"]);
            if device {
                c.args(["-marm", "-mcpu=arm926ej-s", "-mfloat-abi=soft", "-ffreestanding", "-fpie", "-fvisibility=hidden"]);
                c.args(["-ffunction-sections", "-fdata-sections", "-Ivendor/include", "-include", "vendor/include/stdio.h"]);
            } else {
                c.args(["-include", "stdio.h"]);
            }
            run(c.arg(&f).arg("-o").arg(&o));
            objs.push(o);
        }
    }
    run(Command::new(ar).arg("crs").arg(&lib).args(&objs));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=musiccodecs");
}
