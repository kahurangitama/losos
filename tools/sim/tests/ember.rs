//! The dungeon game from its title to the first fights. Alone in its process, for the app keeps its data in statics.
use sim::{parse_script, run};
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

#[test]
fn a_descent_begins_and_is_there_again() {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let sd = std::env::temp_dir().join(format!("sc6531e-sim-ember-{}-{ns}", std::process::id()));
    fs::create_dir_all(sd.join(".losos/apps")).unwrap();
    let s = mkapp::AppSpec { id: "com.sc6531e.ember".into(), name: "Emberdeep".into(), permissions: sc_abi::perm::DISPLAY_DIRECT, languages: if std::env::var_os("SHOTS_UK").is_some() { vec!["uk".into()] } else { vec![] }, ..Default::default() };
    fs::write(sd.join(".losos/apps/ember.cvr"), mkapp::sim_app(&s, 13).unwrap()).unwrap();
    let steps = std::env::var("KEYS").unwrap_or("ok,wait100,snap,softr,wait100,snap,down,down,ok,wait50,1,2,3,ok,wait100,snap,right,wait100,snap,ok,wait1000,snap,wait2500,snap,softr,wait100,snap,softr,ok,wait100,snap,softl,wait100,snap,star,wait100,snap,softr,call,wait100,snap".into());
    let r = run(sd.clone(), parse_script(&format!("ok,wait500,down,down,down,down,down,wait100,ok,wait500,{steps},end,wait100")).unwrap());
    if let Ok(d) = std::env::var("SHOTS") {
        for (n, f) in r.sh.borrow().snapshots.iter().enumerate() {
            sim::write_png(&PathBuf::from(&d).join(format!("ember{n:02}.png")), f);
        }
    }
    let shots = &r.sh.borrow().snapshots;
    assert!(shots.windows(2).all(|w| w[0] != w[1]), "every key shows something");
    let save = fs::read(sd.join(".losos/data/gb/EMBER.SAV")).unwrap();
    assert_eq!(&save[..4], b"EMB1");
    assert_eq!(save, fs::read(sd.join(".losos/data/gb/EMBER.BAK")).unwrap());
}
