//! The two inner loops: a bilinear cell and a horizontal gradient, in ARM assembly on the phone and in Rust elsewhere, with the
//! same results to the bit.
//!
//! A pixel is one register, `ggggggfffff rrrrrffffff bbbbbfffff` (f = fraction): one addition moves all three channels to the next
//! pixel and changes the threshold of the ordered dithering at the same time. Along columns, and from one run of 8 pixels to the
//! next, colours are kept more precisely, as [`Packed`].
use crate::BAYER;

/// Red and blue in units of 1/2048 of an output level in one word, green (1/65536 / 1024) in the other.
pub type Packed = [u32; 2];

/// What is added to the fields of a step so that they are never negative.
pub const BIAS: i32 = 16384;

/// The threshold of a pixel in the format of a pixel.
const fn threshold(x: usize, y: usize) -> u32 {
    let t = BAYER[(y & 3) * 4 + (x & 3)] as u32 * 2 + 1;
    t << 21 | t << 11 | t
}

/// The threshold of the first pixel at `x`, then what the steps to the next four add to it.
const fn thresholds(x: usize, y: usize, bias: u32) -> [u32; 5] {
    let mut out = [threshold(x, y); 5];
    let mut i = 0;
    while i < 4 {
        out[i + 1] = threshold(x + i + 1, y).wrapping_sub(threshold(x + i, y)).wrapping_sub(bias);
        i += 1;
    }
    out
}

static CELL: [[u32; 5]; 8] = {
    let mut out = [[0; 5]; 8];
    let mut y = 0;
    while y < 8 {
        out[y] = thresholds(0, y, (BIAS as u32 >> 5) << 10 | BIAS as u32 >> 6);
        y += 1;
    }
    out
};

