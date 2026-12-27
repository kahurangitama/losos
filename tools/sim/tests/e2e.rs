use sc_appmgr::AppManager;
use sim::{parse_script, run, run_blind, run_in_network, run_offered, SimStorage, W};
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

/// Fresh, uniquely named fake SD card under the OS temp dir (never reuses or deletes anything).
fn sdcard(tag: &str) -> PathBuf {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("sc6531e-sim-{tag}-{}-{ns}", std::process::id()));
    fs::create_dir_all(d.join(".losos/apps")).unwrap();
    d
}

fn spec(id: &str, name: &str, icons: Option<Vec<Vec<u8>>>) -> mkapp::AppSpec {
    mkapp::AppSpec { id: id.into(), name: name.into(), vendor: "test".into(), icons, ..Default::default() }
}

fn add_app_spec(sd: &PathBuf, file: &str, s: &mkapp::AppSpec) {
    fs::write(sd.join(".losos/apps").join(file), mkapp::sim_app(s, 0).unwrap()).unwrap();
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
    let mut m = AppManager::new(&[], &[]);
    let r = m.scan(&mut st, &mut vec![0; 256 * 1024], &|_| 0);
    (m, r)
}

fn names(sd: &PathBuf, m: &AppManager) -> Vec<String> {
    let mut v = vec![];
    m.each(&mut SimStorage(sd.clone()), &mut |_, t| {
        v.push(t.name().to_string());
        false
    });
    v
}

/// macOS leaves a `._` file beside each package it copies.
#[test]
fn finds_apps_among_many_other_files() {
    let sd = sdcard("scan-many");
    for i in 0..40 {
        fs::write(sd.join(format!(".losos/apps/._{i}.cvr")), vec![0u8; 4096]).unwrap();
    }
    for i in 0..18 {
        add_app(&sd, &format!("app{i}.cvr"), &format!("App{i}"));
    }
    let (m, r) = scan(&sd);
    assert_eq!((m.count(), r.rejected, r.dropped), (18, 40, 0));
}

#[test]
fn discovers_only_valid_app_files() {
    let sd = sdcard("scan");
    add_app(&sd, "b.cvr", "Beta");
    add_app(&sd, "a.CVR", "Alpha");
    fs::write(sd.join(".losos/apps/readme.txt"), b"not an app").unwrap();
    fs::write(sd.join(".losos/apps/broken.cvr"), vec![0xAAu8; 200]).unwrap();
    let (m, r) = scan(&sd);
    // The broken package was seen and refused; the text file was ignored silently.
    assert_eq!((r.registered, r.rejected), (2, 1));
    assert_eq!(names(&sd, &m), ["Alpha", "Beta"], "sorted by name");
}

#[test]
fn duplicate_ids_first_file_wins_and_corrupt_packages_are_refused() {
    let sd = sdcard("dup");
    add_app_id(&sd, "a.cvr", "com.test.same", "First");
    add_app_id(&sd, "b.cvr", "com.test.same", "Second");
    // Truncated package: total_size no longer equals the file size.
    let mut p = fs::read(sd.join(".losos/apps/a.cvr")).unwrap();
    p.truncate(p.len() - 1);
    fs::write(sd.join(".losos/apps/c.cvr"), p).unwrap();
    let (m, r) = scan(&sd);
    assert!(r.rejected >= 1);
    assert_eq!(m.count(), 1, "only one app registered");
    assert_eq!(names(&sd, &m)[0], "First");
}

#[test]
fn launch_app_and_return_to_menu_on_end() {
    let sd = sdcard("launch");
    add_app(&sd, "keys.cvr", "Keys");
    // Home -> OK opens the menu on Contacts -> Down: the only app, after the four of the system -> OK starts it -> End leaves it again
    let s = run(sd, parse_script("wait500,snap,ok,wait500,down,wait500,snap,ok,wait500,snap,end,wait500,snap").unwrap());
    let sh = s.sh.borrow();
    let shots = &sh.snapshots;
    assert_ne!(shots[0], shots[1], "OK opens the menu");
    assert_ne!(shots[1], shots[2], "OK starts the app");
    assert_eq!(shots[1], shots[3], "End leaves the app and shows the menu again");
    assert_eq!(px(&shots[2], 200, 150), sc_sdk::rgb(0, 24, 0), "inside the app: its background");
}

/// Far more apps than have a place in memory: the last ones are shown and start, in the grid and in the list.
#[test]
fn many_apps_are_shown_and_start() {
    let sd = sdcard("many");
    for i in 0..1300 {
        add_app_id(&sd, &format!("a{i:04}.cvr"), &format!("com.test.a{i}"), &format!("App {i:04}"));
    }
    // left from the first tile goes round to the last page
    let s = run(sd, parse_script("wait500,ok,wait800,left,wait500,left,wait800,snap,ok,wait500,snap,end,wait800,snap").unwrap());
    let sh = s.sh.borrow();
    let shots = &sh.snapshots;
    if let Ok(d) = std::env::var("SHOTS") {
        for (i, f) in shots.iter().enumerate() {
            sim::write_png(&PathBuf::from(&d).join(format!("many{i}.png")), f);
        }
    }
    assert_eq!(px(&shots[1], 200, 150), sc_sdk::rgb(0, 24, 0), "inside the app: its background");
    assert_eq!(shots[0], shots[2], "back at the same tile");
}

/// The list keeps a few rows and refills them; at its end the last app starts too.
#[test]
fn list_layout_scrolls_through_many_apps() {
    let sd = sdcard("list");
    for i in 0..60 {
        add_app_id(&sd, &format!("a{i:04}.cvr"), &format!("com.test.a{i}"), &format!("App {i:04}"));
    }
    let list = "wait500,ok,wait800,4,wait800,down,wait200,down,wait200,ok,wait500,down,wait200,down,wait200,down,wait200,down,wait200,down,wait200,down,wait200,ok,wait300,end,wait800,ok,wait800";
    let s = run(sd, parse_script(&format!("{list},up,wait300,up,wait800,snap,ok,wait500,snap,end,wait800,ok,wait500,snap,end,wait300")).unwrap());
    let sh = s.sh.borrow();
    let shots = &sh.snapshots;
    if let Ok(d) = std::env::var("SHOTS") {
        for (i, f) in shots.iter().enumerate() {
            sim::write_png(&PathBuf::from(&d).join(format!("list{i}.png")), f);
        }
    }
    assert_eq!(px(&shots[1], 200, 150), sc_sdk::rgb(0, 24, 0), "inside the app: its background");
    assert_eq!(shots[1], shots[2], "End goes back to the same row");
}

