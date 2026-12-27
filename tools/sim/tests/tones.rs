//! A MIDI file as the ringtone: chosen in the settings, kept, and heard when somebody calls. Alone in its process, like the calls.
use sc_abi::{Kind, Version, RES_BINARY};
use sim::{parse_script, run, run_called, AudioState};
use std::{fs, path::PathBuf, time::{SystemTime, UNIX_EPOCH}};

fn power(s: &[i16]) -> i64 {
    s.iter().map(|&x| x as i64 * x as i64).sum::<i64>() / s.len().max(1) as i64
}

/// Seconds with sound.
fn heard(a: &AudioState) -> f32 {
    a.played.chunks(a.rate.max(8000) as usize / 10).filter(|c| power(c) > 10_000).count() as f32 / 10.0
}

#[test]
fn a_midi_file_rings() {
    let ns = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let sd = std::env::temp_dir().join(format!("sc6531e-sim-tones-{}-{ns}", std::process::id()));
    fs::create_dir_all(sd.join(".losos/apps")).unwrap();
    fs::create_dir_all(sd.join("Tones")).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../ext/synth");
    fs::copy(root.join("engine/tests/demo.mid"), sd.join("Tones/Demo.mid")).unwrap();
    fs::write(sd.join("Tones/Huge.mid"), vec![0; sc_kernel::TONE_MAX + 1]).unwrap();
    let shot = |i: usize, f: &Vec<u16>| {
        if let Ok(d) = std::env::var("SHOTS") {
            sim::write_png(&PathBuf::from(d).join(format!("tone{i}.png")), f);
        }
    };
    let open = "wait500,ok,wait500,4,wait500,ok,wait300,down,down,down,wait200,snap,ok,wait300,snap";

    // without the synthesizer there is only the tune of the phone
    let s = run(sd.clone(), parse_script(open).unwrap());
    s.sh.borrow().snapshots.iter().enumerate().for_each(|(i, f)| shot(i, f));
    let synth = mkapp::AppSpec {
        id: "com.test.synth".into(),
        name: "Synth".into(),
        kind: Kind::Synth,
        tells: true,
        version: Version::parse("1.0.0").unwrap(),
        min_os: Version::parse("0.9.6").unwrap(),
        resources: vec![(1, RES_BINARY, fs::read(root.join("samples.pcm")).unwrap())],
        ..Default::default()
    };
    fs::write(sd.join(".losos/apps/synth.cvr"), mkapp::sim_app(&synth, 1).unwrap()).unwrap();

    // resting on the file plays it once, OK chooses it; then somebody calls
    let steps = format!("{open},down,wait2000,snap,ok,wait300,snap,softr,wait200,snap,end,wait8000");
    let s = run_called(sd.clone(), parse_script(&steps).unwrap(), 16_000..24_000);
    s.sh.borrow().snapshots.iter().enumerate().for_each(|(i, f)| shot(i + 2, f));
    let a = s.audio.borrow();
    println!("{} s of {} heard, {} opens, {:?}", heard(&a), a.played.len() / 16_000, a.opens, s.log.borrow());
    assert!(!a.open && a.opens == a.closes && a.opens >= 2, "once to try it, once for the call: {} {}", a.opens, a.closes);
    assert!(heard(&a) > 9.0, "{}", heard(&a));

    // not a MIDI file after all: the phone rings all the same
    fs::write(sd.join("Tones/Demo.mid"), b"MThd and nothing else").unwrap();
    let s = run_called(sd.clone(), parse_script(&steps).unwrap(), 16_000..24_000);
    assert!(heard(&s.audio.borrow()) > 3.0);
}
