//! APU behaviour, driven by tiny 6502 programs that poke the sound registers.
use sc_nes::Nes;
use std::mem::MaybeUninit;

/// NROM image: `code` at $C000 ends in `JMP *`; $C100.. holds `data` (for the DMC, which reads $C000-$FFFF).
fn rom(code: &[u8], data: &[u8]) -> &'static [u8] {
    let mut r = vec![0u8; 16 + 16384 + 8192];
    r[..4].copy_from_slice(b"NES\x1a");
    r[4] = 1;
    r[5] = 1;
    r[16..16 + code.len()].copy_from_slice(code);
    r[16 + 0x100..16 + 0x100 + data.len()].copy_from_slice(data);
    let v = 16 + 0x3ffc;
    r[v] = 0x00;
    r[v + 1] = 0xc0;
    Box::leak(r.into_boxed_slice())
}

/// `writes` = (register, value) pairs executed once at boot.
fn program(writes: &[(u16, u8)]) -> Vec<u8> {
    let mut c = vec![];
    for &(a, v) in writes {
        c.extend_from_slice(&[0xa9, v, 0x8d, a as u8, (a >> 8) as u8]); // LDA #v; STA a
    }
    let here = 0xc000 + c.len() as u16;
    c.extend_from_slice(&[0x4c, here as u8, (here >> 8) as u8]); // JMP *
    c
}

fn nes(writes: &[(u16, u8)], data: &[u8], rate: u32) -> &'static mut Nes {
    let slot: &'static mut MaybeUninit<Nes> = Box::leak(Box::new(MaybeUninit::uninit()));
    let n = Nes::init(slot, rom(&program(writes), data)).unwrap();
    n.audio_start(rate);
    n
}

/// Run `frames` frames, returning all samples.
fn capture(n: &mut Nes, frames: usize) -> Vec<i16> {
    let mut out = vec![];
    let mut buf = [0i16; 1024];
    for _ in 0..frames {
        n.run_frame(false);
        loop {
            let k = n.audio_read(&mut buf);
            if k == 0 {
                break;
            }
            out.extend_from_slice(&buf[..k]);
        }
    }
    out
}

fn rms(s: &[i16]) -> f64 {
    (s.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / s.len().max(1) as f64).sqrt()
}

/// Frequency from rising zero crossings.
fn freq(s: &[i16], rate: u32) -> f64 {
    let mut up = 0;
    for w in s.windows(2) {
        if w[0] < 0 && w[1] >= 0 {
            up += 1;
        }
    }
    up as f64 * rate as f64 / s.len() as f64
}

const RATE: u32 = 22050;

#[test]
fn sample_count_tracks_frame_time() {
    let mut n = nes(&[], &[], RATE);
    let s = capture(&mut n, 60);
    // 60 NTSC frames = 29780.5 * 60 cycles = ~0.9984 s.
    let expect = RATE as f64 * 60.0 * 29780.5 / 1_789_773.0;
    assert!((s.len() as f64 - expect).abs() < 4.0, "got {} expected {expect}", s.len());
    assert_eq!(rms(&s), 0.0, "nothing enabled: silence");
}

#[test]
fn pulse_pitch_and_enable() {
    // timer 253 -> 1789773 / (16 * 254) = 440.4 Hz; duty 2 (50%), constant volume 15, halt length.
    let mut n = nes(&[(0x4015, 1), (0x4000, 0xbf), (0x4002, 253), (0x4003, 0x00)], &[], RATE);
    let s = capture(&mut n, 60);
    let tail = &s[RATE as usize / 4..]; // skip the DC blocker settling
    let f = freq(tail, RATE);
    assert!((f - 440.4).abs() < 6.0, "pulse frequency {f}");
    assert!(rms(tail) > 2000.0, "audible");
    // Same program with the channel disabled in $4015 is silent.
    let mut n = nes(&[(0x4015, 0), (0x4000, 0xbf), (0x4002, 253), (0x4003, 0x00)], &[], RATE);
    assert_eq!(rms(&capture(&mut n, 30)), 0.0);
}