/// An app of the firmware needs no card.
#[test]
fn bundled_app_starts_without_a_file() {
    let sd = sdcard("bundled");
    let app: &'static [u8] = Box::leak(mkapp::sim_app(&spec("com.test.keys", "Keys", None), 0).unwrap().into_boxed_slice());
    let bundled: &'static [&'static [u8]] = Box::leak(vec![app].into_boxed_slice());
    let s = sim::run_with_bundled(sd, parse_script("wait500,ok,wait500,down,wait500,snap,ok,wait500,snap,end,wait500,snap").unwrap(), bundled);
    let sh = s.sh.borrow();
    let shots = &sh.snapshots;
    assert_eq!(px(&shots[1], 200, 150), sc_sdk::rgb(0, 24, 0), "inside the app: its background");
    assert_eq!(shots[0], shots[2], "End shows the menu again");
}

#[test]
fn empty_apps_dir_is_harmless() {
    let sd = sdcard("empty");
    let (m, r) = scan(&sd);
    assert_eq!((m.count(), r.registered, r.rejected), (0, 0, 0));
    run(sd, parse_script("wait500,ok,wait500,5,wait800").unwrap());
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
    add_app_spec(&sd, "a.cvr", &spec("com.test.alpha", "Alpha", Some(own)));
    add_app(&sd, "b.cvr", "Beta"); // no icon
    let (m, _) = scan(&sd);
    let mut st = SimStorage(sd.clone());
    let side = sc_abi::ICON_SIDES[0];
    let mut buf = vec![0u8; side * side * 3];
    assert!(m.read_icon(&mut st, &m.get(&mut SimStorage(sd.clone()), 0).unwrap(), side, &mut buf), "Alpha ships icons");
    assert_eq!(&buf[..2], &green[..]);
    assert_eq!(buf[side * side * 2], 0, "transparent corner");
    assert_eq!(buf[side * side * 2 + 1], 255);
    assert!(!m.read_icon(&mut st, &m.get(&mut SimStorage(sd.clone()), 1).unwrap(), side, &mut buf), "Beta has none");
}

#[test]
fn bad_icon_size_is_rejected_by_the_packer() {
    assert!(mkapp::sim_app(&spec("com.test.x", "X", Some(vec![vec![0; 10]; 2])), 0).is_err());
}

fn add_native(sd: &PathBuf, file: &str, id: &str, name: &str, index: u32) {
    fs::write(sd.join(".losos/apps").join(file), mkapp::sim_app(&spec(id, name, None), index).unwrap()).unwrap();
}

#[test]
fn audio_api_streams_pcm_and_the_os_closes_it_when_the_app_returns() {
    let sd = sdcard("audio");
    add_native(&sd, "tone.cvr", "com.test.tone", "Tone", 1);
    // Home -> OK opens the menu -> key 5 starts the only app
    let s = run(sd, parse_script("wait500,ok,wait500,5,wait800").unwrap());
    let a = s.audio.borrow();
    assert_eq!((a.opens, a.rate), (1, 8000));
    // The whole second reached the "DAC", in order, at the common loudness.
    assert_eq!(a.played.len(), 8000, "all samples drained");
    assert!(a.played.chunks(8).enumerate().all(|(i, c)| c.iter().all(|&x| (4000..=8000).contains(&(x * [1, -1][i % 2])))));
    assert!(a.underruns <= 1, "only the final partial drain tick may find the queue empty (got {})", a.underruns);
    // The app never called audio_close: the loader did when it returned.
    assert!(!a.open && a.closes == 1);
}

/// The Files app on a card with one 50 KB file; `keys` are pressed with the permission question on the screen.
fn files_send(tag: &str, keys: &str) -> Vec<String> {
    let sd = sdcard(tag);
    let s = mkapp::AppSpec { permissions: sc_abi::perm::BLUETOOTH, ..spec("com.test.files", "Files", None) };
    fs::write(sd.join(".losos/apps/files.cvr"), mkapp::sim_app(&s, 3).unwrap()).unwrap();
    fs::write(sd.join("a note.txt"), vec![1u8; 50_000]).unwrap();
    let r = run(sd, parse_script(&format!("wait500,ok,wait500,4,wait100,{keys}")).unwrap());
    let log = r.log.borrow().iter().filter(|l| l.starts_with("bt ")).cloned().collect();
    log
}

#[test]
fn files_sends_a_file_by_bluetooth_when_allowed() {
    // allow, open the file, Send
    assert_eq!(files_send("bt-ok", "ok,wait50,ok,wait50,softl,wait800,end,wait100"), ["bt send a note.txt 50000", "bt sent 50000"]);
    assert_eq!(files_send("bt-deny", "softr,wait50,softl,wait50,down,wait30,down,wait30,down,wait30,down,wait30,down,wait30,down,wait30,ok,wait50,end,wait100"), [""; 0]);
    assert_eq!(files_send("bt-end", "ok,wait50,softl,wait50,down,wait30,down,wait30,down,wait30,down,wait30,down,wait30,down,wait30,ok,wait10,end,wait100"), ["bt send a note.txt 50000", "bt cancelled"]);
}

/// Files in Ukrainian or English on the card `sd`; the keys are pressed in its first list. Pictures go to `SHOTS`.
fn files(sd: &std::path::Path, tag: &str, keys: &str) {
    add_native(&sd.to_path_buf(), "files.cvr", "com.test.files", "Files", 3);
    let r = run(sd.to_path_buf(), parse_script(&format!("wait500,ok,wait500,4,wait300,{keys},wait300,end,wait300")).unwrap());
    if let Ok(d) = std::env::var("SHOTS") {
        for (i, f) in r.sh.borrow().snapshots.iter().enumerate() {
            sim::write_png(&std::path::PathBuf::from(&d).join(format!("files-{tag}{i}.png")), f);
        }
    }
}

const DOWN: &str = "down,wait50";
fn downs(n: usize) -> String {
    vec![DOWN; n].join(",")
}

fn visible(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|n| !n.starts_with('.')).collect();
    v.sort();
    v
}

