//! Generated landscape used as the picture source when the phone has no working sensor: sky gradient, a sun that moves with
//! time, snowy mountains, a lake that mirrors them and a dark shore. Integer maths only.

/// Triangle wave: 0..=`a`, period `2 * p`.
fn tri(v: i32, p: i32, a: i32) -> i32 {
    let m = v.rem_euclid(2 * p);
    a - (m - p).abs() * a / p
}

fn mix(a: i32, b: i32, t: i32, max: i32) -> i32 {
    a + (b - a) * t / max
}

const HORIZON: i32 = 300;

/// Colour above the horizon, `x` in 0..640, `y` in 0..=300, `t` in ms.
fn land(x: i32, y: i32, t: i32) -> (i32, i32, i32) {
    let y = y.clamp(0, HORIZON);
    let (mut r, mut g, mut b) = (mix(24, 255, y, HORIZON), mix(56, 176, y, HORIZON), mix(140, 112, y, HORIZON));
    let sx = 80 + (t / 30) % 480;
    let d2 = (x - sx) * (x - sx) + (y - 170) * (y - 170);
    if d2 < 36 * 36 {
        return (255, 244, 190);
    }
    if d2 < 100 * 100 {
        let add = (100 * 100 - d2) / 170;
        r = (r + add).min(255);
        g = (g + add * 3 / 4).min(255);
        b = (b + add / 3).min(255);
    }
    let ridge = HORIZON - tri(x + 120, 200, 110) - tri(x * 3, 70, 18);
    if y >= ridge {
        let snow = ridge < 215 && y < ridge + (215 - ridge) / 2 + 4;
        return if snow {
            (240, 244, 255)
        } else {
            let shade = 100 - (y - ridge).min(60) / 2;
            (64 * shade / 100, 72 * shade / 100, 108 * shade / 100)
        };
    }
    (r, g, b)
}

fn pixel(x: i32, y: i32, t: i32) -> u16 {
    let (r, g, b) = if y < HORIZON {
        land(x, y, t)
    } else if y > 440 + tri(x, 60, 12) {
        (20 + tri(x * 5, 9, 14), 52 + tri(x * 3 + y, 7, 16), 30)
    } else {
        let (r, g, b) = land(x, 2 * HORIZON - y, t);
        let ripple = tri(y * 9 + t / 12 + x / 8, 11, 22) - 11;
        let f = |c: i32, k: i32| ((c * 3 / 4 + ripple + k).clamp(0, 255)) as u32;
        return rgb(f(r, 0), f(g, 6), f(b, 18));
    };
    rgb(r as u32, g as u32, b as u32)
}

fn rgb(r: u32, g: u32, b: u32) -> u16 {
    (((r & 0xf8) << 8) | ((g & 0xfc) << 3) | (b >> 3)) as u16
}

/// Fill `dst` (`w` x `h`) with the scene, scaled from a 640x480 view.
pub fn render(dst: &mut [u16], w: usize, h: usize, t_ms: u32) {
    let t = (t_ms % 600_000) as i32;
    for y in 0..h {
        let sy = (y * 480 / h) as i32;
        for x in 0..w {
            dst[y * w + x] = pixel((x * 640 / w) as i32, sy, t);
        }
    }
}
