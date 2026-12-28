//! The loops over the pixels of a row. On the phone they are in assembly: the compiler has not enough registers for them and reloads up to
//! eleven values from the stack for each pixel. The Rust next to each says the same and runs on a computer.
//!
//! All of them get the block `Run`. `end` is behind the last pixel; an empty run draws nothing. Coordinates of a texture go packed in one word,
//! so one addition moves both.
use crate::raster::{MAX_H, MAX_W};

/// From a pixel to its depth, in bytes: `Engine` keeps the depth right behind the picture. The assembly has this number too.
pub const DEPTH: usize = MAX_W * MAX_H * 2;
const _: () = assert!(DEPTH == 153_600);

#[repr(C)]
pub struct Run {
    pub at: *mut u16,
    pub end: *mut u16,
    /// 1/z, its upper bits from 12 on are what the depth buffer holds.
    pub d: i32,
    pub dd: i32,
    pub uv: u32,
    pub duv: u32,
    pub l: i32,
    pub dl: i32,
    /// The texture, and what gives the colours: `Tones` or a `Ramp`.
    pub tex: *const u8,
    pub tones: *const u16,
    /// Relief: light along u and v, low and high half, and what is added to it at each pixel (`floor` only).
    pub along: i32,
    pub turn: i32,
}

impl Run {
    pub const NONE: Run = Run { at: core::ptr::null_mut(), end: core::ptr::null_mut(), d: 0, dd: 0, uv: 0, duv: 0, l: 0, dl: 0, tex: core::ptr::null(), tones: core::ptr::null(), along: 0, turn: 0 };
}

/// A triangle of a few pixels. All goes evenly from pixel to pixel; `_down` is what is added behind the last one of a row.
#[repr(C)]
pub struct Tiny {
    pub at: *mut u16,
    /// Bytes of a row that is looked at.
    pub wide: i32,
    pub d: i32,
    pub dd: i32,
    /// How far inside of two sides, low and high half, and of the third one. Negative = outside.
    pub ab: i32,
    pub abx: i32,
    pub c: i32,
    pub cx: i32,
    /// Light with the texture in it.
    pub l: i32,
    pub dl: i32,
    pub ramp: *const u16,
    pub rows: i32,
    /// Bytes.
    pub down: i32,
    pub d_down: i32,
    pub ab_down: i32,
    pub c_down: i32,
    pub l_down: i32,
}

/// For `solid`, `glass`, `glow`: 64x64, 1/256 texel. `u` in the bits 18.., `v` in 4..18.
#[inline(always)]
pub fn small(u: i32, v: i32) -> u32 {
    (u as u32) << 18 | ((v as u32) << 4 & 0x3ffff)
}
#[inline(always)]
pub fn small_step(u: i32, v: i32) -> u32 {
    ((u as u32) << 18).wrapping_add((v as u32) << 4)
}
/// For `wall`: 128 wide, up to 128 high. `u` in 17.., `v` in 0..15.
#[inline(always)]
pub fn wide(u: i32, v: i32) -> u32 {
    (u as u32) << 17 | (v as u32 & 0x1ffff)
}
#[inline(always)]
pub fn wide_step(u: i32, v: i32) -> u32 {
    ((u as u32) << 17).wrapping_add(v as u32)
}

pub use of::*;

#[cfg(target_arch = "arm")]
mod of {
    use super::{Run, Tiny};
    core::arch::global_asm!(include_str!("span.s"));
    extern "C" {
        fn sc3d_floor(r: *const Run);
        fn sc3d_solid(r: *const Run);
        fn sc3d_glass(r: *const Run);
        fn sc3d_glow(r: *const Run);
        fn sc3d_tiny(t: *const Tiny);
        fn sc3d_flat(r: *const Run, colour: u32, depth: usize);
        fn sc3d_wall5(r: *const Run);
        fn sc3d_wall6(r: *const Run);
        fn sc3d_wall7(r: *const Run);
        fn sc3d_face5(r: *const Run);
        fn sc3d_face6(r: *const Run);
        fn sc3d_face7(r: *const Run);
    }
    // SAFETY of all: the caller keeps the contract that the Rust versions below state; the assembly saves the registers it must.
    #[inline(always)]
    pub unsafe fn floor(r: &Run) { sc3d_floor(r) }
    #[inline(always)]
    pub unsafe fn solid<const GLASS: bool>(r: &Run) { if GLASS { sc3d_glass(r) } else { sc3d_solid(r) } }
    #[inline(always)]
    pub unsafe fn glow(r: &Run) { sc3d_glow(r) }
    #[inline(always)]
    pub unsafe fn tiny(t: &Tiny) { sc3d_tiny(t) }
    #[inline(always)]
    pub unsafe fn flat(r: &Run, colour: u16, depth: usize) { sc3d_flat(r, colour as u32, depth) }
    #[inline(always)]
    pub unsafe fn wall(r: &Run, high: u32, tested: bool) {
        match (high, tested) {
            (5, false) => sc3d_wall5(r),
            (6, false) => sc3d_wall6(r),
            (_, false) => sc3d_wall7(r),
            (5, true) => sc3d_face5(r),
            (6, true) => sc3d_face6(r),
            (_, true) => sc3d_face7(r),
        }
    }
}

#[cfg(not(target_arch = "arm"))]
mod of {
    use super::{Run, Tiny, DEPTH};

