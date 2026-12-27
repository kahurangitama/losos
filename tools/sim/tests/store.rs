//! Caviar, from the list to the installed app, against the store that `mkapp` builds and serves.
use ed25519_dalek::SigningKey;
use mkapp::{store, AppSpec};
use sc_abi::{perm, Category, Kind, Version};
use sc_store::Source;
use sim::{parse_script, run_with_store, SimStorage, Sim};
use std::{fs, net::TcpListener, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

fn folder(tag: &str) -> PathBuf {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("sc6531e-store-{tag}-{}-{ns}", std::process::id()));
    fs::create_dir_all(d.join(".losos/apps")).unwrap();
    d
}

fn spec(name: &str, version: &str) -> AppSpec {
    let about = [("en".to_string(), format!("{name} is an app for tests of the store.")), ("uk".to_string(), format!("{name} перевіряє магазин."))].into();
    AppSpec { id: format!("com.test.{}", name.to_lowercase()), name: name.into(), vendor: "test".into(), version: Version::parse(version).unwrap(), about, ..Default::default() }
}

fn app(s: &AppSpec) -> Vec<u8> {
    mkapp::sim_app(s, 0).unwrap()
}

/// Bytes that LZMA cannot make smaller.
fn noise(n: usize) -> Vec<u8> {
    let mut x = 1u32;
    (0..n).map(|_| { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as u8 }).collect()
}

/// A store with an update of Alpha, a big new Beta and a Gamma for a later system.
fn repository(tag: &str) -> PathBuf {
    repository_of(tag, 150_000)
}

fn repository_of(tag: &str, beta: usize) -> PathBuf {
    let icon = |side: usize| [vec![0xE0, 0x07].repeat(side * side), vec![255; side * side]].concat();
    let shot = |colour: [u8; 2]| (240, 320, colour.repeat(240 * 320));
    let lang = AppSpec { kind: Kind::Language, tells: true, languages: vec!["uk".into()], min_os: Version::parse("0.9.3").unwrap(), ..spec("Ukrainian", "1.0.0") };
    let keys = AppSpec { kind: Kind::Input, ..AppSpec { id: "com.test.keys".into(), name: "Keys T9".into(), ..lang.clone() } };
    let paper = AppSpec { kind: Kind::Wallpaper, languages: vec![], ..AppSpec { id: "com.test.paper".into(), name: "Paper".into(), ..lang.clone() } };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pack = mkapp::lang::build(&fs::read_to_string(root.join("lang/uk.txt")).unwrap()).unwrap();
    let words = mkapp::input::build(&fs::read_to_string(root.join("lang/input/uk.txt")).unwrap(), "мама\nпривіт\n").unwrap();
    let extensions = [mkapp::data_app(&lang, &pack).unwrap(), mkapp::data_app(&keys, &words).unwrap(), mkapp::sim_app(&paper, 0).unwrap()];
    let specs = [
        AppSpec { category: Category::Games, screens: vec![(240, 320), (128, 160)], languages: vec!["en".into(), "uk".into()], tells: true, shots: vec![shot([0, 0xF8]), shot([0xE0, 7]), shot([0x1F, 0])],
            min_os: Version::parse("0.9.3").unwrap(), ..spec("Alpha", "1.1.0") },
        AppSpec { permissions: perm::MICROPHONE, icons: Some(vec![icon(24), icon(48)]), resources: vec![(9, 1, noise(beta))], ..spec("Beta", "1.0.0") },
        AppSpec { min_os: Version::parse("9.0.0").unwrap(), ..spec("Gamma", "2.0.0") },
    ];
    let dir = folder(tag);
    let packages: Vec<_> = specs.iter().map(app).chain(extensions).collect();
    let files = store::build(&packages, &[&specs[..], &[lang, keys, paper]].concat(), &SigningKey::from_bytes(&[7; 32])).unwrap();
    store::write(&dir, &files).unwrap();
    dir
}

fn serve(dir: &Path, key: u8) -> Source {
    let at = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", at.local_addr().unwrap()).leak();
    let dir = dir.to_path_buf();
    std::thread::spawn(move || store::serve(&dir, at));
    Source { url, keys: vec![SigningKey::from_bytes(&[key; 32]).verifying_key().to_bytes()].leak() }
}

fn card(tag: &str) -> PathBuf {
    let sd = folder(tag);
    fs::write(sd.join(".losos/apps/alpha.cvr"), app(&spec("Alpha", "1.0.0"))).unwrap();
    sd
}

