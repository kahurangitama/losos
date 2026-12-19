//! Renders the default wallpaper (dusk sky over mountains) to RGB565 at build time.
use std::{env, fs, path::PathBuf};

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn hex(c: u32) -> [f32; 3] {
    [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]
}
fn ramp(stops: &[(f32, u32)], y: f32) -> [f32; 3] {
    for w in stops.windows(2) {
        if y <= w[1].0 {
            return mix(hex(w[0].1), hex(w[1].1), (y - w[0].0) / (w[1].0 - w[0].0));
        }
    }
    hex(stops[stops.len() - 1].1)
}
/// Height of a ridge line at x, piecewise linear between peaks plus a little roughness.
fn ridge(pts: &[(f32, f32)], x: f32, rough: f32) -> f32 {
    let mut y = pts[pts.len() - 1].1;
    for w in pts.windows(2) {
        if x <= w[1].0 {
            y = w[0].1 + (w[1].1 - w[0].1) * (x - w[0].0) / (w[1].0 - w[0].0);
            break;
        }
    }
    y + rough * ((x * 0.31).sin() + 0.6 * (x * 0.83 + 1.7).sin() + 0.35 * (x * 1.9).sin())
}

fn main() {
    let (w, h) = (240usize, 320usize);
    let sky = [(0.0, 0x1b3365), (60.0, 0x35508c), (110.0, 0x8a6aa0), (145.0, 0xe38f95), (172.0, 0xf9ab83), (210.0, 0xfcc79a)];
    let layers: [(&[(f32, f32)], f32, u32, u32); 3] = [
        (&[(0., 178.), (26., 158.), (48., 172.), (84., 141.), (112., 168.), (150., 150.), (186., 126.), (214., 152.), (240., 138.)], 0.6, 0x9a7fa6, 0x6d6398),
        (&[(0., 203.), (38., 166.), (62., 188.), (78., 181.), (118., 153.), (152., 190.), (174., 180.), (205., 168.), (240., 196.)], 0.7, 0x46568f, 0x1c2a55),
        (&[(0., 221.), (55., 203.), (105., 230.), (160., 210.), (200., 225.), (240., 205.)], 0.9, 0x142044, 0x060b1a),
    ];
    let bayer = [[0., 8., 2., 10.], [12., 4., 14., 6.], [3., 11., 1., 9.], [15., 7., 13., 5.]];
    let mut out = Vec::with_capacity(w * h * 2);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32, y as f32);
            let mut c = ramp(&sky, fy);
            for (pts, rough, top, bottom) in &layers {
                let edge = ridge(pts, fx, *rough);
                let cover = (fy - edge + 0.5).clamp(0.0, 1.0);
                if cover > 0.0 {
                    c = mix(c, mix(hex(*top), hex(*bottom), (fy - edge) / 90.0), cover);
                }
            }
            let d = bayer[y & 3][x & 3] / 16.0;
            let q = |v: f32, max: f32| (v / 255.0 * max + d).floor().clamp(0.0, max) as u16;
            let p = q(c[0], 31.) << 11 | q(c[1], 63.) << 5 | q(c[2], 31.);
            out.extend_from_slice(&p.to_le_bytes());
        }
    }
    fs::write(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("wallpaper.bin"), out).unwrap();
    println!("cargo:rerun-if-changed=build.rs");
}