    /// Colour of a relief texel in the light: `l` in 1/16 `LEVEL`.
    #[inline(always)]
    unsafe fn relief(t: i32, l: i32, along: i32, tones: *const u16) -> u16 {
        let bump = (t << 21 >> 27) * (along as i16 as i32) + (t >> 11) * (along >> 16);
        *tones.add(((((l >> 4) + bump) >> 5) & (0x7f << 5) | (t >> 1) & 31) as usize)
    }
    /// A row of a floor: `uv` is u alone, 128 texels = 2^32. No depth.
    ///
    /// # Safety
    /// `at..end` is writable, `tex` has 128 texels, `tones` 4096 entries.
    pub unsafe fn floor(r: &Run) {
        let Run { mut at, mut uv, mut l, mut along, .. } = *r;
        while at < r.end {
            *at = relief(*r.tex.cast::<i16>().add((uv >> 25) as usize) as i32, l, along, r.tones);
            at = at.add(1);
            uv = uv.wrapping_add(r.duv);
            l = l.wrapping_add(r.dl);
            along = along.wrapping_add(r.turn);
        }
    }
    /// A relief surface with depth, 128 x 2^`high` texels; `tested`: only where it is nearer.
    ///
    /// # Safety
    /// `at..end` lies in the picture of an `Engine`, `tones` has 4096 entries.
    pub unsafe fn wall(r: &Run, high: u32, tested: bool) {
        let Run { mut at, mut d, mut uv, mut l, .. } = *r;
        while at < r.end {
            let z = at.byte_add(DEPTH);
            if !tested || d >> 12 > *z as i32 {
                *z = (d >> 12) as u16;
                let i = (uv >> 8 & ((1 << high) - 1)) << 7 | uv >> 25;
                *at = relief(*r.tex.cast::<i16>().add(i as usize) as i32, l, r.along, r.tones);
            }
            at = at.add(1);
            d = d.wrapping_add(r.dd);
            uv = uv.wrapping_add(r.duv);
            l = l.wrapping_add(r.dl);
        }
    }
    /// A model; `GLASS`: mixed half with what is there.
    ///
    /// # Safety
    /// `at..end` lies in the picture of an `Engine`, `tex` has 4096 bytes, `tones` 256 entries.
    pub unsafe fn solid<const GLASS: bool>(r: &Run) {
        let Run { mut at, mut d, mut uv, mut l, .. } = *r;
        while at < r.end {
            let z = at.byte_add(DEPTH);
            if d >> 12 > *z as i32 {
                *z = (d >> 12) as u16;
                let t = *r.tex.cast::<i8>().add((uv >> 6 & 0xfc0 | uv >> 26) as usize) as i32;
                let c = *r.tones.add((((l >> 8) + t) & 255) as usize);
                *at = if GLASS { (*at & c) + (((*at ^ c) & 0xf7de) >> 1) } else { c };
            }
            at = at.add(1);
            d = d.wrapping_add(r.dd);
            uv = uv.wrapping_add(r.duv);
            l = l.wrapping_add(r.dl);
        }
    }
    /// A tiny triangle of a model.
    ///
    /// # Safety
    /// `rows` rows of `wide` bytes from `at` on lie in the picture of an `Engine`, `ramp` has 256 entries.
    pub unsafe fn tiny(t: &Tiny) {
        let Tiny { mut at, mut d, mut ab, mut c, mut l, .. } = *t;
        for _ in 0..t.rows {
            for _ in 0..t.wide / 2 {
                let z = at.byte_add(DEPTH);
                if (ab | ab << 16 | c) >= 0 && d >> 12 > *z as i32 {
                    *z = (d >> 12) as u16;
                    *at = *t.ramp.add((l >> 8 & 255) as usize);
                }
                at = at.add(1);
                d = d.wrapping_add(t.dd);
                ab = ab.wrapping_add(t.abx);
                c = c.wrapping_add(t.cx);
                l = l.wrapping_add(t.dl);
            }
            at = at.wrapping_byte_offset(t.down as isize);
            d = d.wrapping_add(t.d_down);
            ab = ab.wrapping_add(t.ab_down);
            c = c.wrapping_add(t.c_down);
            l = l.wrapping_add(t.l_down);
        }
    }
    /// Adds light where nothing is nearer; `l` is added to the texture.
    ///
    /// # Safety
    /// As for `solid`.
    pub unsafe fn glow(r: &Run) {
        let Run { mut at, mut d, mut uv, l: dim, .. } = *r;
        while at < r.end {
            let t = *r.tex.cast::<i8>().add((uv >> 6 & 0xfc0 | uv >> 26) as usize) as i32 + dim;
            if t > 0 && d >> 12 >= *at.byte_add(DEPTH) as i32 {
                let (a, b) = (*at as u32, *r.tones.add((t & 127) as usize) as u32);
                // each colour stops at its most
                let sum = a + b - ((a ^ b) & 0x0821);
                let carry = sum & 0x1_0820;
                *at = ((sum - carry) | (carry - (carry >> 5))) as u16;
            }
            at = at.add(1);
            d = d.wrapping_add(r.dd);
            uv = uv.wrapping_add(r.duv);
        }
    }
    /// One colour, with the depth `depth` bytes behind the picture.
    ///
    /// # Safety
    /// `at..end` is writable, and as much from `depth` bytes on.
    pub unsafe fn flat(r: &Run, colour: u16, depth: usize) {
        let Run { mut at, mut d, .. } = *r;
        while at < r.end {
            let z = at.wrapping_byte_add(depth);
            if d >> 12 > *z as i32 {
                *z = (d >> 12) as u16;
                *at = colour;
            }
            at = at.add(1);
            d = d.wrapping_add(r.dd);
        }
    }
}
