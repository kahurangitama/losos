//! Exception vectors, interrupt dispatch and the crash record.
//!
//! Virtual address 0 is the stock boot code, so the vectors go to the high address 0xffff_0000 (CP15 control bit V): a page of our
//! RAM mapped there by [`crate::cpu::map_high_vectors`].
//!
//! Interrupt controllers (datasheet 5.9, table 5-11): INTC0 0x8000_0000 = lines 0..31, INTC1 0x8000_1000 = lines 32..63; masked
//! status +0, enable +8, disable +0xc, software interrupt +0x10 (line 1); the FIQ half starts at +0x20. Lines are level triggered.
//!
//! The core takes interrupts only while at least one handler is attached. Handlers must not touch the analog die (ADI
//! accesses are command + data pairs that main code may be in the middle of) and must quiet their own line. The background job (`task`) runs in one
//! and may touch the analog die, as `hw` masks interrupts around each access.
use crate::hw::{millis, rd, wr};
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};

const INTC: [usize; 2] = [0x8000_0000, 0x8000_1000];
const STATUS: usize = 0x00;
const ENABLE: usize = 0x08;
const DISABLE: usize = 0x0c;
const SOFT: usize = 0x10;
const FIQ_DISABLE: usize = 0x2c;

/// Software interrupt.
pub const SOFT_LINE: u8 = 1;
pub const KEYPAD: u8 = 12;