/// Files deletes through its options and offers no deleting in the phone's own memory.
#[test]
fn files_deletes_from_the_options() {
    let sd = sdcard("files-del");
    fs::create_dir_all(sd.join("Phone memory/Photos")).unwrap();
    fs::create_dir_all(sd.join("old/deep")).unwrap();
    for f in ["old/x.txt", "old/deep/y.txt", "old/deep/._y.txt", "a note.txt"] {
        fs::write(sd.join(f), b"text").unwrap();
    }
    // rows: Phone memory, old, a note.txt. In the phone's memory the options are Open, Choose several, Choose all, Copy
    let phone = "ok,wait100,softl,wait100,snap,softr,wait100,pound,wait100,snap,softr,wait100";
    // the last option of the note; then the folder with the key
    let gone = format!("{},softl,wait100,up,wait50,snap,ok,wait100,snap,softl,wait300", downs(2));
    files(&sd, "del", &format!("snap,{phone},{gone},snap,pound,wait100,snap,ok,wait300,snap"));
    assert_eq!(visible(&sd), ["Phone memory"]);
    assert!(sd.join("Phone memory/Photos").exists());
}

#[test]
fn files_moves_and_copies_several_at_once() {
    let sd = sdcard("files-move");
    fs::create_dir_all(sd.join("Album/in")).unwrap();
    for i in 1..6 {
        fs::write(sd.join(format!("f{i}.txt")), vec![i as u8; 40_000]).unwrap();
    }
    fs::write(sd.join("Album/in/z.txt"), b"z").unwrap();
    // rows: Album, f1 .. f5 in the order of the directory: whichever two are chosen with *, they move into Album
    let choose = format!("{DOWN},star,wait50,star,wait50,snap");
    // with files chosen the options are Choose all, Move, Copy, Delete
    let mv = format!("softl,wait100,snap,{DOWN},ok,wait100,up,wait50,up,wait50,up,wait50,snap,ok,wait100,softl,wait100,snap,ok,wait500,snap");
    files(&sd, "move", &format!("{choose},{mv}"));
    let moved: Vec<_> = visible(&sd.join("Album")).into_iter().filter(|n| n != "in").collect();
    assert_eq!((moved.len(), visible(&sd).len()), (2, 4), "{moved:?}");
    for n in &moved {
        assert_eq!(fs::read(sd.join("Album").join(n)).unwrap(), vec![n.as_bytes()[1] - b'0'; 40_000]);
    }
    // the folder is copied beside itself, with all that is in it; options: Open, Choose several, Choose all, Move, Copy
    files(&sd, "copy", &format!("softl,wait100,{},ok,wait100,softl,wait100,ok,wait900,snap", downs(4)));
    assert_eq!(visible(&sd.join("Album (2)")), visible(&sd.join("Album")));
    assert_eq!(fs::read(sd.join("Album (2)/in/z.txt")).unwrap(), b"z");
    for n in &moved {
        assert_eq!(fs::read(sd.join("Album (2)").join(n)).unwrap().len(), 40_000);
    }
}

#[test]
fn files_renames_and_makes_folders() {
    let sd = sdcard("files-name");
    fs::write(sd.join("q.txt"), b"text").unwrap();
    // Rename is the sixth option; "q" goes, "ad" comes
    let type_ad = "softr,wait100,2,wait1500,3,wait1500";
    files(&sd, "name", &format!("softl,wait100,snap,{},ok,wait100,snap,{type_ad},snap,ok,wait300,snap", downs(5)));
    assert_eq!(visible(&sd).iter().map(|n| n.to_lowercase()).collect::<Vec<_>>(), ["ad.txt"]);
    // New folder is the last but one; an empty name is refused
    files(&sd, "folder", "softl,wait100,up,wait50,up,wait50,ok,wait100,ok,wait100,snap,2,wait1500,ok,wait300,snap");
    assert_eq!(visible(&sd).iter().map(|n| n.to_lowercase()).collect::<Vec<_>>(), ["a", "ad.txt"]);
    assert!(sd.join(visible(&sd)[0].as_str()).is_dir());
}

#[test]
fn files_installs_a_package() {
    let sd = sdcard("files-install");
    let app = |v: &str| mkapp::sim_app(&mkapp::AppSpec { version: sc_abi::Version::parse(v).unwrap(), ..spec("com.test.new", "Newcomer", None) }, 0).unwrap();
    let installed = |sd: &std::path::Path| {
        let mut v = visible(&sd.join(".losos/apps"));
        v.retain(|n| n != "files.cvr");
        v
    };
    fs::write(sd.join("downloaded app.cvr"), app("1.0.0")).unwrap();
    // the menu has it at once: End leaves Files, whose tile stays selected, and the new one is beside it
    files(&sd, "install", "ok,wait100,snap,ok,wait300,snap,softr,wait100,snap,end,wait500,snap");
    let first = installed(&sd);
    assert_eq!((visible(&sd).len(), first.len()), (0, 1), "{first:?}");
    // the same again is refused, a newer one takes its place, and what is no package stays
    fs::write(sd.join("again.cvr"), app("1.0.0")).unwrap();
    files(&sd, "again", "ok,wait100,ok,wait300,snap");
    assert_eq!((visible(&sd), installed(&sd)), (vec!["again.cvr".to_string()], first.clone()));
    fs::write(sd.join("again.cvr"), app("1.1.0")).unwrap();
    files(&sd, "newer", "ok,wait100,ok,wait300,snap");
    assert!(visible(&sd).is_empty() && installed(&sd).len() == 1 && installed(&sd) != first);
    fs::write(sd.join("bad.cvr"), vec![7; 900]).unwrap();
    files(&sd, "bad", "ok,wait100,ok,wait300,snap");
    assert_eq!(visible(&sd), ["bad.cvr"]);
}

/// The options of a tile remove the app; its data only when that is marked and confirmed.
#[test]
fn the_menu_deletes_an_app_and_its_data_when_asked() {
    let play = |tag: &str, keys: &str| {
        let sd = sdcard(&format!("uninstall-{tag}"));
        add_app_id(&sd, "radio.cvr", "com.sc6531e.radio", "Radio");
        add_app_id(&sd, "zebra.cvr", "com.test.zebra", "Zebra");
        for app in ["radio", "gallery"] {
            fs::create_dir_all(sd.join(".losos/data").join(app)).unwrap();
            fs::write(sd.join(".losos/data").join(app).join("X.CFG"), b"x").unwrap();
        }
        let r = run(sd.clone(), parse_script(&format!("wait500,ok,wait500,down,wait500,softl,wait500,snap,up,wait200,ok,wait500,snap,{keys},snap")).unwrap());
        if let Ok(d) = std::env::var("SHOTS") {
            for (i, f) in r.sh.borrow().snapshots.iter().enumerate() {
                sim::write_png(&PathBuf::from(&d).join(format!("uninstall-{tag}{i}.png")), f);
            }
        }
        assert!(sd.join(".losos/data/gallery/X.CFG").exists() && sd.join(".losos/apps/zebra.cvr").exists(), "nothing of the others");
        (sd.join(".losos/apps/radio.cvr").exists(), sd.join(".losos/data/radio/X.CFG").exists())
    };
    assert_eq!(play("back", "softr,wait500"), (true, true));
    assert_eq!(play("app", "ok,wait500"), (false, true));
    assert_eq!(play("no", "softl,wait200,snap,ok,wait300,snap,softr,wait300,softl,wait200,ok,wait500"), (false, true), "thought better of it");
    assert_eq!(play("data", "softl,wait200,ok,wait300,ok,wait500"), (false, false));
}