static SPAN: [[[u32; 5]; 4]; 4] = {
    let mut out = [[[0; 5]; 4]; 4];
    let mut i = 0;
    while i < 16 {
        out[i / 4][i % 4] = thresholds(i % 4, i / 4, 0);
        i += 1;
    }
    out
};

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn register(c: Packed) -> u32 {
    (c[0] >> 21) << 10 | (c[0] & 0xffff) >> 6 | (c[1] >> 21) << 21
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn show(r: u32) -> u16 {
    (r >> 5 & 0xf81f | r >> 21 & 0x07e0) as u16
}

/// One dithered pixel.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
pub fn pixel(c: Packed, x: usize, y: usize) -> u16 {
    show(register(c) + SPAN[y & 3][x & 3][0])
}

/// A cell of `size` (4 or 8) by `size` pixels.
#[repr(C)]
pub struct Cell {
    /// The left end of the row and how it changes to the next.
    pub left: Packed,
    pub left_step: Packed,
    /// The step per pixel, [`BIAS`] added to red and blue, and how it changes to the next row.
    pub step: Packed,
    pub step_step: Packed,
}

/// Part of a row.
#[repr(C)]
pub struct Span {
    pub first: Packed,
    /// The step per pixel as a pixel, and precisely for 8 pixels.
    pub step: u32,
    pub step8: Packed,
}

/// `px` starts at the first pixel of the cell, `width` pixels from one row to the next. The columns count from a multiple of 4.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
pub fn cell(px: &mut [u16], width: usize, size: usize, c: &mut Cell) {
    assert!((size == 4 || size == 8) && width >= size && px.len() >= (size - 1) * width + size);
    #[cfg(target_arch = "arm")]
    // SAFETY: the rows are inside `px`, and there is a line of thresholds for each.
    unsafe {
        let skip = (width - size) * 2;
        if size == 8 {
            losos_wall_cell8(px.as_mut_ptr(), skip, c, CELL.as_ptr());
        } else {
            losos_wall_cell4(px.as_mut_ptr(), skip, c, CELL.as_ptr());
        }
    }
    #[cfg(not(target_arch = "arm"))]
    for (row, t) in px.chunks_mut(width).zip(&CELL).take(size) {
        let mut r = register(c.left).wrapping_add(t[0]);
        let step = register(c.step);
        for (i, p) in row[..size].iter_mut().enumerate() {
            *p = show(r);
            r = r.wrapping_add(step).wrapping_add(t[1 + i % 4]);
        }
        for i in 0..2 {
            c.left[i] = c.left[i].wrapping_add(c.left_step[i]);
            c.step[i] = c.step[i].wrapping_add(c.step_step[i]);
        }
    }
}

/// `px` are the pixels from (`x`, `y`) on.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
pub fn span(px: &mut [u16], x: usize, y: usize, s: &Span) {
    let t = &SPAN[y & 3][x & 3];
    #[cfg(target_arch = "arm")]
    // SAFETY: it writes `px.len()` pixels.
    unsafe {
        losos_wall_span(px.as_mut_ptr(), px.len(), s, t.as_ptr())
    }
    #[cfg(not(target_arch = "arm"))]
    {
        let mut c = s.first;
        for run in px.chunks_mut(8) {
            let mut r = register(c).wrapping_add(t[0]);
            for (i, p) in run.iter_mut().enumerate() {
                *p = show(r);
                r = r.wrapping_add(s.step).wrapping_add(t[1 + i % 4]);
            }
            c = [c[0].wrapping_add(s.step8[0]), c[1].wrapping_add(s.step8[1])];
        }
    }
}

#[cfg(target_arch = "arm")]
extern "C" {
    fn losos_wall_cell8(px: *mut u16, skip: usize, c: *mut Cell, thresholds: *const [u32; 5]);
    fn losos_wall_cell4(px: *mut u16, skip: usize, c: *mut Cell, thresholds: *const [u32; 5]);
    fn losos_wall_span(px: *mut u16, n: usize, s: *const Span, thresholds: *const u32);
}

#[cfg(target_arch = "arm")]
core::arch::global_asm!(
    r#"
    .arm
    @ write the pixel r4 to r0, step to the next; r9 = 0xf81f, r10 = 0x07e0
    .macro WALLPX step
    and r11, r9, r4, lsr #5
    and r12, r10, r4, lsr #21
    orr r11, r11, r12
    strh r11, [r0], #2
    add r4, r4, \step
    .endm
    @ out = the Packed rb, g as a pixel; rb and g are lost
    .macro WALLREG out, rb, g
    mov \out, \rb, lsr #21
    mov \rb, \rb, lsl #16
    mov \rb, \rb, lsr #22
    orr \out, \rb, \out, lsl #10
    mov \g, \g, lsr #21
    orr \out, \out, \g, lsl #21
    .endm

    .macro WALLCELL name, size
    .section .text.\name,"ax"
    .p2align 2
    .global \name
    .type \name, %function
\name:
    push {{r4-r11, lr}}
    ldr r9, =0xf81f
    mov r10, #0x07e0
    mov lr, #\size
1:  ldmia r2, {{r4-r7}}
    add r6, r6, r4
    add r7, r7, r5
    stmia r2, {{r6, r7}}
    WALLREG r11, r4, r5
    add r4, r2, #16
    ldmia r4, {{r5-r8}}
    add r7, r7, r5
    add r8, r8, r6
    stmia r4, {{r7, r8}}
    WALLREG r12, r5, r6
    ldmia r3!, {{r4-r8}}
    add r4, r4, r11
    add r5, r5, r12
    add r6, r6, r12
    add r7, r7, r12
    add r8, r8, r12
    .rept \size / 4
    WALLPX r5
    WALLPX r6
    WALLPX r7
    WALLPX r8
    .endr
    add r0, r0, r1
    subs lr, lr, #1
    bne 1b
    pop {{r4-r11, pc}}
    .ltorg
    .size \name, . - \name
    .endm

    WALLCELL losos_wall_cell8, 8
    WALLCELL losos_wall_cell4, 4

    .section .text.losos_wall_span,"ax"
    .p2align 2
    .global losos_wall_span
    .type losos_wall_span, %function
losos_wall_span:
    push {{r4-r11, lr}}
    ldmia r3, {{r4-r8}}
    mov lr, r4
    ldr r9, [r2, #8]
    add r5, r5, r9
    add r6, r6, r9
    add r7, r7, r9
    add r8, r8, r9
    ldr r11, [r2, #12]
    ldr r12, [r2, #16]
    push {{r11, r12}}
    ldmia r2, {{r2, r3}}
    ldr r9, =0xf81f
    mov r10, #0x07e0
1:  mov r11, r2
    mov r12, r3
    WALLREG r4, r11, r12
    add r4, r4, lr
    subs r1, r1, #8
    blo 2f
    .rept 2
    WALLPX r5
    WALLPX r6
    WALLPX r7
    WALLPX r8
    .endr
    beq 3f
    ldmia sp, {{r11, r12}}
    add r2, r2, r11
    add r3, r3, r12
    b 1b
2:  adds r1, r1, #8
    beq 3f
    .irp step, r5, r6, r7, r8, r5, r6, r7
    WALLPX \step
    subs r1, r1, #1
    beq 3f
    .endr
3:  add sp, sp, #8
    pop {{r4-r11, pc}}
    .ltorg
    .size losos_wall_span, . - losos_wall_span
    .purgem WALLPX
    .purgem WALLREG
    .purgem WALLCELL
    .thumb
    .text
"#
);
