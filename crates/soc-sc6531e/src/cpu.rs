//! ARM926EJ-S CP15 operations (architecture-defined, not SoC specific).
//!
//! Implemented as ARM-state assembly because Thumb-1 has no coprocessor instructions, and the
//! rest of the firmware is built as Thumb (`thumbv5te`) for code size.
use core::arch::global_asm;

global_asm!(
    r#"
    .section .text.sc_cpu,"ax"
    .arm
    .global sc_wfi
    .type sc_wfi, %function
sc_wfi:
    mov r0, #0
    mcr p15, 0, r0, c7, c0, 4      @ wait for interrupt
    bx lr

    @ void sc_sync_code(const void *start, size_t len)
    .global sc_sync_code
    .type sc_sync_code, %function
sc_sync_code:
    add r1, r0, r1                 @ end
    bic r0, r0, #31                @ 32-byte D-cache lines
1:  cmp r0, r1
    bcs 2f
    mcr p15, 0, r0, c7, c10, 1     @ clean D line by MVA
    add r0, r0, #32
    b 1b
2:  mov r2, #0
    mcr p15, 0, r2, c7, c10, 4     @ drain write buffer
    mcr p15, 0, r2, c7, c5, 0      @ invalidate I-cache
    bx lr
"#
);

extern "C" {
    fn sc_wfi();
    fn sc_sync_code(start: *const u8, len: usize);
}

/// Make `[start, start+len)` executable after being written as data.
pub fn sync_code(start: *const u8, len: usize) {
    unsafe { sc_sync_code(start, len) }
}

/// Halt the core until an interrupt.
pub fn wait_for_interrupt() {
    unsafe { sc_wfi() }
}