fn play(tag: &str, sd: &Path, steps: &str, from: Source, rings: std::ops::Range<u32>) -> Sim {
    let s = run_with_store(sd.to_path_buf(), parse_script(steps).unwrap(), from, rings);
    if let Ok(d) = std::env::var("SHOTS") {
        for (i, f) in s.sh.borrow().snapshots.iter().enumerate() {
            sim::write_png(&PathBuf::from(&d).join(format!("{tag}{i}.png")), f);
        }
    }
    s
}

/// Name and version of the apps on the card, sorted.
fn apps(sd: &Path) -> Vec<String> {
    let mut m = sc_appmgr::AppManager::new(&[], &[]);
    let mut st = SimStorage(sd.to_path_buf());
    m.scan(&mut st, &mut vec![0; 256 * 1024], &|_| 0);
    let mut v = vec![];
    m.each(&mut st, &mut |_, a| {
        v.push(format!("{} {}", a.name(), a.version()));
        false
    });
    v.sort();
    v
}

fn parts(sd: &Path) -> Vec<u64> {
    let of = |e: fs::DirEntry| e.path().extension().is_some_and(|x| x == "PRT").then(|| e.metadata().unwrap().len());
    fs::read_dir(sd.join(".losos/cache/parts")).unwrap().filter_map(|e| of(e.unwrap())).collect()
}

/// From Home to the list: after Messages, Contacts, Phone, Settings and Alpha.
const OPEN: &str = "wait500,softl,wait500,6,wait1000";

#[test]
fn updates_installs_and_deletes() {
    let (sd, from) = (card("full"), serve(&repository("full"), 7));
    // update Alpha; Beta: break off, go on, look at the page; then delete Alpha
    let steps = format!("{OPEN},snap,ok,wait500,snap,ok,wait1500,snap,wait2000,softr,wait500,snap,down,ok,wait500,snap,ok,wait300,snap,ok,wait500,snap,wait2000,ok,wait4000,snap,\
        softr,wait500,down,ok,wait500,snap,softr,wait500,up,up,ok,wait500,softl,wait500,snap,ok,wait500,snap");
    play("full", &sd, &steps, from, 0..0);
    assert_eq!(apps(&sd), ["Beta 1.0.0"]);
    assert!(parts(&sd).is_empty());
}

#[test]
fn leaving_the_page_pauses_the_download() {
    let (sd, from) = (card("pause"), serve(&repository_of("pause", 600_000), 7));
    play("pause", &sd, &format!("{OPEN},down,ok,wait500,ok,wait300,softr,wait3000,snap"), from, 0..0);
    assert_eq!(apps(&sd), ["Alpha 1.0.0"]);
    assert!(matches!(parts(&sd)[..], [n] if n > 0 && n < 600_000), "{:?}", parts(&sd));
    play("resume", &sd, &format!("{OPEN},down,ok,wait500,ok,wait9000,snap"), from, 0..0);
    assert_eq!(apps(&sd), ["Alpha 1.0.0", "Beta 1.0.0"]);
}

#[test]
fn a_call_pauses_the_download() {
    let (sd, from) = (card("call"), serve(&repository_of("call", 600_000), 7));
    play("call", &sd, &format!("{OPEN},down,ok,wait500,ok,wait5000,snap"), from, 8300..9300);
    assert_eq!(apps(&sd), ["Alpha 1.0.0"]);
    assert_eq!(parts(&sd).len(), 1);
}

#[test]
fn a_foreign_signature_is_refused() {
    let (sd, from) = (card("foreign"), serve(&repository("foreign"), 8));
    play("foreign", &sd, &format!("{OPEN},ok,wait500,ok,wait1000,snap"), from, 0..0);
    assert_eq!(apps(&sd), ["Alpha 1.0.0"], "the installed version stays");
    assert!(parts(&sd).is_empty());
}

#[test]
fn without_a_network_the_saved_list_is_shown() {
    let (sd, from) = (card("offline"), serve(&repository("offline"), 7));
    // nobody listens on this port any more
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let nowhere = Source { url: format!("http://{nobody}/").leak(), ..from };
    let none = play("none", &sd, &format!("{OPEN},snap"), nowhere, 0..0);
    let online = play("online", &sd, &format!("{OPEN},snap"), from, 0..0);
    let saved = play("saved", &sd, &format!("{OPEN},wait3000,snap"), nowhere, 0..0);
    let at = |s: &Sim, y: usize| s.sh.borrow().snapshots[0][y * 240..(y + 200) * 240].to_vec();
    assert!(at(&online, 60) != at(&none, 60));
    assert!(at(&online, 60) == at(&saved, 60));
}