/// Scrolling through a big folder stays with the selected row; past the last one it begins again.
#[test]
fn files_scrolls_through_a_big_folder() {
    let sd = sdcard("files-many");
    for i in 0..80 {
        fs::write(sd.join(format!("file {i:02}.txt")), b"x").unwrap();
    }
    add_native(&sd, "files.cvr", "com.test.files", "Files", 3);
    let steps: Vec<_> = (0..80).map(|_| "down,wait300,snap").collect();
    let r = run(sd.clone(), parse_script(&format!("wait500,ok,wait500,4,wait300,snap,{},end,wait300", steps.join(","))).unwrap());
    let shots = &r.sh.borrow().snapshots;
    // the row with the frame of the selection: its top left part has the colour of the selection
    let selected = |f: &[u16]| (51..290usize).find(|&y| { let p = px(f, 150, y); (p & 31) > 14 && (p >> 11) < 10 });
    let rows: Vec<_> = shots.iter().map(|f| selected(f)).collect();
    assert!(rows.iter().all(|r| r.is_some()), "{rows:?}");
    // it goes down to the lowest place and stays there until the end
    let lowest = rows.iter().flatten().max().unwrap();
    assert!(rows[10..80].iter().all(|r| r.unwrap() + 2 >= *lowest), "{rows:?}");
    assert_eq!(shots[80], shots[0], "after the last one comes the first");
}

/// Settings > Bluetooth, from the home screen.
const BT_PAGE: &str = "wait500,ok,wait900,5,wait900,down,wait300,down,wait300,down,wait300,down,wait300,ok,wait600,ok,wait600";

#[test]
fn a_picture_goes_on_while_an_app_is_open() {
    let sd = sdcard("bt-app");
    add_native(&sd, "files.cvr", "com.test.files", "Files", 3);
    fs::write(sd.join("A.JPG"), vec![1u8; 2_500_000]).unwrap();
    let send = "down,wait200,down,wait200,down,wait200,ok,wait500,snap,ok,wait300,snap";
    let r = run(sd, parse_script(&format!("{BT_PAGE},{send},end,wait400,end,wait400,end,wait400,ok,wait900,4,wait600,snap,wait4000,snap,end,wait600,snap")).unwrap());
    for (i, s) in r.sh.borrow().snapshots.iter().enumerate() {
        sim::write_png(&std::env::temp_dir().join(format!("bt-app-{i}.png")), s);
    }
    let log = r.log.borrow().iter().filter(|l| l.starts_with("bt ")).cloned().collect::<Vec<_>>();
    assert_eq!(log, ["bt send A.JPG 2500000", "bt sent 2500000"]);
}

/// A change of the volume shows only its part of the tuner again; the mute key and back shows everything.
#[test]
fn the_radio_page_is_the_same_after_a_part_and_after_the_whole() {
    let sd = sdcard("radio");
    add_native(&sd, "radio.cvr", "com.test.radio", "Radio", 2);
    let r = run(sd, parse_script("wait500,ok,wait500,5,wait3000,snap,up,wait300,snap,ok,wait300,snap,ok,wait300,snap,end,wait500").unwrap());
    let s = &r.sh.borrow().snapshots;
    let differs = |a: usize, b: usize| s[a].iter().zip(&s[b]).filter(|(x, y)| x != y).count();
    assert!(r.log.borrow().iter().any(|l| l.starts_with("radio volume")), "the radio is open");
    assert!(differs(0, 1) > 0, "the volume is shown");
    assert!(differs(1, 2) > 0, "muted");
    assert_eq!(differs(1, 3), 0, "a part and the whole look the same");
}

#[test]
fn a_button_of_the_headphones_reaches_the_running_app_once() {
    let sd = sdcard("media");
    add_native(&sd, "radio.cvr", "com.test.radio", "Radio", 8);
    let r = run(sd, parse_script("wait500,next,wait100,ok,wait500,5,wait300,next,wait100,end,wait500,next,wait100").unwrap());
    let log = r.log.borrow();
    assert_eq!(log.iter().filter(|l| l.contains("button 35")).count(), 1, "neither before the app nor after it");
}

#[test]
fn the_bluetooth_page_names_the_key_of_the_row() {
    let sd = sdcard("bt-keys");
    add_native(&sd, "files.cvr", "com.test.files", "Files", 3);
    let r = run(sd, parse_script(&format!("{BT_PAGE},snap,down,wait400,down,wait400,down,wait400,snap,end,wait400")).unwrap());
    let s = &r.sh.borrow().snapshots;
    for (i, s) in s.iter().enumerate() {
        sim::write_png(&std::env::temp_dir().join(format!("bt-keys-{i}.png")), s);
    }
    // "Turn off" for the switch, "Choose" for Send picture
    assert!(s[0][295 * 240..] != s[1][295 * 240..]);
}

/// A file is offered at `at` ms. What the paired device heard, the snapshots, the card.
fn offered(tag: &str, app: u32, at: u32, keys: &str, rings: std::ops::Range<u32>) -> (Vec<String>, Vec<Vec<u16>>, PathBuf) {
    let sd = sdcard(tag);
    let (id, name) = if app == 5 { ("com.sc6531e.recorder", "Recorder") } else { ("com.test.app", "App") };
    let s = mkapp::AppSpec { permissions: if app == 5 { sc_abi::perm::MICROPHONE | sc_abi::perm::BLUETOOTH } else { 0 }, ..spec(id, name, None) };
    fs::write(sd.join(".losos/apps/app.cvr"), mkapp::sim_app(&s, app).unwrap()).unwrap();
    let r = run_offered(sd.clone(), parse_script(keys).unwrap(), at, 20_000, rings);
    let log = r.log.borrow().iter().filter(|l| l.starts_with("bt ") || l.starts_with("mic")).cloned().collect();
    let shots = r.sh.borrow().snapshots.clone();
    for (i, s) in shots.iter().enumerate() {
        sim::write_png(&std::env::temp_dir().join(format!("{tag}-{i}.png")), s);
    }
    (log, shots, sd)
}

