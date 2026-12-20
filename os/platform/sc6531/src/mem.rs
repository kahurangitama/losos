//! `memcpy`, `memset` and `memcmp` for the ARM926 (replacing the weak byte/word loops of `compiler_builtins`).
//!
//! Written in ARM-state assembly (the rest of the firmware is Thumb): 32-byte blocks go through `ldm`/`stm`, which move eight
//! words in one burst, where the portable code needs a load, a store and loop bookkeeping per word. `memcmp` compares words.
//! Copies whose source and destination are not 4-byte aligned relative to each other fall back to halfwords or bytes.
//! The LVGL renderer, the FAT driver and every `copy_from_slice` in the firmware end up here.
//! `memmove` stays with `compiler_builtins` (it handles overlap).
//!
//! Also the 32-bit divisions: Thumb-1 has no `clz`, so the portable routine normalises with a loop; the ARM-state one here uses `clz`.
use core::arch::global_asm;

global_asm!(
    r#"
    .section .text.sc_mem,"ax"
    .arm

    @ void *memcpy(void *dst, const void *src, size_t n)
    .global memcpy
    .type memcpy, %function
memcpy:
    cmp r2, #8
    blo .Lmc_small
    push {{r4-r10}}
    mov r3, r0
    eor r4, r0, r1
    tst r4, #3
    bne .Lmc_mis
    ands r4, r3, #3                @ head: bring dst (and so src) to a word boundary
    beq .Lmc_blocks
    rsb r4, r4, #4
    sub r2, r2, r4
1:  ldrb r5, [r1], #1
    strb r5, [r3], #1
    subs r4, r4, #1
    bne 1b
.Lmc_blocks:
    subs r2, r2, #32
    blo .Lmc_words
2:  ldmia r1!, {{r4-r10, r12}}
    stmia r3!, {{r4-r10, r12}}
    subs r2, r2, #32
    bhs 2b
.Lmc_words:
    adds r2, r2, #32
    subs r2, r2, #4
    blo .Lmc_tail
3:  ldr r4, [r1], #4
    str r4, [r3], #4
    subs r2, r2, #4
    bhs 3b
.Lmc_tail:
    adds r2, r2, #4
    beq .Lmc_done
4:  ldrb r4, [r1], #1
    strb r4, [r3], #1
    subs r2, r2, #1
    bne 4b
.Lmc_done:
    pop {{r4-r10}}
    bx lr
.Lmc_mis:                          @ r4 = dst ^ src
    tst r4, #1
    bne 4b                         @ different parity: bytes (r2 > 0)
    tst r3, #1
    bne 4b
5:  subs r2, r2, #2                @ both halfword aligned
    blo 6f
    ldrh r4, [r1], #2
    strh r4, [r3], #2
    b 5b
6:  adds r2, r2, #2
    beq .Lmc_done
    b 4b
.Lmc_small:
    mov r3, r0
    cmp r2, #0
    bxeq lr
7:  ldrb r12, [r1], #1
    strb r12, [r3], #1
    subs r2, r2, #1
    bne 7b
    bx lr

    @ void *memset(void *dst, int c, size_t n)
    .global memset
    .type memset, %function
memset:
    cmp r2, #8
    blo .Lms_small
    push {{r4-r10}}
    and r1, r1, #0xff
    orr r1, r1, r1, lsl #8
    orr r1, r1, r1, lsl #16
    mov r3, r0
    ands r4, r3, #3
    beq .Lms_blocks
    rsb r4, r4, #4
    sub r2, r2, r4
1:  strb r1, [r3], #1
    subs r4, r4, #1
    bne 1b
.Lms_blocks:
    mov r4, r1
    mov r5, r1
    mov r6, r1
    mov r7, r1
    mov r8, r1
    mov r9, r1
    mov r10, r1
    mov r12, r1
    subs r2, r2, #32
    blo .Lms_words
2:  stmia r3!, {{r4-r10, r12}}
    subs r2, r2, #32
    bhs 2b
.Lms_words:
    adds r2, r2, #32
    subs r2, r2, #4
    blo .Lms_tail
3:  str r1, [r3], #4
    subs r2, r2, #4
    bhs 3b
.Lms_tail:
    adds r2, r2, #4
    beq .Lms_done
4:  strb r1, [r3], #1
    subs r2, r2, #1
    bne 4b
.Lms_done:
    pop {{r4-r10}}
    bx lr
.Lms_small:
    mov r3, r0
    cmp r2, #0
    bxeq lr
5:  strb r1, [r3], #1
    subs r2, r2, #1
    bne 5b
    bx lr

    @ int memcmp(const void *a, const void *b, size_t n)
    .global memcmp
    .type memcmp, %function
memcmp:
    cmp r2, #0
    moveq r0, #0
    bxeq lr
    orr r3, r0, r1
    tst r3, #3
    bne .Lmcmp_b
.Lmcmp_w:
    subs r2, r2, #4
    blo .Lmcmp_rest
    ldr r3, [r0], #4
    ldr r12, [r1], #4
    cmp r3, r12
    beq .Lmcmp_w
    sub r0, r0, #4                 @ the words differ: find the byte
    sub r1, r1, #4
    mov r2, #4
    b .Lmcmp_b
.Lmcmp_rest:
    adds r2, r2, #4
    moveq r0, #0
    bxeq lr
.Lmcmp_b:
    ldrb r3, [r0], #1
    ldrb r12, [r1], #1
    subs r3, r3, r12
    movne r0, r3
    bxne lr
    subs r2, r2, #1
    bne .Lmcmp_b
    mov r0, #0
    bx lr

    @ The ARM EABI entry points rustc and LLVM use for aligned copies and clears. `compiler_builtins` defines them as calls into
    @ its own copy of memcpy, so overriding `memcpy` alone does not reach them.
    .global __aeabi_memcpy
    .global __aeabi_memcpy4
    .global __aeabi_memcpy8
    .type __aeabi_memcpy, %function
    .type __aeabi_memcpy4, %function
    .type __aeabi_memcpy8, %function
__aeabi_memcpy:
__aeabi_memcpy4:
__aeabi_memcpy8:
    b memcpy

    @ void __aeabi_memset(void *dst, size_t n, int c): note the swapped arguments
    .global __aeabi_memset
    .global __aeabi_memset4
    .global __aeabi_memset8
    .type __aeabi_memset, %function
    .type __aeabi_memset4, %function
    .type __aeabi_memset8, %function
__aeabi_memset:
__aeabi_memset4:
__aeabi_memset8:
    mov r3, r1
    mov r1, r2
    mov r2, r3
    b memset

    @ void __aeabi_memclr(void *dst, size_t n)
    .global __aeabi_memclr
    .global __aeabi_memclr4
    .global __aeabi_memclr8
    .type __aeabi_memclr, %function
    .type __aeabi_memclr4, %function
    .type __aeabi_memclr8, %function
__aeabi_memclr:
__aeabi_memclr4:
__aeabi_memclr8:
    mov r2, r1
    mov r1, #0
    b memset

    @ unsigned r0 / r1 -> quotient r0, remainder r1 (division by zero: quotient 0, remainder = the dividend)
    .global __aeabi_uidivmod
    .global __aeabi_uidiv
    .type __aeabi_uidivmod, %function
    .type __aeabi_uidiv, %function   @ every entry needs its own type: the linker only turns a Thumb `bl` into `blx` for functions
__aeabi_uidiv:
__aeabi_uidivmod:
    cmp r1, #0
    moveq r1, r0
    moveq r0, #0
    bxeq lr
    cmp r0, r1
    movlo r1, r0
    movlo r0, #0
    bxlo lr
    clz r2, r1
    clz r3, r0
    sub r2, r2, r3                 @ how far the divisor must move up to meet the dividend
    mov r1, r1, lsl r2
    mov r3, #1
    mov r3, r3, lsl r2             @ the quotient bit that goes with it
    mov r2, #0
1:  cmp r0, r1
    subhs r0, r0, r1
    orrhs r2, r2, r3
    movs r3, r3, lsr #1
    mov r1, r1, lsr #1
    bne 1b
    mov r1, r0
    mov r0, r2
    bx lr

    @ signed: quotient truncates toward zero, remainder takes the sign of the dividend
    .global __aeabi_idivmod
    .global __aeabi_idiv
    .type __aeabi_idivmod, %function
    .type __aeabi_idiv, %function
__aeabi_idiv:
__aeabi_idivmod:
    push {{r4, r5, lr}}
    eor r5, r0, r1
    mov r4, r0
    cmp r0, #0
    rsblt r0, r0, #0
    cmp r1, #0
    rsblt r1, r1, #0
    bl __aeabi_uidivmod
    cmp r5, #0
    rsblt r0, r0, #0
    cmp r4, #0
    rsblt r1, r1, #0
    pop {{r4, r5, lr}}
    bx lr
"#
);

