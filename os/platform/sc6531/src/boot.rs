//! What has to happen between the boot ROM and `_start`: the analog bus, the clocks and the PSRAM controller.
//!
//! It replaces the vendor's code from its reset handler (0x90b34) to the jump into this firmware (0x90c14); the order and the
//! values are the vendor's, see docs/need_improve/BOOT_INDEPENDENCE.md. The PSRAM part also agrees with `init_sc6531e.h` of
//! spreadtrum_flash (Unlicense).
//!
//! Runs in place from the flash with the stack in the IRAM. Until [`init`] is done there is no RAM: nothing here may use a static
//! that is not constant.

/// The registers, so that the tests can record what is written.
trait Bus {
    fn read(&mut self, addr: usize) -> u32;
    fn write(&mut self, addr: usize, value: u32);
    fn read_byte(&mut self, addr: usize) -> u8;
    fn write_byte(&mut self, addr: usize, value: u8);
    /// A few microseconds or more. The vendor counts to 100 here.
    fn pause(&mut self);

    fn set(&mut self, addr: usize, bits: u32) {
        let v = self.read(addr);
        self.write(addr, v | bits);
    }
    fn clear(&mut self, addr: usize, bits: u32) {
        let v = self.read(addr);
        self.write(addr, v & !bits);
    }
}

const APB_CLOCK_ON: usize = 0x8b00_10a8;
const APB_RESET_ON: usize = 0x8b00_1068;
const APB_RESET_OFF: usize = 0x8b00_2068;
const ADI_CLOCK: u32 = 1 << 24;
const ADI_RESET: u32 = 1 << 19;

/// Where the second flash chip begins, in MiB: all of the first one has to be below. A power of two from 1.
const SFC_CS1_START: usize = 0x20a0_0200;
const FLASH_MIB: u32 = 4;

/// Bits 1:0 = 3: 208 MHz; bit 2 would hold the bus at 104 MHz whatever the CPU runs at.
const CLOCK: usize = 0x8b00_004c;
/// Two more clock selects the vendor sets with it; what they feed is not known.
const CLOCK_A: usize = 0x8d20_002c;
const CLOCK_B: usize = 0x8d20_0030;

/// Bits 21:19: three blocks of memory, 1 = the ARM's, 0 = the DSP's.
const MEM_SWITCH: usize = 0x8b00_01a0;

const PSRAM: usize = 0x0400_0000;
const SMC: usize = 0x2000_0000;
const CFG0: usize = SMC;
const CFG1: usize = SMC + 0x04;
const CFG2: usize = SMC + 0x08;
/// Seven delay lines, 4 bytes apart: clk_out, clk_sample, clk_wr, dqs0p, dqs0n, dqs1p, dqs1n.
const DELAY: usize = SMC + 0x20;
const CS0_CFG0: usize = SMC + 0x50;
const CS0_CFG1: usize = SMC + 0x54;
const CS0_CFG3: usize = SMC + 0x5c;
const MODE: usize = SMC + 0x80;
/// Bit 0 clear: PSRAM addresses reach the chip's own registers instead of its memory.
const MEMORY: usize = SMC + 0x84;
const START: usize = SMC + 0x88;
const RESET: usize = SMC + 0x8c;
const TIMING: usize = SMC + 0x94;
const MODE_KEY: usize = SMC + 0xa0;
/// The vendor leaves the chip's id here: bits 12:8 id, bit 3 and bits 2:0 more of its registers.
const CHIP_NOTE: usize = 0x2050_0168;

/// What differs between the PSRAM chips the vendor knows (its table is at 0x98948).
struct Chip {
    id: u8,
    /// Bit 0 of `MODE`.
    mode: u32,
    cfg0: u32,
    cs0_cfg3: u32,
    timing: u32,
    /// For the chip's own mode register.
    register: u8,
}
/// With the code of the start: the other constants are not in RAM yet.
#[cfg_attr(target_os = "none", link_section = ".rodata.sc_boot")]
static CHIPS: [Chip; 2] = [
    Chip { id: 6, mode: 1, cfg0: 0x5555_2880, cs0_cfg3: 0x1600_0000, timing: 0x6_4350, register: 0x34 },
    Chip { id: 13, mode: 0, cfg0: 0x3335_20c0, cs0_cfg3: 0x1d00_0000, timing: 0x5_434a, register: 0x12 },
];

