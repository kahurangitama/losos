//! What the page of an app shows besides the list: `media/<id>-<version>.bin`, made by `mkapp store`.
//!
//! One LZMA stream: the 48 px icon (`icon_bytes(48)`, all transparent if there is none), then for each picture its thumbnail, half
//! as wide and high as the display of the picture, RGB565. The pictures themselves are `media/<id>-<version>-<n>.bin`, n from 1:
//! one LZMA stream of RGB565. Nothing of this is signed: it is only shown.

use sc_abi::icon_bytes;

/// Pixels of a thumbnail on a display of 240 x 320, the only one so far.
pub const THUMB: (usize, usize) = (120, 160);
const ICON: usize = icon_bytes(48);

/// The unpacked file.
#[derive(Clone, Copy)]
pub struct Media<'a>(&'a [u8]);

impl<'a> Media<'a> {
    /// Bytes for an app with `shots` pictures.
    pub const fn size(shots: usize) -> usize {
        ICON + shots * THUMB.0 * THUMB.1 * 2
    }
    /// `None` if it has another length.
    pub fn new(b: &'a [u8], shots: usize) -> Option<Self> {
        (b.len() == Self::size(shots)).then_some(Self(b))
    }
    pub fn icon(&self) -> Option<&'a [u8]> {
        let px = &self.0[..ICON];
        px[48 * 48 * 2..].iter().any(|&a| a != 0).then_some(px)
    }
    pub fn thumb(&self, i: usize) -> Option<&'a [u8]> {
        self.0[ICON..].chunks_exact(THUMB.0 * THUMB.1 * 2).nth(i)
    }
}
