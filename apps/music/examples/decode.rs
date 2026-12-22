//! Host tool: run a file through the app's tag reader and decoders.
//! usage: decode <file> <out.raw> [seek_ms]   (out: mono s16le at the printed rate)
use app_music::decode::{Decoder, Kind, FRAME_MAX};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&a[1]).unwrap();
    let mut s = data.as_slice();
    let t = app_music::tags::read(&mut s);
    let mut d = Box::new(Decoder::new());
    match d.open(&mut s, Kind::from_name(&a[1]).unwrap()) {
        Err(e) => println!("error: {e}"),
        Ok(info) => {
            if let Some(ms) = a.get(3) {
                d.seek(&mut s, ms.parse().unwrap());
            }
            let mut out = [0i16; FRAME_MAX];
            let mut pcm = Vec::new();
            while let Some(n) = d.read(&mut s, &mut out) {
                for x in &out[..n] {
                    pcm.extend_from_slice(&x.to_le_bytes());
                }
            }
            println!("rate {} duration_ms {} samples {} title={:?} artist={:?} album={:?} cover={:?}", info.rate, info.duration_ms, pcm.len() / 2,
                t.title.as_str(), t.artist.as_str(), t.album.as_str(), t.cover.map(|c| (c.kind, c.len)));
            std::fs::write(&a[2], pcm).unwrap();
            if let Some(c) = t.cover {
                let mut img = Box::new([0u16; app_music::cover::SIZE * app_music::cover::SIZE]);
                println!("cover decoded: {}", app_music::cover::decode(&mut s, &c, &mut img));
                let mut ppm = format!("P6\n{0} {0}\n255\n", app_music::cover::SIZE).into_bytes();
                for p in img.iter() {
                    ppm.extend_from_slice(&[((p >> 11) << 3) as u8, ((p >> 5 & 63) << 2) as u8, ((p & 31) << 3) as u8]);
                }
                std::fs::write(format!("{}.ppm", a[2]), ppm).unwrap();
            }
        }
    }
}
