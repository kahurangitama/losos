//! One background job with a stack of its own, for work that has to go on whatever the main program is doing.
//!
//! The timer interrupt switches to the job, which runs with interrupts masked until it calls [`rest`]; the main program then gets
//! at least [`TICK_MS`]. So the job is never interrupted, and main code needs [`crate::irq::masked`] only around what the job also
//! uses: the analog die (done in `hw`). While the job runs the timer is taken: `sleep` waits for its ticks instead of its own.
use crate::{hw::millis, irq, sleep};
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};

const TICK_MS: u32 = 4;
const WORDS: usize = 4096;
const PAINT: u64 = 0x5afe_5afe_5afe_5afe;

#[repr(C, align(8))]
struct Stack([u64; WORDS]);
static mut STACK: Stack = Stack([0; WORDS]);
static mut SP: u32 = 0;
static mut MAIN_SP: u32 = 0;
static mut BODY: Option<fn()> = None;
static mut RUNNING: bool = false;
static mut INSIDE: bool = false;
static mut LINE: u8 = 0;
/// Longest time without a rest.
static mut LONGEST: u32 = 0;

#[cfg(target_os = "none")]
core::arch::global_asm!(
    r#"
    .section .text.sc_swap,"ax"
    .arm
    @ void sc_swap(uint32_t *save, uint32_t sp): leave this stack, go on where the other one was left
    .global sc_swap
    .type sc_swap, %function
sc_swap:
    stmfd sp!, {{r4-r11, lr}}
    str sp, [r0]
    mov sp, r1
    ldmfd sp!, {{r4-r11, pc}}
"#
);
#[cfg(target_os = "none")]
extern "C" {
    fn sc_swap(save: *mut u32, sp: u32);
}
#[cfg(not(target_os = "none"))]
unsafe fn sc_swap(_: *mut u32, _: u32) {}

/// Start `body` in the background. False if there is a job already or no timer for it.
pub fn start(body: fn()) -> bool {
    if running() {
        return false;
    }
    let Some(line) = sleep::timer_line() else { return false };
    // SAFETY: the timer is not attached yet, so nothing else looks at these.
    unsafe {
        let stack = addr_of_mut!(STACK) as *mut u64;
        (0..WORDS).for_each(|i| write_volatile(stack.add(i), PAINT));
        let top = stack.add(WORDS) as *mut u32;
        // what `sc_swap` takes from the stack: r4-r11, pc
        write_volatile(top.sub(1), entry as extern "C" fn() -> ! as usize as u32);
        SP = top.sub(9) as u32;
        BODY = Some(body);
        LINE = line;
        LONGEST = 0;
        write_volatile(addr_of_mut!(RUNNING), true);
    }
    if !irq::attach(line, tick) {
        unsafe { write_volatile(addr_of_mut!(RUNNING), false) };
        return false;
    }
    while !sleep::timer_start(TICK_MS) {}
    true
}

extern "C" fn entry() -> ! {
    // SAFETY: set by `start`.
    if let Some(body) = unsafe { BODY } {
        body();
    }
    unsafe { write_volatile(addr_of_mut!(RUNNING), false) };
    loop {
        rest();
    }
}

fn tick() {
    sleep::timer_quiet();
    let t = millis();
    // SAFETY: interrupts are masked in here, and the job's stack holds what `sc_swap` left on it.
    unsafe {
        write_volatile(addr_of_mut!(INSIDE), true);
        sc_swap(addr_of_mut!(MAIN_SP), read_volatile(addr_of!(SP)));
        write_volatile(addr_of_mut!(INSIDE), false);
        LONGEST = LONGEST.max(millis().wrapping_sub(t));
        if running() {
            while !sleep::timer_start(TICK_MS) {}
        } else {
            sleep::timer_stop();
            irq::detach(LINE);
        }
    }
}

/// In the job: let the main program go on until the next tick. Elsewhere: nothing.
#[inline]
pub fn rest() {
    if inside() {
        // SAFETY: only the job gets here, and `tick` is waiting on the other stack.
        unsafe { sc_swap(addr_of_mut!(SP), read_volatile(addr_of!(MAIN_SP))) }
    }
}

/// Whether this is the job.
#[inline]
pub fn inside() -> bool {
    unsafe { read_volatile(addr_of!(INSIDE)) }
}

pub fn running() -> bool {
    unsafe { read_volatile(addr_of!(RUNNING)) }
}

/// Longest time without a rest in ms, and bytes of the stack never used.
pub fn figures() -> (u32, u32) {
    let stack = addr_of!(STACK) as *const u64;
    let free = (0..WORDS).take_while(|&i| unsafe { read_volatile(stack.add(i)) } == PAINT).count();
    (unsafe { read_volatile(addr_of!(LONGEST)) }, free as u32 * 8)
}
