//! Light sleep: halt the core with `WFI` until a timer interrupt instead of spinning on the 1 ms counter.
//!
//! Wake source: general-purpose timer 0 (datasheet 5.10, `0x8100_0000`: LOAD +0, VALUE +4, CTL +8, INT +0xc), clocked from the
//! 32.768 kHz RTC clock, routed to interrupt controller 0 channel 4 (table 5-11, `0x8000_0000`: ENABLE +8, DISABLE +0xc).
//! Nothing here uses the CPSR I bit or a vector: the ARM926 leaves `WFI` when an interrupt line is asserted even though it
//! is masked in the CPSR (ARM926EJ-S TRM, "wait for interrupt"), and the line is cleared before we return. So no handler is needed.
//!
//! On the E281 (2026-12-22) timer 0 has no clock and reads 0; the fallback, the system-timer alarm on channel 24, wakes the
//! core on time (10 and 50 ms). The emulator has a running timer 0. The guards:
//! * the board switches it on at boot, the Tests page switches it (`Platform::set_sleep`);
//! * [`probe`] runs once before the first sleep: the timer must count down and raise its raw status within a bounded time
//!   polled on the 1 ms counter. Otherwise sleeping is switched off for good and `idle` keeps spinning.
use crate::hw::{clr, millis, rd, wr};

const TMR: usize = 0x8100_0000;
const LOAD: usize = TMR;
const VALUE: usize = TMR + 0x04;
const CTL: usize = TMR + 0x08;
const INT: usize = TMR + 0x0c;
const INTC_STATUS: usize = 0x8000_0000; // masked status
const INTC_ENABLE: usize = 0x8000_0008;
const INTC_DISABLE: usize = 0x8000_000c;
const CH_TMR0: u32 = 1 << 4;

const CTL_RUN: u32 = 1 << 7;
const INT_EN: u32 = 1;
const INT_RAW: u32 = 1 << 1;
const INT_CLR: u32 = 1 << 3;
const LD_BUSY: u32 = 1 << 4;

// System timer alarm (datasheet 5.11, block at 0x8100_2000, registers at +0x1000): the 1 ms counter `millis()` reads is the same
// block and is known to run on the phone, so its alarm is the fallback wake source. INTC0 channel 24.
const SYS: usize = 0x8100_3000;
const SYS_ALARM: usize = SYS;
const SYS_INT: usize = SYS + 0x08;
const SYS_SHDW: usize = SYS + 0x0c;
const CH_SYS: u32 = 1 << 24;
const APB_EN: usize = 0x8b00_00a8; // diagnostics only

const TICKS_PER_MS_X1000: u32 = 32_768; // ticks per second; ms * this / 1000

#[derive(Clone, Copy, PartialEq)]
enum State {
    Unknown,
    Works,
    Broken,
}
static mut STATE: State = State::Unknown;

#[derive(Clone, Copy, PartialEq)]
enum Src {
    Gp,
    Sys,
}
static mut SRC: Src = Src::Gp;
/// What the probes saw (for the Tests page): [GP load accepted, GP VALUE before, after, INT, CTL, APB enable word,
/// alarm raw seen, source used: 0 none / 1 GP timer / 2 system alarm].
static mut DIAG: [u32; 8] = [0; 8];

pub fn diag() -> [u32; 8] {
    unsafe { DIAG }
}

/// Ticks of the 32.768 kHz clock for `ms` (at least 2: a load of 0 or 1 is not reliably an event).
fn ticks(ms: u32) -> u32 {
    ((ms as u64 * TICKS_PER_MS_X1000 as u64 / 1000) as u32).max(2)
}

/// Bounded wait for the previous load to be taken (it lasts 2-3 RTC clocks, about 60-92 us).
fn wait_load() -> bool {
    for _ in 0..20_000 {
        if rd(INT) & LD_BUSY == 0 {
            return true;
        }
    }
    false
}

fn stop() {
    wr(INTC_DISABLE, CH_TMR0);
    clr(CTL, CTL_RUN);
    wr(INT, INT_CLR);
}

/// Start the one-shot timer for `ms`; false if the timer did not accept the load.
fn start(ms: u32) -> bool {
    stop();
    arm(ms)
}

fn arm(ms: u32) -> bool {
    clr(CTL, CTL_RUN);
    if !wait_load() {
        return false;
    }
    wr(LOAD, ticks(ms));
    wr(CTL, CTL_RUN); // one-shot
    wr(INT, INT_EN | INT_CLR);
    true
}

/// Interrupt line of the timer that passed the probe, for [`crate::irq::attach`]. On the E281 that is the system-timer alarm:
/// general-purpose timer 0 has no clock there.
pub(crate) fn timer_line() -> Option<u8> {
    unsafe {
        if STATE == State::Unknown {
            STATE = if crate::irq::masked(probe) { State::Works } else { State::Broken };
        }
        (STATE == State::Works).then_some(if SRC == Src::Sys { 24 } else { 4 })
    }
}
/// One shot in `ms`; the handler of [`timer_line`] calls [`timer_quiet`].
pub(crate) fn timer_start(ms: u32) -> bool {
    if unsafe { SRC } == Src::Sys { sys_start(ms) } else { arm(ms) }
}
pub(crate) fn timer_quiet() {
    wr(if unsafe { SRC } == Src::Sys { SYS_INT } else { INT }, INT_CLR);
}
pub(crate) fn timer_stop() {
    if unsafe { SRC } == Src::Sys { sys_stop() } else { stop() }
}

