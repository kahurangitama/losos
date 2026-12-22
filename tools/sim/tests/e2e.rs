use sc_appmgr::AppManager;
use sim::{parse_script, run, SimStorage, W};
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

/// Fresh, uniquely named fake SD card under the OS temp dir (never reuses or deletes anything).
fn sdcard(tag: &str) -> PathBuf {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("sc6531e-sim-{tag}-{}-{ns}", std::process::id()));
    fs::create_dir_all(d.join("apps")).unwrap();
    d
}

fn spec(id: &str, name: &str, icons: Option<Vec<Vec<u8>>>) -> mkapp::AppSpec {
    mkapp::AppSpec { id: id.into(), name: name.into(), vendor: "test".into(), icons, ..Default::default() }
}

fn add_app_spec(sd: &PathBuf, file: &str, s: &mkapp::AppSpec) {
    fs::write(sd.join("apps").join(file), mkapp::sim_app(s, 0).unwrap()).unwrap();
}

fn add_app_id(sd: &PathBuf, file: &str, id: &str, name: &str) {
    add_app_spec(sd, file, &spec(id, name, None));
}

fn add_app(sd: &PathBuf, file: &str, name: &str) {
    add_app_id(sd, file, &format!("com.test.{}", name.to_lowercase()), name);
}

fn px(fb: &[u16], x: usize, y: usize) -> u16 {
    fb[y * W as usize + x]
}

fn scan(sd: &PathBuf) -> (AppManager, sc_appmgr::ScanReport) {
    let mut st = SimStorage(sd.clone());
    let mut m = AppManager::new();
    let r = m.scan(&mut st);
    (m, r)
}

#[test]
fn discovers_only_valid_app_files() {
    let sd = sdcard("scan");
    add_app(&sd, "b.sexy", "Beta");
    add_app(&sd, "a.SEXY", "Alpha");
    fs::write(sd.join("apps/readme.txt"), b"not an app").unwrap();
    fs::write(sd.join("apps/broken.sexy"), vec![0xAAu8; 200]).unwrap();
    let (m, r) = scan(&sd);
    // The broken package was seen and refused; the text file was ignored silently.
    assert_eq!((r.registered, r.rejected), (2, 1));
    let names: Vec<_> = m.apps().iter().map(|a| a.name().to_string()).collect();
    assert_eq!(names, ["Alpha", "Beta"], "sorted by name");
}

#[test]
fn duplicate_ids_first_file_wins_and_corrupt_packages_are_refused() {
    let sd = sdcard("dup");
    add_app_id(&sd, "a.sexy", "com.test.same", "First");
    add_app_id(&sd, "b.sexy", "com.test.same", "Second");
    // Truncated package: total_size no longer equals the file size.
    let mut p = fs::read(sd.join("apps/a.sexy")).unwrap();
    p.truncate(p.len() - 1);
    fs::write(sd.join("apps/c.sexy"), p).unwrap();
    let (m, r) = scan(&sd);
    assert!(r.rejected >= 1);
    assert_eq!(m.apps().len(), 1, "only one app registered");
    assert_eq!(m.apps()[0].name(), "First");
}

#[test]
fn launch_app_and_return_to_menu_on_end() {
    let sd = sdcard("launch");
    add_app(&sd, "counter.sexy", "Counter");
    // Home -> OK opens the menu -> OK starts the only app -> End leaves it again
    let s = run(sd, parse_script("wait500,snap,ok,wait500,snap,ok,wait500,snap,end,wait500,snap").unwrap());
    let sh = s.sh.borrow();
    let shots = &sh.snapshots;
    assert_ne!(shots[0], shots[1], "OK opens the menu");
    assert_ne!(shots[1], shots[2], "OK starts the app");
    assert_eq!(shots[1], shots[3], "End leaves the app and shows the menu again");
    assert_eq!(px(&shots[2], 200, 150), 0, "inside the app: black background");
}

