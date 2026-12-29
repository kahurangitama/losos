//! Our system from the external RAM, without a byte of it in the flash: the same as `cpu::launch` of the platform does for a developer's phone,
//! but from the internal RAM of a phone that has never seen our system. The image finds the MMU on and knows by that (`cpu::trial`): it writes
//! nothing to the flash.
use soc_sc6531e::hw;

/// The image is linked for this place; there the MMU shows it, in pages of the PSRAM.
const IMAGE: usize = 0x0010_0000;
const PAGE: usize = 4096;
/// The end of the RAM for apps in our images (`map.x`): behind it is the window of the Bluetooth controller.
const END: usize = 0x0437_4000;
/// Below the statics of the image: the tables, in its stack, which it needs that deep only later.
const TABLE: usize = 0x0400_4000;
const PAGES: usize = TABLE + 0x4000;

static mut SIZE: (usize, usize) = (0, 0);
static mut HAVE: usize = 0;

fn size() -> (usize, usize) {
    // SAFETY: one core, no interrupts.
    unsafe { SIZE }
}
/// What stays in use lies at the end, the rest, which the image only copies from, before it.
fn place(at: usize) -> usize {
    let (all, keep) = size();
    if at < keep { END - keep + at } else { END - all + at - keep }
}

pub fn room(len: usize, stays: usize) -> bool {
    if stays > len || len < PAGE || len > 512 * PAGE {
        return false;
    }
    // SAFETY: as in `size`.
    unsafe {
        SIZE = (len.next_multiple_of(PAGE), stays.next_multiple_of(PAGE));
        HAVE = 0;
    }
    true
}

/// The parts come in order. A part may be sent again.
///
/// # Safety
/// `from` is good for `words` words.
pub unsafe fn put(at: usize, from: *const u32, words: usize) -> bool {
    let have = unsafe { HAVE };
    if size().0 == 0 || at % 4 != 0 || at > have || at + words * 4 > size().0 {
        return false;
    }
    for i in 0..words {
        // SAFETY: `from` as promised; the target is PSRAM below `END`, which is in no use here.
        unsafe { hw::wr(place(at + i * 4), from.add(i).read()) };
    }
    unsafe { HAVE = have.max(at + words * 4) };
    true
}

pub fn whole() -> bool {
    let (all, _) = size();
    // SAFETY: as in `size`.
    all != 0 && all - unsafe { HAVE } < PAGE && hw::rd(place(0x24)) == u32::from_le_bytes(*b"BOOT")
}

/// The writer (../write) instead of an image: the same way there, but it is called and comes back. Its entry, if it is there whole.
#[no_mangle]
pub extern "C" fn overlay() -> usize {
    let (all, stays) = size();
    // SAFETY: as in `size`.
    if all == 0x4000 && stays == all && unsafe { HAVE } == all && hw::rd(place(0x24)) == u32::from_le_bytes(*b"WRIT") { place(0) } else { 0 }
}

core::arch::global_asm!(
    r#"
    .section .text.phone_jump,"ax"
    .arm
    .global phone_jump
    .type phone_jump, %function
phone_jump:                        @ r0 = table; the data cache has never been on
    msr cpsr_c, #0xD3
    mov r1, #0
    mcr p15, 0, r1, c7, c7, 0      @ invalidate both caches
    mcr p15, 0, r1, c7, c10, 4     @ drain write buffer
    mcr p15, 0, r0, c2, c0, 0
    mcr p15, 0, r1, c8, c7, 0      @ invalidate TLBs
    mov r1, #1
    mcr p15, 0, r1, c3, c0, 0      @ domain 0 = client
    mrc p15, 0, r1, c1, c0, 0
    bic r1, r1, #4                 @ the image switches its data cache on itself
    orr r1, r1, #0x1000
    orr r1, r1, #1
    mcr p15, 0, r1, c1, c0, 0
    nop
    nop
    nop
    ldr r2, =0x00100000
    bx r2
    .pool
"#
);

/// After the answer to the last request has left.
#[no_mangle]
pub extern "C" fn launch() -> ! {
    extern "C" {
        fn phone_jump(table: *const u32) -> !;
    }
    const USB_CTRL: usize = 0x9000_0000;
    hw::delay_ms(20);
    hw::clr(USB_CTRL, 1); // the computer sees the phone go
    hw::delay_ms(150);
    let (all, _) = size();
    for i in 0..4096usize {
        hw::wr(TABLE + i * 4, (i as u32) << 20 | 0xc12); // section, full access, uncached
    }
    for i in 0..512 {
        let at = i * PAGE;
        // small pages, full access: RAM written back, flash written through
        hw::wr(PAGES + i * 4, if at < all { place(at) as u32 | 0xffe } else { (IMAGE + at) as u32 | 0xffa });
    }
    for i in 0..2 {
        hw::wr(TABLE + ((IMAGE >> 20) + i) * 4, (PAGES + i * 0x400) as u32 | 0x11);
    }
    // SAFETY: the table shows this code and the registers where they are, and the image at its place.
    unsafe { phone_jump(TABLE as *const u32) }
}
