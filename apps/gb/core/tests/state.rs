//! Save states: a state taken at frame N and loaded later (here or in a fresh machine) plays on exactly like the original.
mod common;
use common::*;
use sc_gb::{pad, state_peek, Gb, StateError, STATE_HEADER, THUMB_BYTES};

/// MBC1 + RAM + battery, 8 KB RAM, two banks; a program that scribbles over the whole address space.
fn rom() -> Vec<u8> {
    let mut r = tiny_rom(&[0x34, 0x23, 0x18, 0xfc]); // loop: inc (hl); inc hl; jr loop
    r[0x147] = 0x03;
    r[0x149] = 0x02;
    let mut sum = 0u8;
    for &b in &r[0x134..0x14d] {
        sum = sum.wrapping_sub(b).wrapping_sub(1);
    }
    r[0x14d] = sum;
    r
}

fn fnv(h: u64, b: u8) -> u64 {
    (h ^ b as u64).wrapping_mul(0x100000001b3)
}

/// Hash of everything a player could see or hear: picture, registers, RAM, video RAM, cartridge RAM.
fn digest(g: &mut Gb) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for p in g.fb.0.iter() {
        h = fnv(fnv(h, *p as u8), (*p >> 8) as u8);
    }
    for r in g.debug_regs() {
        h = fnv(fnv(h, r as u8), (r >> 8) as u8);
    }
    for a in (0x8000u16..=0xffff).filter(|a| !(0xfea0..0xff00).contains(a)) {
        h = fnv(h, g.debug_peek(a));
    }
    h
}

fn run(g: &mut Gb, from: u32, n: u32) {
    for f in from..from + n {
        g.pad = if f % 7 == 0 { pad::A } else { 0 };
        g.run_frame(true);
    }
}

fn save(g: &mut Gb, stamp: u32) -> Vec<u8> {
    let v = g.save_state(stamp).unwrap().to_vec();
    g.end_state();
    v
}

fn load(g: &mut Gb, file: &[u8]) -> Result<(), StateError> {
    let b = g.scratch();
    b[..file.len()].copy_from_slice(file);
    g.load_state(file.len())
}

#[test]
fn a_state_plays_on_like_the_original() {
    let g = boot(rom());
    run(g, 0, 30);
    let st = save(g, 1234);
    // the original goes on...
    run(g, 30, 20);
    let want = digest(g);
    // ...and so does the same machine after going back
    load(g, &st).unwrap();
    run(g, 30, 20);
    assert_eq!(digest(g), want, "same machine, state loaded");
    // ...and so does a fresh machine for the same cartridge
    let h = boot(rom());
    load(h, &st).unwrap();
    run(h, 30, 20);
    assert_eq!(digest(h), want, "fresh machine, state loaded");
}

#[test]
fn header_and_thumbnail_are_readable() {
    let g = boot(rom());
    run(g, 0, 5);
    let st = save(g, 99);
    let p = state_peek(&st[..STATE_HEADER]).unwrap();
    assert_eq!((p.stamp, p.frames), (99, g.frame_count()));
    assert!(st.len() > STATE_HEADER + THUMB_BYTES);
}

#[test]
fn damaged_and_foreign_states_are_refused_and_change_nothing() {
    let g = boot(rom());
    run(g, 0, 10);
    let mut st = save(g, 1);
    let before = digest(g);
    let mut bad = st.clone();
    let k = bad.len() - 100;
    bad[k] ^= 0x55;
    assert_eq!(load(g, &bad), Err(StateError::Bad));
    assert_eq!(load(g, &st[..st.len() - 1]), Err(StateError::Bad));
    assert_eq!(load(g, b"not a state at all, but long enough?"), Err(StateError::Bad));
    assert_eq!(digest(g), before, "a refused state leaves the machine alone");
    // another cartridge (different RAM size)
    let mut other = rom();
    other[0x149] = 0x03;
    let mut sum = 0u8;
    for &b in &other[0x134..0x14d] {
        sum = sum.wrapping_sub(b).wrapping_sub(1);
    }
    other[0x14d] = sum;
    let h = boot(other);
    assert_eq!(load(h, &st), Err(StateError::OtherGame));
    st[0] = b'X';
    assert_eq!(load(g, &st), Err(StateError::Bad));
}

#[test]
fn the_rom_is_still_readable_after_saving_and_loading() {
    let g = boot(rom());
    run(g, 0, 5);
    let a = digest(g);
    let st = save(g, 0);
    assert_eq!(digest(g), a, "saving does not disturb the machine (ROM banks come back)");
    load(g, &st).unwrap();
    assert_eq!(digest(g), a);
    assert_eq!(g.debug_peek(0x0100), 0x34, "ROM bank 0 is back in the cache");
}

/// With `GB_ROM=<file> cargo test -p sc-gb --test state`: the same round trip on a real game (audio running, scrolling, banks).
#[test]
fn real_game_round_trip() {
    let Ok(path) = std::env::var("GB_ROM") else { return };
    let g = boot(std::fs::read(path).unwrap());
    g.audio_start(22_050);
    let mut buf = [0i16; 512];
    let mut go = |g: &mut Gb, from: u32, n: u32| {
        for f in from..from + n {
            g.pad = if (f / 30) % 3 == 0 { pad::START } else if f % 50 < 5 { pad::A } else { 0 };
            g.run_frame(true);
            while g.audio_read(&mut buf) == buf.len() {}
        }
    };
    go(g, 0, 700);
    let st = save(g, 7);
    go(g, 700, 120);
    let want = digest(g);
    load(g, &st).unwrap();
    g.audio_start(22_050);
    go(g, 700, 120);
    assert_eq!(digest(g), want);
    println!("state of {} bytes", st.len());
}

/// A file whose checksum is right but whose payload does not fit this machine (made by another layout) is refused whole.
#[test]
fn a_valid_checksum_with_the_wrong_length_changes_nothing() {
    let g = boot(rom());
    run(g, 0, 10);
    let st = save(g, 1);
    let before = digest(g);
    let mut short = st[..st.len() - 4].to_vec();
    let payload = (short.len() - STATE_HEADER) as u32;
    short[8..12].copy_from_slice(&payload.to_le_bytes());
    let mut h: u32 = 0x811c_9dc5;
    for &b in &short[STATE_HEADER..] {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    short[12..16].copy_from_slice(&h.to_le_bytes());
    run(g, 10, 5);
    let moved = digest(g);
    assert_ne!(before, moved);
    assert_eq!(load(g, &short), Err(StateError::Bad));
    assert_eq!(digest(g), moved, "nothing was applied");
}
