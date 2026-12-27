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

    @ void sc_copy32(void *dst, const void *src, size_t blocks): copy blocks * 32 bytes (both 4-byte aligned)
    .global sc_copy32
    .type sc_copy32, %function
sc_copy32:
    push {{r4-r10}}
1:  subs r2, r2, #1
    bcc 2f
    ldmia r1!, {{r3-r10}}
    stmia r0!, {{r3-r10}}
    b 1b
2:  pop {{r4-r10}}
    bx lr

    @ void sc_clean_dcache(const void *start, size_t len): write dirty lines back (before a DMA reads them)
    .global sc_clean_dcache
    .type sc_clean_dcache, %function
sc_clean_dcache:
    add r1, r0, r1
    bic r0, r0, #31
1:  cmp r0, r1
    bcs 2f
    mcr p15, 0, r0, c7, c10, 1     @ clean D line by MVA
    add r0, r0, #32
    b 1b
2:  mov r2, #0
    mcr p15, 0, r2, c7, c10, 4     @ drain write buffer
    bx lr

    @ void sc_flush_inval_dcache(const void *start, size_t len): clean + invalidate the D lines of a range (before and after a DMA
    @ that writes it). The range must be 32-byte aligned and a multiple of 32 bytes, or neighbours would be dropped unwritten.
    .global sc_flush_inval_dcache
    .type sc_flush_inval_dcache, %function
sc_flush_inval_dcache:
    add r1, r0, r1
    bic r0, r0, #31
1:  cmp r0, r1
    bcs 2f
    mcr p15, 0, r0, c7, c14, 1     @ clean and invalidate D line by MVA
    add r0, r0, #32
    b 1b
2:  mov r2, #0
    mcr p15, 0, r2, c7, c10, 4     @ drain write buffer
    bx lr

    @ void sc_mmu_on(uint32_t *ttb): invalidate D-cache + TLB, load the table, enable MMU + D-cache
    .global sc_mmu_on
    .type sc_mmu_on, %function
sc_mmu_on:
    mov r1, #0
    mcr p15, 0, r1, c7, c6, 0      @ invalidate D-cache (it has never been on, nothing to lose)
    mcr p15, 0, r1, c7, c10, 4     @ drain write buffer
    mcr p15, 0, r1, c8, c7, 0      @ invalidate TLBs
    mcr p15, 0, r0, c2, c0, 0      @ translation table base
    mov r1, #1
    mcr p15, 0, r1, c3, c0, 0      @ domain 0 = client
    mrc p15, 0, r1, c1, c0, 0
    orr r1, r1, #5                 @ M (MMU) | C (D-cache)
    mcr p15, 0, r1, c1, c0, 0
    nop
    nop
    nop
    bx lr

    @ The way into a firmware laid out by map.x: MMU and caches on, code copied to RAM, `__main`. Runs in place from the flash
    @ with interrupts masked. r4 = table; a copy that does not read back equal is made again.
    .section .text.sc_map,"ax"
    .arm
    .global sc_enter_mapped
    .type sc_enter_mapped, %function
sc_enter_mapped:
    ldr r0, =0x8100300c            @ milliseconds, for `marks`
    ldr r0, [r0]
    ldr r1, =SC_MARKS
    str r0, [r1]
    ldr r0, =_early_start          @ quad reads of the flash, see nor/early.rs: copied to the bottom of the stack and called there
    ldr r1, =_early_end
    ldr r2, =_stack_low
    mov r5, r2
7:  cmp r0, r1
    ldrcc r3, [r0], #4
    strcc r3, [r2], #4
    bcc 7b
    mov r3, #0
    mcr p15, 0, r3, c7, c10, 4     @ drain write buffer
    mcr p15, 0, r3, c7, c5, 0      @ invalidate I-cache
    ldr r0, =_early_start
    ldr r1, =sc_early
    sub r1, r1, r0
    add r1, r1, r5
    blx r1
    mov r3, #0
    mcr p15, 0, r3, c7, c5, 0
    ldr r4, =SC_TTB
    ldr r3, =0xc12                 @ section, full access, uncached
    mov r1, #0