/// The packages that are no apps.
fn in_ext(sd: &Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(sd.join(".losos/apps")).map(|d| d.map(|e| e.unwrap().file_name().to_string_lossy().to_uppercase()).collect()).unwrap_or_default();
    v.retain(|n: &String| !n.starts_with("ALPHA") && !n.starts_with("BETA"));
    v.sort();
    v
}

/// Extensions are the last tab. Its rows: Keys, Paper, Ukrainian.
const EXTENSIONS: &str = "wait2500,left,wait500";

#[test]
fn extensions_are_installed_used_and_deleted() {
    let (sd, from) = (card("ext"), serve(&repository("ext"), 7));
    let steps = format!("{OPEN},{EXTENSIONS},snap,down,down,wait200,ok,wait800,snap,ok,wait2500,snap,ok,wait1000,snap,softr,wait500,\
        up,wait200,ok,wait500,ok,wait2500,snap,ok,wait500,snap,down,wait100,ok,wait800,snap");
    play("ext", &sd, &steps, from, 0..0);
    assert_eq!(in_ext(&sd), ["PAPER.CVR", "UKRAINIA.CVR"]);
    assert_eq!(apps(&sd), ["Alpha 1.0.0"], "they are no apps");
    // they are there after a restart, and go away again
    let steps = format!("{OPEN},{EXTENSIONS},down,wait200,ok,wait500,snap,softl,wait500,snap,ok,wait1000,snap");
    play("exts", &sd, &steps, from, 0..0);
    assert_eq!(in_ext(&sd), ["UKRAINIA.CVR"]);
}

#[test]
fn text_entry_comes_as_an_extension() {
    let (sd, from) = (card("t9"), serve(&repository("t9"), 7));
    play("t9", &sd, &format!("{OPEN},{EXTENSIONS},ok,wait500,ok,wait2500,ok,wait500,snap"), from, 0..0);
    assert_eq!(in_ext(&sd), ["KEYS.CVR"]);
}

#[test]
fn an_app_shows_its_pictures() {
    let (sd, from) = (card("shots"), serve(&repository("shots"), 7));
    let steps = format!("{OPEN},wait1500,ok,wait100,snap,wait1500,snap,right,wait50,snap,wait1500,snap,right,wait1500,snap,right,wait1500,snap,right,wait1500,snap,softr,wait500,snap");
    let s = play("shots", &sd, &steps, from, 0..0);
    let s = s.sh.borrow();
    let middle = |i: usize| s.snapshots[i][150 * 240 + 120];
    assert_eq!([middle(3), middle(4), middle(5), middle(6)], [0xF800, 0x07E0, 0x001F, 0xF800], "round and round");
    assert!(s.snapshots[1] == s.snapshots[7], "back on the page");
    // they are kept while the list has the app, not the pieces of older versions
    let kept: Vec<_> = fs::read_dir(sd.join(".losos/cache/store")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| n.contains(".S") || n.ends_with(".MED")).collect();
    assert_eq!(kept.len(), 4, "{kept:?}");
}

#[test]
fn the_list_says_when_it_is_fetched() {
    let (sd, from) = (card("status"), serve(&repository("status"), 7));
    let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let nowhere = Source { url: format!("http://{nobody}/").leak(), ..from };
    // it promises a list and does not send it
    let mute = TcpListener::bind("127.0.0.1:0").unwrap();
    let slow = Source { url: format!("http://{}/", mute.local_addr().unwrap()).leak(), ..from };
    std::thread::spawn(move || {
        let mut held = vec![];
        for mut s in mute.incoming().flatten() {
            use std::io::Write;
            let _ = s.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 500\r\nContent-Range: bytes 0-499/500\r\n\r\n");
            held.push(s);
        }
    });
    let top = |s: &Sim, i: usize| s.sh.borrow().snapshots[i][20 * 240..44 * 240].to_vec();
    play("first", &sd, &format!("{OPEN},wait2000"), from, 0..0);
    let busy = play("status-busy", &sd, &format!("{OPEN},snap,wait150,snap"), slow, 0..0);
    let fresh = play("status-fresh", &sd, &format!("{OPEN},wait2500,snap,wait150,snap"), from, 0..0);
    let old = play("status-old", &sd, &format!("{OPEN},wait2500,snap"), nowhere, 0..0);
    assert!(top(&busy, 0) != top(&busy, 1), "something moves while the list is fetched");
    assert!(top(&fresh, 0) == top(&fresh, 1) && top(&fresh, 0) != top(&old, 0));
}