/// Everything `_start` relies on. False = a PSRAM chip nobody has settings for; there is no RAM then.
fn init(b: &mut impl Bus) -> bool {
    b.write(APB_CLOCK_ON, ADI_CLOCK);
    b.write(APB_RESET_ON, ADI_RESET);
    b.pause();
    b.write(APB_RESET_OFF, ADI_RESET);

    b.write(SFC_CS1_START, FLASH_MIB);

    b.clear(CLOCK, 4);
    b.set(CLOCK, 3);
    b.pause();
    let v = b.read(CLOCK_A);
    b.write(CLOCK_A, v & !7 | 2);
    let v = b.read(CLOCK_B);
    b.write(CLOCK_B, v & !(3 << 8) | 1 << 8);
    b.pause();

    let ok = psram(b);
    b.clear(MEM_SWITCH, 7 << 19);
    ok
}

fn psram(b: &mut impl Bus) -> bool {
    // slow enough for any chip, to ask which one it is
    b.write(CFG0, 0x3333_a0c0);
    b.write(CFG1, 7);
    for i in 0..7 {
        b.write(DELAY + i * 4, if i < 3 { 15 } else { 10 });
    }
    b.write(CS0_CFG0, 0x0acc_177f);
    b.write(CS0_CFG3, 0x1d00_0000);
    b.write(TIMING, 0x5_434a);
    b.set(CFG0, 0x100);
    b.clear(CFG0, 0x100);
    b.pause();
    b.write(START, 3);
    b.clear(RESET, 1);
    b.set(RESET, 1);
    b.pause();

    b.clear(MEMORY, 1);
    let id = b.read_byte(PSRAM + 1) & 0x1f;
    b.pause();
    b.set(MEMORY, 1);
    let Some(chip) = CHIPS.iter().find(|c| c.id == id) else { return false };
    b.write(MODE_KEY, 0x5a5a);
    let v = b.read(MODE);
    b.write(MODE, v & !1 | chip.mode);

    b.write(CHIP_NOTE, 0);
    b.clear(MEMORY, 1);
    let one = b.read_byte(PSRAM + 1) & 0x20;
    b.pause();
    let two = b.read_byte(PSRAM + 2) & 7;
    b.pause();
    b.set(MEMORY, 1);
    b.write(CHIP_NOTE, (id as u32) << 8 | (one >> 2 | two) as u32);

    b.clear(CFG0, 0x3333_78c0);
    b.set(CFG0, chip.cfg0);
    for i in 0..7 {
        b.clear(DELAY + i * 4, 0x7f);
    }
    for i in 0..7 {
        b.set(DELAY + i * 4, if (2..5).contains(&i) { 0x50 } else { 0 });
    }
    b.clear(CFG2, 0xf4ff);
    b.set(CFG2, 0); // zero for both chips, like CS0_CFG1 below: kept so that the writes are exactly the vendor's
    for i in 2..5 {
        b.set(DELAY + i * 4, 0x100);
    }
    b.set(CFG2, 0x480);
    b.set(CS0_CFG0, 0x0280_0000);
    b.clear(CS0_CFG0, 0x0070_0fff);
    b.set(CS0_CFG0, 0x0040_0fff);
    b.set(CS0_CFG0, 0x080c_0000);
    b.clear(CS0_CFG1, 0x0300_0000);
    b.set(CS0_CFG1, 0);
    b.clear(CS0_CFG3, 0x1f00_0000);
    b.set(CS0_CFG3, chip.cs0_cfg3);
    b.clear(TIMING, 0x1f_ffff);
    b.set(TIMING, chip.timing);

    b.clear(MEMORY, 1);
    b.write_byte(PSRAM, chip.register);
    b.pause();
    b.set(MEMORY, 1);
    true
}

#[cfg(target_os = "none")]
pub mod entry {
    use super::{init, Bus};
    use crate::hw::{rd, wr};

    // The ROM comes here through the vendor's reset vector, see `patch` in tools/mkapp. Interrupts stay masked; the stack is
    // below the boot record at 0x40002000, which must survive.
    core::arch::global_asm!(
        r#"
        .section .text.sc_boot,"ax"
        .arm
        .global sc_boot_entry
        .type sc_boot_entry, %function
    sc_boot_entry:
        msr cpsr_c, #0xD3              @ SVC mode, IRQ+FIQ masked
        ldr sp, =0x40002000
        bl sc_boot_init
        mov r0, #0
        mcr p15, 0, r0, c7, c5, 0      @ invalidate I-cache
        mrc p15, 0, r0, c1, c0, 0
        orr r0, r0, #0x1000            @ I-cache on
        mcr p15, 0, r0, c1, c0, 0
        b _start
        .pool
    "#
    );

