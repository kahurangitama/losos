//! `cargo run --release -p sc-gb --example mkstate -- rom frames out.st [stamp]` : play a ROM headless with the golden button
//! script and write a save-state file (to test loading in the emulator, whose card is read-only).
use sc_gb::{pad, Gb, RomSource};
use std::mem::MaybeUninit;

struct VecRom(Vec<u8>);
impl RomSource for VecRom {
    fn read(&mut self, offset: usize, dst: &mut [u8]) -> bool {
        let n = dst.len().min(self.0.len().saturating_sub(offset));
        dst[..n].copy_from_slice(&self.0[offset..offset + n]);
        dst[n..].fill(0xff);
        true
    }
}

fn buttons(f: u32) -> u8 {
    let t = f % 100;
    let mut m = 0;
    if f > 400 && f < 1400 {
        if t < 6 {
            m |= pad::START;
        }
        if (25..31).contains(&t) {
            m |= pad::A;
        }
    }
    if f >= 1400 {
        m |= match (f / 90) % 4 {
            0 => pad::RIGHT,
            1 => pad::DOWN,
            2 => pad::LEFT,
            _ => pad::UP,
        };
    }
    m
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rom = std::fs::read(&a[1]).unwrap();
    let frames: u32 = a[2].parse().unwrap();
    let stamp: u32 = a.get(4).map_or(0, |s| s.parse().unwrap());
    let len = rom.len();
    let src: &'static mut VecRom = Box::leak(Box::new(VecRom(rom)));
    let slot = Box::leak(Box::<Gb>::new_uninit());
    let gb = Gb::init(unsafe { &mut *(slot as *mut MaybeUninit<Gb>) }, src, len).unwrap();
    for f in 0..frames {
        gb.pad = buttons(f);
        gb.run_frame(true);
    }
    let st = gb.save_state(stamp).unwrap().to_vec();
    std::fs::write(&a[3], &st).unwrap();
    println!("{} bytes", st.len());
}
