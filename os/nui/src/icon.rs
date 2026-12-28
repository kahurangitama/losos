//! Interface icons of the design system: outlines made by tools/icons.swift, drawn like letters (`svf::icon`) and coloured when drawn.
//! Only the ones the code names end up in the firmware.

/// A square icon.
pub struct Icon {
    /// Of its canvas, in pixels.
    pub side: u8,
    /// Of what the 16 px cell of the design becomes.
    pub(crate) size: u8,
    /// The cell begins at the left edge, not half a pixel in: an odd size on an even canvas.
    pub(crate) odd: bool,
    pub(crate) shape: &'static [u8],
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
