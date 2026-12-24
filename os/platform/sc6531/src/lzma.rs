//! Hardware LZMA unpacker at `0x20e0_0000` (docs/LZMA_HW.md; the packed format is `os/lzma`). Registers from the datasheet,
//! their order from the stock driver (ps.bin 0x349d8, 0x4f884..0x4fa54). It is polled, no interrupt is used.
use crate::cpu::{clean_dcache, flush_inval_dcache};
use crate::hw::{ahb_power_off, ahb_power_on, ahb_reset, millis, rd, set, wr};

const LZMA: usize = 0x20e0_0000;
const CTRL: usize = LZMA;
const STATUS: usize = LZMA + 4;
const INT: usize = LZMA + 8;
const SRC: usize = LZMA + 0xc;
const DST: usize = LZMA + 0x10;
const SRC_LEN: usize = LZMA + 0x14;
const DST_LEN: usize = LZMA + 0x18;

const CLOCK: u32 = 1 << 16;
const RESET: u32 = 1 << 13;
const CLOCK_SOURCE: usize = 0x8d20_0088;

const START: u32 = 1;
const CLEAR: u32 = 0x1f00;
const DONE: u32 = 1 << 24;
/// Bus, data, output length, buffer length.
const ERRORS: u32 = 0x1e00_0000;

/// Which step failed, in the low byte of the error; the interrupt register's top byte is above it.
const BAD_INPUT: u32 = 1;
const BAD_DATA: u32 = 2;
const TIMEOUT: u32 = 3;

/// Unpack `packed` to the start of `out`, both on a multiple of 32 bytes; so is the length of `out`. Err = the step that failed.
pub fn unpack(packed: &[u8], out: &mut [u8]) -> Result<usize, u32> {
    let head = packed.get(..13).ok_or(BAD_INPUT)?;
    let size = u32::from_le_bytes([head[5], head[6], head[7], head[8]]) as usize;
    // the stock driver works around a source that is not on a cache line
    let aligned = packed.as_ptr() as usize % 32 == 0 && out.as_ptr() as usize % 32 == 0 && out.len() % 32 == 0;
    if !aligned || head[0] != 0x5a || size == 0 || size > out.len() {
        return Err(BAD_INPUT);
    }
    clean_dcache(packed.as_ptr(), packed.len());
    flush_inval_dcache(out.as_ptr(), out.len());
    ahb_power_on(CLOCK);
    ahb_reset(RESET);
    set(CLOCK_SOURCE, 3);

    wr(SRC, packed.as_ptr() as u32);
    wr(SRC_LEN, packed.len() as u32);
    wr(DST, out.as_mut_ptr() as u32);
    wr(DST_LEN, size as u32);
    wr(INT, rd(INT) | CLEAR);
    wr(CTRL, rd(STATUS) | START);
    // far slower than the software would be
    let (t0, limit) = (millis(), 50 + size as u32 / 256);
    let state = loop {
        let state = rd(INT);
        if state & (DONE | ERRORS) != 0 || millis().wrapping_sub(t0) > limit {
            break state;
        }
    };
    wr(INT, rd(INT) | CLEAR);
    let failed = state & ERRORS != 0 || state & DONE == 0;
    if failed {
        // whatever it is still doing, it must not write to memory any more
        ahb_reset(RESET);
    }
    ahb_power_off(CLOCK);
    match failed {
        false => Ok(size),
        true => Err(state >> 24 << 8 | if state & ERRORS != 0 { BAD_DATA } else { TIMEOUT }),
    }
}
