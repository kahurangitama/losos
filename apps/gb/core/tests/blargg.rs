//! Runs Blargg's test ROMs when the directory in $GB_TEST_ROMS has them (they are not part of the repository).
mod common;
use common::*;

fn run_serial(path: &str, max_frames: u32) -> String {
    let Ok(rom) = std::fs::read(path) else {
        eprintln!("skipping {path}: not found");
        return "SKIPPED".into();
    };
    let gb = boot(rom);
    let mut text = String::new();
    let mut buf = [0u8; 256];
    for _ in 0..max_frames {
        gb.run_frame(false);
        let n = gb.take_serial(&mut buf);
        text.push_str(&String::from_utf8_lossy(&buf[..n]));
        if text.contains("Passed") || text.contains("Failed") {
            break;
        }
    }
    text
}

fn dir() -> String {
    std::env::var("GB_TEST_ROMS").unwrap_or_else(|_| "/tmp/gbtest_dl".into())
}

#[test]
fn cpu_instrs() {
    let t = run_serial(&format!("{}/cpu_instrs.gb", dir()), 6000);
    eprintln!("{t}");
    assert!(t == "SKIPPED" || t.contains("Passed"), "{t}");
}

#[test]
fn instr_timing() {
    let t = run_serial(&format!("{}/instr_timing.gb", dir()), 1500);
    eprintln!("{t}");
    assert!(t == "SKIPPED" || t.contains("Passed"), "{t}");
}
