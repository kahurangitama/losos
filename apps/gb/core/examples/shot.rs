//! `cargo run --release -p sc-gb --example shot -- rom.gb frames out.ppm [scale]` : run a ROM headless, save the screen.
use sc_gb::{Gb, RomSource};
use std::io::Write;
use std::mem::MaybeUninit;

struct VecRom(Vec<u8>);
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

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rom = std::fs::read(&a[1]).unwrap();
    let frames: u32 = a[2].parse().unwrap();
    let len = rom.len();
    let src: &'static mut VecRom = Box::leak(Box::new(VecRom(rom)));
    let slot = Box::leak(Box::<Gb>::new_uninit());
    let gb = Gb::init(unsafe { &mut *(slot as *mut MaybeUninit<Gb>) }, src, len).unwrap();
    for _ in 0..frames {
        gb.run_frame(true);
    }
    let mut f = std::fs::File::create(&a[3]).unwrap();
    write!(f, "P6\n160 144\n255\n").unwrap();
    for &p in gb.fb.0.iter() {
        let (r, g, b) = ((p >> 11) & 31, (p >> 5) & 63, p & 31);
        f.write_all(&[(r << 3 | r >> 2) as u8, (g << 2 | g >> 4) as u8, (b << 3 | b >> 2) as u8]).unwrap();
    }
    let mut s = [0u8; 256];
    let n = gb.take_serial(&mut s);
    if n > 0 {
        println!("serial: {}", String::from_utf8_lossy(&s[..n]));
    }
}
