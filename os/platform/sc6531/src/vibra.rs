//! Vibration motor. The motor hangs on the analog die's VIBR LDO, so "vibrate" is "power the LDO".
//!
//! Evidence (docs/VIBRATOR.md): datasheet 13.1.1.82 `VIBR_CTRL` at analog offset 0x144 of the block based at 0x8200_1400,
//! i.e. **0x8200_1544**; bit 8 `LDO_VIBR_PD` (1 = off, reset 1), bit 9 `SLP_LDOVIBR_PD_EN` (reset 1), bits 7:0 `LDO_VIBR_V`
//! (1.2 V + 10 mV per step, reset 0xb4 = 3.0 V). The stock firmware's LDO power table has the same register with masks
//! 0x100 (power down) and 0x200 (sleep power down). The LDO supplies 1.8..3.3 V at up to 100 mA, turn-on time 80 us.
use crate::hw::{adi_write, millis};

const VIBR_CTRL: u32 = 0x8200_1544;

pub use sc_hal::vibra::{ctrl_value, expired, DEFAULT_MV, MAX_MV, MAX_PULSE_MS, MIN_MV};

struct State {
    on: bool,
    mv: u32,
    /// Time (ms counter) at which a timed pulse ends.
    deadline: Option<u32>,
}

static mut STATE: State = State { on: false, mv: DEFAULT_MV, deadline: None };

fn st() -> &'static mut State {
    // SAFETY: single core, and never used from an interrupt.
    unsafe { &mut *core::ptr::addr_of_mut!(STATE) }
}

/// Motor on or off (stays as it is until changed: keep it short, or use [`pulse`]).
pub fn set(on: bool) {
    let s = st();
    s.on = on;
    if !on {
        s.deadline = None;
    }
    adi_write(VIBR_CTRL, ctrl_value(on, s.mv));
}

pub fn is_on() -> bool {
    st().on
}

/// Supply voltage while running, in mV (1800..=3300): the strength of the buzz. Applies at the next start.
pub fn set_voltage(mv: u32) {
    st().mv = mv.clamp(MIN_MV, MAX_MV);
    if st().on {
        adi_write(VIBR_CTRL, ctrl_value(true, st().mv));
    }
}

/// Run for `ms` (at most [`MAX_PULSE_MS`]); [`service`] switches it off, so call that regularly (the idle loop does).
pub fn pulse(ms: u32) {
    set(true);
    st().deadline = Some(millis().wrapping_add(ms.clamp(1, MAX_PULSE_MS)));
}

/// Switch the motor off when a pulse has run out.
pub fn service() {
    if let Some(d) = st().deadline {
        if expired(millis(), d) {
            set(false);
        }
    }
}

/// Longest the caller may sleep without missing the end of a pulse.
pub fn limit(max_ms: u32) -> u32 {
    match st().deadline {
        Some(d) => max_ms.min(d.wrapping_sub(millis()).min(MAX_PULSE_MS)).max(1),
        None => max_ms,
    }
}
