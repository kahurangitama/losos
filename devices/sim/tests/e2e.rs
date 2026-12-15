use sim::{parse_script, run, W};
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

/// Fresh, uniquely named fake SD card under the OS temp dir (never reuses or deletes anything).
fn sdcard(tag: &str) -> PathBuf {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("sc6531e-sim-{tag}-{}-{ns}", std::process::id()));
    fs::create_dir_all(d.join("apps")).unwrap();
    d
}

fn icon() -> [u8; 72] {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/counter/icon.txt");
    mkapp::parse_icon(&fs::read_to_string(p).unwrap()).unwrap()
}

fn add_app(sd: &PathBuf, file: &str, name: &str) {
    fs::write(sd.join("apps").join(file), mkapp::sim_app(name, icon(), 0).unwrap()).unwrap();
}

fn px(fb: &[u16], x: usize, y: usize) -> u16 {
    fb[y * W as usize + x]
}

const AMBER: u16 = ((255u16 & 0xF8) << 8) | ((176 & 0xFC) << 3);

#[test]
fn discovers_only_valid_app_files() {
    let sd = sdcard("scan");
    add_app(&sd, "b.app", "Beta");
    add_app(&sd, "a.APP", "Alpha");
    fs::write(sd.join("apps/readme.txt"), b"not an app").unwrap();
    fs::write(sd.join("apps/broken.app"), vec![0xAAu8; 200]).unwrap();
    let s = run(sd, parse_script("snap").unwrap());
    // The broken .app was seen and refused (logged); the text file was ignored silently.
    assert!(s.log.borrow().iter().any(|l| l.contains("rejected")));
    let sh = s.sh.borrow();
    // Alpha sorts first and is selected -> amber cell at the first grid position.
    assert_eq!(px(&sh.snapshots[0], 30, 22), AMBER);
    // Only two apps: the third grid cell is not drawn selected.
    assert_ne!(px(&sh.snapshots[0], 160, 22), AMBER);
}

#[test]
fn launch_app_and_return_to_menu_on_end() {
    let sd = sdcard("launch");
    add_app(&sd, "counter.app", "Counter");
    let s = run(sd, parse_script("ok,up,up,snap,end,snap").unwrap());
    let sh = s.sh.borrow();
    assert_ne!(sh.snapshots[0], sh.snapshots[1], "End must leave the app and redraw the menu");
    assert_eq!(px(&sh.snapshots[0], 200, 150), 0, "inside the app: black background");
    assert_ne!(px(&sh.snapshots[1], 200, 150), 0, "back in the menu: not black");
}

#[test]
fn empty_apps_dir_is_harmless() {
    let sd = sdcard("empty");
    let s = run(sd, parse_script("ok,down,snap").unwrap());
    assert!(s.log.borrow().is_empty());
}