#[test]
fn empty_apps_dir_is_harmless() {
    let sd = sdcard("empty");
    let (m, r) = scan(&sd);
    assert_eq!((m.apps().len(), r.registered, r.rejected), (0, 0, 0));
    run(sd, parse_script("ok,snap").unwrap());
}

#[test]
fn package_icons_are_found_when_present_and_absent_otherwise() {
    let sd = sdcard("icons");
    let green = 0x07E0u16.to_le_bytes();
    // RGB565 plane, then the alpha plane: solid green, except that the top-left pixel is fully transparent
    let own: Vec<Vec<u8>> = sc_abi::ICON_SIDES
        .iter()
        .map(|&side| {
            let mut v: Vec<u8> = (0..side * side).flat_map(|_| green).collect();
            let mut alpha = vec![255u8; side * side];
            alpha[0] = 0;
            v.extend(alpha);
            v
        })
        .collect();
    add_app_spec(&sd, "a.sexy", &spec("com.test.alpha", "Alpha", Some(own)));
    add_app(&sd, "b.sexy", "Beta"); // no icon
    let (m, _) = scan(&sd);
    let mut st = SimStorage(sd);
    let side = sc_abi::ICON_SIDES[0];
    let mut buf = vec![0u8; side * side * 3];
    assert!(m.read_icon(&mut st, 0, side, &mut buf), "Alpha ships icons");
    assert_eq!(&buf[..2], &green[..]);
    assert_eq!(buf[side * side * 2], 0, "transparent corner");
    assert_eq!(buf[side * side * 2 + 1], 255);
    assert!(!m.read_icon(&mut st, 1, side, &mut buf), "Beta has none");
}

#[test]
fn bad_icon_size_is_rejected_by_the_packer() {
    assert!(mkapp::sim_app(&spec("com.test.x", "X", Some(vec![vec![0; 10]; 5])), 0).is_err());
}

fn add_native(sd: &PathBuf, file: &str, id: &str, name: &str, index: u32) {
    fs::write(sd.join("apps").join(file), mkapp::sim_app(&spec(id, name, None), index).unwrap()).unwrap();
}

#[test]
fn audio_api_streams_pcm_and_the_os_closes_it_when_the_app_returns() {
    let sd = sdcard("audio");
    add_native(&sd, "tone.sexy", "com.test.tone", "Tone", 1);
    // Home -> OK opens the menu -> OK starts the only app
    let s = run(sd, parse_script("wait500,ok,wait500,ok,wait800").unwrap());
    let a = s.audio.borrow();
    assert_eq!((a.opens, a.rate), (1, 8000));
    // The whole second reached the "DAC", in order, unmodified.
    assert_eq!(a.played.len(), 8000, "all samples drained");
    assert!(a.played[..8].iter().all(|&x| x == 8000) && a.played[8..16].iter().all(|&x| x == -8000));
    assert!(a.underruns <= 1, "only the final partial drain tick may find the queue empty (got {})", a.underruns);
    // The app never called audio_close: the loader did when it returned.
    assert!(!a.open && a.closes == 1);
}

/// The Files app on a card with one 50 KB file; `keys` are pressed with the permission question on the screen.
fn files_send(tag: &str, keys: &str) -> Vec<String> {
    let sd = sdcard(tag);
    let s = mkapp::AppSpec { permissions: sc_abi::perm::BLUETOOTH, ..spec("com.test.files", "Files", None) };
    fs::write(sd.join("apps/files.sexy"), mkapp::sim_app(&s, 3).unwrap()).unwrap();
    fs::write(sd.join("a note.txt"), vec![1u8; 50_000]).unwrap();
    let r = run(sd, parse_script(&format!("wait500,ok,wait500,ok,wait100,{keys}")).unwrap());
    let log = r.log.borrow().iter().filter(|l| l.starts_with("bt ")).cloned().collect();
    log
}

