//! Hardware watchdog (datasheet 5.13): a 32-bit down counter on the 32.768 kHz RTC clock in the analog die (`0x8200_1480`),
//! reset mode. The kernel's event loop feeds it (`Platform::watchdog_feed`), so an app that stops calling the OS is reset
//! after [`PERIOD_S`] seconds and the phone reboots into the OS.
//!
//! Datasheet 5.13.6 sequence: module enable (`MODULE_EN0` bit 2) and RTC clock enable (`RTC_CLK_EN0` bit 2), write `0xE551` to
//! WDG_LOCK to unlock, load LOAD_LOW/HIGH, set CTRL = new | rst_en | run, lock again. A write of any other value to
//! WDG_LOCK locks; locked means no control register can be written, which also protects against stray writes.
//!
//! Off at boot; `Platform::set_watchdog` (Tests page) starts it. Once started the hardware cannot be stopped (the control register
//! is rewritten with run cleared, which the datasheet allows, but that is untested). Not verified in the emulator (it has no watchdog) or on the phone.
//! The risks to check on the first flash: the period must be longer than any blocking step of the OS (SD scan, flash save,
//! picture decode); and the vendor boot may already have the watchdog running with its own period (then the first `feed`
//! simply takes it over). A boot loop would mean a blocking step is longer than the period: remove the feature.
use crate::hw::{adi_read, adi_write, adi_write_or};

static mut ON: bool = false;

pub fn enabled() -> bool {
    unsafe { ON }
}

/// Start or stop feeding; stopping also stops the counter (CTRL = 0), starting loads it. False if the control register did not take it.
pub fn set_enabled(on: bool) -> bool {
    unsafe {
        ON = on;
    }
    if on {
        unsafe {
            if !STARTED {
                adi_write_or(MODULE_EN0, 1 << 2);
                adi_write_or(RTC_CLK_EN0, 1 << 2);
                STARTED = true;
            }
            LAST_FEED_MS = crate::hw::millis();
        }
        load();
        running()
    } else {
        adi_write(LOCK, UNLOCK);
        adi_write(CTRL, 0);
        adi_write(LOCK, 0);
        !running()
    }
}

const MODULE_EN0: u32 = 0x8200_1408;
const RTC_CLK_EN0: u32 = 0x8200_140c;
const WDG: u32 = 0x8200_1480;
const LOAD_LOW: u32 = WDG;
const LOAD_HIGH: u32 = WDG + 0x04;
const CTRL: u32 = WDG + 0x08;
const LOCK: u32 = WDG + 0x20;

const UNLOCK: u32 = 0xe551;
const CTRL_RUN_RESET: u32 = (1 << 3) | (1 << 2) | (1 << 1); // rst_en | new | run
pub const PERIOD_S: u32 = 20;
const TICKS: u32 = PERIOD_S * 32_768;

static mut STARTED: bool = false;
static mut LAST_FEED_MS: u32 = 0;

fn load() {
    adi_write(LOCK, UNLOCK);
    // datasheet 5.13.6: LOAD_HIGH first, then LOAD_LOW; the write of LOAD_LOW is what loads the counter. (Low first loads the
    // old high half, the reset value 0xFFFF: a counter of about 36 hours.)
    adi_write(LOAD_HIGH, TICKS >> 16);
    adi_write(LOAD_LOW, TICKS & 0xffff);
    adi_write(CTRL, CTRL_RUN_RESET);
    adi_write(LOCK, 0);
}

/// Start the watchdog on the first call, reload it on later ones (at most every 500 ms: each reload is four ADI writes).
pub fn feed() {
    let now = crate::hw::millis();
    unsafe {
        if !STARTED {
            adi_write_or(MODULE_EN0, 1 << 2);
            adi_write_or(RTC_CLK_EN0, 1 << 2);
            STARTED = true;
        } else if now.wrapping_sub(LAST_FEED_MS) < 500 {
            return;
        }
        LAST_FEED_MS = now;
    }
    load();
}

/// Whether the control register reads back as running in reset mode (for the Hardware page).
pub fn running() -> bool {
    adi_read(CTRL) & CTRL_RUN_RESET == CTRL_RUN_RESET
}
