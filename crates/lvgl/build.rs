//! Compiles the vendored LVGL sources and the shim into a static library, for the host or for the ARM926.
use std::{env, fs, path::{Path, PathBuf}, process::Command};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "c") {
            out.push(p);
        }
    }
}

fn run(c: &mut Command) {
    let s = c.status().unwrap_or_else(|e| panic!("cannot run {c:?}: {e}"));
    assert!(s.success(), "{c:?} failed");
}

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let arm = env::var("CARGO_CFG_TARGET_ARCH").unwrap() == "arm";
    let (cc, ar) = if arm { ("arm-none-eabi-gcc", "arm-none-eabi-ar") } else { ("cc", "ar") };
    let mut srcs = vec![PathBuf::from("c/shim.c")];
    walk(Path::new("vendor/lvgl/src"), &mut srcs);
    srcs.sort();
    let objdir = out.join("obj");
    let _ = fs::remove_dir_all(&objdir);
    fs::create_dir_all(&objdir).unwrap();
    let lib = out.join("liblvgl_sc.a");
    let _ = fs::remove_file(&lib);
    let jobs = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut objs = Vec::new();
    for (n, chunk) in srcs.chunks(srcs.len().div_ceil(jobs)).enumerate() {
        objs.push((n, chunk.to_vec()));
    }
    let handles: Vec<_> = objs
        .into_iter()
        .map(|(n, chunk)| {
            let objdir = objdir.clone();
            std::thread::spawn(move || {
                let mut done = Vec::new();
                for (i, src) in chunk.iter().enumerate() {
                    let o = objdir.join(format!("{n}_{i}.o"));
                    let mut c = Command::new(cc);
                    c.args(["-c", "-O2", "-ffunction-sections", "-fdata-sections", "-DLV_CONF_INCLUDE_SIMPLE", "-Ic", "-Ivendor/lvgl"]);
                    if cfg!(target_os = "macos") && !arm {
                        c.arg("-mmacosx-version-min=11.0");
                    }
                    if arm {
                        c.args(["-mcpu=arm926ej-s", "-mthumb", "-mthumb-interwork", "-mfloat-abi=soft", "-ffreestanding", "-Ic/freestanding"]);
                    }
                    run(c.arg(src).arg("-o").arg(&o));
                    done.push(o);
                }
                done
            })
        })
        .collect();
    let mut a = Command::new(ar);
    a.arg("crs").arg(&lib);
    for h in handles {
        a.args(h.join().expect("C compilation failed"));
    }
    run(&mut a);
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=lvgl_sc");
    for p in ["c", "vendor", "build.rs"] {
        println!("cargo:rerun-if-changed={p}");
    }
}
