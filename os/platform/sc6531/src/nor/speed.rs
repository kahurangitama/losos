//! The fastest way to read the flash that this chip and the controller really manage.
//!
//! The ROM leaves the memory mapping on one line and a quarter of the clock. [`fastest`] goes down [`MODES`] and keeps the first one the
//! chip says it can do and that reads the same data; whatever fails, the ROM's own mode is still there. Nothing on the chip changes for
//! good: the QE bit is only read, QPI and its parameters are volatile.
//!
//! In QPI the chip does not understand the ROM's plain reads, and only the loss of power ends it. So whatever may reset the phone calls
//! [`before_reset`], and commands ([`super::session`]) are always given on one line, between [`pause`] and [`resume`].
//!
//! No DTR: chips with this id (`ef4016`) have none, and no use of it by this controller is known.
use super::*;
use sc_hal::{FlashSpeed, FlashState};

/// What the ROM leaves, and what the vendor's OS sets for its own QPI reads: about 18 and 63 MHz, measured.
const SLOW: u32 = 2;
const FAST: u32 = 0x780;

#[derive(Clone, Copy, PartialEq)]
enum Lines {
    One,
    /// Command on one line, the rest on four.
    Quad,
    /// Everything on four lines.
    Qpi,
}

struct Mode {
    name: &'static str,
    lines: Lines,
    clock: u32,
}

/// Fastest first; the last one always works.
const MODES: [Mode; 5] = [
    Mode { name: "QPI fast", lines: Lines::Qpi, clock: FAST },
    Mode { name: "Quad fast", lines: Lines::Quad, clock: FAST },
    Mode { name: "QPI", lines: Lines::Qpi, clock: SLOW },
    Mode { name: "Quad", lines: Lines::Quad, clock: SLOW },
    Mode { name: "One line", lines: Lines::One, clock: SLOW },
];
const PLAIN: usize = MODES.len() - 1;

/// The mode of the memory mapping.
static mut NOW: usize = PLAIN;

fn now() -> usize {
    // SAFETY: a plain word, changed only with interrupts masked.
    unsafe { NOW }
}

/// Type bits of a buffer that goes over four lines.
const FOUR: u32 = 2 << 1;

/// `bytes` (1 or 2) as a command, on one line (`lines` 0) or [`FOUR`].
fn command(bytes: &[u8], lines: u32) -> Result<()> {
    begin(bytes[0]);
    let mut types = 1 | lines;
    if let Some(&b) = bytes.get(1) {
        wr(CMD + 4, b as u32);
        types |= (1 | lines) << 8;
    }
    wr(TYPE, types);
    run()
}

fn status(opcode: u8) -> Result<u8> {
    wr(CMD + 28, 0);
    begin(opcode);
    part(7, 1, true, false);
    run()?;
    Ok((rd(CMD + 28) >> 24) as u8)
}

fn id_on_four() -> Result<u32> {
    wr(CMD + 28, 0);
    begin(0x9f);
    wr(TYPE, 1 | FOUR);
    wr(TYPE + 4, (1 | FOUR | 2 << 3 | 1 << 5) << 24);
    run()?;
    Ok(rd(CMD + 28) >> 8)
}

/// QPI with six dummy clocks, enough for 80 MHz.
fn enter_qpi() -> Result<()> {
    command(&[0x38], 0)?;
    command(&[0xc0, 0x20], FOUR)
}

/// Bring the chip back to one line. One that is there already sees two clocks, which are no command.
fn leave_qpi() {
    wr(CLOCK, SLOW);
    let _ = command(&[0xff], FOUR);
}

/// Point the memory mapping at the read of `mode`. The chip has to be in it.
fn map(mode: &Mode) {
    // buffers: command, 3 bytes of address, 3 bytes that are the mode bits (0: no continuous read) and 4 dummy clocks
    let (opcode, types, data) = match mode.lines {
        Lines::One => (0x03, 0x9101, 0),
        Lines::Quad => (0xeb, 0x15_9501, FOUR),
        Lines::Qpi => (0xeb, 0x15_9505, FOUR),
    };
    wr(TBUF_CLR, 1);
    wr(AUX, 0);
    for i in 0..3 {
        wr(TYPE + i * 4, 0);
    }
    wr(CLOCK, mode.clock);
    wr(CMD, opcode);
    wr(CMD + 4, 0);
    wr(CMD + 8, 0);
    wr(TYPE, types);
    wr(CMD_SET, 1 | data);
    wr(INT_CLR, 1);
    cpu::invalidate_caches();
}

