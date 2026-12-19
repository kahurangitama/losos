use sc_gb::{Gb, RomSource};
struct VecRom(Vec<u8>);
impl RomSource for VecRom {
    fn read(&mut self, offset: usize, dst: &mut [u8]) -> bool {
        if offset >= self.0.len() { return false; }
        let n = dst.len().min(self.0.len() - offset);
        dst[..n].copy_from_slice(&self.0[offset..offset + n]);
        dst[n..].fill(0xff);
        true
    }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rom = std::fs::read(&a[1]).unwrap();
    let n: usize = a[2].parse().unwrap();
    let len = rom.len();
    let src: &'static mut VecRom = Box::leak(Box::new(VecRom(rom)));
    let slot = Box::leak(Box::<Gb>::new_uninit());
    let gb = Gb::init(slot, src, len).unwrap();
    for i in 0..n {
        let r = gb.debug_regs();
        if i > n - 40 { println!("pc={:04x} sp={:04x} af={:04x} bc={:04x} de={:04x} hl={:04x} op={:02x}", r[0], r[1], r[2], r[3], r[4], r[5], gb.debug_peek(r[0])); }
        gb.debug_step();
    }
}