1:  orr r2, r3, r1, lsl #20
    cmp r1, #4                     @ flash: write-through
    orrcc r2, r2, #0x8
    str r2, [r4, r1, lsl #2]
    add r1, r1, #1
    cmp r1, #4096
    bne 1b
    ldr r3, =0x04000c1e            @ PSRAM: write-back
    add r0, r4, #0x40 * 4
    add r5, r4, #5 * 4             @ 0x005..0x007: its first three megabytes once more, for .low
    mov r1, #0
2:  orr r2, r3, r1, lsl #20
    str r2, [r0, r1, lsl #2]
    cmp r1, #3
    strne r2, [r5, r1, lsl #2]
    streq r2, [r4, #4 * 4]         @ 0x004: the last one, for .high
    add r1, r1, #1
    cmp r1, #4
    bne 2b
    mov r2, #0
    str r2, [r4, #0x3f * 4]        @ nothing below the stack

    mov r1, #0
    mcr p15, 0, r1, c7, c6, 0      @ invalidate D-cache (it has never been on)
    mcr p15, 0, r1, c7, c10, 4     @ drain write buffer
    mcr p15, 0, r1, c8, c7, 0      @ invalidate TLBs
    mcr p15, 0, r4, c2, c0, 0      @ translation table base
    mov r1, #1
    mcr p15, 0, r1, c3, c0, 0      @ domain 0 = client
    mrc p15, 0, r1, c1, c0, 0
    orr r1, r1, #5                 @ MMU, D-cache
    mcr p15, 0, r1, c1, c0, 0
    nop
    nop
    nop

    ldr r0, =_high_load
    ldr r1, =_high_start
    ldr r2, =_high_end
    bl 3f
    ldr r0, =_low_load
    ldr r1, =_low_start
    ldr r2, =_low_end
    bl 3f
6:  mrc p15, 0, APSR_nzcv, c7, c14, 3    @ the copies go out to the PSRAM, where they are fetched from
    bne 6b
    mov r0, #0
    mcr p15, 0, r0, c7, c10, 4
    mcr p15, 0, r0, c7, c5, 0      @ invalidate I-cache
    ldr r0, =__main
    bx r0

    @ copy r0 to r1..r2, whole cache lines, and compare
3:  mov r11, r0
    mov r12, r1
4:  cmp r1, r2
    ldmcc r0!, {{r3-r10}}
    stmcc r1!, {{r3-r10}}
    bcc 4b
    mov r0, r11
    mov r1, r12
5:  cmp r1, r2
    bxcs lr
    ldmia r0!, {{r3-r6}}
    ldmia r1!, {{r7-r10}}
    cmp r3, r7
    cmpeq r4, r8
    cmpeq r5, r9
    cmpeq r6, r10
    beq 5b
    mov r0, r11
    mov r1, r12
    b 4b
    .pool

    @ void sc_launch(const void *image, size_t len, void *to): leave this firmware for one that lies in RAM: MMU and caches off,
    @ copy it over whatever is at `to`, jump. Runs in place from the flash, never returns.
    .section .text.sc_launch,"ax"
    .arm
    .global sc_launch
    .type sc_launch, %function
sc_launch:
    msr cpsr_c, #0xD3
1:  mrc p15, 0, APSR_nzcv, c7, c14, 3
    bne 1b
    mov r3, #0
    mcr p15, 0, r3, c7, c10, 4
    mrc p15, 0, r4, c1, c0, 0
    bic r4, r4, #5
    mcr p15, 0, r4, c1, c0, 0
    nop
    nop
    nop
    mcr p15, 0, r3, c8, c7, 0
    mov r5, r2
    add r1, r0, r1
2:  cmp r0, r1
    ldrcc r4, [r0], #4
    strcc r4, [r5], #4
    bcc 2b
    mcr p15, 0, r3, c7, c10, 4
    mcr p15, 0, r3, c7, c5, 0
    bx r2

    .section .text.sc_cpu,"ax"
    .arm
    @ void sc_mmu_resync(void): after a page-table change. Cleans + invalidates the D-cache (which also pushes the
    @ new descriptor out to RAM, where the table walker reads it), then drops the TLB and the I-cache.
    .global sc_mmu_resync
    .type sc_mmu_resync, %function
sc_mmu_resync:
1:  mrc p15, 0, APSR_nzcv, c7, c14, 3    @ test, clean and invalidate D-cache
    bne 1b
    mov r0, #0
    mcr p15, 0, r0, c7, c10, 4     @ drain write buffer
    mcr p15, 0, r0, c8, c7, 0      @ invalidate TLBs
    mcr p15, 0, r0, c7, c5, 0      @ invalidate I-cache
    nop
    nop
    bx lr

    @ void sc_high_vectors(void): exceptions go to 0xffff0000
    .global sc_high_vectors
    .type sc_high_vectors, %function
sc_high_vectors:
    mrc p15, 0, r0, c1, c0, 0
    orr r0, r0, #0x2000            @ V
    mcr p15, 0, r0, c1, c0, 0
    nop
    nop
    bx lr

    @ uint32_t sc_cp15_control(void)
    .global sc_cp15_control
    .type sc_cp15_control, %function
sc_cp15_control:
    mrc p15, 0, r0, c1, c0, 0
    bx lr

    @ uint32_t sc_cp15_cache_type(void)
    .global sc_cp15_cache_type
    .type sc_cp15_cache_type, %function
sc_cp15_cache_type:
    mrc p15, 0, r0, c0, c0, 1
    bx lr
"#
);

extern "C" {
    fn sc_mmu_resync();
    fn sc_high_vectors();
    fn sc_cp15_control() -> u32;
    fn sc_cp15_cache_type() -> u32;
    fn sc_copy32(dst: *mut u8, src: *const u8, blocks: usize);
    fn sc_clean_dcache(start: *const u8, len: usize);
    fn sc_mmu_on(ttb: *const u32);
    fn sc_wfi();
    fn sc_flush_inval_dcache(start: *const u8, len: usize);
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

/// Write back and drop the D-cache lines of `[start, start+len)`, which must be 32-byte aligned (both start and length):
/// before and after a DMA engine writes that memory.
pub fn flush_inval_dcache(start: *const u8, len: usize) {
    debug_assert!(start as usize % 32 == 0 && len % 32 == 0);
    unsafe { sc_flush_inval_dcache(start, len) }
}

/// Write back dirty D-cache lines covering `[start, start+len)` (needed before a DMA engine reads RAM).
/// Harmless when the D-cache is off.
pub fn clean_dcache(start: *const u8, len: usize) {
    unsafe { sc_clean_dcache(start, len) }
}

#[repr(C, align(16384))]
struct Ttb([u32; 4096]);
#[no_mangle]
static mut SC_TTB: Ttb = Ttb([0; 4096]);

/// Milliseconds since the reset at some points of the start: 0 before the copy, 1 `__main`, 2 splash on, 3 card tried, 4 shell called, 5 its
/// loop runs. For the console.
#[no_mangle]
static mut SC_MARKS: [u32; 6] = [0; 6];

pub fn mark(i: usize) {
    // SAFETY: plain words, one writer.
    unsafe {
        if SC_MARKS[i] == 0 {
            SC_MARKS[i] = crate::hw::millis();
        }
    }
}

pub fn marks() -> [u32; 6] {
    // SAFETY: as above.
    unsafe { SC_MARKS }
}

/// Identity-map the address space and turn on the MMU and the data cache.
///
/// * `0x00000000..0x00400000` flash (execute in place): cacheable, write-through.
/// * `0x04000000..0x04400000` PSRAM: cacheable, write-back.
/// * everything else (peripherals, LCM windows, USB...): uncached, unbuffered.
///
/// Only DMA masters need care: the LCD controller reads the framebuffer, so the display driver cleans it
/// (`clean_dcache`) before starting a transfer. Everything else is PIO.
///
/// # Safety
/// Call once, early, from SVC mode with the D-cache and MMU off. Not in a firmware laid out by map.x: there `sc_enter_mapped` has
/// done it.
pub unsafe fn enable_caches() {
    let ttb = &mut *core::ptr::addr_of_mut!(SC_TTB);
    for (i, e) in ttb.0.iter_mut().enumerate() {
        let base = (i as u32) << 20;
        // section | bit 4 (ARMv5 SBO) | AP = 0b11 (full access), domain 0
        let mut d = base | 0xc12;
        if i < 4 {
            d |= 0x8; // C
        } else if (0x40..0x44).contains(&i) {
            d |= 0xc; // C + B
        }
        *e = d;
    }
    sc_mmu_on(ttb.0.as_ptr());
}

#[repr(C, align(1024))]
struct Coarse([u32; 256]);
/// Second-level table of the last megabyte: 4 KiB pages, identity mapped except the vector page.
static mut LAST_MIB: Coarse = Coarse([0; 256]);

/// Show the 4 KiB page at `phys` at 0xffff_0000 and take exceptions there.
///
/// # Safety
/// [`enable_caches`] must have been called, and `phys` must hold vectors.
pub unsafe fn map_high_vectors(phys: u32) {
    let t = &mut *core::ptr::addr_of_mut!(LAST_MIB);
    for (i, e) in t.0.iter_mut().enumerate() {
        *e = 0xfff0_0000 | (i as u32) << 12 | 0xff2; // small page, full access, uncached
    }
    t.0[0xf0] = phys | 0xffa; // cacheable, write-through
    let table = t.0.as_ptr() as u32;
    core::ptr::write_volatile(&mut (*core::ptr::addr_of_mut!(SC_TTB)).0[0xfff], table | 0x11); // coarse table, domain 0
    sc_mmu_resync();
    sc_high_vectors();
}

/// Copy `src` into `dst` (same length). Uses burst loads/stores for the 4-byte aligned bulk, which
/// is several times faster than the generic memcpy on this core.
pub fn copy_u16(dst: &mut [u16], src: &[u16]) {
    assert_eq!(dst.len(), src.len());
    let bytes = dst.len() * 2;
    let blocks = bytes / 32;
    if blocks > 0 && (dst.as_ptr() as usize | src.as_ptr() as usize) & 3 == 0 {
        unsafe { sc_copy32(dst.as_mut_ptr() as *mut u8, src.as_ptr() as *const u8, blocks) };
        let done = blocks * 16;
        dst[done..].copy_from_slice(&src[done..]);
    } else {
        dst.copy_from_slice(src);
    }
}

/// CP15 control register (bit 0 MMU, bit 2 D-cache, bit 12 I-cache).
pub fn control_register() -> u32 {
    unsafe { sc_cp15_control() }
}

/// CP15 cache type register (encodes I- and D-cache sizes).
pub fn cache_type() -> u32 {
    unsafe { sc_cp15_cache_type() }
}

/// Whether the 1 MiB section at `rom` is currently served from the copy at `shadow` (see [`set_ram_exec`]).
pub fn runs_from(rom: usize, shadow: usize) -> bool {
    control_register() & 1 != 0 && unsafe { (*core::ptr::addr_of!(SC_TTB)).0[rom >> 20] } & 0xfff0_0000 == shadow as u32
}

/// Whether the code at `f` lies in RAM although the flash cannot be read: a firmware laid out by map.x is linked into
/// 0x0040_0000..0x0080_0000, which shows the PSRAM.
pub fn in_ram(f: usize) -> bool {
    control_register() & 1 != 0 && (0x0040_0000..0x0080_0000).contains(&f)
}

/// Start the firmware `image`, which was linked for `to` in the PSRAM and expects the MMU to be off.
///
/// # Safety
/// Only from a firmware laid out by map.x. Nothing may be left running that writes to memory.
#[cfg(feature = "ram-resident")]
pub unsafe fn launch(image: &[u8], to: usize) -> ! {
    extern "C" {
        fn sc_launch(image: *const u8, len: usize, to: usize) -> !;
    }
    sc_launch(image.as_ptr(), image.len(), to)
}

/// Drop everything cached, for when memory changed underneath the caches.
pub fn invalidate_caches() {
    unsafe { sc_mmu_resync() }
}

/// Execute from RAM (`on`) or in place from flash (`!on`).
///
/// XIP from SPI NOR makes every I-cache miss a serial flash read, which dominates anything with a working set larger
/// than the cache. This copies `len` bytes of firmware at `rom` (1 MiB aligned) to `shadow` (1 MiB aligned, 1 MiB of
/// otherwise unused PSRAM) and points the MMU section of `rom` at the copy. Addresses don't change, so it can be
/// switched at any time, including by code that is itself being remapped.
///
/// Returns whether the firmware now runs from RAM. Refuses (and stays on flash) if the copy does not read back intact.
///
/// # Safety
/// [`enable_caches`] must have been called, and nothing else may use `shadow..shadow + 1 MiB`.
pub unsafe fn set_ram_exec(on: bool, rom: usize, len: usize, shadow: usize) -> bool {
    const MIB: usize = 1 << 20;
    let on = on && len <= MIB && rom % MIB == 0 && shadow % MIB == 0 && {
        let words = len.div_ceil(4);
        let src = core::slice::from_raw_parts(rom as *const u32, words);
        let dst = core::slice::from_raw_parts_mut(shadow as *mut u32, words);
        if control_register() & 1 != 0 && (*core::ptr::addr_of!(SC_TTB)).0[rom / MIB] & 0xfff0_0000 == shadow as u32 {
            true // already remapped: `src` reads the copy
        } else {
            dst.copy_from_slice(src);
            src == dst
        }
    };
    let desc = if on { shadow as u32 | 0xc1e } else { rom as u32 | 0xc1a };
    core::ptr::write_volatile(&mut (*core::ptr::addr_of_mut!(SC_TTB)).0[rom / MIB], desc);
    sc_mmu_resync();
    on
}
