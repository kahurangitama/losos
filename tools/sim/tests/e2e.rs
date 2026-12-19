use sim::{parse_script, run, W};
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

const MENU_BG: u16 = ((16u16 & 0xF8) << 8) | ((24 & 0xFC) << 3) | (48 >> 3);
/// Cell 0 starts at x=1, y=20 (TOP); its selection frame is pure amber, cell 1 starts at x=81.
const AMBER: u16 = ((255u16 & 0xF8) << 8) | ((176 & 0xFC) << 3);

#[test]
fn discovers_only_valid_app_files() {
    let sd = sdcard("scan");
    add_app(&sd, "b.sexy", "Beta");
    add_app(&sd, "a.SEXY", "Alpha");
    fs::write(sd.join("apps/readme.txt"), b"not an app").unwrap();
    fs::write(sd.join("apps/broken.sexy"), vec![0xAAu8; 200]).unwrap();
    let s = run(sd, parse_script("snap").unwrap());
    // The broken .app was seen and refused (logged); the text file was ignored silently.
    assert!(s.log.borrow().iter().any(|l| l.contains("rejected")));
    let sh = s.sh.borrow();
    // Alpha sorts first and is selected -> amber cell at the first grid position.
    assert_eq!(px(&sh.snapshots[0], 5, 20), AMBER);
    // Only two apps: the third grid cell is not drawn selected.
    assert_ne!(px(&sh.snapshots[0], 165, 20), AMBER);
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
    let s = run(sd, parse_script("snap").unwrap());
    assert!(s.log.borrow().iter().any(|l| l.contains("rejected")));
    let sh = s.sh.borrow();
    assert_eq!(px(&sh.snapshots[0], 5, 20), AMBER);
    assert_ne!(px(&sh.snapshots[0], 85, 20), AMBER, "only one app registered");
}

#[test]
fn launch_app_and_return_to_menu_on_end() {
    let sd = sdcard("launch");
    add_app(&sd, "counter.sexy", "Counter");
    let s = run(sd, parse_script("ok,up,up,snap,end,snap").unwrap());
    let sh = s.sh.borrow();
    assert_ne!(sh.snapshots[0], sh.snapshots[1], "End must leave the app and redraw the menu");
    assert_eq!(px(&sh.snapshots[0], 200, 150), 0, "inside the app: black background");
    assert_eq!(px(&sh.snapshots[1], 200, 150), MENU_BG, "back in the menu: flat background");
}

#[test]
fn empty_apps_dir_is_harmless() {
    let sd = sdcard("empty");
    let s = run(sd, parse_script("ok,down,snap").unwrap());
    assert!(s.log.borrow().is_empty());
}

#[test]
fn menu_shows_package_icon_and_no_icon_when_absent() {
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
    add_app(&sd, "b.sexy", "Beta"); // no icon: only the label is drawn
    let s = run(sd, parse_script("snap").unwrap());
    let sh = s.sh.borrow();
    let fb = &sh.snapshots[0];
    assert_eq!(px(fb, 100, 300), MENU_BG, "flat background");
    // Alpha's own icon (solid green) at the centre of the icon box: x = 1+23+16, y = 20+3+16.
    assert_eq!(px(fb, 40, 39), 0x07E0);
    // The transparent corner pixel of the icon box (x = 24, y = 23) shows the cell behind it, like its left neighbour.
    assert_eq!(px(fb, 24, 23), px(fb, 23, 23));
    assert_ne!(px(fb, 25, 23), px(fb, 23, 23));
    // Beta (cell 1, x=81..) has no icon: the same spot in its icon box is plain background.
    assert_eq!(px(fb, 81 + 23 + 16, 39), MENU_BG);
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
    let s = run(sd, parse_script("ok,wait800").unwrap());
    let a = s.audio.borrow();
    assert_eq!((a.opens, a.rate), (1, 8000));
    // The whole second reached the "DAC", in order, unmodified.
    assert_eq!(a.played.len(), 8000, "all samples drained");
    assert!(a.played[..8].iter().all(|&x| x == 8000) && a.played[8..16].iter().all(|&x| x == -8000));
    assert!(a.underruns <= 1, "only the final partial drain tick may find the queue empty (got {})", a.underruns);
    // The app never called audio_close: the loader did when it returned.
    assert!(!a.open && a.closes == 1);
}
