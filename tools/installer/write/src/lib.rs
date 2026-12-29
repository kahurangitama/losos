//! The writer: 16 KB at the end of the arena in the PSRAM (`write.ld`), sent there like an image and called by ../reader/reader.c.
//!
//! | what | at, n | answer |
//! |---|---|---|
//! | 48 line | the first byte that is the phone's own, size of the flash | 0 or a problem, id and status of the chip, battery in mV or 0. Writes nothing |
//! | 49 read | offset, bytes up to 4096 | the bytes |
//! | 50 sector | offset, 4096 | the bytes come behind the request; 0 or a problem, 1 if it had to be written |
//! | 51 sum | offset, bytes | the sum that the reader makes |
//!
//! A problem is the number in [`WORDS`] + 1.
#![no_std]
#![cfg(target_os = "none")]
use soc_sc6531e::{hw, nor::whole::Whole, power};

static mut FLASH: Option<Whole> = None;
const SIZE: usize = 4 << 20;

/// So that the page can say what it is.
const WORDS: [&str; 10] = ["no records there", "unknown chip id", "write protected", "read check failed", "write enable refused", "chip stays busy", "controller timeout", "mapping not restored", "not ours to write", "reads back wrong"];
fn problem(e: &str) -> u32 {
    WORDS.iter().position(|w| *w == e).unwrap_or(WORDS.len()) as u32 + 1
}

core::arch::global_asm!(
    r#"
    .section .text.head,"ax"
    .arm
    .global phone_write
phone_write:                       @ (what, at, n, to), as `check`
    ldr ip, =write
    bx ip
    .pool
    .org 0x24
    .ascii "WRIT"
"#
);

/// # Safety
/// `to` has room for 1024 words. Called from one place only, with no interrupts.
#[no_mangle]
unsafe extern "C" fn write(what: u32, at: u32, n: u32, to: *mut u32) -> i32 {
    // SAFETY: the only user, see above.
    let (flash, to) = unsafe { (&mut *core::ptr::addr_of_mut!(FLASH), core::slice::from_raw_parts_mut(to, 1024)) };
    let (at, n) = (at as usize, n as usize);
    let inside = at % 4 == 0 && n % 4 == 0 && n > 0 && at < SIZE && n <= SIZE - at;
    match what {
        48 => {
            let (id, status, w) = Whole::new(at, n);
            let told = w.as_ref().err().map_or(0, |e| problem(e));
            *flash = w.ok();
            to[..4].copy_from_slice(&[told, id, status as u32, power::battery().map_or(0, |b| b.millivolts as u32)]);
            4
        }
        49 if inside && n <= 4096 => {
            (0..n / 4).for_each(|i| to[i] = hw::rd(at + i * 4));
            (n / 4) as i32
        }
        50 if n == 4096 => {
            let Some(w) = flash else { return -1 };
            // SAFETY: the reader has put 4096 bytes there; copied, because the answer goes to the same place.
            let data = unsafe { &*(to.as_ptr() as *const [u8; 4096]) };
            let r = w.sector(at, data);
            to[..2].copy_from_slice(&match r { Ok(new) => [0, new as u32], Err(e) => [problem(e), 0] });
            2
        }
        51 if inside => {
            let (mut a, mut b) = (1u32, 0u32);
            for i in 0..n / 4 {
                a = a.wrapping_add(hw::rd(at + i * 4));
                b = b.wrapping_add(a);
            }
            to[0] = a ^ b.rotate_left(16);
            1
        }
        _ => -1,
    }
}
