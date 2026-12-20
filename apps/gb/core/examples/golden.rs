//! `cargo run --release -p sc-gb --example golden -- rom frames [every]` : run a ROM headless with a fixed button script and
//! print a hash of the picture every `every` frames (default 20) plus one over all of them. Equal output before and after a
//! change to the core means the picture is bit-identical. Also prints host ms per frame (host speed, not phone speed).
use sc_gb::{pad, Gb, RomSource};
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

fn fnv(h: u64, bytes: impl Iterator<Item = u8>) -> u64 {
    bytes.fold(h, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Buttons held at frame `f`: START and A taps until frame 1400 (gets a game past its title and menus), then a slow walk.
/// The same script is `bench_pad` in apps/gb.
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
    let every: u32 = a.get(3).map_or(20, |v| v.parse().unwrap());
    let len = rom.len();
    let src: &'static mut VecRom = Box::leak(Box::new(VecRom(rom)));
    let slot = Box::leak(Box::<Gb>::new_uninit());
    let gb = Gb::init(unsafe { &mut *(slot as *mut MaybeUninit<Gb>) }, src, len).unwrap();
    let mut all = 0xcbf29ce484222325u64;
    let t0 = std::time::Instant::now();
    for f in 0..frames {
        gb.pad = buttons(f);
        // every third frame is not drawn, like the app's frame skip: the picture of the others must not depend on it
        let draw = f % 3 != 1;
        gb.run_frame(draw);
        let mut b = [0u8; 0];
        let _ = &mut b;
        if draw && f % every == 0 {
            let h = fnv(0xcbf29ce484222325, gb.fb.0.iter().flat_map(|p| p.to_le_bytes()));
            println!("{f:5} {h:016x}");
            if f % 100 == 0 { eprintln!("frame {f}: bank loads {}", gb.bank_loads()); }
            all = fnv(all, h.to_le_bytes().into_iter());
        }
    }
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("all {all:016x}   host {:.3} ms/frame", ms / frames as f64);
    if let Some(path) = a.get(4) {
        use std::io::Write;
        let mut o = std::fs::File::create(path).unwrap();
        write!(o, "P6\n160 144\n255\n").unwrap();
        for &p in gb.fb.0.iter() {
            let (r, g, b) = ((p >> 11) & 31, (p >> 5) & 63, p & 31);
            o.write_all(&[(r << 3 | r >> 2) as u8, (g << 2 | g >> 4) as u8, (b << 3 | b >> 2) as u8]).unwrap();
        }
    }
}
