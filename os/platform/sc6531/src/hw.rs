//! Low-level register helpers shared by the drivers: MMIO, ADI (analog die) bus, power gates,
//! chip id and pin-mux. Sequences mirror the hardware-proven fpdoom project (Unlicense) for SC6531E.
use core::ptr::{read_volatile, write_volatile};

#[inline(always)]
pub fn rd(a: usize) -> u32 {
    unsafe { read_volatile(a as *const u32) }
}
#[inline(always)]
pub fn wr(a: usize, v: u32) {
    unsafe { write_volatile(a as *mut u32, v) }
}
#[inline(always)]
pub fn set(a: usize, bits: u32) {
    wr(a, rd(a) | bits)
}
#[inline(always)]
pub fn clr(a: usize, bits: u32) {
    wr(a, rd(a) & !bits)
}

use crate::irq::masked;

// ---------------------------------------------------------------- time

const SYSTMR_MS: usize = 0x8100_300c;

/// 1 ms free-running counter. Read until two reads agree (the counter is clocked asynchronously).
pub fn millis() -> u32 {
    let mut a = rd(SYSTMR_MS);
    loop {
        let b = rd(SYSTMR_MS);
        if a == b {
            return a;
        }
        a = b;
    }
}

pub fn delay_ms(ms: u32) {
    let t = millis();
    while millis().wrapping_sub(t) < ms {
        crate::task::rest();
    }
}

// ---------------------------------------------------------------- ADI (analog die interface)

const ADI_FIFO_STS: usize = 0x8200_0004;
const ADI_RD_CMD: usize = 0x8200_0008;
const ADI_RD_DATA: usize = 0x8200_000c;

/// Bounded spin: returns false on timeout so a dead bus can never hang boot.
fn spin(mut f: impl FnMut() -> bool) -> bool {
    for _ in 0..200_000 {
        if f() {
            return true;
        }
    }
    false
}

/// Read a 16-bit analog-die register (`addr` is the 0x8200_xxxx bus address).
pub fn adi_read(addr: u32) -> u32 {
    // command and data belong together: the background job uses the analog die too
    masked(|| {
        wr(ADI_RD_CMD, addr & 0xfff);
        spin(|| rd(ADI_RD_DATA) & (1 << 31) == 0);
        rd(ADI_RD_DATA) & 0xffff
    })
}

/// Read an ADI register for diagnostics, retaining a timeout as missing data.
pub fn adi_read_checked(addr: u32) -> Option<u32> {
    masked(|| {
        wr(ADI_RD_CMD, addr & 0xfff);
        spin(|| rd(ADI_RD_DATA) & (1 << 31) == 0).then(|| rd(ADI_RD_DATA) & 0xffff)
    })
}

pub fn adi_write(addr: u32, val: u32) {
    masked(|| {
        spin(|| rd(ADI_FIFO_STS) & (1 << 22) == 0); // FIFO not full
        wr(addr as usize, val);
        spin(|| rd(ADI_FIFO_STS) & (1 << 21) != 0); // FIFO drained
    })
}

pub fn adi_write_or(addr: u32, bits: u32) {
    masked(|| adi_write(addr, adi_read(addr) | bits))
}

pub fn adi_write_clr(addr: u32, bits: u32) {
    masked(|| adi_write(addr, adi_read(addr) & !bits))
}

// ---------------------------------------------------------------- power / reset gates

const AHB_PWR_ON: usize = 0x2050_1080;
const AHB_PWR_OFF: usize = 0x2050_2080;
const AHB_RST_SET: usize = 0x2050_1040;
const AHB_RST_CLR: usize = 0x2050_2040;
const APB_PWR_ON: usize = 0x8b00_10a8;
const APB_PWR_OFF: usize = 0x8b00_20a8;
const APB_RST_SET: usize = 0x8b00_1068;
const APB_RST_CLR: usize = 0x8b00_2068;

pub fn ahb_power_on(bits: u32) {
    wr(AHB_PWR_ON, bits)
}
pub fn ahb_power_off(bits: u32) {
    wr(AHB_PWR_OFF, bits)
}
/// Pulse the block reset line(s) `bits` (set then clear register aliases).
pub fn ahb_reset(bits: u32) {
    wr(AHB_RST_SET, bits);
    delay_ms(1);
    wr(AHB_RST_CLR, bits);
}
pub fn apb_power_on(bits: u32) {
    wr(APB_PWR_ON, bits)
}
pub fn apb_power_off(bits: u32) {
    wr(APB_PWR_OFF, bits)
}
pub fn apb_reset(bits: u32) {
    wr(APB_RST_SET, bits);
    delay_ms(1);
    wr(APB_RST_CLR, bits);
}

// ---------------------------------------------------------------- chip id

/// SC6531E chip id (`0x6562_0000 | rev`): 0x65620000 = SC6531EFM, 0x65620001 = SC6531EFM_AB.
pub fn chip_id() -> u32 {
    let t1 = rd(0x8b00_035c); // 0x36320000
    let t0 = rd(0x8b00_0360); // 0x53433635 ("SC65")
    let t0 = (t0 >> 8) << 28 | (t0 << 28) >> 4;
    t0 | (t1 & 0x0f00_0000) >> 4 | (t1 & 0x000f_0000) | rd(0x8b00_0364)
}

// ---------------------------------------------------------------- pin-mux

const PIN_BASE: u32 = 0x8c00_0000;

/// Apply a `(addr, value)` pin-mux table generated from the stock dump (see `mkapp pinmap`).
/// Entries in the analog-die range go through ADI. LDO-dependent tweak for the 0x114..0x12c pins
/// follows the vendor code path used by fpdoom.
pub fn apply_pinmap(table: &[(u32, u32)]) {
    let sf_ldo = adi_read(0x8200_148c) & (1 << 9) != 0;
    let rev0 = chip_id() == 0x6562_0000;
    for &(addr, mut val) in table {
        if (0x8200_1000..0x8200_2000).contains(&addr) {
            adi_write(addr, val & 0xffff);
            continue;
        }
        if (PIN_BASE + 0x114..=PIN_BASE + 0x12c).contains(&addr) {
            if sf_ldo {
                val |= 0x20_0000;
            } else if rev0 {
                val |= 0x28_0000;
            }
        }
        wr(addr as usize, val);
    }
}

/// Read-only: the words the stock BT boot function (`ps.bin 0x3bd00`) writes: APB clock-enable word (bit 15 is set by stock),
/// then `0x8b000280 + 0x20 / 0x28 / 0x30`. Stock writes 1, `0x00374000` and `0x3c000` there; reset values show whether the block exists.
pub fn bt_probe() -> [u32; 4] {
    [rd(0x8b00_00a8), rd(0x8b00_02a0), rd(0x8b00_02a8), rd(0x8b00_02b0)]
}
