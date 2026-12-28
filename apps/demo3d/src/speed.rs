//! The speed of single things: the clock, the memory, a pixel of each kind, a corner, a triangle, the screen.
use crate::art::{self, DETAIL, METAL, ROUND, SKINS};
use crate::scene::{q, Stage, BLUE};
use sc_3d::lit::{Corner, Edge, Lamp, Lum, Paint, Solid, Vert, LEVEL};
use sc_3d::{Camera, Engine, Mat, Mesh, Palette, Size, SCREEN_H, SCREEN_W};

/// What a number means.
#[derive(Clone, Copy, PartialEq)]
pub enum Unit {
    Mhz,
    /// Millions of bytes in a second.
    Bytes,
    /// Nanoseconds.
    Ns,
    /// Millions of pixels in a second.
    Pixels,
    /// Thousands in a second.
    Kilo,
    /// Milliseconds.
    Ms,
}

pub const CLOCK: usize = 0;
pub const CLEAR: usize = 5;
pub const FLOOR: usize = 6;
pub const MODEL: usize = 8;
pub const GLOW: usize = 11;
pub const TRIANGLES: usize = 16;
pub const SEND: usize = 17;
pub const TESTS: usize = 20;
pub const NAMES: [(&str, Unit); TESTS] = [
    ("CPU CLOCK", Unit::Mhz),
    ("MEMORY WRITE", Unit::Bytes),
    ("MEMORY COPY", Unit::Bytes),
    ("MEMORY READ", Unit::Bytes),
    ("CACHE MISS", Unit::Ns),
    ("CLEAR A FRAME", Unit::Ms),
    ("PIXEL: STONE FLOOR", Unit::Pixels),
    ("PIXEL: STONE WALL", Unit::Pixels),
    ("PIXEL: MODEL", Unit::Pixels),
    ("PIXEL: HIDDEN", Unit::Pixels),
    ("PIXEL: GLASS", Unit::Pixels),
    ("PIXEL: ADDED LIGHT", Unit::Pixels),
    ("PIXEL: FLAT", Unit::Pixels),
    ("PIXEL: FREE STONE", Unit::Pixels),
    ("MODEL CORNERS", Unit::Kilo),
    ("SMALL TRI: FLAT", Unit::Kilo),
    ("SMALL TRI: MODEL", Unit::Kilo),
    ("SCREEN 240X320", Unit::Ms),
    ("SCREEN 240X160", Unit::Ms),
    ("SCREEN 120X160", Unit::Ms),
];

/// How long one is measured, ms.
const LONG: u32 = 400;

/// Do `f` again and again; `between` is not measured. Gives how often, and the ms.
fn often(now: &dyn Fn() -> u32, e: &mut Engine, mut between: impl FnMut(&mut Engine), mut f: impl FnMut(&mut Engine)) -> (u64, u64) {
    let (mut n, mut ms) = (0, 0);
    while ms < LONG as u64 {
        between(e);
        let t = now();
        f(e);
        ms += now().wrapping_sub(t) as u64;
        n += 1;
    }
    (n, ms)
}

/// Turns of 204 cycles. Apart from other code: the assembler must know how long that is.
#[cfg(target_arch = "arm")]
#[inline(never)]
fn cycles(loops: u32) -> u64 {
    // SAFETY: only registers. 200 additions, `subs`, and 3 cycles for the jump of an ARM926.
    unsafe {
        core::arch::asm!("2:", ".rept 200", "add {x}, {x}, #1", ".endr", "subs {n}, {n}, #1", "bne 2b", x = inout(reg) 0 => _, n = inout(reg) loops => _);
    }
    loops as u64 * 204
}
#[cfg(not(target_arch = "arm"))]
fn cycles(loops: u32) -> u64 {
    loops as u64 * 204
}

/// A square of 6 x 6 units that faces the eye.
static WALL: Solid = {
    const fn v(x: i16, y: i16, u: u8, w: u8) -> Vert {
        Vert { p: [x, y, 0], n: [0, 0, -127], uv: [u, w] }
    }
    Solid { verts: &[v(-12288, 12288, 0, 0), v(12288, 12288, 255, 0), v(12288, -12288, 255, 255), v(-12288, -12288, 0, 255)], tris: &[[0, 1, 2], [0, 2, 3]], slots: [2, 2, 2], rad: 1, less: None, off: 0 }
};
/// Only corners, no triangles: so they are placed on the screen, but not lit.
fn corners_of(s: &'static Solid) -> Solid {
    Solid { verts: s.verts, tris: &[], slots: [0; 3], rad: s.rad, less: None, off: 0 }
}

