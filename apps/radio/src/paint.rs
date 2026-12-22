//! The materials of an old valve radio.
pub use app_paint::*;

/// Dark wood with a wavy grain, over the whole picture.
pub fn wood_grain(c: &mut Canvas) {
    let mut wave = [0i32; W as usize];
    for (x, w) in wave.iter_mut().enumerate() {
        *w = sin(x as i32 * 17 + 300) / 5 + sin(x as i32 * 41) / 14;
    }
    for y in 0..H {
        let swell = 128 + noise(y * 9, 7);
        for x in 0..W {
            let v = y * 256 + wave[x as usize] * swell / 256;
            let grain = (noise(v / 5, 1) * 3 + noise(v / 2, 2)) / 4;
            c.put(x, y, mix(0x120a05, 0x3a2212, grain * grain / 300));
        }
    }
}
/// Loudspeaker cloth.
pub fn cloth(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
    for yy in y..y + h {
        for xx in x..x + w {
            c.put(xx, yy, if (xx + yy) & 3 == 0 || (xx - yy) & 3 == 0 { 0x2c2014 } else { 0x1d140c });
        }
    }
}
/// A panel sunk into the wood: a brass edge and a dark inside.
pub fn panel(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, r: i32) {
    c.round(x, y, w, h, r, 256, |_, yy| mix(0x5a3b1a, 0x9a7032, yy * 256 / h));
    c.round(x + 1, y + 1, w - 2, h - 2, r - 1, 256, |_, yy| mix(0x050302, 0x1a100a, yy * 256 / h));
}
/// A brass ring around a hole, from radius `r` inwards.
pub fn bezel(c: &mut Canvas, cx: i32, cy: i32, r: i32) {
    c.disc(cx, cy, r, |dx, dy| brass(dx + dy, r * 23));
}
/// A selected row.
pub fn selection(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
    c.round(x, y, w, h, 6, 256, |_, _| 0xffa836);
    c.round(x + 1, y + 1, w - 2, h - 2, 5, 256, |_, yy| mix(0x6e3f10, 0x3c200a, yy * 256 / h));
}
/// A cream piano key.
pub fn key_cap(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, pressed: bool) {
    let r = (h / 6).clamp(3, 5);
    c.round(x, y, w, h, r, 256, |_, _| 0x5d4a30);
    let (top, face) = if pressed { (2, (0xb29a6c, 0xdcc48e)) } else { (0, (0xfffaeb, 0xd9cdb0)) };
    c.round(x, y + top, w, h - 3, r, 256, |_, yy| mix(face.0, face.1, yy * 256 / h));
    if pressed {
        c.rect(x + 8, y + top, w - 16, 2, 0xff9a1f, 256);
    }
}
pub fn pill(c: &mut Canvas, cx: i32, y: i32, w: i32, h: i32) {
    c.round(cx - w / 2, y, w, h, h / 2, 256, |_, yy| mix(0xf0d08a, 0x94692a, yy * 256 / h));
}
/// A brass knob with its mark at an angle.
pub fn knob(c: &mut Canvas, cx: i32, cy: i32, r: i32, deg10: i32) {
    c.disc(cx + 1, cy + 2, r, |_, _| 0x080402);
    // the milled edge: notches all around
    c.disc(cx, cy, r, |dx, dy| brass(dx + dy, r * 23));
    for a in (0..3600).step_by(200) {
        let at = |k: i32| (cx * 16 + sin(a) * r * k / 4096, cy * 16 - cos(a) * r * k / 4096);
        c.line(at(13), at(16), 14, 0x5a3a14);
    }
    c.disc(cx, cy, r * 3 / 4, |dx, dy| brass(dx + dy, r * 18));
    let at = |k: i32| (cx * 16 + sin(deg10) * r * k / 4096, cy * 16 - cos(deg10) * r * k / 4096);
    c.line(at(3), at(11), 24, 0x2a1706);
}
/// The green tuning eye: its shadow closes as `open` goes from 0 to 256.
pub fn eye(c: &mut Canvas, cx: i32, cy: i32, r: i32, open: i32) {
    bezel(c, cx, cy, r);
    let inner = (r - 2) * 16;
    let half = 750 - open * 670 / 256; // of the shadow, in tenths of a degree
    let (s, k) = (sin(half), cos(half));
    c.disc(cx, cy, r - 2, |dx, dy| {
        let d = ((dx * dx + dy * dy) as u32).isqrt() as i32;
        // on which side of the shadow's edge; it points down
        let side = (dx.abs() * k - dy * s) >> 12;
        let glow = mix(0x8dffc0, 0x14804e, d * 256 / inner);
        mix(0x06281a, glow, (side * 16 + 128).clamp(0, 256))
    });
    c.disc(cx, cy, r / 4 + 1, |_, _| 0x0b1510);
}
/// The lit amber face of a dial, `t`: how far from its bright middle, 0..=256.
pub fn amber(t: i32) -> u32 {
    if t < 128 { mix(0xffe2a0, 0xf2ad55, t * 2) } else { mix(0xf2ad55, 0x9c5a1c, (t - 128) * 2) }
}

/// Brass lit from the upper left; `d` from `-r` to `r` along the diagonal.
fn brass(d: i32, r: i32) -> u32 {
    let t = (d + r) * 128 / r.max(1);
    if t < 100 { mix(0xffeab4, 0xc89a4c, t * 256 / 100) } else { mix(0xc89a4c, 0x5d3c14, (t - 100) * 256 / 156) }
}

/// Smooth random values 0..256 along `v`, a new one every 256.
fn noise(v: i32, seed: u32) -> i32 {
    let at = |i: i32| {
        let h = (i as u32).wrapping_mul(0x9e37_79b1) ^ seed.wrapping_mul(0x85eb_ca6b);
        ((h ^ h >> 15).wrapping_mul(0x2c1b_3c6d) >> 24) as i32
    };
    let (i, f) = (v >> 8, v & 255);
    let f = f * f * (768 - 2 * f) >> 16;
    at(i) + ((at(i + 1) - at(i)) * f >> 8)
}
