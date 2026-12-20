//! Camera register record (docs/CAMERA.md E-013): one layout for our Camera frame (served by debug console opcode 8)
//! and for the `camhook` capture inside the stock firmware (written to flash sector [`FLASH_AT`]), so the two can be
//! compared word for word by `tools/debug/camrec.py`.
//!
//! Words: [`HEADER`] header words, then the register ranges in [`RANGES`] order, then the 256 sensor registers packed
//! four per word (register 0 in the low byte).
use crate::hw::{adi_read, rd};

pub const MAGIC: u32 = u32::from_le_bytes(*b"CAM1");
/// Header: magic, source (1 our Camera frame, 2 stock hook), DCAM +0x20 OR over the wait, INTC1 raw OR over the wait,
/// checksum of the first 4 KiB of the Y buffer at the start and at the end of the wait, sensor registers that changed
/// in 300 ms, DCAM +0x40 (Y buffer address).
pub const HEADER: usize = 8;
/// (base, words, kind): 0 plain read, 1 ADI read, 2 plain read only while the DCAM AHB clock is on.
pub const RANGES: [(u32, u32, u8); 8] = [
    (0x8b00_0000, 208, 0),
    (0x8c00_0000, 128, 0),
    (0x2050_0000, 96, 0),
    (0x8d20_0000, 48, 0),
    (0x8a00_0000, 160, 0),
    (0x8200_1400, 64, 1),
    (0x2020_0000, 80, 2),
    (0x8000_1000, 8, 0),
];
pub const REG_WORDS: usize = 208 + 128 + 96 + 48 + 160 + 64 + 80 + 8;
pub const SENSOR_WORDS: usize = 64;
pub const WORDS: usize = HEADER + REG_WORDS + SENSOR_WORDS;
pub const BYTES: usize = WORDS * 4;
/// Flash sector the hook writes to: the last erased sector of the stock image's free gap (0x3a38a0..0x3a8000).
pub const FLASH_AT: usize = 0x3a_7000;
const _: () = assert!(BYTES <= 0x1000);

/// Pseudo addresses for the header and sensor words, so a record can be shown as address → value.
pub const HEADER_ADDR: u32 = 0xca00_0000;
pub const SENSOR_ADDR: u32 = 0xc500_0000;

/// Fill the register part (`out.len() == REG_WORDS`).
pub fn collect_regs(out: &mut [u32]) {
    let dcam_on = rd(0x2050_0080) & 2 != 0;
    let mut i = 0;
    for (base, words, kind) in RANGES {
        for w in 0..words {
            let a = base + w * 4;
            out[i] = match kind {
                1 => adi_read(a),
                2 if !dcam_on => 0xdead_c10c,
                _ => rd(a as usize),
            };
            i += 1;
        }
    }
}

pub fn pack_sensor(regs: &[u8; 256], out: &mut [u32]) {
    for (o, c) in out.iter_mut().zip(regs.chunks_exact(4)) {
        *o = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
    }
}

/// Address of word `i` of a record.
pub fn word_address(i: usize) -> u32 {
    if i < HEADER {
        return HEADER_ADDR + i as u32 * 4;
    }
    let mut rest = (i - HEADER) as u32;
    for (base, words, _) in RANGES {
        if rest < words {
            return base + rest * 4;
        }
        rest -= words;
    }
    SENSOR_ADDR + rest * 4
}

/// Sum of the first 4 KiB at `addr` (a physical buffer address), as a cheap "did the frame change" check.
pub fn checksum(addr: u32) -> u32 {
    if !(0x0400_0000..0x0480_0000).contains(&addr) {
        return 0;
    }
    (0..1024u32).fold(0u32, |s, k| s.wrapping_mul(31).wrapping_add(rd((addr + k * 4) as usize)))
}