const AHEAD: Camera = Camera { pos: [0; 3], yaw: 0, pitch: 0 };
const DOWN: Camera = Camera { pos: [0, q(1500), 0], yaw: 0, pitch: -700 };
const PAL: Palette = [[220, 80, 60], [240, 200, 80], [80, 160, 220], [90, 200, 110]];
const LAMP: Lamp = Lamp { at: [q(1000), q(1500), 0], power: 90 };

fn paint<'a>(s: &'a Stage, r: [usize; 4], ghost: bool) -> Paint<'a> {
    Paint { ramps: r.map(|i| &s.ramps[i]), detail: &DETAIL[METAL], ambient: 20, lamps: [LAMP, Lamp { at: [q(-2000), q(1000), 0], power: 40 }], rim: 20, gloss: 20, ghost }
}

/// One full picture of pixels of a kind.
pub fn fill(kind: usize, e: &mut Engine, s: &mut Stage, step: i32, flat: &Mesh) {
    // each a little nearer than the one before: so none is hidden
    let z = q(2400) - step * q(20);
    let ramps = s.mix([[170, 150, 130]; 4]);
    match kind {
        FLOOR => {
            const L: Lum = Lum { l: 40 * LEVEL, u: 300, v: 200 };
            const M: Lum = Lum { l: 20 * LEVEL, u: -300, v: 200 };
            let light = [[L, M, L, M, L, M, L, M, L, M, L, M, L], [M, L, M, L, M, L, M, L, M, L, M, L, M]];
            // half cells, as in a game
            for j in (0..14).rev() {
                let edge = |j: i32| Edge { y: 0, z: q(-300) + j * q(500), v: -(q(-300) + j * q(500)) * 32, light: &light[j as usize & 1] };
                e.strip(q(-6000), q(1000), 32, 0, &edge(j + 1), &edge(j), u64::MAX, &SKINS[0][0].relief(), &s.tones[0], true);
            }
        }
        7 => {
            for j in 0..8 {
                for i in 0..6 {
                    let c = |i: i32, j: i32| Corner { p: [(i - 3) * q(600), (4 - j) * q(600), z], u: i * 20 << 16, v: j * 16 << 16, light: Lum { l: (20 + (i + j) % 2 * 20) * LEVEL, u: 300, v: 200 } };
                    e.relief(&[c(i, j), c(i + 1, j), c(i + 1, j + 1), c(i, j + 1)], &SKINS[0][1].relief(), &s.tones[1]);
                }
            }
        }
        13 => {
            let c = |x: i32, y: i32| Corner { p: [x * q(2100), y * q(2600), z], u: x * 40 << 16, v: -y * 48 << 16, light: Lum { l: (40 + x * 10) * LEVEL, u: 300, v: 200 } };
            e.surface(&[c(-1, 1), c(1, 1), c(1, -1), c(-1, -1)], &SKINS[0][1].relief(), &s.tones[1]);
        }
        8 | 10 => e.solid(&WALL, &Mat::IDENT.at([0, 0, z]), &paint(s, ramps, kind == 10)),
        9 => e.solid(&WALL, &Mat::IDENT.at([0, 0, q(2600)]), &paint(s, ramps, false)),
        GLOW => {
            let c = |x: i32, y: i32| [x * q(2000), y * q(2400), q(2400)];
            e.glow([c(-1, 1), c(1, 1), c(1, -1), c(-1, -1)], &DETAIL[ROUND], [[8, 8], [55, 8], [55, 55], [8, 55]], &s.shines[BLUE], 0, false);
        }
        _ => e.draw(flat, &Mat::IDENT.at([0, 0, z]), &PAL),
    }
}
pub fn camera_of(kind: usize) -> Camera {
    if kind == FLOOR { DOWN } else { AHEAD }
}
/// Pixels that `fill` touches.
pub fn covered(kind: usize, e: &mut Engine, s: &mut Stage, flat: &Mesh) -> u64 {
    (e.sky_top, e.sky_horizon) = ([0; 3], [0; 3]);
    e.begin_frame(&camera_of(kind));
    let n = e.w * e.h;
    if kind == 9 {
        return n as u64;
    }
    fill(kind, e, s, 0, flat);
    e.fb[..n].iter().zip(&e.z[..n]).filter(|(c, z)| **c != 0 || **z != 0).count() as u64
}