/// Keys, open and at rest after 5 s.
const KEYS: &str = "wait500,ok,wait500,5,wait300,snap";

#[test]
fn an_offered_file_is_asked_about_over_the_app() {
    // the picture is the same before and after: the keys of the window do not reach the app
    let keys = format!("{KEYS},wait900,snap,ok,wait250,snap,wait700,snap,end,wait100,snap,end,wait300,snap");
    let (log, s, sd) = offered("bt-in", 0, 7000, &keys, 0..0);
    assert!(log.len() == 1 && log[0].starts_with("bt answer true"), "{log:?}");
    assert_eq!(fs::read(sd.join("Received/BT0001.JPG")).unwrap(), [1; 20_000]);
    assert!(s[0] == s[4], "the app stands as it stood");
    assert!(s[5] != s[4], "a second End leaves the app");
    for i in 1..5 {
        assert!(s[i] != s[i - 1], "{i}");
    }
}

#[test]
fn an_offer_ends_with_no_after_30_seconds_everywhere() {
    for (tag, open) in [("bt-late-app", KEYS), ("bt-late-shell", "wait1300")] {
        let (log, ..) = offered(tag, 0, 7000, &format!("{open},wait9200,end,wait300"), 0..0);
        let at: u32 = log[0].strip_prefix("bt answer false at ").unwrap().parse().unwrap();
        assert!(log.len() == 1 && (37_000..37_500).contains(&at), "{tag} {log:?}");
    }
}

#[test]
fn a_recording_is_not_interrupted_by_an_offer() {
    // it records from 11 s to 18 s, and End closes the app
    let (log, ..) = offered("bt-mic", 5, 13_000, "wait500,ok,wait500,5,wait300,ok,wait1500,ok,wait2000,end,wait1000,softr,wait300", 0..0);
    let answer = log.iter().position(|l| l.starts_with("bt answer false")).unwrap();
    assert!(log[..answer].iter().any(|l| l == "mic off"), "{log:?}");
    let at: u32 = log[answer].rsplit(' ').next().unwrap().parse().unwrap();
    assert!((17_000..30_000).contains(&at), "{log:?}");
}

#[test]
fn a_call_comes_before_the_offer() {
    let keys = format!("{KEYS},wait900,snap,wait700,snap,wait3500,snap,softr,wait500");
    let (log, s, _) = offered("bt-call", 0, 7000, &keys, 10_000..14_000);
    assert!(s[0] != s[1] && s[1] != s[2] && s[2] != s[3]);
    let at: u32 = log[0].strip_prefix("bt answer false at ").unwrap().parse().unwrap();
    assert!(log.len() == 1 && at > 14_000, "{log:?}");
}

/// The recording app on an empty card; `key` answers the permission question. The log and the card.
fn record(tag: &str, key: &str) -> (Vec<String>, PathBuf) {
    let sd = sdcard(tag);
    let s = mkapp::AppSpec { permissions: sc_abi::perm::MICROPHONE, ..spec("com.test.mic", "Mic", None) };
    fs::write(sd.join(".losos/apps/mic.cvr"), mkapp::sim_app(&s, 4).unwrap()).unwrap();
    let r = run(sd.clone(), parse_script(&format!("wait500,ok,wait500,5,wait100,{key},wait300")).unwrap());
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
    fs::write(sd.join(".losos/apps/recorder.cvr"), mkapp::sim_app(&s, 5).unwrap()).unwrap();
    fs::create_dir_all(sd.join("input")).unwrap();
    let r = run(sd.clone(), parse_script(&format!("wait500,ok,wait500,5,wait300,ok,wait1500,{keys},wait300,end,wait500")).unwrap());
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
    assert_eq!(a.loudest, 81, "the level of programs in the mixer: from 10 one step up");
}

#[test]
fn recorder_finishes_when_the_app_is_closed() {
    let (sd, _) = recorder("rec-end", "ok,wait2000");
    let f = fs::read(sd.join("Recordings/Запис 001.mp3")).unwrap();
    assert!(f.len() > 1024 + 28_000 && f[1024] == 0xff);
    let (sd, _) = recorder("rec-cancel", "ok,wait1500,ok,softl,wait100,softl,wait300");
    assert_eq!(fs::read_dir(sd.join("Recordings")).unwrap().count(), 0);
}

/// 30 s of film at 10 frames a second. Sample n of its sound, 8000 a second, is n / 16.
fn film() -> Vec<u8> {
    let words = |w: &[u32]| w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
    let chunk = |id: &[u8], d: &[u8]| [id, &words(&[d.len() as u32]), d].concat();
    let strh = |kind: &[u8], rate, n| chunk(b"strh", &[kind, &words(&[0, 0, 0, 1, rate, 0, n, 0, 0, 0, 0, 0])].concat());
    let hdrl = [
        &b"hdrl"[..],
        &chunk(b"avih", &words(&[100_000, 0, 0, 0, 300, 0, 2, 0, 160, 120, 0, 0, 0, 0])),
        &chunk(b"LIST", &[&b"strl"[..], &strh(b"vidsMJPG", 10, 300), &chunk(b"strf", &[&words(&[40, 160, 120, 0x18_0001])[..], b"MJPG", &[0; 20]].concat())].concat()),
        &chunk(b"LIST", &[&b"strl"[..], &strh(b"auds\0\0\0\0", 8000, 240_000), &chunk(b"strf", &words(&[0x1_0001, 8000, 16000, 0x10_0002]))].concat()),
    ]
    .concat();
    let mut movi = b"movi".to_vec();
    for f in 0..300 {
        movi.extend(chunk(b"00dc", b"no picture"));
        movi.extend(chunk(b"01wb", &(f * 800..(f + 1) * 800).flat_map(|n: i32| ((n / 16) as i16).to_le_bytes()).collect::<Vec<u8>>()));
    }
    chunk(b"RIFF", &[&b"AVI "[..], &chunk(b"LIST", &hdrl), &chunk(b"LIST", &movi)].concat())
}

