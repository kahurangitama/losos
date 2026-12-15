use std::{env, fs, process::exit};

const USAGE: &str = "usage:
  mkapp sim   --name N --icon icon.txt --index I -o out.app
  mkapp elf   --name N --icon icon.txt app.elf   -o out.app
  mkapp image -o sd.img  a.app b.app ... [--rom f.nes[=NAME.NES]]  (FAT32 image with /apps/* and /roms/*)
  mkapp pinmap --orig flash.bin -o pinmap.rs
  mkapp plan --orig stock.bin --new patched.bin -o outdir   (range files + checklist; flashes nothing)
  mkapp flash --orig flash.bin --fw fw.bin [--at 0x100000] -o out.bin";

fn die(m: &str) -> ! {
    eprintln!("mkapp: {m}");
    exit(1)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let get = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let Some(mode) = args.first() else { die(USAGE) };
    let Some(out) = get("-o") else { die(USAGE) };
    let read = |p: &str| fs::read(p).unwrap_or_else(|e| die(&format!("{p}: {e}")));
    let icon = || {
        let p = get("--icon").unwrap_or_else(|| die(USAGE));
        mkapp::parse_icon(&String::from_utf8_lossy(&read(&p))).unwrap_or_else(|e| die(&e))
    };
    let name = || get("--name").unwrap_or_else(|| die(USAGE));
    let bytes = match mode.as_str() {
        "sim" => {
            let idx = get("--index").and_then(|s| s.parse().ok()).unwrap_or_else(|| die(USAGE));
            mkapp::sim_app(&name(), icon(), idx)
        }
        "elf" => {
            let elf = args.iter().rev().find(|a| a.ends_with(".elf")).unwrap_or_else(|| die(USAGE));
            mkapp::elf_app(&name(), icon(), &read(elf))
        }
        "image" => {
            // mkapp image -o sd.img a.app b.app --rom game.nes=GAME.NES ...
            let mut files: Vec<(String, Vec<u8>)> = Vec::new();
            let mut roms: Vec<(String, Vec<u8>)> = Vec::new();
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" => i += 1,
                    "--rom" => {
                        i += 1;
                        let spec = args.get(i).unwrap_or_else(|| die(USAGE));
                        let (path, name) = spec.split_once('=').map(|(p, n)| (p.to_string(), n.to_string())).unwrap_or_else(|| {
                            (spec.clone(), std::path::Path::new(spec).file_name().unwrap().to_string_lossy().to_string())
                        });
                        roms.push((name, read(&path)));
                    }
                    a if a.starts_with('-') => {}
                    p => files.push((std::path::Path::new(p).file_name().unwrap().to_string_lossy().to_string(), read(p))),
                }
                i += 1;
            }
            let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
            let rrefs: Vec<(&str, &[u8])> = roms.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
            mkapp::fatimg::build_with_roms(&refs, &rrefs)
        }
        "plan" => {
            let (o, n) = (get("--orig").unwrap_or_else(|| die(USAGE)), get("--new").unwrap_or_else(|| die(USAGE)));
            let (a, b) = (read(&o), read(&n));
            let ranges = mkapp::plan::diff_ranges(&a, &b).unwrap_or_else(|e| die(&e));
            fs::create_dir_all(&out).unwrap_or_else(|e| die(&format!("{out}: {e}")));
            for &(s, e) in &ranges {
                fs::write(format!("{out}/new_{s:06x}.bin"), &b[s..e]).unwrap_or_else(|e| die(&e.to_string()));
                fs::write(format!("{out}/orig_{s:06x}.bin"), &a[s..e]).unwrap_or_else(|e| die(&e.to_string()));
            }
            print!("{}", mkapp::plan::checklist(&ranges, &out));
            return;
        }
        "pinmap" => {
            let o = get("--orig").unwrap_or_else(|| die(USAGE));
            mkapp::pinmap::extract(&read(&o)).map(|t| mkapp::pinmap::to_rust(&t).into_bytes())
        }
        "flash" => {
            let at = get("--at").map(|s| usize::from_str_radix(s.trim_start_matches("0x"), 16).unwrap_or_else(|_| die("bad --at"))).unwrap_or(0x100000);
            let (o, f) = (get("--orig").unwrap_or_else(|| die(USAGE)), get("--fw").unwrap_or_else(|| die(USAGE)));
            mkapp::flash::patch(&read(&o), &read(&f), at)
        }
        _ => die(USAGE),
    }
    .unwrap_or_else(|e| die(&e));
    fs::write(&out, bytes).unwrap_or_else(|e| die(&format!("{out}: {e}")));
}