    struct Chip;
    impl Bus for Chip {
        #[inline(always)]
        fn read(&mut self, addr: usize) -> u32 {
            rd(addr)
        }
        #[inline(always)]
        fn write(&mut self, addr: usize, value: u32) {
            wr(addr, value)
        }
        #[inline(always)]
        fn read_byte(&mut self, addr: usize) -> u8 {
            // SAFETY: only the PSRAM window, while `MEMORY` shows the chip's registers there.
            unsafe { core::ptr::read_volatile(addr as *const u8) }
        }
        #[inline(always)]
        fn write_byte(&mut self, addr: usize, value: u8) {
            // SAFETY: as above.
            unsafe { core::ptr::write_volatile(addr as *mut u8, value) }
        }
        #[link_section = ".text.sc_boot_init"] // nothing outside .boot can be called yet (map.x)
        fn pause(&mut self) {
            // Counted, not timed: nothing tells whether the system timer runs yet. Ten times the vendor's count, at the same clock.
            for i in 0..1000 {
                core::hint::black_box(i);
            }
        }
    }

    /// The same for a program that already runs in the internal RAM, with nothing in the PSRAM. False = a PSRAM chip nobody has settings for.
    #[cfg(feature = "start-check")]
    pub fn start() -> bool {
        init(&mut Chip)
    }

    #[no_mangle]
    #[link_section = ".text.sc_boot_init"]
    extern "C" fn sc_boot_init() {
        if !init(&mut Chip) {
            // Without RAM there is no screen to say so. The ROM's USB download (CALL held at power-on) still works.
            loop {
                core::hint::spin_loop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{collections::HashMap, vec::Vec};

    struct Fake {
        regs: HashMap<usize, u32>,
        id: u8,
        writes: Vec<(usize, u32)>,
    }
    impl Bus for Fake {
        fn read(&mut self, addr: usize) -> u32 {
            *self.regs.get(&addr).unwrap_or(&0)
        }
        fn write(&mut self, addr: usize, value: u32) {
            self.regs.insert(addr, value);
            self.writes.push((addr, value));
        }
        fn read_byte(&mut self, addr: usize) -> u8 {
            assert_eq!(self.regs[&MEMORY] & 1, 0, "the chip's registers are not shown");
            [0, self.id, 5][addr - PSRAM]
        }
        fn write_byte(&mut self, addr: usize, value: u8) {
            assert_eq!(self.regs[&MEMORY] & 1, 0, "this would go to the memory");
            self.write(addr, value as u32);
        }
        fn pause(&mut self) {}
    }
    fn run(id: u8) -> (bool, Fake) {
        let mut f = Fake { regs: HashMap::new(), id, writes: Vec::new() };
        (init(&mut f), f)
    }

    /// What the vendor's code leaves behind for either chip, recorded in the emulator.
    #[test]
    fn leaves_the_vendors_values() {
        let common = [
            (CFG1, 7), (CFG2, 0x480), (DELAY, 0), (DELAY + 4, 0), (DELAY + 8, 0x150), (DELAY + 12, 0x150), (DELAY + 16, 0x150),
            (DELAY + 20, 0), (DELAY + 24, 0), (CS0_CFG0, 0x0acc_1fff), (CS0_CFG1, 0), (MEMORY, 1), (START, 3), (RESET, 1),
            (MODE_KEY, 0x5a5a), (SFC_CS1_START, 4), (CLOCK, 3), (CLOCK_A, 2), (CLOCK_B, 0x100), (MEM_SWITCH, 0),
        ];
        for (id, own) in [
            (6, [(CFG0, 0x5555_a880), (CS0_CFG3, 0x1600_0000), (TIMING, 0x6_4350), (MODE, 1), (CHIP_NOTE, 0x605), (PSRAM, 0x34)]),
            (13, [(CFG0, 0x3335_a0c0), (CS0_CFG3, 0x1d00_0000), (TIMING, 0x5_434a), (MODE, 0), (CHIP_NOTE, 0xd05), (PSRAM, 0x12)]),
        ] {
            let (ok, f) = run(id);
            assert!(ok);
            for (addr, want) in common.iter().chain(&own) {
                assert_eq!(f.regs[addr], *want, "chip {id}, {addr:#x}");
            }
        }
    }

    #[test]
    fn stops_at_an_unknown_chip() {
        let (ok, f) = run(9);
        assert!(!ok);
        assert!(!f.writes.iter().any(|w| w.0 == PSRAM));
    }
}
