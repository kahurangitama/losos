//! `sim --sdcard DIR --keys down,ok,snap --out DIR`: run the OS on the host; every `snap`
//! (and a final frame) is written as PNG.
use std::{env, path::PathBuf, process::exit};

fn main() {
    let a: Vec<String> = env::args().skip(1).collect();
    let get = |f: &str| a.iter().position(|x| x == f).and_then(|i| a.get(i + 1)).cloned();
    let Some(sd) = get("--sdcard") else { eprintln!("usage: sim --sdcard DIR [--keys k,k,snap] [--out DIR]"); exit(2) };
    let script = sim::parse_script(&get("--keys").unwrap_or_default()).unwrap_or_else(|e| { eprintln!("{e}"); exit(2) });
    let out = PathBuf::from(get("--out").unwrap_or_else(|| ".".into()));
    std::fs::create_dir_all(&out).unwrap();
    let s = sim::run(PathBuf::from(sd), script);
    let sh = s.sh.borrow();
    for (i, f) in sh.snapshots.iter().enumerate() { sim::write_png(&out.join(format!("snap{i}.png")), f); }
    sim::write_png(&out.join("final.png"), &sh.fb);
    for l in s.log.borrow().iter() { eprintln!("[log] {l}"); }
}
