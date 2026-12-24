//! Deep sleep, one step at a time (ticket 08). **Never run on hardware yet**: the Tests page of `sleep-test` builds is the only
//! caller. The order and the values follow the vendor firmware (`ps.bin`: entry `0x31f94`, one-time preparation `0x31d96`,
//! gates `0x31cc0`, halt in internal RAM `0x40000000`); what most of the bits mean is not known. Every register written here
//! gets its old value back after waking.
//!
//! The halt itself runs from internal RAM: the memory chip may be unreachable until the clocks are back.
use crate::hw::{adi_read, adi_write, millis, rd, wr};
use core::arch::global_asm;
use sc_hal::DeepSleep;

global_asm!(
    r#"
    .section .text.sc_deep,"ax"
    .arm
    @ void sc_deep_halt(uint32_t deep): position-independent, no stack and no literals
    .global sc_deep_halt
    .type sc_deep_halt, %function
sc_deep_halt:
    mov r1, #0x20000000
    orr r1, r1, #0x500000
    orr r1, r1, #0xd4
    ldr r2, [r1]
    cmp r0, #0
    orrne r2, r2, #0x18
    strne r2, [r1]
    mov r3, #32
1:  subs r3, r3, #1
    bne 1b
2:  mrc p15, 0, APSR_nzcv, c7, c10, 3   @ clean the D-cache, a line at a time
    bne 2b
    mov r0, #0
    mcr p15, 0, r0, c7, c10, 4          @ drain the write buffer
    mcr p15, 0, r0, c7, c0, 4           @ wait for interrupt
    nop
    nop
    nop
    nop
    nop
    nop
    nop
    nop
    nop
    nop
    nop
    nop
    mov r3, #256
3:  subs r3, r3, #1
    bne 3b
    bx lr
    .global sc_deep_halt_end
sc_deep_halt_end:
"#
);
unsafe extern "C" {
    fn sc_deep_halt(deep: u32);
    static sc_deep_halt_end: u8;
}

/// Internal RAM below the Bluetooth controller's code; only the boot ROM uses it, before we run.
const IRAM: usize = 0x4000_0000;

const AHB_ON: usize = 0x2050_1080;
const AHB_OFF: usize = 0x2050_2080;
const AHB_NOW: usize = 0x2050_0080;
const APB_ON: usize = 0x8b00_10a8;
const APB_OFF: usize = 0x8b00_20a8;
const APB_NOW: usize = 0x8b00_00a8;
const AHB_ASLEEP: u32 = 0x9_d217;
const APB_ASLEEP: u32 = 0x8000_cd1c;
const SLEEP_CTL: usize = 0x2050_00d4;
const DEEP_BITS: u32 = 0x18;

/// (register, bits cleared, bits set)
type Change = (usize, u32, u32);

/// Before every sleep, as the vendor does (it switches the clocks off after the second, we after the last).
const GATES: [Change; 5] = [
    (0x8b00_01c4, 0x1f8, 4),
    (0x8b00_0100, 4, 0),
    (0x8b00_0330, 1 << 12, 0),
    (0x8b00_02e4, 3 << 21, 0),
    (0x8b00_0324, !0, 0x40),
];
/// Once at the vendor's boot: digital part.
const DIGITAL: [Change; 14] = [
    (0x8b00_0000, 1 << 15 | 5 << 22 | 0x140, 1 << 20 | 1 << 5),
    (0x8b00_0320, 1 << 23, 0),
    (0x8b00_0318, 0x140 << 21 | 0x140 << 11, 0x140 << 18 | 0x140 << 8),
    (0x8b00_02f8, 0x540, 0x28),
    (0x2050_00d8, 0, !0),
    (0x8b00_02e4, 0, 0xf << 23),
    (0x8b00_0020, 0x6000_0000, 0),
    (0x8b00_0268, 0xffff, 0),
    (0x8b00_026c, 0xff_ffff, 1 << 24),
    (0x8b00_0274, 0xff_ff07, 0),
    (0x8b00_0284, !0, 0),
    (0x8b00_0288, !0, 0),
    (0x8b00_028c, !0, 0),
    (0x8b00_0290, !0, 0),
];
const LAST_ZERO: Change = (0x8b00_0294, !0, 0);
/// Once at the vendor's boot: analog part, then which supplies go off in sleep (`0x9aa6c`: the values its deep mode asks for).
const ANALOG: [Change; 9] = [
    (0x8200_1534, 0xff, 0x32),
    (0x8200_151c, 0, 0x20),
    (0x8200_14ec, 0xfff, 0x3c0 | 10),
    (0x8200_14f0, 0xfff, 0x5c0 | 19),
    (0x8200_14f4, 0xfff, 0x7c0 | 27),
    (0x8200_14e8, 0, 7),
    (0x8200_14dc, 0, 3),
    (0x8200_14e4, 0, 0xef2f),
    (0x8200_14e0, 0x6c03, 0x9128),
];

fn change<const N: usize>(list: &[Change; N], read: fn(usize) -> u32, write: fn(usize, u32)) -> [u32; N] {
    list.map(|(at, off, on)| {
        let old = read(at);
        write(at, old & !off | on);
        old
    })
}

