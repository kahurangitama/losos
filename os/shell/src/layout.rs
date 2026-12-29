//! Two designs, of which a firmware holds one: that for 240x320, and that for small screens (feature `compact`, 171x213 units on 128x160
//! pixels, or lying). Both are made of the same parts in the same units (`sc_nui`); here is where they lie. All of it is known when the shell is
//! built, so nothing of the other design is in the firmware. What the small one draws in its own way is in `compact.rs`.
pub use sc_nui::{units, COMPACT, FLAT, HIGH, NARROW, WIDE};

/// The place or size in the design for 240x320, and in the small one.
#[inline(always)]
pub const fn pick(big: i32, small: i32) -> i32 {
    if COMPACT { small } else { big }
}

/// The same with a third one for the small design on a lying screen, 213x171 units.
#[inline(always)]
pub const fn fit(big: i32, small: i32, flat: i32) -> i32 {
    if FLAT { flat } else { pick(big, small) }
}

/// Where the content of a page begins, under its title.
pub const TOP: i32 = pick(42, 39);
/// Where the soft keys begin.
pub const BAR: i32 = HIGH - pick(26, 22);
/// Between the title and the soft keys.
pub const PAGE_H: i32 = BAR - TOP;
/// Where the content begins under the tabs of a page.
pub const UNDER_TABS: i32 = pick(66, 57);
/// A field for a search under the title, its height, and where the content begins under it.
pub const FIELD: i32 = pick(46, 40);
pub const FIELD_H: i32 = pick(28, 26);
pub const UNDER_FIELD: i32 = pick(80, 69);
/// A row of one line and one of two, before the text makes them higher.
pub const ROW: i32 = pick(28, 25);
pub const ROW2: i32 = pick(36, 34);