#[test]
fn files_sends_a_file_by_bluetooth_when_allowed() {
    // allow, open the file, Send
    assert_eq!(files_send("bt-ok", "ok,wait50,down,ok,wait50,softl,wait800,end,wait100"), ["bt send a note.txt 50000", "bt sent 50000"]);
    assert_eq!(files_send("bt-deny", "softr,wait50,down,star,wait50,end,wait100"), [""; 0]);
    assert_eq!(files_send("bt-end", "ok,wait50,down,star,wait10,end,wait100"), ["bt send a note.txt 50000", "bt cancelled"]);
}

/// The recording app on an empty card; `key` answers the permission question. The log and the card.
fn record(tag: &str, key: &str) -> (Vec<String>, PathBuf) {
    let sd = sdcard(tag);
    let s = mkapp::AppSpec { permissions: sc_abi::perm::MICROPHONE, ..spec("com.test.mic", "Mic", None) };
    fs::write(sd.join("apps/mic.sexy"), mkapp::sim_app(&s, 4).unwrap()).unwrap();
    let r = run(sd.clone(), parse_script(&format!("wait500,ok,wait500,ok,wait100,{key},wait300")).unwrap());
    let log = r.log.borrow().iter().filter(|l| l.starts_with("mic")).cloned().collect();
    (log, sd)
}

#[test]
fn recording_needs_the_permission_and_ends_with_the_app() {
    let (log, sd) = record("mic-ok", "ok");
    assert_eq!(log, ["mic 16000", "mic off"]);
    let f = fs::read(sd.join("Моя нотатка.bin")).unwrap();
    assert!(f.len() >= 6400 && f.starts_with(b"head") && !sd.join("REC.BIN").exists());
    let (log, sd) = record("mic-deny", "softr");
    assert!(log.is_empty() && !sd.join("REC.BIN").exists());
}

/// A card with the voice recorder, after `keys` in it.
fn recorder(tag: &str, keys: &str) -> (PathBuf, sim::Sim) {
    let sd = sdcard(tag);
    let s = mkapp::AppSpec { permissions: sc_abi::perm::MICROPHONE | sc_abi::perm::BLUETOOTH, ..spec("com.sc6531e.recorder", "Recorder", None) };
    fs::write(sd.join("apps/recorder.sexy"), mkapp::sim_app(&s, 5).unwrap()).unwrap();
    fs::create_dir_all(sd.join("input")).unwrap();
    let r = run(sd.clone(), parse_script(&format!("wait500,ok,wait500,ok,wait300,ok,wait1500,{keys},wait300,end,wait500")).unwrap());
    (sd, r)
}

#[test]
fn recorder_keeps_what_was_said_and_plays_it_quietly() {
    // three seconds, a mark, a pause, two seconds more, stop, listen, louder once
    let (sd, r) = recorder("rec", "ok,wait1000,pound,wait2000,ok,wait1500,ok,wait2000,softr,wait300,ok,wait300,up,wait6500");
    let f = fs::read(sd.join("Recordings/Запис 001.mp3")).unwrap();
    assert!(f.starts_with(b"ID3"));
    let sound = (f.len() - 1024) as f32 / 16_000.0;
    assert!(sound > 4.7, "{sound} s");
    let a = r.audio.borrow();
    assert_eq!(a.rate, 48_000);
    assert!((a.played.len() as f32 / 48_000.0 - sound).abs() < 0.2, "{} played", a.played.len());
    assert!(a.played.iter().any(|s| s.abs() > 1000) && a.played[..480].iter().all(|s| s.abs() < 600), "fades in");
    assert_eq!(a.loudest, 6, "the second step");
}

#[test]
fn recorder_finishes_when_the_app_is_closed() {
    let (sd, _) = recorder("rec-end", "ok,wait2000");
    let f = fs::read(sd.join("Recordings/Запис 001.mp3")).unwrap();
    assert!(f.len() > 1024 + 28_000 && f[1024] == 0xff);
    let (sd, _) = recorder("rec-cancel", "ok,wait1500,ok,softl,wait100,softl,wait300");
    assert_eq!(fs::read_dir(sd.join("Recordings")).unwrap().count(), 0);
}