fn put_back<const N: usize>(list: &[Change; N], old: &[u32; N], write: fn(usize, u32)) {
    for (c, v) in list.iter().zip(old).rev() {
        write(c.0, *v);
    }
}

fn ana(at: usize) -> u32 {
    adi_read(at as u32)
}
fn ana_put(at: usize, v: u32) {
    adi_write(at as u32, v)
}

/// Timer 2 counts the 26 MHz bus clock (datasheet 5.10.4.2), so it stands still when that clock does.
struct BusClock;
impl BusClock {
    const LOAD: usize = 0x8100_0040;
    const VALUE: usize = 0x8100_0044;
    const CTL: usize = 0x8100_0048;
    fn start() -> Self {
        wr(Self::CTL, 0);
        wr(Self::LOAD, !0);
        wr(Self::CTL, 1 << 7);
        BusClock
    }
    fn ticks(&self) -> u32 {
        !rd(Self::VALUE)
    }
}
impl Drop for BusClock {
    fn drop(&mut self) {
        wr(Self::CTL, 0);
    }
}

/// Why a sleep was refused.
fn busy() -> Option<u32> {
    let sound = crate::audio::active() || crate::audio::voice::active();
    [
        crate::task::running(),
        sound,
        crate::fm::status().is_some(),
        crate::bt::indicator().is_some(),
        crate::vibra::is_on(),
    ]
    .iter()
    .position(|b| *b)
    .map(|i| i as u32 + 1)
}

/// Sleep for `ms` or until a key. Stage 1: halt from internal RAM. 2: with the gates and clocks off. 3: with the digital
/// preparation and the deep bits. 4: with the analog preparation. Err: 1 network, 2 sound, 3 radio, 4 Bluetooth, 5 vibration,
/// 7 no timer to wake us, 8 the code did not arrive in internal RAM; the caller adds 9 for the USB disk and the camera.
pub fn sleep(stage: u8, ms: u32) -> Result<DeepSleep, u32> {
    if let Some(why) = busy() {
        return Err(why);
    }
    let line = crate::sleep::timer_line().ok_or(7u32)?;
    // the calendar clock runs on its own crystal: it tells whether the 1 ms counter slept too
    let calendar = crate::power::rtc_seconds();
    crate::watchdog::feed();
    let r = crate::irq::masked(|| {
        // SAFETY: both symbols bound the routine above; the target is free memory (see `IRAM`), mapped uncached and executable.
        let halt: extern "C" fn(u32) = unsafe {
            let from = sc_deep_halt as *const () as *const u32;
            let words = (&raw const sc_deep_halt_end as usize - from as usize) / 4;
            for i in 0..words {
                (IRAM as *mut u32).add(i).write_volatile(from.add(i).read());
            }
            if (0..words).any(|i| (IRAM as *const u32).add(i).read_volatile() != from.add(i).read()) {
                return Err(8);
            }
            crate::cpu::sync_code(IRAM as *const u8, words * 4);
            core::mem::transmute(IRAM)
        };
        let clock = BusClock::start();
        let (t, bus) = (millis(), clock.ticks());
        let mut asleep = [0; 4];
        let woke = crate::sleep::until_wake(line, ms, || {
            let digital = (stage >= 3).then(|| (change(&DIGITAL, rd, wr), change(&[LAST_ZERO], rd, wr)));
            let analog = (stage >= 4).then(|| change(&ANALOG, ana, ana_put));
            asleep = [ana(0x8200_14e0), rd(0x2050_00d0), rd(SLEEP_CTL), rd(0x8b00_0100)];
            if stage >= 2 {
                let (apb, ahb) = (rd(APB_NOW), rd(AHB_NOW));
                let old = change(&GATES, rd, wr);
                wr(APB_OFF, APB_ASLEEP);
                wr(AHB_OFF, AHB_ASLEEP);
                let ctl = rd(SLEEP_CTL);
                halt((stage >= 3) as u32);
                put_back(&GATES, &old, wr);
                wr(SLEEP_CTL, ctl & !DEEP_BITS);
                wr(APB_ON, apb);
                wr(AHB_ON, ahb);
            } else {
                halt(0);
            }
            if let Some(old) = analog {
                put_back(&ANALOG, &old, ana_put);
            }
            if let Some((old, last)) = digital {
                put_back(&[LAST_ZERO], &last, wr);
                put_back(&DIGITAL, &old, wr);
            }
        });
        let woke = woke.ok_or(7u32)?;
        let ticks = clock.ticks().wrapping_sub(bus);
        Ok(DeepSleep { ms: millis().wrapping_sub(t), seconds: None, timer: woke & 1 << line != 0, key: woke & 1 << crate::irq::KEYPAD != 0, bus_ms: ticks / 26_000, asleep })
    });
    crate::watchdog::feed();
    // the USB clock was off: the computer has to find the console again
    #[cfg(feature = "usb-debug")]
    if stage >= 2 && r.is_ok() {
        crate::usb::restart();
    }
    let after = crate::power::rtc_seconds();
    r.map(|s| DeepSleep { seconds: calendar.zip(after).map(|(a, b)| b.wrapping_sub(a)), ..s })
}
