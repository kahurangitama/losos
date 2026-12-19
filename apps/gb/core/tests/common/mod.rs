#![allow(dead_code)]
use sc_gb::{Gb, RomSource};
use std::mem::MaybeUninit;

pub struct VecRom(pub Vec<u8>);

impl RomSource for VecRom {
    fn read(&mut self, offset: usize, dst: &mut [u8]) -> bool {
        if offset >= self.0.len() {
            return false;
        }
        let n = dst.len().min(self.0.len() - offset);
        dst[..n].copy_from_slice(&self.0[offset..offset + n]);
        dst[n..].fill(0xff);
        true
    }
}

pub fn boot(rom: Vec<u8>) -> &'static mut Gb {
    let len = rom.len();
    let src: &'static mut VecRom = Box::leak(Box::new(VecRom(rom)));
    let slot: &'static mut MaybeUninit<Gb> = Box::leak(Box::<Gb>::new_uninit());
    Gb::init(slot, src, len).expect("rom")
}

/// A 32 KB ROM-only cartridge with a valid header; `code` is placed at 0x100.
pub fn tiny_rom(code: &[u8]) -> Vec<u8> {
    let mut r = vec![0u8; 0x8000];
    r[0x100..0x100 + code.len()].copy_from_slice(code);
    r[0x148] = 0;
    let mut sum = 0u8;
    for &b in &r[0x134..0x14d] {
        sum = sum.wrapping_sub(b).wrapping_sub(1);
    }
    r[0x14d] = sum;
    r
}
