//! Compiles the C codecs (Shine to write MP3, the music app's Helix to play it) for the phone or for host tests.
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
    let lib = out.join("librecordercodecs.a");
    let _ = fs::remove_file(&lib);
    let mut objs = vec![];
    println!("cargo:rerun-if-changed=vendor/include");
    for (name, dir) in [("shine", "vendor/shine"), ("glue", "vendor/glue"), ("helix", "../music/vendor/libhelix-mp3")] {
        println!("cargo:rerun-if-changed={dir}");
        for f in fs::read_dir(dir).unwrap() {
            let f = f.unwrap().path();
            if f.extension().is_none_or(|e| e != "c") {
                continue;
            }
            let o = out.join(format!("{name}-{}.o", f.file_stem().unwrap().to_str().unwrap()));
            let mut c = Command::new(cc);
            c.args(["-c", "-O2", "-w", "-DMAX_CHANNELS=1", "-DSHINE_NO_ENVIRONMENT", "-DESP_PLATFORM", "-Ivendor/shine"]);
            if device {
                c.args(["-marm", "-mcpu=arm926ej-s", "-mfloat-abi=soft", "-ffreestanding", "-fpie", "-fvisibility=hidden"]);
                c.args(["-ffunction-sections", "-fdata-sections", "-Ivendor/include"]);
            }
            if name == "helix" {
                c.args(["-I../music/vendor", "-I../music/vendor/utils", "-include", "stdio.h"]);
            } else {
                c.args(["-include", "vendor/glue/heap.h"]);
            }
            run(c.arg(&f).arg("-o").arg(&o));
            objs.push(o);
        }
    }
    run(Command::new(ar).arg("crs").arg(&lib).args(&objs));
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=recordercodecs");
}
