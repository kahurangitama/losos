//! audiohook: EXPERIMENTAL in-RTOS capture hook for the Ergo E281 (never run on hardware yet).
//!
//! The vendor firmware boots normally. `mkapp flash --adi-hook` patches the first instructions of the vendor
//! ADI write routine (ps.bin 0xa532) to jump to `adi_hook` below, which lets every ADI write through unchanged
//! EXCEPT the vendor's "start playback" step (a write to Aud_ana B+0x54 = 0x820013d4 with bit 9 set). On that
//! write it jumps to `_start` (the crt in soc-sc6531e): interrupts masked, own stack, bss/data initialised;
//! the vendor RTOS is frozen for good. `__main` then disables the analog-die watchdog, snapshots the audio and
//! global registers (the state the vendor sets up for playback), and shows the non-zero ones on the LCD.
//! Compare with `audiolab` page "dump" (our state) to see what the vendor enables that we do not.
//! Keys: UP / DOWN scroll.
#![no_std]
#![no_main]

use core::arch::global_asm;
use sc_abi::key::*;
use sc_gfx::{draw_text, fill_rect, rgb};
use sc_hal::{Display, Keypad};
use soc_sc6531e::hw;
use soc_sc6531e::lcd::{set_backlight_percent, LcdcDisplay, Lcm};
use soc_sc6531e::periph::SprdKeypad;

#[path = "../../e281/src/panel.rs"]
mod panel;
#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
#[path = "../../e281/src/dump.rs"]
mod dump;
#[cfg(feature = "adcfind")]
mod adcfind;
#[path = "../../e281/src/pinmap.rs"]
mod pinmap;

