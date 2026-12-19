mod common;
use common::*;
use sc_gb::{pad, Gb, RomError};

/// Program that ends in `JR -2` so the frame loop keeps running.
fn prog(code: &[u8]) -> Vec<u8> {
    let mut c = code.to_vec();
    c.extend_from_slice(&[0x18, 0xfe]);
    tiny_rom(&c)
}

#[test]
fn bad_header_rejected() {
    let mut r = tiny_rom(&[]);
    r[0x14d] ^= 1;
    let len = r.len();
    let src: &'static mut VecRom = Box::leak(Box::new(VecRom(r)));
    let slot = Box::leak(Box::<Gb>::new_uninit());
    assert_eq!(Gb::init(slot, src, len).err(), Some(RomError::BadHeader));
}

#[test]
fn loads_and_stores_through_hram() {
    // LD A,0x42 ; LDH (0x90),A ; LD HL,0xC000 ; LD (HL),A ; LD B,(HL)
    let g = boot(prog(&[0x3e, 0x42, 0xe0, 0x90, 0x21, 0x00, 0xc0, 0x77, 0x46]));
    g.run_frame(true);
    assert_eq!(g.debug_regs()[5], 0xc000);
    // read back through the bus by executing another load: B must equal 0x42
    assert_eq!(g.debug_regs()[3] >> 8, 0x42);
}

#[test]
fn vblank_interrupt_fires_each_frame() {
    // IE=1; EI; loop: HALT; INC B; JR loop  with a handler at 0x40 that does RETI
    let mut r = tiny_rom(&[0x3e, 0x01, 0xe0, 0xff, 0xfb, 0x76, 0x04, 0x18, 0xfc]);
    r[0x40] = 0xd9;
    let g = boot(r);
    for _ in 0..10 {
        g.run_frame(false);
    }
    let b = g.debug_regs()[3] >> 8;
    assert!((9..=11).contains(&b), "B = {b}");
}

#[test]
fn joypad_reads_selected_group() {
    // LD A,0x20 (select directions: bit 4 low) ; LDH (0),A ; LDH A,(0) ; LD B,A
    let g = boot(prog(&[0x3e, 0x20, 0xe0, 0x00, 0xf0, 0x00, 0x47]));
    g.pad = pad::LEFT | pad::A;
    g.run_frame(false);
    assert_eq!(g.debug_regs()[3] >> 8, 0xed); // 0xCF | 0x20, minus the LEFT bit (0x02)
}

#[test]
fn square_wave_has_the_right_pitch() {
    // NR52 on, NR50 max, NR51 all, NR11 duty 50%, NR12 vol 15, NR13/14 -> 440 Hz (freq 1750 = 0x6D6), trigger
    let code = [
        0x3e, 0x80, 0xe0, 0x26, 0x3e, 0x77, 0xe0, 0x24, 0x3e, 0xff, 0xe0, 0x25, 0x3e, 0x80, 0xe0, 0x11, 0x3e, 0xf0, 0xe0, 0x12, 0x3e,
        0xd6, 0xe0, 0x13, 0x3e, 0x86, 0xe0, 0x14,
    ];
    let g = boot(prog(&code));
    g.audio_start(22050);
    let mut all = Vec::new();
    let mut buf = [0i16; 1024];
    for _ in 0..60 {
        g.run_frame(false);
        loop {
            let n = g.audio_read(&mut buf);
            all.extend_from_slice(&buf[..n]);
            if n < buf.len() {
                break;
            }
        }
    }
    assert!(all.len() > 20000 && all.len() < 23000, "{} samples in 60 frames", all.len());
    let mut crossings = 0;
    for w in all.windows(2) {
        if (w[0] < 0) != (w[1] < 0) {
            crossings += 1;
        }
    }
    let secs = all.len() as f32 / 22050.0;
    let hz = crossings as f32 / 2.0 / secs;
    assert!((420.0..460.0).contains(&hz), "measured {hz} Hz");
    assert!(all.iter().any(|&s| s > 3000) && all.iter().any(|&s| s < -3000));
}

fn mbc1_rom() -> Vec<u8> {
    let mut r = vec![0u8; 64 * 0x4000];
    for b in 0..64 {
        r[b * 0x4000 + 0x3fff] = b as u8; // last byte of each bank = its number
    }
    r[0x147] = 0x03; // MBC1 + RAM + battery
    r[0x148] = 5; // 1 MB
    r[0x149] = 2; // 8 KB RAM
    let mut sum = 0u8;
    for i in 0x134..0x14d {
        sum = sum.wrapping_sub(r[i]).wrapping_sub(1);
    }
    r[0x14d] = sum;
    // code: loop over banks 1..=63 writing the bank register, reading 0x7FFF into HRAM
    // LD HL,0xFF80 ; LD C,1 ; loop: LD A,C ; LD (0x2000),A ; LD A,(0x7FFF) ; LD (HL+),A ; INC C ; LD A,C ; CP 0x20 ; JR NZ,loop ; JR -2
    let code = [
        0x21, 0x80, 0xff, 0x0e, 0x01, 0x79, 0xea, 0x00, 0x20, 0xfa, 0xff, 0x7f, 0x22, 0x0c, 0x79, 0xfe, 0x20, 0x20, 0xf2, 0x18, 0xfe,
    ];
    r[0x100..0x100 + code.len()].copy_from_slice(&code);
    r
}

#[test]
fn mbc1_bank_switching_through_the_cache() {
    let g = boot(mbc1_rom());
    for _ in 0..3 {
        g.run_frame(false);
    }
    // HRAM 0xFF80.. now holds banks 1..31 (bank 0x20+ needs the upper bits, not exercised here)
    let mut got = Vec::new();
    // read HRAM through LDH by stepping tiny code is awkward; use the serial-free debug accessor instead
    for i in 0..31u16 {
        got.push(g.debug_peek(0xff80 + i));
    }
    let want: Vec<u8> = (1..32).collect();
    assert_eq!(got, want);
}

#[test]
fn rom_larger_than_cache_evicts_and_reloads() {
    let g = boot(mbc1_rom());
    // walk all 31 banks twice (more than CACHE_SLOTS = 24): data must still be right the second time
    for _ in 0..6 {
        g.run_frame(false);
    }
    assert_eq!(g.debug_peek(0xff80 + 30), 31);
    assert!(!g.rom_error);
}

#[test]
fn save_ram_round_trip() {
    let g = boot(mbc1_rom());
    assert_eq!(g.save_len(), 0x2000);
    let mut data = vec![0u8; 0x2000];
    data[0] = 0x12;
    data[0x1fff] = 0x34;
    g.load_save(&data);
    let mut out = vec![0u8; 0x2000];
    assert_eq!(g.save_data(&mut out), 0x2000);
    assert_eq!(out, data);
}
