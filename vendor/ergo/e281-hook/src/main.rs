//! stockhook: capture hook in the stock firmware of the Ergo E281.
//!
//! The vendor firmware boots normally. `mkapp flash --adi-hook-stub` patches the first instructions of the vendor
//! ADI write routine (ps.bin 0xa532) to jump to `adi_hook` below, which lets every ADI write through unchanged
//! until the trigger of the chosen feature is met. Then it freezes the vendor RTOS for good and enters `__main`.
//! Features: `camhook` (live camera preview, docs/CAMERA.md E-013), `adcfind` (what the battery ADC needs).
#![no_std]
#![no_main]

use core::arch::global_asm;
#[cfg(feature = "adcfind")]
use sc_gfx::{fill_rect, rgb};
#[cfg(feature = "adcfind")]
use sc_hal::Display;
use soc_sc6531e::hw;
use soc_sc6531e::lcd::set_backlight_percent;
#[cfg(feature = "adcfind")]
use soc_sc6531e::lcd::{LcdcDisplay, Lcm};

#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
compile_error!("choose what to capture: --features camhook or adcfind");

/// The tiny 3x5 font: the hook has 18 KB of flash, the system font alone takes 66.
#[cfg(feature = "adcfind")]
#[path = "../../../../os/engine3d/src/font.rs"]
mod font;

/// Text in cells of 8x8, each letter 6 wide and 8 high.
#[cfg(feature = "adcfind")]
fn draw_text<D: Display>(d: &mut D, x: u16, y: u16, s: &[u8], fg: u16, bg: u16) {
    /// Row of the letter for each row of the cell.
    const ROW: [usize; 8] = [0, 0, 1, 2, 2, 3, 4, 4];
    for (i, &c) in s.iter().enumerate() {
        let x = x + i as u16 * 8;
        if x + 8 > d.width() || y + 8 > d.height() {
            return;
        }
        let mut px = [bg; 64];
        if let Some(g) = font::glyph(c) {
            for (row, &r) in px.chunks_exact_mut(8).zip(&ROW) {
                for (k, p) in row[..6].iter_mut().enumerate() {
                    if g[r].as_bytes()[k / 2] == b'1' {
                        *p = fg;
                    }
                }
            }
        }
        d.set_window(x, y, x + 7, y + 7);
        d.write_pixels(&px);
    }
}

#[cfg(feature = "adcfind")]
#[path = "../../e281/src/panel.rs"]
mod panel;
#[cfg(feature = "adcfind")]
mod adcfind;
#[cfg(feature = "adcfind")]
#[path = "../../e281/src/pinmap.rs"]
mod pinmap;

// Patched into vendor ps.bin 0xa532 (Thumb): `ldr r3,[pc,#4]; bx r3; .. ; .word adi_hook|1`.
// Replays the four displaced vendor instructions (push, two movs, bl 0x15dd2) and resumes at 0xa53c.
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
// We arrive with the vendor's MMU and caches on. Turn them off, so that the crt and everything after it see the same
// plain physical memory our firmware starts with.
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
    ldr  r3, =hook_entry        @ freeze: ARM-state entry of this image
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

#[cfg(feature = "adcfind")]
static mut FRAMEBUF: [u16; 240 * 320] = [0; 240 * 320];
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
