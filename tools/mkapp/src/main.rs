use std::{env, fs, process::exit};

const USAGE: &str = "usage:
  mkapp sim   --meta apps/X/metadata.json --index I -o out.cvr
  mkapp elf   --meta apps/X/metadata.json app.elf -o out.cvr
  mkapp data  --meta ext/X/metadata.json file.lng|file.inp -o out.cvr   (a language or text entry as an extension)
  mkapp store --key KEY.pem --meta apps --meta ext a.cvr b.cvr ... -o DIR   (signs the apps and makes the folder of the store, docs/STORE.md)
  mkapp serve DIR [--port 8017]   (hands it out to this computer only)
  mkapp image -o sd.img  a.cvr b.cvr ... [--rom f.nes[=NAME.NES]]  (FAT32 image with /apps/* and /roms/*)
  mkapp lang  lang/uk.txt -o uk.lng   (interface language, docs/LANGUAGES.md)
  mkapp input lang/input/uk.txt [-w words.txt] -o uk.inp   (text entry and T9, docs/LANGUAGES.md)
  mkapp pinmap --orig flash.bin -o pinmap.rs
  mkapp profile --orig flash.bin -o profile.json   what the phone is made of, read from its own firmware
  mkapp passport --orig flash.bin --fw fw.bin -o fw.bin   the firmware with the passport of that phone in it
  mkapp plan --orig stock.bin --new patched.bin -o outdir   (range files + checklist; flashes nothing)
  mkapp flash --orig flash.bin --fw fw.bin [--at 0x100000] [--own] [--adi-hook-stub 0xADDR] -o out.bin";

fn die(m: &str) -> ! {
    eprintln!("mkapp: {m}");
    exit(1)
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let get = |f: &str| args.iter().position(|a| a == f).and_then(|i| args.get(i + 1)).cloned();
    let Some(mode) = args.first() else { die(USAGE) };
    if mode == "serve" {
        let port = get("--port").map_or(Ok(8017), |p| p.parse()).unwrap_or_else(|_| die(USAGE));
        let at = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| die(&format!("port {port}: {e}")));
        println!("http://127.0.0.1:{port}/");
        return mkapp::store::serve(std::path::Path::new(args.get(1).unwrap_or_else(|| die(USAGE))), at);
    }
    let Some(out) = get("-o") else { die(USAGE) };
    let read = |p: &str| fs::read(p).unwrap_or_else(|e| die(&format!("{p}: {e}")));
    let spec = || mkapp::AppSpec::load(std::path::Path::new(&get("--meta").unwrap_or_else(|| die(USAGE)))).unwrap_or_else(|e| die(&e));
    let bytes = match mode.as_str() {
        "sim" => {
            let idx = get("--index").and_then(|s| s.parse().ok()).unwrap_or_else(|| die(USAGE));
            mkapp::sim_app(&spec(), idx)
        }
        "elf" => {
            let elf = args.iter().rev().find(|a| a.ends_with(".elf")).unwrap_or_else(|| die(USAGE));
            let spec = spec();
            mkapp::elf_app(&spec, &read(elf)).map(|(b, r)| {
                eprintln!(
                    "{}: code {} data {} (in the file {}: {} holes, LZMA) bss {} relocs {} resources {} total {} bytes; RAM for image {}; arch ARMv5TE, format v1, PIE (loader relocates)",
                    spec.id, r.code, r.data, r.stored, r.holes, r.bss, r.relocs, r.resources, r.total, r.ram
                );
                b
            })
        }
        "data" => {
            let data = args.iter().find(|a| a.ends_with(".lng") || a.ends_with(".inp")).unwrap_or_else(|| die(USAGE));
            mkapp::data_app(&spec(), &read(data))
        }
        "store" => {
            let key = String::from_utf8(read(&get("--key").unwrap_or_else(|| die(USAGE)))).unwrap_or_default();
            let key = mkapp::store::read_key(&key).unwrap_or_else(|e| die(&e));
            if !sc_store::KEYS.contains(key.verifying_key().as_bytes()) {
                die("phones do not know this key (os/store/keys)");
            }
            let dirs = args.windows(2).filter(|w| w[0] == "--meta").map(|w| w[1].as_str());
            let metas = dirs.flat_map(|dir| fs::read_dir(dir).unwrap_or_else(|e| die(&format!("{dir}: {e}")))).flatten().map(|d| d.path().join("metadata.json"));
            let specs: Vec<_> = metas.filter(|p| p.exists()).map(|p| mkapp::AppSpec::load(&p).unwrap_or_else(|e| die(&format!("{}: {e}", p.display())))).collect();
            let apps: Vec<_> = args.iter().filter(|a| a.ends_with(".cvr")).map(|a| read(a)).collect();
            let files = mkapp::store::build(&apps, &specs, &key).unwrap_or_else(|e| die(&e));
            for f in mkapp::store::write(std::path::Path::new(&out), &files).unwrap_or_else(|e| die(&e)) {
                eprintln!("warning: {f} changed, its version did not: phones that have it will not update");
            }
            eprintln!("{out}: {} apps, {} bytes", apps.len(), files.iter().map(|f| f.1.len()).sum::<usize>());
            return;
        }
        "lang" => {
            let text = args.iter().find(|a| a.ends_with(".txt")).unwrap_or_else(|| die(USAGE));
            mkapp::lang::build(&String::from_utf8(read(text)).unwrap_or_else(|_| die("not UTF-8")))
        }
        "input" => {
            let utf8 = |b| String::from_utf8(b).unwrap_or_else(|_| die("not UTF-8"));
            let text = args.get(1).unwrap_or_else(|| die(USAGE));
            let words = get("-w").map_or(String::new(), |w| utf8(read(&w)));
            mkapp::input::build(&utf8(read(text)), &words).inspect(|b| eprintln!("{out}: {} bytes, largest slot {}", b.len(), mkapp::input::largest_slot(b)))
        }
        "image" => {
            // mkapp image -o sd.img a.app b.app --rom game.nes=GAME.NES ...
            let mut files: Vec<(String, Vec<u8>)> = Vec::new();
            let mut roms: Vec<(String, Vec<u8>)> = Vec::new();
            let mut pics: Vec<(String, String, Vec<u8>)> = Vec::new();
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
                    "--pic" => {
                        // --pic file.jpg=DIR/NAME.JPG
                        i += 1;
                        let spec = args.get(i).unwrap_or_else(|| die(USAGE));
                        let (path, dest) = spec.split_once('=').unwrap_or_else(|| die(USAGE));
                        let (dir, name) = dest.split_once('/').unwrap_or_else(|| die(USAGE));
                        pics.push((dir.to_string(), name.to_string(), read(path)));
                    }
                    a if a.starts_with('-') => {}
                    p => files.push((std::path::Path::new(p).file_name().unwrap().to_string_lossy().to_string(), read(p))),
                }
                i += 1;
            }
            let refs: Vec<(&str, &[u8])> = files.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
            let rrefs: Vec<(&str, &[u8])> = roms.iter().map(|(n, d)| (n.as_str(), d.as_slice())).collect();
            let mut names: Vec<&str> = pics.iter().map(|p| p.0.as_str()).collect();
            names.sort();
            names.dedup();
            let lists: Vec<Vec<(&str, &[u8])>> = names.iter().map(|d| pics.iter().filter(|p| p.0 == *d).map(|p| (p.1.as_str(), p.2.as_slice())).collect()).collect();
            let mut dirs: Vec<(&str, &[(&str, &[u8])])> = vec![("ROMS", rrefs.as_slice())];
            for (n, l) in names.iter().zip(&lists) {
                dirs.push((n, l.as_slice()));
            }
            mkapp::fatimg::build_with_dirs(&refs, &dirs)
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
        "profile" => {
            let o = get("--orig").unwrap_or_else(|| die(USAGE));
            phone_profile::read(&read(&o)).map(|p| {
                println!("missing for our system: {:?}", p.missing());
                p.json().into_bytes()
            })
        }
        "passport" => {
            let (o, f) = (get("--orig").unwrap_or_else(|| die(USAGE)), get("--fw").unwrap_or_else(|| die(USAGE)));
            phone_profile::read(&read(&o)).and_then(|p| p.passport()).and_then(|w| mkapp::flash::with_passport(&read(&f), &w))
        }
        "flash" => {
            let at = get("--at").map(|s| usize::from_str_radix(s.trim_start_matches("0x"), 16).unwrap_or_else(|_| die("bad --at"))).unwrap_or(0x100000);
            let (o, f) = (get("--orig").unwrap_or_else(|| die(USAGE)), get("--fw").unwrap_or_else(|| die(USAGE)));
            match get("--adi-hook-stub") {
                // EXPERIMENTAL capture hook: the vendor firmware boots normally, only its ADI write routine detours.
                Some(st) => {
                    let st = usize::from_str_radix(st.trim_start_matches("0x"), 16).unwrap_or_else(|_| die("bad --adi-hook-stub"));
                    mkapp::flash::patch_adi_hook(&read(&o), &read(&f), at, st)
                }
                None if args.iter().any(|a| a == "--own") => mkapp::flash::standalone(&read(&o), &read(&f), at),
                None => mkapp::flash::patch(&read(&o), &read(&f), at),
            }
        }
        _ => die(USAGE),
    }
    .unwrap_or_else(|e| die(&e));
    fs::write(&out, bytes).unwrap_or_else(|e| die(&format!("{out}: {e}")));
}