#[test]
fn film_is_heard_stops_and_jumps() {
    let sd = sdcard("film");
    add_native(&sd, "video.cvr", "com.sc6531e.video", "Video", 6);
    fs::write(sd.join("Film.avi"), film()).unwrap();
    // watch, louder once, a pause, on, ten seconds ahead, to the list
    let r = sim::run_unleveled(sd, parse_script("wait500,ok,wait500,5,wait300,ok,wait400,up,wait400,ok,wait400,ok,wait400,right,wait800,softr,wait100,end,wait200").unwrap());
    let a = r.audio.borrow();
    assert!(!a.open && a.rate == 8000 && a.opens == 3, "{} opened", a.opens);
    assert_eq!(a.loudest, 81, "the level of programs in the mixer: from 10 one step up");
    let p = &a.played;
    let starts: Vec<_> = (1..p.len()).filter(|&i| (p[i] - p[i - 1]).abs() > 40).collect();
    // 200 ms after a start the fade is over: which moment of the film is heard then?
    let ms = |i: usize| p[i + 1600] as i32 * 2 - 200;
    let [on, ahead] = starts[..] else { panic!("{starts:?}") };
    assert!((ms(0)).abs() < 5 && p[..80].iter().all(|x| *x < 20));
    assert!((ms(on) - on as i32 / 8).abs() < 150, "goes on where it stopped: {} {}", ms(on), on / 8);
    let was = ms(on) + (ahead - on) as i32 / 8;
    assert!((ms(ahead) - was - 10_000).abs() < 150, "{was} -> {}", ms(ahead));
    assert!(a.underruns <= 1);
}

#[test]
fn a_camera_without_pictures_can_be_left() {
    let sd = sdcard("camera-blind");
    let s = mkapp::AppSpec { permissions: sc_abi::perm::CAMERA | sc_abi::perm::DISPLAY_DIRECT, ..spec("com.sc6531e.camera", "Camera", None) };
    fs::write(sd.join(".losos/apps/camera.cvr"), mkapp::sim_app(&s, 7).unwrap()).unwrap();
    let r = run_blind(sd, parse_script("wait500,ok,wait500,snap,4,wait300,ok,wait500,ok,wait10,snap,end,wait500,snap").unwrap());
    let shots = &r.sh.borrow().snapshots;
    // the third tile, whichever of the others is marked
    let tile = |i: usize| (48..96).flat_map(|y| shots[i][y * W as usize + 176..][..48].to_vec()).collect::<Vec<u16>>();
    assert!(tile(0) != tile(1), "the viewfinder is open");
    assert!(tile(0) == tile(2), "End leaves it");
}

#[test]
fn camera_films_with_sound() {
    let sd = sdcard("camera-film");
    let s = mkapp::AppSpec { permissions: sc_abi::perm::CAMERA | sc_abi::perm::MICROPHONE | sc_abi::perm::DISPLAY_DIRECT, ..spec("com.sc6531e.camera", "Camera", None) };
    fs::write(sd.join(".losos/apps/camera.cvr"), mkapp::sim_app(&s, 7).unwrap()).unwrap();
    let r = run(sd.clone(), parse_script("wait500,ok,wait500,4,wait300,ok,wait500,snap,down,wait200,ok,wait500,snap,ok,wait3000,snap,ok,wait600,snap,softl,wait300,snap,end,wait200,end,wait300").unwrap());
    if let Ok(dir) = std::env::var("SHOTS") {
        for (i, f) in r.sh.borrow().snapshots.iter().enumerate() {
            let rgb: Vec<u8> = f.iter().flat_map(|p| [(p >> 11 << 3) as u8, (p >> 5 << 2) as u8, (p << 3) as u8]).collect();
            fs::write(format!("{dir}/cam{i}.ppm"), [b"P6 240 320 255\n".as_slice(), &rgb].concat()).unwrap();
        }
    }
    let f = fs::read(sd.join("DCIM/VID_0001.AVI")).unwrap();
    let word = |at: usize| u32::from_le_bytes(f[at..at + 4].try_into().unwrap());
    assert_eq!(word(4) as usize + 8, f.len(), "the final head is written");
    let (frames, samples) = (word(48), word(264));
    assert!(frames > 30 && (samples / 1000).abs_diff(frames * 16 / 15) <= 3, "{frames} pictures, {samples} samples");
    assert!(f[..2048].windows(4).any(|w| w == b"MJPG") && f.windows(4).any(|w| w == b"idx1"));
}

/// What the network was sent and the pictures, with `keys` typed from Home.
fn code(tag: &str, keys: &str) -> (Vec<String>, Vec<Vec<u16>>) {
    let r = run_in_network(sdcard(tag), parse_script(&format!("wait500,{keys},wait300")).unwrap());
    let log = r.log.borrow().iter().filter(|l| l.starts_with("ussd")).cloned().collect();
    let shots = r.sh.borrow().snapshots.clone();
    for (i, s) in shots.iter().enumerate() {
        sim::write_png(&std::env::temp_dir().join(format!("{tag}-{i}.png")), s);
    }
    (log, shots)
}

#[test]
fn a_code_shows_the_menu_of_the_network_and_takes_the_answer() {
    let keys = "star,1,1,1,pound,wait300,snap,ok,wait300,snap,wait2500,snap,1,wait100,snap,ok,wait2500,snap,down,wait300,snap,softr,wait300,snap";
    let (log, s) = code("ussd", keys);
    assert_eq!(log, ["ussd *111#", "ussd 1"]);
    for i in 1..s.len() {
        assert!(s[i] != s[i - 1], "{i}");
    }
}

#[test]
fn a_code_can_be_given_up_and_its_refusal_is_shown() {
    let (log, _) = code("ussd-stop", "star,1,1,1,pound,wait300,ok,wait300,softr,wait3000");
    assert_eq!(log, ["ussd *111#", "ussd stop"]);
    let (log, s) = code("ussd-no", "star,9,pound,wait300,ok,wait300,snap,wait2500,snap,end,wait300");
    assert_eq!(log, ["ussd *9#"]);
    assert!(s[0] != s[1]);
    // the phone's own codes and a changed PIN never go to the network
    let (log, _) = code("ussd-own", "star,pound,0,6,pound,wait300,ok,wait300,end,wait300,star,star,0,4,star,1,pound,wait300,ok,wait300");
    assert!(log.is_empty(), "{log:?}");
}