/// From any mode to `to`, if the chip can do it. On an error it is in the plain one.
fn switch(to: usize) -> Result<()> {
    set(IEN, 3);
    leave_qpi();
    let ready = match MODES[to].lines {
        Lines::One => Ok(()),
        // without the QE bit the other two lines have another meaning; setting it would be a write for good
        _ if status(0x35)? & 2 == 0 => Err("no quad"),
        Lines::Quad => Ok(()),
        Lines::Qpi => read_id().and_then(|plain| {
            enter_qpi()?;
            // some chips have another middle byte in QPI
            if (id_on_four()? ^ plain) & 0xff_00ff != 0 { Err("no QPI") } else { Ok(()) }
        }),
    };
    let to = if ready.is_ok() { to } else { PLAIN };
    if ready.is_err() {
        leave_qpi();
    }
    map(&MODES[to]);
    // SAFETY: interrupts are masked, see the callers.
    unsafe { NOW = to };
    ready
}

/// `switch`, and the plain mode after any error on the way.
fn try_switch(to: usize) -> bool {
    let ok = switch(to).is_ok();
    if !ok && now() != PLAIN || !ok && rd(CMD_SET) & 1 == 0 {
        leave_qpi();
        map(&MODES[PLAIN]);
        unsafe { NOW = PLAIN };
    }
    ok
}

/// Sum of some of the flash: the start of the vendor's code, which never changes and is never shown from RAM, and a word from every 16 KiB of the chip for the address lines.
fn sum() -> u32 {
    let add = |s: u32, at: usize| s.rotate_left(1) ^ rd(at);
    let s = (0..0x4000).step_by(4).fold(0, add);
    // below the saved records: they change
    (0..REGION).step_by(0x4000).fold(s, add)
}

/// Read the flash in the fastest mode there is from now on. Call from code in RAM.
pub fn fastest() {
    if !in_ram() {
        return;
    }
    crate::irq::masked(|| {
        try_switch(PLAIN);
        let want = sum();
        for to in 0..PLAIN {
            if MODES[to].lines == Lines::Qpi && crate::watchdog::enabled() {
                continue;
            }
            // read twice: the second time finds what only works now and then
            if try_switch(to) && sum() == want && { cpu::invalidate_caches(); sum() == want } {
                return;
            }
        }
        try_switch(PLAIN);
    })
}

/// The phone may be reset from now on without losing power: the ROM has to be able to read the flash.
pub fn before_reset() {
    if MODES[now()].lines == Lines::Qpi {
        // QPI and quad at the same clock are neighbours in the list
        crate::irq::masked(|| try_switch(now() + 1));
    }
}

/// Before commands: the chip listens on one line. The caller keeps the controller's registers.
pub(super) fn pause() {
    if now() != PLAIN {
        leave_qpi();
    }
}

/// After commands, before the caller puts the registers back.
pub(super) fn resume() {
    if MODES[now()].lines == Lines::Qpi {
        let _ = enter_qpi();
    }
}

/// The mapping does not show what it did before: back to what always works.
pub(super) fn give_up() {
    leave_qpi();
    map(&MODES[PLAIN]);
    // SAFETY: interrupts are masked in a session.
    unsafe { NOW = PLAIN };
}

/// Try mode `index` and measure it, then go back to the one in use. `None` past the last.
pub fn measure(index: usize) -> Option<FlashSpeed> {
    let mode = MODES.get(index)?;
    let active = now();
    let mut out = FlashSpeed { name: mode.name, kib_s: 0, state: FlashState::Unsupported, active: index == active };
    if !in_ram() {
        return Some(out);
    }
    crate::irq::masked(|| {
        let want = sum();
        if try_switch(index) {
            // whole cache lines, until it took long enough for the millisecond clock
            const PART: usize = 0x1_0000;
            let (t, mut done, mut took) = (millis(), 0, 0);
            while done < 0x10_0000 && took < 60 {
                (0..PART).step_by(32).for_each(|at| {
                    rd(done + at);
                });
                done += PART;
                took = millis().wrapping_sub(t);
            }
            out.kib_s = (done / 1024 * 1000) as u32 / took.max(1);
            cpu::invalidate_caches();
            out.state = if sum() == want { FlashState::Good } else { FlashState::Wrong };
        }
        try_switch(active);
    });
    Some(out)
}

/// For the console: id, then status registers 1 to 3 from the lowest byte on.
#[cfg(feature = "usb-debug")]
pub fn registers() -> [u32; 2] {
    let mut out = [0; 2];
    let _ = session(|| {
        out[0] = read_id()?;
        out[1] = status(0x05)? as u32 | (status(0x35)? as u32) << 8 | (status(0x15)? as u32) << 16;
        Ok(())
    });
    out
}

/// LAB: stay in QPI although the watchdog runs, to see what the ROM makes of it after the reset.
#[cfg(feature = "lab")]
pub fn stay_in_qpi() -> bool {
    crate::irq::masked(|| {
        let ok = try_switch(0);
        // SAFETY: a plain word, changed only with interrupts masked. `before_reset` goes by it, and shall not know.
        unsafe { NOW = PLAIN };
        ok
    })
}
