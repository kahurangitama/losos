//! Host harness: run a ROM headless, write frames as PPM. usage: dump rom.nes out_prefix frames [every] [buttons-hex@frame,...]
use std::io::Write;
use std::mem::MaybeUninit;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let rom: &'static [u8] = Box::leak(std::fs::read(&a[1]).unwrap().into_boxed_slice());
    let frames: u32 = a[3].parse().unwrap();
    let every: u32 = a.get(4).map(|s| s.parse().unwrap()).unwrap_or(frames);
    // buttons: "start:60:10" => button mask held from frame 60 for 10 frames
    let mut presses = vec![];
    for p in a.iter().skip(5) {
        let f: Vec<&str> = p.split(':').collect();
        presses.push((u8::from_str_radix(f[0], 16).unwrap(), f[1].parse::<u32>().unwrap(), f[2].parse::<u32>().unwrap()));
    }
    let slot: &'static mut MaybeUninit<sc_nes::Nes> = Box::leak(Box::new(MaybeUninit::uninit()));
    let nes = sc_nes::Nes::init(slot, rom).expect("rom");
    let t = std::time::Instant::now();
    for f in 1..=frames {
        nes.pad[0] = presses.iter().filter(|p| f >= p.1 && f < p.1 + p.2).fold(0, |m, p| m | p.0);
        nes.run_frame(true);
        if f % every == 0 {
            let mut o = std::fs::File::create(format!("{}_{:04}.ppm", a[2], f)).unwrap();
            write!(o, "P6\n{} {}\n255\n", sc_nes::SCREEN_W, sc_nes::SCREEN_H).unwrap();
            let mut buf = Vec::new();
            for &p in nes.fb.iter() {
                let (r, g, b) = ((p >> 11) as u8 & 31, (p >> 5) as u8 & 63, p as u8 & 31);
                buf.extend_from_slice(&[r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]);
            }
            o.write_all(&buf).unwrap();
        }
    }
    eprintln!("{} frames in {:?}", frames, t.elapsed());
}
