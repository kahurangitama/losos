//! SC6531E (ARM926EJ-S, ARMv5TE) platform support.
//!
//! Verified-by-architecture (generic ARM926): boot sequence, CP15 cache maintenance, WFI.
//! NOT yet implemented (needs the SC6531E register map, see docs/BRINGUP.md): `periph::*`.
#![no_std]

pub mod audio;
pub mod bt;
pub mod board;
mod boot;
#[cfg(all(feature = "start-check", target_os = "none"))]
pub use boot::entry::start;
pub mod bf30a2;
pub mod camera;
pub mod camrec;
pub mod cpu;
pub mod fm;
pub mod hw;
pub mod irq;
pub mod jpeg;
pub mod lcd;
pub mod deep;
pub mod lzma;
#[cfg(target_os = "none")]
pub mod mem;
#[cfg(not(feature = "camhook"))]
mod nor;
#[cfg(feature = "https")]
mod net;
#[cfg(feature = "camhook")]
pub mod nor;
pub mod periph;
pub mod power;
pub mod dsp;
pub mod sim;
pub mod sleep;
pub mod task;
pub mod watchdog;
pub mod usb;
pub mod vibra;

/// Read the flash as fast as the chip allows, see `nor::speed`.
#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
pub use nor::speed::fastest as fast_flash;

use core::arch::global_asm;

global_asm!(
    r#"
    .section .vectors,"ax"
    .arm
    .global _start
_start:
    b reset
    b .          @ undefined instruction
    b .          @ svc
    b .          @ prefetch abort
    b .          @ data abort
    b .          @ reserved
    b .          @ irq   (never used: the stock image is at 0, see irq.rs)
    b .          @ fiq
reset:                         @ stays at 0x20: the RAM loader knows an image by its first word
    b 3f
    .ascii "BOOT"              @ 0x24, for `mkapp flash`: where the boot ROM goes, see boot.rs; 0: the vendor's start comes first
    .word _boot
    .word _stays               @ 0x2c, for `cpu::launch`: the end of what is still used in the flash after the start
3:  msr cpsr_c, #0xD3          @ SVC mode, IRQ+FIQ masked
    ldr sp, =_stack_top
    ldr r0, =_sbss
    ldr r1, =_ebss
    mov r2, #0
1:  cmp r0, r1
    strcc r2, [r0], #4
    bcc 1b
    ldr r0, =_sdata
    ldr r1, =_edata
    ldr r2, =_sidata
2:  cmp r0, r1
    ldrcc r3, [r2], #4
    strcc r3, [r0], #4
    bcc 2b
    ldr r0, =_enter            @ __main, or what sets up its memory first (map.x)
    bx r0
    .pool
"#
);

/// RAM region apps are loaded into: what the linker script leaves over, less what stands for the flash in a trial.
///
/// # Safety
/// Call once; a resident image has used it before that for its receive window.
pub unsafe fn arena() -> &'static mut [u32] {
    extern "C" {
        static mut _arena_start: u32;
        static _arena_end: u32;
    }
    let start = core::ptr::addr_of_mut!(_arena_start);
    let end = cpu::trial_from().unwrap_or(core::ptr::addr_of!(_arena_end) as usize);
    let len = (end - start as usize) / 4;
    core::slice::from_raw_parts_mut(start, len)
}

#[cfg(all(not(test), target_os = "none"))]
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    let at = info.location().map_or(("?", 0), |l| (l.file(), l.line()));
    irq::stop(&irq::Crash { regs: [0; 17], kind: 0, fault: [0; 3], panic: Some(at) })
}
