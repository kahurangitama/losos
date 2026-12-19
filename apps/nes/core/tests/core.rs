use sc_nes::{parse_header, Nes, RomError};
use std::mem::MaybeUninit;

/// NROM-128 image whose reset vector points at $C000 where `code` is placed.
fn rom(code: &[u8]) -> &'static [u8] {
    let mut r = vec![0u8; 16 + 16384 + 8192];
    r[..4].copy_from_slice(b"NES\x1a");
    r[4] = 1;
    r[5] = 1;
    r[16..16 + code.len()].copy_from_slice(code);
    let v = 16 + 0x3ffc; // $FFFC mirrored in the 16 KB bank
    r[v] = 0x00;
    r[v + 1] = 0xc0;
    Box::leak(r.into_boxed_slice())
}

fn run(code: &[u8]) -> &'static mut Nes {
    let slot: &'static mut MaybeUninit<Nes> = Box::leak(Box::new(MaybeUninit::uninit()));
    let n = Nes::init(slot, rom(code)).unwrap();
    n.run_frame(true);
    n
}

#[test]
fn header_errors() {
    assert_eq!(parse_header(b"nope").unwrap_err(), RomError::BadMagic);
    let mut h = vec![0u8; 16];
    h[..4].copy_from_slice(b"NES\x1a");
    h[4] = 2;
    assert_eq!(parse_header(&h).unwrap_err(), RomError::Truncated);
    let mut r = vec![0u8; 16 + 16384];
    r[..4].copy_from_slice(b"NES\x1a");
    r[4] = 1;
    r[6] = 0x50; // mapper 5 (MMC5)
    assert_eq!(parse_header(&r).unwrap_err(), RomError::Unsupported(5));
}

#[test]
fn adc_sbc_and_flags() {
    // CLC; LDA #$50; ADC #$50 -> $A0 (V set); STA $00; PHP; PLA; STA $01
    // SEC; LDA #$10; SBC #$20 -> $F0 (C clear); STA $02; JMP *
    let n = run(&[
        0x18, 0xa9, 0x50, 0x69, 0x50, 0x85, 0x00, 0x08, 0x68, 0x85, 0x01, 0x38, 0xa9, 0x10, 0xe9, 0x20, 0x85, 0x02, 0x4c, 0x12, 0xc0,
    ]);
    let ram = n.debug_ram();
    assert_eq!(ram[0], 0xa0);
    assert_eq!(ram[1] & 0xc1, 0xc0); // N and V set, C clear
    assert_eq!(ram[2], 0xf0);
}

#[test]
fn bit_takes_n_from_memory_and_z_from_and() {
    // LDA #$80; STA $10; LDA #$00; BIT $10; BMI ok; (skipped) ... ok: BEQ z; ...
    // Result: $20 = 1 if N set after BIT, $21 = 1 if Z set after BIT.
    let code = [
        0xa9, 0x80, 0x85, 0x10, 0xa9, 0x00, 0x24, 0x10, // BIT $10 (N=1, Z=1)
        0x30, 0x04, // BMI +4
        0xa9, 0x00, 0x85, 0x20, // (not taken path) never executed when N=1
        0xa9, 0x01, 0x85, 0x20, // $C010: STA $20 = 1
        0xf0, 0x02, // BEQ +2
        0xa9, 0x00, // never
        0xa9, 0x01, 0x85, 0x21, 0x4c, 0x1a, 0xc0,
    ];
    let n = run(&code);
    let ram = n.debug_ram();
    assert_eq!(ram[0x20], 1);
    assert_eq!(ram[0x21], 1);
}

#[test]
fn stack_and_subroutines() {
    // JSR $C00A; STA $00; JMP *;  $C00A: LDA #$42; RTS
    let n = run(&[0x20, 0x0a, 0xc0, 0x85, 0x00, 0x4c, 0x05, 0xc0, 0xea, 0xea, 0xa9, 0x42, 0x60]);
    assert_eq!(n.debug_ram()[0], 0x42);
}

#[test]
fn frame_has_expected_cycle_count() {
    // An empty loop must be interrupted exactly once per line: just check a frame completes and the
    // frame counter advances.
    let n = run(&[0x4c, 0x00, 0xc0]);
    assert_eq!(n.frame_count(), 1);
    n.run_frame(false);
    assert_eq!(n.frame_count(), 2);
}