#[test]
fn length_counter_silences_and_shows_in_status() {
    // Length index 3 = 2 half-frame ticks (~1/30 s), no halt. $4003 = 0x18 -> LEN[3] = 2.
    let mut n = nes(&[(0x4015, 1), (0x4000, 0x9f), (0x4002, 120), (0x4003, 0x18)], &[], RATE);
    let s = capture(&mut n, 12); // 0.2 s
    assert!(rms(&s[..100]) > 1000.0, "starts audible");
    assert!(rms(&s[s.len() / 2..]) < 5.0, "stopped after the length ran out");
    // $4015 reflects that: a program that keeps copying $4015 to RAM $00.
    let status_after = |len_reg: u8, frames: usize| {
        let mut code = program(&[(0x4015, 1), (0x4000, 0x9f), (0x4002, 120), (0x4003, len_reg)]);
        code.truncate(code.len() - 3);
        let top = 0xc000 + code.len() as u16;
        code.extend_from_slice(&[0xad, 0x15, 0x40, 0x85, 0x00, 0x4c, top as u8, (top >> 8) as u8]); // LDA $4015; STA $00; JMP top
        let slot: &'static mut MaybeUninit<Nes> = Box::leak(Box::new(MaybeUninit::uninit()));
        let m = Nes::init(slot, rom(&code, &[])).unwrap();
        for _ in 0..frames {
            m.run_frame(false);
        }
        m.debug_ram()[0] & 1
    };
    assert_eq!(status_after(0x08, 12), 1, "long length (254 ticks): still running");
    assert_eq!(status_after(0x18, 12), 0, "short length (2 ticks): expired");
}

#[test]
fn triangle_and_noise_make_sound() {
    // Triangle: halt/linear = 0xff, timer 100.
    let mut n = nes(&[(0x4015, 4), (0x4008, 0xff), (0x400a, 100), (0x400b, 0x00)], &[], RATE);
    let s = capture(&mut n, 30);
    let tail = &s[RATE as usize / 4..];
    assert!(rms(tail) > 1000.0);
    let f = freq(tail, RATE);
    let want = 1_789_773.0 / (32.0 * 101.0);
    assert!((f - want).abs() < want * 0.05, "triangle {f} vs {want}");
    // Noise: constant volume 15, period index 6.
    let mut n = nes(&[(0x4015, 8), (0x400c, 0x3f), (0x400e, 6), (0x400f, 0x00)], &[], RATE);
    assert!(rms(&capture(&mut n, 30)[2000..]) > 500.0);
}

#[test]
fn dmc_plays_samples_from_prg_rom() {
    // $4012 = 4 -> address $C000 + 4*64 = $C100 (our data), length $4013 = 4 -> 65 bytes, fastest rate.
    let data = [0xaau8; 80];
    let mut n = nes(&[(0x4010, 0x0f), (0x4012, 4), (0x4013, 4), (0x4015, 0x10)], &data, RATE);
    let s = capture(&mut n, 10);
    assert!(rms(&s[200..]) > 100.0, "DMC delta stream moves the output level");
}

#[test]
fn audio_off_does_not_change_game_visible_state() {
    // With sound output off the length counters must still run (games poll $4015).
    let mut code = program(&[(0x4015, 1), (0x4000, 0x9f), (0x4002, 120), (0x4003, 0x18)]);
    code.truncate(code.len() - 3);
    let top = 0xc000 + code.len() as u16;
    code.extend_from_slice(&[0xad, 0x15, 0x40, 0x85, 0x00, 0x4c, top as u8, (top >> 8) as u8]);
    let slot: &'static mut MaybeUninit<Nes> = Box::leak(Box::new(MaybeUninit::uninit()));
    let m = Nes::init(slot, rom(&code, &[])).unwrap(); // rate 0 = off
    for _ in 0..12 {
        m.run_frame(false);
    }
    assert_eq!(m.debug_ram()[0] & 1, 0, "length expired even though no samples were generated");
    let mut buf = [0i16; 16];
    assert_eq!(m.audio_read(&mut buf), 0, "no samples while off");
}