// Patched into vendor ps.bin 0xa532 (Thumb): `ldr r3,[pc,#4]; bx r3; .. ; .word adi_hook|1`.
// Replays the four displaced vendor instructions (push, two movs, bl 0x15dd2) and resumes at 0xa53c.
#[cfg(not(any(feature = "selftest", feature = "wide", feature = "open", feature = "takeover", feature = "takeover-emu", feature = "adcfind", feature = "camhook")))]
macro_rules! const_trigger {
    () => {
        "ldr  r3, =0x820013d4        @ Aud_ana B+0x54 (analog clock block)
    cmp  r0, r3
    bne  1f
    movs r3, #2
    lsls r3, r3, #8             @ 0x200: the vendor sets this bit when it starts playback
    tst  r1, r3
    beq  1f"
    };
}
// open: freeze on a NON-ZERO write to Aud_dig 0x12b8 (end of the vendor codec open; close writes 0 there).
#[cfg(feature = "open")]
macro_rules! const_trigger {
    () => {
        "ldr  r3, =0x820012b8
    cmp  r0, r3
    bne  1f
    cmp  r1, #0
    beq  1f"
    };
}
// takeover: freeze when the vendor is about to clear the speaker amp enable (bit 0) in Aud_ana B+0x20 (0x820013a0) while it is currently set,
// i.e. at the end of a playback, with the whole analog path still on. The write itself is not performed.
#[cfg(feature = "takeover")]
macro_rules! const_trigger {
    () => {
        "ldr  r3, =0x820013a0
    cmp  r0, r3
    bne  1f
    movs r3, #1
    tst  r1, r3
    bne  1f
    ldr  r4, =0x82000008        @ ADI read command, data at +4 (bit 31 = busy)
    ldr  r5, =0x3a0
    str  r5, [r4]
2:  ldr  r5, [r4, #4]
    cmp  r5, #0
    blt  2b
    tst  r5, r3
    beq  1f"
    };
}
// takeover-emu: freeze when the vendor is about to clear bit 12 (the emulator plays through headphones) in Aud_ana B+0x20 (0x820013a0) while it is currently set,
// i.e. at the end of a playback, with the whole analog path still on. The write itself is not performed.
#[cfg(feature = "takeover-emu")]
macro_rules! const_trigger {
    () => {
        "ldr  r3, =0x820013a0
    cmp  r0, r3
    bne  1f
    movs r3, #1
    lsls r3, r3, #12
    tst  r1, r3
    bne  1f
    ldr  r4, =0x82000008        @ ADI read command, data at +4 (bit 31 = busy)
    ldr  r5, =0x3a0
    str  r5, [r4]
2:  ldr  r5, [r4, #4]
    cmp  r5, #0
    blt  2b
    tst  r5, r3
    beq  1f"
    };
}
// adcfind: freeze right after the vendor's first finished battery conversion (it then ORs 0xfff into the ADC's
// interrupt-clear register; before a conversion it only ORs 1).
#[cfg(feature = "adcfind")]
macro_rules! const_trigger {
    () => {
        "ldr  r3, =0x82001354
    cmp  r0, r3
    bne  1f
    ldr  r3, =0xfff
    movs r4, r1
    ands r4, r3
    cmp  r4, r3
    bne  1f"
    };
}
// camhook: freeze at the vendor's watchdog kick (unlock 0xe551 to WDG_LOCK 0x82001060, every ~3 s) once the camera
// preview runs: DCAM AHB clock on (0x20500080 bit 1) and DCAM started (0x20200000 bit 5). The DCAM is only read with
// its clock on, so the check cannot hang.
#[cfg(all(feature = "camhook", not(feature = "camhook-emu")))]
macro_rules! const_trigger {
    () => {
        "ldr  r3, =0x82001060
    cmp  r0, r3
    bne  1f
    ldr  r3, =0xe551
    cmp  r1, r3
    bne  1f
    ldr  r4, =0x20500080
    ldr  r5, [r4]
    movs r3, #2
    tst  r5, r3
    beq  1f
    ldr  r4, =0x20200000
    ldr  r5, [r4]
    movs r3, #0x20
    tst  r5, r3
    beq  1f"
    };
}
#[cfg(feature = "camhook-emu")]
macro_rules! const_trigger {
    () => {
        "ldr  r3, =0x82001060
    cmp  r0, r3
    bne  1f
    ldr  r3, =0xe551
    cmp  r1, r3
    bne  1f
    ldr  r4, =0x20200000
    ldr  r5, [r4]
    movs r3, #0x20
    tst  r5, r3
    beq  1f"
    };
}
// wide: freeze on the first ADI write anywhere in Aud_dig (0x1280) .. Aud_ana (0x13ff), whatever the value.
#[cfg(feature = "wide")]
macro_rules! const_trigger {
    () => {
        "ldr  r3, =0x82001280
    cmp  r0, r3
    blo  1f
    ldr  r3, =0x82001400
    cmp  r0, r3
    bhs  1f"
    };
}
// selftest: freeze on the very first ADI write, proving the detour, the flash gap and the LCD takeover work.
#[cfg(feature = "selftest")]
macro_rules! const_trigger {
    () => {
        ""
    };
}

#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
macro_rules! freeze_target {
    () => {
        "_start"
    };
}
#[cfg(any(feature = "adcfind", feature = "camhook"))]
macro_rules! freeze_target {
    () => {
        "hook_entry"
    };
}

// We arrive with the vendor's MMU and caches on. Turn them off, so that the crt and everything after it see the same
// plain physical memory our firmware starts with.
#[cfg(any(feature = "adcfind", feature = "camhook"))]
global_asm!(
    r#"
    .section .text.hook_entry,"ax"
    .arm
    .global hook_entry
    .type hook_entry, %function
hook_entry:
    msr  cpsr_c, #0xD3
1:  mrc  p15, 0, APSR_nzcv, c7, c14, 3   @ clean and invalidate D-cache
    bne  1b
    mov  r0, #0
    mcr  p15, 0, r0, c7, c10, 4
    mrc  p15, 0, r0, c1, c0, 0
    bic  r0, r0, #5
    bic  r0, r0, #0x3000
    mcr  p15, 0, r0, c1, c0, 0
    mov  r0, #0
    mcr  p15, 0, r0, c8, c7, 0
    mcr  p15, 0, r0, c7, c5, 0
    mcr  p15, 0, r0, c7, c6, 0
    nop
    nop
    ldr  r0, =_start
    bx   r0
    .ltorg
"#
);

global_asm!(concat!(
    r#"
    .section .text.adi_hook,"ax"
    .thumb
    .thumb_func
    .global adi_hook
adi_hook:
    push {{r3, r4, r5, r6, r7, lr}}
    movs r6, r0
    movs r7, r1
"#,
    const_trigger!(),
    r#"
    ldr  r4, =0x043e0000        @ scratch above our bss, below our stack: r0 addr, r1 value, caller lr
    str  r0, [r4]
    str  r1, [r4, #4]
    ldr  r5, [sp, #20]
    str  r5, [r4, #8]
    ldr  r3, ="#,
    freeze_target!(),
    r#"            @ freeze: ARM-state entry of this image
    bx   r3
1:  ldr  r3, =0x00015dd3        @ displaced `bl 0x15dd2`
    blx  r3
    ldr  r3, =0x0000a53d        @ resume vendor code at 0xa53c (Thumb)
    bx   r3
    .ltorg
"#
));

extern "C" {
    fn adi_hook();
}
/// Keeps `adi_hook` out of the linker's garbage collection (link.x only KEEPs `.vectors`).
#[used]
#[link_section = ".vectors"]
static KEEP_HOOK: unsafe extern "C" fn() = adi_hook;

static mut FRAMEBUF: [u16; 240 * 320] = [0; 240 * 320];
#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
static mut DUMP: dump::Dump = dump::Dump::new();

#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
static KEYMAP: [u16; 32] = {
    let mut m = [0u16; 32];
    m[7] = UP;
    m[15] = DOWN;
    m
};

/// Takeover builds: play a square wave through the VBC into whatever the vendor left configured. Only undoes what the
/// vendor's own stop sequence has already done by now: VBC off, AUD soft-muted.
#[cfg(any(feature = "takeover", feature = "takeover-emu"))]
fn beep() {
    const VBC: usize = 0x8200_3000;
    hw::set(0x8b00_01c4, 0x160);
    hw::wr(0x8a00_200c, hw::rd(0x8a00_200c) & !(1 << 14));
    hw::wr(0x8a00_2000, hw::rd(0x8a00_2000) | 5);
    hw::wr(VBC + 0x18, 0);
    hw::wr(VBC + 0x44, 0x1818); // digital gain bypassed
    hw::wr(VBC + 0x48, 0x017f); // IIR bypassed, 24-bit output
    hw::wr(VBC + 0x18, 1 << 10);
    hw::wr(VBC + 0x10, 159 << 8);
    for buf in [1u32, 0] {
        hw::wr(VBC + 0x18, 1 << 10 | buf << 9);
        for n in 0..160 {
            let s = if n & 31 < 16 { 6000i16 } else { -6000 } as u16 as u32;
            hw::wr(VBC, s);
            hw::wr(VBC + 4, s);
        }
    }
    hw::wr(VBC + 0x18, 0);
    hw::wr(VBC + 0x10, 159 << 8 | 159);
    hw::wr(VBC + 0x18, 1 << 15);
}
#[cfg(not(any(feature = "takeover", feature = "takeover-emu")))]
fn beep() {}

/// Stop the analog-die watchdog (datasheet 5.13: unlock 0xe551 at WDG_LOCK, then clear WDG_CTRL).
fn stop_watchdog() {
    hw::adi_write(0x8200_1060, 0xe551);
    hw::adi_write(0x8200_1048, 0);
}

#[cfg(feature = "adcfind")]
#[no_mangle]
pub extern "C" fn __main() -> ! {
    use soc_sc6531e::board::{log, Snapshot};
    stop_watchdog();
    let blink = |times: u32, ms: u32| {
        for _ in 0..times {
            set_backlight_percent(0);
            hw::delay_ms(ms);
            set_backlight_percent(100);
            hw::delay_ms(ms);
        }
    };
    // Before anything that could go wrong: three blinks say "the hook has taken over".
    blink(3, 400);
    // The same memory setup our firmware uses. Flash can only be written while running from RAM.
    let in_ram = unsafe {
        soc_sc6531e::cpu::enable_caches();
        soc_sc6531e::cpu::set_ram_exec(true, 0x0030_0000, 0x000a_8000, 0x0430_0000)
    };
    soc_sc6531e::board::leave_qpi();
    log(1, in_ram as u32, 0, 0);
    let stock = Snapshot::read();
    log(2, 0, 0, 0);
    let report = adcfind::search(&stock);
    log(0xf, 0, 0, 0);
    // fast blinks: the search is over and the log is complete
    blink(12, 120);
    // The display is a bonus from here on; the answer is already in flash.
    hw::apply_pinmap(&pinmap::PINMAP);
    log(0x30, 0, 0, 0);
    let mut lcm = Lcm::new(0);
    let id = panel::read_id(&mut lcm);
    log(0x31, id, 0, 0);
    let kind = panel::identify(id).unwrap_or(panel::Panel::Gc9307);
    panel::init(&mut lcm, kind);
    log(0x32, 0, 0, 0);
    let fb: &'static mut [u16] = unsafe { &mut *core::ptr::addr_of_mut!(FRAMEBUF) };
    let mut lcd = LcdcDisplay::new(&lcm, fb, 240, 320);
    set_backlight_percent(100);
    fill_rect(&mut lcd, 0, 0, 240, 320, rgb(0, 0, 0));
    report.draw(&mut lcd);
    lcd.flush();
    lcd.wait_idle();
    log(0x33, 0, 0, 0);
    loop {}
}

#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
#[no_mangle]
pub extern "C" fn __main() -> ! {
    stop_watchdog();
    let hit = unsafe { [hw::rd(0x043e_0000), hw::rd(0x043e_0004), hw::rd(0x043e_0008)] };
    // Snapshot first, before touching the LCD (which enables more clocks).
    let dump = unsafe { &mut *core::ptr::addr_of_mut!(DUMP) };
    // The AHB window is left out of takeover builds: nothing there is needed and an unclocked read would hang.
    dump.collect(!cfg!(any(feature = "takeover", feature = "takeover-emu")));
    // Before the LCD, so the answer is audible even if taking over the display fails.
    beep();

    // selftest freezes at the very first ADI write, before the vendor has touched pins or the panel:
    // bring them up like `audiolab` does. The real hook runs long after the vendor did this.
    hw::apply_pinmap(&pinmap::PINMAP);
    let mut lcm = Lcm::new(0);
    let kind = panel::identify(panel::read_id(&mut lcm)).unwrap_or(panel::Panel::Gc9307);
    panel::init(&mut lcm, kind);
    let fb: &'static mut [u16] = unsafe { &mut *core::ptr::addr_of_mut!(FRAMEBUF) };
    let mut lcd = LcdcDisplay::new(&lcm, fb, 240, 320);
    set_backlight_percent(100);
    let mut keys = SprdKeypad::new(&KEYMAP, 0x1f, 0x4f, END);

    let (bg, hi, dim) = (rgb(0, 0, 0), rgb(255, 200, 0), rgb(120, 120, 120));
    let mut scroll = 0usize;
    loop {
        fill_rect(&mut lcd, 0, 0, 240, 14, bg);
        draw_text(&mut lcd, 0, 0, if cfg!(any(feature = "takeover", feature = "takeover-emu")) { &b"OUR BEEP, STOCK SETUP"[..] } else { &b"audiohook: vendor playback"[..] }, hi, bg);
        let mut h = [b' '; 30];
        h[..2].copy_from_slice(b"a=");
        dump::hex(hit[0], 8, &mut h[2..]);
        h[11..13].copy_from_slice(b"v=");
        dump::hex(hit[1], 8, &mut h[13..]);
        draw_text(&mut lcd, 0, 300, &h[..21], hi, bg);
        let mut l = [b' '; 30];
        l[..3].copy_from_slice(b"lr=");
        dump::hex(hit[2], 8, &mut l[3..]);
        draw_text(&mut lcd, 0, 290, &l[..11], hi, bg);
        let total = dump.render(&mut lcd, 14, 26, scroll);
        let mut b = [b' '; 30];
        b[..5].copy_from_slice(b"regs ");
        dump::hex(dump.n as u32, 3, &mut b[5..]);
        b[9..13].copy_from_slice(b"line");
        dump::hex(scroll as u32, 3, &mut b[14..]);
        b[17] = b'/';
        dump::hex(total as u32, 3, &mut b[18..]);
        draw_text(&mut lcd, 0, 310, if dump.overflow { b"OVERFLOW U/D scroll" } else { b"U/D scroll" }, dim, bg);
        lcd.flush();
        loop {
            beep();
            hw::delay_ms(30);
            match keys.poll() {
                Some(e) if e.pressed && e.key == DOWN && scroll + 26 < total => {
                    scroll += 14;
                    break;
                }
                Some(e) if e.pressed && e.key == UP => {
                    scroll = scroll.saturating_sub(14);
                    break;
                }
                _ => {}
            }
        }
    }
}

#[cfg(feature = "camhook")]
static mut REC: [u32; soc_sc6531e::camrec::WORDS] = [0; soc_sc6531e::camrec::WORDS];

/// camhook: the vendor runs a live preview and is frozen. Record the state with the same layout as our Camera frame,
/// look for signs of a running sensor for 0.8 s, write the record to its flash sector, then blink: fast = written,
/// slow = the flash write failed. MMU and caches are off here (hook_entry), so every read is physical and uncached.
#[cfg(feature = "camhook")]
#[no_mangle]
pub extern "C" fn __main() -> ! {
    use soc_sc6531e::camrec::*;
    stop_watchdog();
    let rec = unsafe { &mut *core::ptr::addr_of_mut!(REC) };
    collect_regs(&mut rec[HEADER..HEADER + REG_WORDS]);
    let y = hw::rd(0x2020_0040);
    let sum0 = checksum(y);
    let (mut status, mut raw) = (0u32, 0u32);
    let t = hw::millis();
    while hw::millis().wrapping_sub(t) < 500 {
        status |= hw::rd(0x2020_0020);
        raw |= hw::rd(0x8000_1004);
    }
    let sum1 = checksum(y);
    let s0 = soc_sc6531e::camera::sensor_regs();
    hw::delay_ms(300);
    let s1 = soc_sc6531e::camera::sensor_regs();
    let live = s0.iter().zip(&s1).filter(|(a, b)| a != b).count() as u32;
    rec[..HEADER].copy_from_slice(&[MAGIC, 2, status, raw, sum0, sum1, live, y]);
    pack_sensor(&s0, &mut rec[HEADER + REG_WORDS..]);
    let ok = unsafe {
        soc_sc6531e::cpu::enable_caches();
        soc_sc6531e::cpu::set_ram_exec(true, 0x0030_0000, 0x000a_8000, 0x0430_0000)
    } && {
        soc_sc6531e::nor::leave_qpi();
        let bytes = unsafe { core::slice::from_raw_parts(rec.as_ptr().cast::<u8>(), BYTES) };
        soc_sc6531e::nor::camhook_program(bytes)
    };
    let ms = if ok { 120 } else { 700 };
    loop {
        set_backlight_percent(0);
        hw::delay_ms(ms);
        set_backlight_percent(100);
        hw::delay_ms(ms);
    }
}
