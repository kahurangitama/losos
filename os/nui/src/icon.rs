//! Interface icons of the design system: opacity masks drawn by tools/icons.swift, coloured when drawn.
//! Only the ones the code names end up in the firmware.

/// A square icon: 4 bits of opacity per pixel, high nibble first.
pub struct Icon {
    pub side: u8,
    pub px: &'static [u8],
}

pub(crate) const BLOB: &[u8] = include_bytes!("icons.bin");

pub(crate) const fn cut<const N: usize>(at: usize) -> [u8; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < N {
        out[i] = BLOB[at + i];
        i += 1;
    }
    out
}

macro_rules! icon {
    ($side:expr, $at:expr) => {{
        static PX: [u8; $side * $side / 2] = crate::icon::cut($at);
        Icon { side: $side, px: &PX }
    }};
}
pub(crate) use icon;