/// Can the timer be trusted to expire? Counts a 3 ms one-shot and watches the raw status on the 1 ms counter.
fn probe_gp() -> bool {
    unsafe { DIAG[5] = rd(APB_EN) };
    if !start(3) {
        stop();
        return false;
    }
    unsafe { DIAG[0] = 1 };
    wr(INTC_ENABLE, CH_TMR0);
    let t0 = millis();
    let v0 = rd(VALUE);
    let mut ok = false;
    while millis().wrapping_sub(t0) < 8 {
        if rd(INT) & INT_RAW != 0 {
            ok = true;
            break;
        }
    }
    // it must also have moved: a stuck counter that raised a stale status is not a clock
    let moved = rd(VALUE) != v0 || ok;
    // the interrupt controller must show the line too, else a WFI would never return
    let routed = rd(INTC_STATUS) & CH_TMR0 != 0;
    unsafe { DIAG[1] = v0; DIAG[2] = rd(VALUE); DIAG[3] = rd(INT); DIAG[4] = rd(CTL) | (routed as u32) << 16 };
    stop();
    ok && moved && routed
}

fn sys_stop() {
    wr(INTC_DISABLE, CH_SYS);
    wr(SYS_INT, INT_CLR);
    wr(SYS_INT, 0);
}

/// Arm the system-timer alarm `ms` ahead. False if the alarm time had already passed when it was set.
fn sys_start(ms: u32) -> bool {
    wr(SYS_INT, INT_CLR);
    let alarm = rd(SYS_SHDW).wrapping_add(ms);
    wr(SYS_ALARM, alarm);
    wr(SYS_INT, INT_EN);
    (rd(SYS_SHDW).wrapping_sub(alarm) as i32) < 0
}

fn probe_sys() -> bool {
    wr(INTC_ENABLE, CH_SYS);
    let ok = if sys_start(3) {
        let t0 = millis();
        let mut seen = false;
        while millis().wrapping_sub(t0) < 8 {
            if rd(SYS_INT) & INT_RAW != 0 {
                seen = true;
                break;
            }
        }
        seen && rd(INTC_STATUS) & CH_SYS != 0
    } else {
        false
    };
    unsafe { DIAG[6] = ok as u32 };
    sys_stop();
    ok
}

/// Pick a wake source: the general-purpose timer if it counts, else the system-timer alarm.
fn probe() -> bool {
    unsafe {
        if probe_gp() {
            SRC = Src::Gp;
            DIAG[7] = 1;
            return true;
        }
        if probe_sys() {
            SRC = Src::Sys;
            DIAG[7] = 2;
            return true;
        }
    }
    false
}

/// Sleep until an interrupt or about `ms` milliseconds. Returns false if sleeping is not available (caller spins).
pub fn light_sleep(ms: u32) -> bool {
    if crate::task::running() {
        sleep_ticks(ms);
        return true;
    }
    crate::irq::masked(|| sleep_masked(ms))
}

fn sleep_masked(ms: u32) -> bool {
    unsafe {
        if STATE == State::Unknown {
            STATE = if probe() { State::Works } else { State::Broken };
        }
        if STATE != State::Works {
            return false;
        }
    }
    if ms < 2 {
        return false;
    }
    // a key press ends the sleep too: the controller holds its line until the event is read
    let _keys = KeyWake::arm();
    if unsafe { SRC } == Src::Sys {
        if !sys_start(ms) {
            sys_stop();
            return false;
        }
        wr(INTC_ENABLE, CH_SYS);
        crate::cpu::wait_for_interrupt();
        sys_stop();
        return true;
    }
    if !start(ms) {
        return false;
    }
    wr(INTC_ENABLE, CH_TMR0);
    crate::cpu::wait_for_interrupt();
    stop();
    true
}

/// The same while the background job has the timer: its ticks end each wait.
fn sleep_ticks(ms: u32) {
    const KEYS: u32 = 1 << crate::irq::KEYPAD;
    let t = millis();
    let mut key = false;
    while !key && crate::task::running() && millis().wrapping_sub(t) < ms {
        key = crate::irq::masked(|| {
            let _keys = KeyWake::arm();
            if rd(INTC_STATUS) & KEYS == 0 {
                crate::cpu::wait_for_interrupt();
            }
            rd(INTC_STATUS) & KEYS != 0
        });
    }
}

/// Arm the wake-up timer (`line` from [`timer_line`]) and the keypad, run `halt`, and return the interrupts of controller 0 that
/// stand afterwards. `None`: the timer refused. For [`crate::deep`]; interrupts are masked and no background job runs.
pub(crate) fn until_wake(line: u8, ms: u32, halt: impl FnOnce()) -> Option<u32> {
    let _keys = KeyWake::arm();
    let armed = timer_start(ms);
    let woke = armed.then(|| {
        wr(INTC_ENABLE, 1 << line);
        halt();
        rd(INTC_STATUS)
    });
    timer_stop();
    woke
}

struct KeyWake;
impl KeyWake {
    fn arm() -> Self {
        wr(INTC_ENABLE, 1 << crate::irq::KEYPAD);
        KeyWake
    }
}
impl Drop for KeyWake {
    fn drop(&mut self) {
        wr(INTC_DISABLE, 1 << crate::irq::KEYPAD);
    }
}

static mut ENABLED: bool = false;

pub fn enabled() -> bool {
    unsafe { ENABLED }
}

/// Switch light sleep on or off. Turning it on runs the timer probe; false (and stays off) if the probe fails.
pub fn set_enabled(on: bool) -> bool {
    unsafe {
        if on && STATE == State::Unknown {
            STATE = if crate::irq::masked(probe) { State::Works } else { State::Broken };
        }
        ENABLED = on && STATE == State::Works;
        ENABLED == on
    }
}

/// Whether the timer passed its probe (for the Hardware page). `None` before the first sleep.
pub fn state() -> Option<bool> {
    unsafe {
        match STATE {
            State::Unknown => None,
            State::Works => Some(true),
            State::Broken => Some(false),
        }
    }
}
