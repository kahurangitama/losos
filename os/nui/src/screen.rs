//! The screen this firmware is built for. Everything above the renderer counts in units of the design, which was made for 240x320; here they
//! become pixels. On a small screen a unit is less than a pixel: gaps, icons and texts shrink together, but no text below what can be read,
//! and a screen has fewer units to lay itself out in. Chosen when it is built (feature `compact`), so a firmware holds one design only.

/// Pixels.
pub const W: i32 = if COMPACT { 128 } else { 240 };
pub const H: i32 = if COMPACT { 160 } else { 320 };
/// The small design.
pub const COMPACT: bool = cfg!(feature = "compact");
/// Pixels for so many units.
const PIXELS: i32 = if COMPACT { 3 } else { 1 };
const UNITS: i32 = if COMPACT { 4 } else { 1 };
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
