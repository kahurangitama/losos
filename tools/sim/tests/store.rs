//! Caviar, from the list to the installed app, against the store that `mkapp` builds and serves.
use ed25519_dalek::SigningKey;
use mkapp::{store, AppSpec};
use sc_abi::{perm, Version};
use sc_store::Source;
use sim::{parse_script, run_with_store, SimStorage, Sim};
use std::{fs, net::TcpListener, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};

fn folder(tag: &str) -> PathBuf {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("sc6531e-store-{tag}-{}-{ns}", std::process::id()));
    fs::create_dir_all(d.join("apps")).unwrap();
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
    let specs = [
        spec("Alpha", "1.1.0"),
        AppSpec { permissions: perm::MICROPHONE, icons: Some(vec![icon(24), icon(48)]), resources: vec![(9, 1, noise(beta))], ..spec("Beta", "1.0.0") },
        AppSpec { min_os: Version::parse("9.0.0").unwrap(), ..spec("Gamma", "2.0.0") },
    ];
    let dir = folder(tag);
    let files = store::build(&specs.iter().map(app).collect::<Vec<_>>(), &specs, &SigningKey::from_bytes(&[7; 32])).unwrap();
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
    fs::write(sd.join("apps/alpha.cvr"), app(&spec("Alpha", "1.0.0"))).unwrap();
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
    fs::read_dir(sd.join("apps")).unwrap().filter_map(|e| of(e.unwrap())).collect()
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