#[cfg(target_os = "none")]
core::arch::global_asm!(
    r#"
    .section .text.sc_irq,"ax"
    .arm
    .global sc_vectors
sc_vectors:                        @ copied to the vector page: position independent
    ldr pc, [pc, #24]
    ldr pc, [pc, #24]
    ldr pc, [pc, #24]
    ldr pc, [pc, #24]
    ldr pc, [pc, #24]
    ldr pc, [pc, #24]
    ldr pc, [pc, #24]
    ldr pc, [pc, #24]
    .word sc_v_reset, sc_v_undef, sc_v_svc, sc_v_pabt, sc_v_dabt, sc_v_reset, sc_v_irq, sc_v_fiq

    @ Save r0-r12, the return address, SPSR and the interrupted mode's sp and lr, then sc_fault(kind, frame).
    .macro FAULT kind
    sub sp, sp, #72
    stmia sp, {{r0-r12}}
    mov r0, #\kind
    b sc_v_fault
    .endm
sc_v_reset: FAULT 0
sc_v_undef: FAULT 1
sc_v_svc:   FAULT 2
sc_v_pabt:  FAULT 3
sc_v_dabt:  FAULT 4
sc_v_fiq:   FAULT 5
sc_v_fault:
    str lr, [sp, #60]
    mrs r1, spsr
    str r1, [sp, #64]
    mov r3, sp
    mrs r2, cpsr
    and r4, r1, #0x1f
    orr r4, r4, #0xc0
    msr cpsr_c, r4
    str sp, [r3, #52]
    str lr, [r3, #56]
    msr cpsr_c, r2
    mov r1, r3
    bl sc_fault
    b .

sc_v_irq:
    sub lr, lr, #4
    stmfd sp!, {{r0-r3, r12, lr}}
    bl sc_irq
    ldmfd sp!, {{r0-r3, r12, pc}}^

    @ void sc_exc_stacks(uint32_t irq_top, uint32_t fault_top): called in SVC mode, everything stays masked
    .global sc_exc_stacks
    .type sc_exc_stacks, %function
sc_exc_stacks:
    mrs r2, cpsr
    msr cpsr_c, #0xd2              @ IRQ
    mov sp, r0
    msr cpsr_c, #0xd1              @ FIQ
    mov sp, r1
    msr cpsr_c, #0xd7              @ abort
    mov sp, r1
    msr cpsr_c, #0xdb              @ undefined
    mov sp, r1
    msr cpsr_c, r2
    bx lr

    @ uint32_t sc_irq_mask(uint32_t masked): set the CPSR I bit, return the old one (0x80 or 0)
    .global sc_irq_mask
    .type sc_irq_mask, %function
sc_irq_mask:
    mrs r1, cpsr
    bic r2, r1, #0x80
    orr r2, r2, r0
    msr cpsr_c, r2
    and r0, r1, #0x80
    bx lr

    @ void sc_fault_status(uint32_t out[3]): data fault status, instruction fault status, fault address
    .global sc_fault_status
    .type sc_fault_status, %function
sc_fault_status:
    mrc p15, 0, r1, c5, c0, 0
    mrc p15, 0, r2, c5, c0, 1
    mrc p15, 0, r3, c6, c0, 0
    stmia r0, {{r1-r3}}
    bx lr
"#
);

#[cfg(target_os = "none")]
extern "C" {
    static sc_vectors: [u32; 16];
    fn sc_exc_stacks(irq_top: u32, fault_top: u32);
    fn sc_irq_mask(masked: u32) -> u32;
    fn sc_fault_status(out: *mut u32);
}

#[cfg(not(target_os = "none"))]
unsafe fn sc_irq_mask(_: u32) -> u32 {
    0x80
}

#[repr(C, align(4096))]
struct Page([u32; 1024]);
#[repr(C, align(8))]
struct Stack([u32; 512]);

static mut VECTORS: Page = Page([0; 1024]);
static mut IRQ_STACK: Stack = Stack([0; 512]);
static mut FAULT_STACK: [Stack; 2] = [const { Stack([0; 512]) }; 2]; // the crash screen is drawn on it

static mut HANDLERS: [Option<fn()>; 64] = [None; 64];
/// Lines that fired with nobody attached; each is switched off the first time.
static mut STRAY: [u32; 2] = [0; 2];
static mut READY: bool = false;

/// What the core was doing when an exception stopped it.
#[derive(Clone, Copy)]
pub struct Crash<'a> {
    /// r0-r12, sp, lr, then the raw exception return address and the SPSR.
    pub regs: [u32; 17],
    pub kind: u32,
    /// Data fault status, instruction fault status, fault address.
    pub fault: [u32; 3],
    /// Source file and line of a Rust panic; the registers are then empty.
    pub panic: Option<(&'a str, u32)>,
}

impl Crash<'_> {
    pub fn name(&self) -> &'static str {
        if self.panic.is_some() {
            return "panic";
        }
        ["reset vector", "undefined instruction", "svc", "prefetch abort", "data abort", "fiq"][(self.kind as usize).min(5)]
    }
    /// Address of the instruction at fault.
    pub fn pc(&self) -> u32 {
        let thumb = self.regs[16] & 0x20 != 0;
        self.regs[15].wrapping_sub(match self.kind {
            1 | 2 if thumb => 2,
            4 => 8,
            _ => 4,
        })
    }
}

static mut ON_CRASH: Option<fn(&Crash)> = None;

/// Install the vectors. `on_crash` shows the record of a fatal exception; it runs on a 4 KiB stack and the core halts afterwards.
///
/// # Safety
/// Call once from SVC mode, after `cpu::enable_caches`.
#[cfg(target_os = "none")]
pub unsafe fn init(on_crash: fn(&Crash)) {
    for base in INTC {
        wr(base + DISABLE, !0);
        wr(base + FIQ_DISABLE, !0);
    }
    ON_CRASH = Some(on_crash);
    sc_exc_stacks(addr_of_mut!(IRQ_STACK).add(1) as u32, addr_of_mut!(FAULT_STACK).add(1) as u32);
    let page = addr_of_mut!(VECTORS) as *mut u32;
    core::ptr::copy_nonoverlapping(addr_of!(sc_vectors) as *const u32, page, 16);
    crate::cpu::map_high_vectors(page as u32);
    READY = true;
}

/// Run `f` with interrupts masked.
pub fn masked<R>(f: impl FnOnce() -> R) -> R {
    // SAFETY: only changes the I bit, and puts it back.
    let old = unsafe { sc_irq_mask(0x80) };
    let r = f();
    unsafe { sc_irq_mask(old) };
    r
}

fn split(line: u8) -> (usize, u32) {
    (INTC[(line >> 5) as usize & 1], 1 << (line & 31))
}

/// Call `f` whenever `line` is asserted. False if the vectors are not installed.
pub fn attach(line: u8, f: fn()) -> bool {
    if unsafe { !READY } {
        return false;
    }
    let (base, bit) = split(line);
    // SAFETY: single core; the entry is written before the line can fire.
    unsafe {
        write_volatile(addr_of_mut!(HANDLERS[line as usize & 63]), Some(f));
        wr(base + ENABLE, bit);
        sc_irq_mask(0);
    }
    true
}

pub fn detach(line: u8) {
    let (base, bit) = split(line);
    wr(base + DISABLE, bit);
    unsafe {
        write_volatile(addr_of_mut!(HANDLERS[line as usize & 63]), None);
        if (*addr_of!(HANDLERS)).iter().all(|h| h.is_none()) {
            sc_irq_mask(0x80);
        }
    }
}

/// Lines switched off because nobody was attached.
pub fn stray() -> [u32; 2] {
    unsafe { read_volatile(addr_of!(STRAY)) }
}

#[cfg(target_os = "none")]
#[no_mangle]
extern "C" fn sc_irq() {
    for (n, base) in INTC.into_iter().enumerate() {
        let mut lines = rd(base + STATUS);
        while lines != 0 {
            let i = lines.trailing_zeros() as usize;
            lines &= lines - 1;
            unsafe {
                match read_volatile(addr_of!(HANDLERS[n * 32 + i])) {
                    Some(f) => f(),
                    None => {
                        wr(base + DISABLE, 1 << i);
                        write_volatile(addr_of_mut!(STRAY[n]), read_volatile(addr_of!(STRAY[n])) | 1 << i);
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "none")]
#[no_mangle]
unsafe extern "C" fn sc_fault(kind: u32, frame: *const [u32; 17]) -> ! {
    let mut c = Crash { regs: *frame, kind, fault: [0; 3], panic: None };
    sc_fault_status(c.fault.as_mut_ptr());
    stop(&c)
}

/// Show the record and halt.
pub fn stop(c: &Crash) -> ! {
    unsafe {
        sc_irq_mask(0x80);
        // taken: a fault inside the hook must not start it again
        if let Some(show) = (*addr_of_mut!(ON_CRASH)).take() {
            show(c);
        }
    }
    loop {}
}

static mut HITS: u32 = 0;
static mut HIT_AT: u32 = 0;

fn hit() {
    unsafe {
        write_volatile(addr_of_mut!(HIT_AT), millis());
        write_volatile(addr_of_mut!(HITS), read_volatile(addr_of!(HITS)) + 1);
    }
}

/// Prove the path on the hardware: `[software interrupts taken (of 3), timer interrupts taken (of 5), ms the five 10 ms timer periods
/// took, stray lines of INTC0, of INTC1, ms until an RTC alarm set 3 s ahead came (0 = never)]`. None if the vectors are not installed.
pub fn self_test() -> Option<[u32; 6]> {
    if crate::task::running() {
        return None; // it has the timer
    }
    let hits = || unsafe { read_volatile(addr_of!(HITS)) };
    let wait = |n: u32| {
        let t = millis();
        while hits() < n && millis().wrapping_sub(t) < 100 {}
    };
    unsafe { HITS = 0 };
    let soft = attach(SOFT_LINE, || {
        wr(INTC[0] + SOFT, 0);
        hit();
    });
    if !soft {
        return None;
    }
    for n in 1..=3 {
        wr(INTC[0] + SOFT, 1 << SOFT_LINE);
        wait(n);
    }
    wr(INTC[0] + SOFT, 0);
    detach(SOFT_LINE);
    let taken = hits();

    unsafe { HITS = 0 };
    let line = crate::sleep::timer_line();
    let t0 = millis();
    if let Some(line) = line {
        attach(line, || {
            crate::sleep::timer_quiet();
            hit();
        });
        for n in 1..=5 {
            if !crate::sleep::timer_start(10) {
                break;
            }
            wait(n);
        }
        detach(line);
        crate::sleep::timer_stop();
    }
    let took = if hits() == 0 { 0 } else { unsafe { read_volatile(addr_of!(HIT_AT)) }.wrapping_sub(t0) };
    let [a, b] = stray();
    Some([taken, hits(), took, a, b, crate::power::alarm_test()])
}