/// Compares the three routines with plain byte loops for every alignment and a range of lengths. Run once at start when
/// measuring; false = a mistake in the assembly.
#[allow(suspicious_runtime_symbol_definitions)]
pub fn self_test() -> bool {
    use core::ptr::{read_volatile, write_volatile};
    extern "C" {
        fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8;
        fn memset(d: *mut u8, c: i32, n: usize) -> *mut u8;
        fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32;
    }
    #[repr(align(4))]
    struct Buf([u8; 192]);
    let mut src = Buf([0; 192]);
    let mut dst = Buf([0; 192]);
    let mut want = Buf([0; 192]);
    for (i, b) in src.0.iter_mut().enumerate() {
        *b = (i as u8).wrapping_mul(37).wrapping_add(11);
    }
    for so in 0..4usize {
        for d_o in 0..4usize {
            for n in 0..72usize {
                for i in 0..192 {
                    // SAFETY: indexes are inside the buffers.
                    unsafe {
                        write_volatile(&mut dst.0[i], 0xa5);
                        write_volatile(&mut want.0[i], 0xa5);
                    }
                }
                for i in 0..n {
                    unsafe { write_volatile(&mut want.0[8 + d_o + i], read_volatile(&src.0[8 + so + i])) };
                }
                unsafe { memcpy(dst.0.as_mut_ptr().add(8 + d_o), src.0.as_ptr().add(8 + so), n) };
                for i in 0..192 {
                    if unsafe { read_volatile(&dst.0[i]) != read_volatile(&want.0[i]) } {
                        return false;
                    }
                }
            }
        }
    }
    for o in 0..4usize {
        for n in 0..72usize {
            for i in 0..192 {
                unsafe { write_volatile(&mut dst.0[i], 0x5a) };
            }
            unsafe { memset(dst.0.as_mut_ptr().add(8 + o), 0x1c3, n) }; // only the low byte counts
            for i in 0..192 {
                let inside = i >= 8 + o && i < 8 + o + n;
                let v = unsafe { read_volatile(&dst.0[i]) };
                if v != if inside { 0xc3 } else { 0x5a } {
                    return false;
                }
            }
        }
    }
    for ao in 0..4usize {
        for bo in 0..4usize {
            for n in 0..40usize {
                for diff in 0..=n {
                    for i in 0..192 {
                        unsafe {
                            write_volatile(&mut dst.0[i], 0);
                            write_volatile(&mut want.0[i], 0);
                        }
                    }
                    for i in 0..n {
                        unsafe {
                            write_volatile(&mut dst.0[8 + ao + i], (i as u8).wrapping_mul(7));
                            write_volatile(&mut want.0[8 + bo + i], (i as u8).wrapping_mul(7));
                        }
                    }
                    if diff < n {
                        unsafe { write_volatile(&mut want.0[8 + bo + diff], (diff as u8).wrapping_mul(7).wrapping_add(if diff % 2 == 0 { 9 } else { 0xf0 })) };
                    }
                    let got = unsafe { memcmp(dst.0.as_ptr().add(8 + ao), want.0.as_ptr().add(8 + bo), n) };
                    let expect = if diff < n {
                        let a = (diff as u8).wrapping_mul(7) as i32;
                        a - (a as u8).wrapping_add(if diff % 2 == 0 { 9 } else { 0xf0 }) as i32
                    } else {
                        0
                    };
                    if (got < 0) != (expect < 0) || (got == 0) != (expect == 0) {
                        return false;
                    }
                }
            }
        }
    }
    // the EABI entry points (argument order differs for the clears)
    extern "C" {
        fn __aeabi_memcpy4(d: *mut u8, s: *const u8, n: usize);
        fn __aeabi_memset8(d: *mut u8, n: usize, c: i32);
        fn __aeabi_memclr(d: *mut u8, n: usize);
    }
    for n in [0usize, 1, 7, 8, 33, 64] {
        for i in 0..192 {
            unsafe { write_volatile(&mut dst.0[i], 0x77) };
        }
        unsafe { __aeabi_memcpy4(dst.0.as_mut_ptr().add(8), src.0.as_ptr().add(8), n) };
        for i in 0..192 {
            let want = if i >= 8 && i < 8 + n { src.0[i] } else { 0x77 };
            if unsafe { read_volatile(&dst.0[i]) } != want {
                return false;
            }
        }
        for i in 0..192 {
            unsafe { write_volatile(&mut dst.0[i], 0x77) };
        }
        unsafe { __aeabi_memset8(dst.0.as_mut_ptr().add(8), n, 0x1ee) };
        for i in 0..192 {
            let want = if i >= 8 && i < 8 + n { 0xee } else { 0x77 };
            if unsafe { read_volatile(&dst.0[i]) } != want {
                return false;
            }
        }
        unsafe { __aeabi_memclr(dst.0.as_mut_ptr().add(8), n) };
        for i in 0..192 {
            let want = if i >= 8 && i < 8 + n { 0 } else { 0x77 };
            if unsafe { read_volatile(&dst.0[i]) } != want {
                return false;
            }
        }
    }
    // divisions against the 64-bit routine
    let mut x = 0x1234_5678u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    extern "C" {
        fn __aeabi_uidivmod(a: u32, b: u32) -> u64; // r0 = quotient, r1 = remainder
        fn __aeabi_idivmod(a: i32, b: i32) -> u64;
    }
    let edge = [0u32, 1, 2, 3, 7, 8, 255, 256, 0x7fff_ffff, 0x8000_0000, 0x8000_0001, 0xffff_fffe, 0xffff_ffff];
    for i in 0..2400u32 {
        let (a, b) = match i {
            0..=168 => (edge[(i / 13) as usize], edge[(i % 13) as usize]),
            _ => {
                let a = next();
                let sh = next() % 32;
                (a, next() >> sh)
            }
        };
        if b != 0 {
            let r = unsafe { __aeabi_uidivmod(a, b) };
            if (r & 0xffff_ffff) as u32 != (a as u64 / b as u64) as u32 || (r >> 32) as u32 != (a as u64 % b as u64) as u32 {
                return false;
            }
            let (sa, sb) = (a as i32, b as i32);
            let r = unsafe { __aeabi_idivmod(sa, sb) };
            let (q, m) = ((sa as i64 / sb as i64) as i32, (sa as i64 % sb as i64) as i32);
            if (r & 0xffff_ffff) as u32 != q as u32 || (r >> 32) as u32 != m as u32 {
                return false;
            }
        }
    }
    true
}