#[test]
fn mobile_network_can_retry_a_locked_sim_from_settings() {
    let sd = sdcard("sim-pin");
    add_native(&sd, "files.cvr", "com.test.files", "Files", 3);
    let keys = concat!(
        "wait500,ok,wait900,5,wait900,down,wait300,down,wait300,down,wait300,down,wait300,",
        "ok,wait600,down,wait300,down,wait300,ok,wait700,",
        "0,1,ok,softr,2,3,4,ok,wait700,",
        "0,1,2,3,ok,wait700"
    );
    let r = sim::run_with_locked_sim(sd, parse_script(keys).unwrap());
    let log = r.log.borrow();
    let sim_states: Vec<_> = log.iter().filter(|entry| entry.starts_with("sim ")).collect();
    assert_eq!(sim_states, ["sim PinNeeded", "sim PinWrong", "sim Ready"], "{log:?}");
}

/// The last picture after `keys`, on a card without apps.
fn typed(tag: &str, keys: &str) -> Vec<u16> {
    let s = run(sdcard(tag), parse_script(keys).unwrap());
    let shots = s.sh.borrow().snapshots.clone();
    shots.last().unwrap().clone()
}

#[test]
fn a_key_pressed_before_star_is_released_is_not_lost() {
    let apart = typed("star-apart", "wait2000,star,wait300,pound,wait300,0,wait300,6,wait500,snap");
    let overlapped = typed("star-over", "wait2000,pressstar,presspound,releasestar,releasepound,wait300,0,wait300,6,wait500,snap");
    assert!(apart == overlapped, "*#06 typed quickly differs from *#06 typed slowly");
    let lost = typed("star-lost", "wait2000,star,wait300,0,wait300,6,wait500,snap");
    assert!(apart != lost, "the picture does not show the number");
}

#[test]
fn star_held_while_end_is_pressed_is_not_typed_afterwards() {
    let home = typed("star-end-0", "wait2000,end,wait500,snap");
    let after = typed("star-end-1", "wait2000,pressstar,end,releasestar,wait500,snap");
    assert!(home == after, "Home was left");
}

/// The browser on the card `tag` with these files of `a.test`; `keys` are pressed with the permission question on the screen. Returns the
/// last screens, which also go to `SHOTS`.
fn browse(tag: &str, pages: &[(&str, Vec<u8>)], keys: &str) -> Vec<Vec<u16>> {
    browse_again(sdcard(tag), tag, pages, keys)
}

fn browse_again(sd: PathBuf, tag: &str, pages: &[(&str, Vec<u8>)], keys: &str) -> Vec<Vec<u16>> {
    let web = sim::web_of(&sd);
    fs::create_dir_all(web.join("a.test")).unwrap();
    for (name, text) in pages {
        fs::write(web.join("a.test").join(name), text).unwrap();
    }
    let s = mkapp::AppSpec { permissions: sc_abi::perm::INTERNET, ..spec("com.sc6531e.browser", "Browser", None) };
    fs::write(sd.join(".losos/apps/browser.cvr"), mkapp::sim_app(&s, 9).unwrap()).unwrap();
    let script = sim::parse_script(&format!("ok,wait60,down,ok,wait60,{keys},end,end")).unwrap();
    let r = sim::run(sd, script);
    let shots = r.sh.borrow().snapshots.clone();
    if let Ok(d) = std::env::var("SHOTS") {
        shots.iter().enumerate().for_each(|(i, f)| sim::write_png(&PathBuf::from(&d).join(format!("{tag}{i}.png")), f));
    }
    shots
}

/// "a.test" on the keys, in the line of the home screen.
const A_TEST: &str = "up,ok,wait20,2,1,8,3,3,7,7,7,7,8,ok,wait1500";

fn html(text: &str) -> Vec<u8> {
    format!("<title>T</title><p>{text}</p>").into_bytes()
}

#[test]
fn the_browser_follows_a_site_that_moved_and_needs_the_permission() {
    let there = browse("web_there", &[("_", html("Hello"))], &format!("ok,wait60,{A_TEST},snap"));
    let moved = browse("web_moved", &[("_", b"MOVED /new".to_vec()), ("_new", html("Hello"))], &format!("ok,wait60,{A_TEST},snap"));
    let round = browse("web_round", &[("_", b"MOVED /".to_vec())], &format!("ok,wait60,{A_TEST},snap"));
    let denied = browse("web_denied", &[("_", html("Hello"))], &format!("softr,wait60,{A_TEST},snap"));
    let page = |f: &[u16]| f[46 * 240..290 * 240].to_vec();
    assert!(page(&there[0]) == page(&moved[0]), "the page is shown wherever it is");
    assert!(page(&round[0]) != page(&there[0]) && page(&denied[0]) != page(&there[0]) && page(&denied[0]) != page(&round[0]));
}

/// A BMP of one colour.
fn picture(w: u32, h: u32, bgr: [u8; 3]) -> Vec<u8> {
    let mut f = b"BM".to_vec();
    f.extend([0; 8]);
    f.extend(54u32.to_le_bytes());
    f.extend([40, w, h].iter().flat_map(|n| n.to_le_bytes()));
    f.extend([1, 0, 24, 0]);
    f.extend([0; 24]);
    let row = (w as usize * 3 + 3) & !3;
    for _ in 0..h {
        let mut r = bgr.repeat(w as usize);
        r.resize(row, 0);
        f.extend(r);
    }
    f
}

#[test]
fn the_browser_shows_pictures_icons_and_keeps_favourites() {
    let sd = sdcard("web_pics");
    let page = html("Hello <img src=/red.bmp width=100 height=60><a href=/next>next</a>");
    let files = [("_", page), ("_red.bmp", picture(50, 30, [0, 0, 255])), ("_favicon.ico", picture(32, 32, [0, 255, 0])), ("_next", html("Next one"))];
    // the page, its picture; `*` keeps it; home; the page behind the link
    let shots = browse_again(sd.clone(), "web_pics", &files, &format!("ok,wait60,{A_TEST},wait1500,snap,star,wait2500,snap,softr,wait500,snap"));
    let has = |f: &[u16], c: u16| f.iter().filter(|&&p| p == c).count();
    assert!(has(&shots[0], 0xf800) >= 100 * 60, "the picture in the size the page asked for");
    assert_eq!(has(&shots[0], 0x07e0), 16 * 16, "the icon in the address bar");
    assert!(shots[1] != shots[0], "the star");
    assert_eq!(has(&shots[2], 0x07e0), 32 * 32, "the tile has the icon");
    let file = fs::read(sd.join(".losos/data/browser/BROWSER.DAT")).unwrap();
    assert!(file.windows(15).any(|w| w == b"https://a.test/"));
    // it is there after a restart: the seventh tile
    let shots = browse_again(sd, "web_pics", &[], "ok,wait300,snap,7,wait3000,snap,down,wait100,ok,wait3000,snap");
    assert_eq!(has(&shots[0], 0x07e0), 32 * 32);
    assert!(has(&shots[1], 0xf800) >= 100 * 60 && has(&shots[2], 0xf800) == 0);
}

