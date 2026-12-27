//! The list of calls. Alone in its process: the shell keeps the list for as long as it runs, so calls of other tests would be in it.
use sim::{parse_script, run_called, W};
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

#[test]
fn a_call_ends_the_app_and_is_listed_as_missed() {
    let sd = sdcard("called");
    add_app(&sd, "keys.cvr", "Keys");
    // the app runs when the phone rings; nobody answers; Back leaves the call, End the menu
    let steps = "wait500,ok,wait500,down,ok,wait500,snap,wait5500,snap,wait4000,snap,softr,wait300,end,wait500,snap,down,wait300,ok,wait500,snap";
    let s = run_called(sd.clone(), parse_script(steps).unwrap(), 7000..10000);
    let sh = s.sh.borrow();
    for (i, f) in sh.snapshots.iter().enumerate() {
        if let Ok(d) = std::env::var("SHOTS") {
            sim::write_png(&PathBuf::from(d).join(format!("call{i}.png")), f);
        }
    }
    assert_eq!(px(&sh.snapshots[0], 200, 150), sc_sdk::rgb(0, 24, 0), "inside the app");
    assert_ne!(sh.snapshots[0], sh.snapshots[1], "the call takes its place");
    let file = fs::read(sd.join(".losos/cellular/CALLS.BIN")).expect("the list is on the card");
    assert_eq!((file.len(), file[8], &file[10..13]), (8 + 28, 3, &b"555"[..]), "one call, missed and seen");
}