/// The test `i`, in tenths of its unit. `send` shows the picture and waits until it is on its way.
pub fn run(i: usize, e: &mut Engine, s: &mut Stage, now: &dyn Fn() -> u32, send: &mut dyn FnMut(&mut Engine)) -> u32 {
    let per_ms = |n: u64, (times, ms): (u64, u64)| n * times / ms.max(1);
    let none = |_: &mut Engine| {};
    e.set_scale(match i { 18 => Size::Rows, 19 => Size::Half, _ => Size::Full });
    match i {
        CLOCK => {
            let r = often(now, e, none, |_| { core::hint::black_box(cycles(1000)); });
            (per_ms(204_000, r) / 100) as u32
        }
        1 => {
            let r = often(now, e, none, |e| core::hint::black_box(&mut e.z).fill(0));
            (per_ms((SCREEN_W * SCREEN_H * 2) as u64, r) / 100) as u32
        }
        2 => {
            let r = often(now, e, none, |e| { let Engine { fb, z, .. } = e; core::hint::black_box(&mut *z).copy_from_slice(core::hint::black_box(&*fb)) });
            (per_ms((SCREEN_W * SCREEN_H * 2) as u64, r) / 100) as u32
        }
        3 | 4 => {
            // every word, or one word of each line of 32 bytes
            let step = if i == 3 { 1 } else { 8 };
            let words = SCREEN_W * SCREEN_H / 2;
            let r = often(now, e, none, |e| {
                let p = e.z.as_ptr().cast::<u32>();
                let mut sum = 0u32;
                for k in (0..words).step_by(step) {
                    // SAFETY: inside `z`, which is aligned to 4 as a part of `Engine` between arrays of whole words.
                    sum = sum.wrapping_add(unsafe { p.add(k).read_volatile() });
                }
                core::hint::black_box(sum);
            });
            if i == 3 { (per_ms(words as u64 * 4, r) / 100) as u32 } else { (r.1 * 10_000_000 / (r.0 * (words / 8) as u64)) as u32 }
        }
        CLEAR => {
            let r = often(now, e, none, |e| e.begin_frame(&AHEAD));
            (r.1 * 10 / r.0) as u32
        }
        6..=13 => {
            let flat = s.board;
            let n = covered(i, e, s, &flat);
            // some in a row, then the depth is cleared
            const ROW: u64 = 16;
            let r = often(now, e, |e| {
                e.begin_frame(&camera_of(i));
                if i == 9 {
                    let n = e.w * e.h;
                    e.z[..n].fill(u16::MAX);
                }
            }, |e| (0..ROW as i32).for_each(|k| fill(i, e, s, k, &flat)));
            (per_ms(n * ROW, r) / 100) as u32
        }
        14 => {
            e.begin_frame(&AHEAD);
            let only = corners_of(&art::PLATE);
            let r = s.mix([[170, 150, 130]; 4]);
            let p = paint(s, r, false);
            let r = often(now, e, none, |e| (0..16).for_each(|k| e.solid(&only, &Mat::IDENT.at([0, 0, q(3000) + k * 64]), &p)));
            (per_ms(only.verts.len() as u64 * 16, r) * 10) as u32
        }
        15 => {
            e.begin_frame(&AHEAD);
            let ball = s.ball;
            e.draw(&ball, &Mat::IDENT.at([0, 0, q(6000)]), &PAL);
            let n = e.drawn as u64;
            let r = often(now, e, |e| e.begin_frame(&AHEAD), |e| (0..16).for_each(|k| e.draw(&ball, &Mat::IDENT.at([(k % 4 - 2) * q(1500), (k / 4 - 2) * q(1500), q(6000)]), &PAL)));
            (per_ms(n * 16, r) * 10) as u32
        }
        16 => {
            let back = Mat::rot_y(&e.trig, 2048);
            let r = s.mix([[170, 150, 130], [220, 170, 80], [150, 40, 40], [90, 90, 100]]);
            let p = paint(s, r, false);
            // always all of its triangles
            let whole = Solid { less: None, ..art::PLATE };
            let at = |k: i32| back.at([(k % 4 - 2) * q(700), (k / 4 - 2) * q(900), q(4000)]);
            e.begin_frame(&AHEAD);
            (0..16).for_each(|k| e.solid(&whole, &at(k), &p));
            let n = e.drawn as u64;
            let r = often(now, e, |e| e.begin_frame(&AHEAD), |e| (0..16).for_each(|k| e.solid(&whole, &at(k), &p)));
            (per_ms(n, r) * 10) as u32
        }
        _ => {
            e.begin_frame(&AHEAD);
            let r = often(now, e, none, |e| send(e));
            (r.1 * 10 / r.0) as u32
        }
    }
}

/// Cycles for one of what is counted, in tenths; 0 if that says nothing.
pub fn cycles_each(i: usize, all: &[u32; TESTS]) -> u32 {
    let (clock, v) = (all[CLOCK] as u64, all[i] as u64);
    if clock == 0 || v == 0 {
        return 0;
    }
    match NAMES[i].1 {
        Unit::Pixels => (clock * 10 / v) as u32,
        Unit::Kilo => (clock * 10_000 / v) as u32,
        Unit::Ns => (clock * v / 10_000) as u32,
        _ => 0,
    }
}
