//! The screen this firmware is built for. Everything above the renderer counts in units of the design, which was made for 240x320; here they
//! become pixels. On a small screen a unit is less than a pixel: gaps, icons and texts shrink together, but no text below what can be read,
//! and a screen has fewer units to lay itself out in. Chosen when it is built (feature `compact`, and with it one of the sizes below), so a
//! firmware holds one design only.
//!
//! | feature | pixels | units |
//! |---|---|---|
//! | | 240x320 | 240x320 |
//! | `compact` | 128x160 | 171x213 |
//! | `s120x160` | 120x160 | 171x229: a little denser, so that the design is the same one |
//! | `s160x128` | 160x128 | 213x171, lying (`FLAT`) |

/// Pixels.
pub const W: i32 = if FLAT { 160 } else if NARROW { 120 } else if COMPACT { 128 } else { 240 };
pub const H: i32 = if FLAT { 128 } else if COMPACT { 160 } else { 320 };
/// The small design.
pub const COMPACT: bool = cfg!(feature = "compact");
/// The small design on a screen that is wider than high.
pub const FLAT: bool = cfg!(feature = "s160x128");
pub const NARROW: bool = cfg!(feature = "s120x160");
const _: () = assert!(!(FLAT && NARROW), "a firmware is for one screen");
/// Pixels for so many units.
const PIXELS: i32 = if NARROW { 7 } else if COMPACT { 3 } else { 1 };
const UNITS: i32 = if NARROW { 10 } else if COMPACT { 4 } else { 1 };
/// Units.
pub const WIDE: i32 = (W * UNITS + PIXELS / 2) / PIXELS;
pub const HIGH: i32 = (H * UNITS + PIXELS / 2) / PIXELS;

/// A place in pixels. Edges are rounded, not sizes: what touches in the design touches on the screen.
#[inline(always)]
pub const fn px(v: i32) -> i32 {
    if COMPACT { (v * PIXELS + UNITS / 2).div_euclid(UNITS) } else { v }
}
/// The units that `v` pixels need.
#[inline(always)]
pub const fn units(v: i32) -> i32 {
    if COMPACT { (v * UNITS + PIXELS - 1).div_euclid(PIXELS) } else { v }
}
/// A length that must not vanish: a line, a corner.
#[inline(always)]
pub const fn thin(v: i32) -> i32 {
    if COMPACT && v > 0 && px(v) == 0 { 1 } else { px(v) }
}