#[test]
fn the_browser_warns_before_a_page_without_encryption() {
    let page = html("<a href='http://a.test/open'>open</a>");
    let files = [("_", page), ("_open", html("Open page"))];
    let go = format!("ok,wait60,{A_TEST},snap,down,wait50,ok,wait300,snap");
    let shots = browse("web_bare", &files, &format!("{go},down,wait50,ok,wait1500,snap,softr,wait1500,snap,down,wait50,ok,wait1500,snap"));
    let light = |f: &[u16]| f[100 * 240..240 * 240].iter().filter(|&&p| p > 0xf79e).count();
    assert!(light(&shots[0]) > 20_000 && light(&shots[1]) < 2_000, "the question is no page");
    assert!(light(&shots[2]) > 20_000, "the user opened it");
    assert!(shots[4] == shots[2], "a site is asked about once");
    // back leaves everything as it was, and the way with encryption is the first choice
    let shots = browse("web_bare2", &files, &format!("{go},softr,wait1000,snap,ok,wait300,ok,wait1500,snap"));
    assert!(shots[2][46 * 240..290 * 240] == shots[0][46 * 240..290 * 240] || light(&shots[2]) > 20_000);
    assert!(light(&shots[3]) > 20_000 && shots[3][20 * 240..42 * 240] != shots[2][20 * 240..42 * 240]);
}

#[test]
fn the_browser_sends_a_form() {
    let page = html("<form action='/find'><input type=hidden name=k value='1 2'><input name=q><input type=submit value=Go></form>");
    let found = [("_", page), ("_find?k=1%202&q=Ad", html("found"))];
    let there = browse("web_form", &found, &format!("ok,wait60,{A_TEST},down,wait50,ok,wait100,2,wait1500,3,wait1500,ok,wait2000,snap"));
    let not = browse("web_form2", &found[..1], &format!("ok,wait60,{A_TEST},down,wait50,ok,wait100,2,wait1500,3,wait1500,ok,wait2000,snap"));
    assert!(there[0] != not[0], "the answer came from the address with both names");
}

#[test]
fn an_app_speaks_the_language_of_the_phone_if_it_can() {
    let sd = sdcard("language");
    let pack = |code: &str, name: &str| mkapp::lang::build(&format!("@code {code}\n@name {name}\nMenu = Меню\n")).unwrap();
    let v = |v| sc_abi::Version::parse(v).unwrap();
    let package = mkapp::AppSpec { kind: sc_abi::Kind::Language, tells: true, version: v("1.0.0"), min_os: v("0.9.3"), ..spec("com.test.uk", "Ukrainian", None) };
    fs::create_dir_all(sd.join(".losos/apps")).unwrap();
    fs::write(sd.join(".losos/apps/uk.cvr"), mkapp::data_app(&package, &pack("uk", "Ukrainian")).unwrap()).unwrap();
    // older systems had loose files: this one would come first
    fs::create_dir_all(sd.join("lang")).unwrap();
    fs::write(sd.join("lang/pl.lng"), pack("pl", "Polish")).unwrap();
    // what the packages list: English first, English second, nothing
    for (id, langs) in [("a", &["en", "uk"][..]), ("b", &["pl", "en"]), ("c", &[])] {
        let s = mkapp::AppSpec { languages: langs.iter().map(|l| l.to_string()).collect(), ..spec(&format!("com.test.{id}"), id, None) };
        fs::write(sd.join(format!(".losos/apps/{id}.cvr")), mkapp::sim_app(&s, 10).unwrap()).unwrap();
    }
    let apps = "ok,wait500,5,wait800,6,wait800,7,wait800";
    // Settings, third from the end: Language & input, Language, the second one
    let r = run(sd, parse_script(&format!("wait500,{apps},4,wait500,up,wait50,up,wait50,up,wait200,ok,wait500,ok,wait300,down,wait50,ok,wait300,end,wait500,{apps}")).unwrap());
    let log: Vec<String> = r.log.borrow().iter().filter(|l| l.starts_with("speak")).cloned().collect();
    assert_eq!(log, ["speak en", "speak en", "speak en", "speak uk", "speak pl", "speak uk"]);
}

/// The synthesizer is found among the packages, loaded behind an app and reads its sounds from its package.
#[test]
fn an_app_plays_notes_with_the_synthesizer() {
    let sd = sdcard("synth");
    let s = mkapp::AppSpec { kind: sc_abi::Kind::App, ..spec("com.test.tune", "Tune", None) };
    fs::write(sd.join(".losos/apps/tune.cvr"), mkapp::sim_app(&s, 11).unwrap()).unwrap();
    // before it is installed
    let sim = run(sd.clone(), parse_script("wait500,ok,wait500,5,wait800").unwrap());
    assert!(sim.log.borrow().iter().any(|l| l == "synth -1"), "{:?}", sim.log.borrow());

    let samples = fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../ext/synth/samples.pcm")).unwrap();
    let ext = |samples: Vec<u8>| {
        let v = sc_abi::Version::parse;
        let s = mkapp::AppSpec { kind: sc_abi::Kind::Synth, tells: true, version: v("1.0.0").unwrap(), min_os: v("0.9.6").unwrap(), resources: vec![(1, sc_abi::RES_BINARY, samples)], ..spec("com.test.synth", "Synth", None) };
        mkapp::sim_app(&s, 1).unwrap()
    };
    fs::write(sd.join(".losos/apps/synth.cvr"), ext(samples)).unwrap();
    let sim = run(sd.clone(), parse_script("wait500,ok,wait500,5,wait4000").unwrap());
    let log = sim.log.borrow();
    assert!(log.iter().any(|l| l == "tune Ok(4550) Err(-5)"), "{log:?}");
    assert!(log.iter().any(|l| l == "silence"), "{log:?}");
    let a = sim.audio.borrow();
    assert!(!a.open && a.rate == 16_000 && a.closes >= 1);
    // six seconds of a piece of under five: it goes on after its end
    let loud = a.played.chunks(8000).filter(|c| c.iter().any(|x| x.abs() > 500)).count();
    assert!(loud >= 11, "{loud} halves of a second in {} samples", a.played.len());
}
