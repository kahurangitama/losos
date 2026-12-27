//! Quad reads for the copy of the firmware at start (`sc_enter_mapped`), long before [`super::speed`] can run.
//!
//! The flash cannot be read while its controller is given commands, so `sc_early` is copied to the bottom of the stack and called there,
//! with the MMU off. It may use nothing outside itself: no calls, no constants in memory. `speed::fastest` starts over afterwards.
use super::{AUX, CLOCK, CMD, CMD_SET, IEN, INT_CLR, SOFT_REQ, STATUS, TBUF_CLR, TYPE};

#[inline(always)]
fn rd(addr: usize) -> u32 {
    // SAFETY: registers of the flash controller, or the mapped flash.
    unsafe { core::ptr::read_volatile(addr as *const u32) }
}

#[inline(always)]
fn wr(addr: usize, value: u32) {
    // SAFETY: registers of the flash controller.
    unsafe { core::ptr::write_volatile(addr as *mut u32, value) }
}

#[inline(always)]
fn map(opcode: u32, types: u32, set: u32, clock: u32) {
    wr(TBUF_CLR, 1);
    wr(AUX, 0);
    wr(TYPE, 0);
    wr(TYPE + 4, 0);
    wr(TYPE + 8, 0);
    wr(CLOCK, clock);
    wr(CMD, opcode);
    wr(CMD + 4, 0);
    wr(CMD + 8, 0);
    wr(TYPE, types);
    wr(CMD_SET, set);
    wr(INT_CLR, 1);
}

/// A word from every 2 KiB of the firmware.
#[inline(always)]
fn sum() -> u32 {
    let (mut s, mut at) = (0u32, 0x10_0000);
    while at < 0x20_0000 {
        s = s.rotate_left(1) ^ rd(at);
        at += 0x804;
    }
    s
}

/// The values are those of `speed`: the ROM's mode, and quad at the fast clock.
#[no_mangle]
#[link_section = ".text.sc_early"]
extern "C" fn sc_early() {
    // anything else than what the ROM leaves: hands off
    if rd(CMD_SET) != 1 || rd(CMD) != 0x03 || rd(TYPE) != 0x9101 || rd(CLOCK) != 2 {
        return;
    }
    let want = sum();
    // status register 2: is the QE bit on?
    wr(IEN, rd(IEN) | 3);
    wr(CMD + 28, 0);
    wr(TBUF_CLR, 1);
    wr(AUX, 0);
    wr(TYPE, 0);
    wr(TYPE + 4, 0);
    wr(TYPE + 8, 0);
    wr(CMD_SET, 0);
    wr(CMD, 0x35);
    wr(TYPE, 1);
    wr(TYPE + 4, 0x21 << 24);
    wr(INT_CLR, 1);
    wr(SOFT_REQ, rd(SOFT_REQ) | 1);
    let mut left = 100_000;
    while rd(STATUS) & 1 == 0 && left != 0 {
        left -= 1;
    }
    if left != 0 && rd(CMD + 28) >> 24 & 2 != 0 {
        map(0xeb, 0x15_9501, 5, 0x780);
        if sum() == want {
            return;
        }
    }
    map(0x03, 0x9101, 1, 2);
}
