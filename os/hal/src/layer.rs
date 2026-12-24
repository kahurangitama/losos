//! Pictures that the display controller itself puts together: an image, and another one over it.

pub enum Pixels<'a> {
    Rgb565(&'a [u16]),
    /// As the JPEG decoder delivers them (`jpeg::Strip`): Cb, Cr pairs for two pixels, a row for each luma row or (`halved`)
    /// for two.
    Yuv { luma: &'a [u8], chroma: &'a [u8], halved: bool },
}

pub struct Layer<'a> {
    pub pixels: Pixels<'a>,
    /// Pixels from row to row.
    pub stride: u16,
    /// Size in memory.
    pub w: u16,
    pub h: u16,
    /// Where its top left corner goes on the screen.
    pub x: u16,
    pub y: u16,
    /// Quarter turns clockwise, 0..=3.
    pub turn: u8,
    /// Spread what 16-bit pixels cannot show over the neighbours. For the image only, and of use only when it is YUV.
    pub dither: bool,
}

/// How the upper picture covers the image.
#[derive(Clone, Copy)]
pub struct Blend {
    /// 255 = covers completely.
    pub alpha: u8,
    /// Pixels of this colour are holes.
    pub key: Option<u16>,
}

impl Layer<'_> {
    /// Size on the screen.
    pub fn size(&self) -> (u16, u16) {
        if self.turn & 1 != 0 { (self.h, self.w) } else { (self.w, self.h) }
    }

    /// The buffers hold all the rows, and the controller can address them.
    pub fn valid(&self) -> bool {
        let (stride, w, h) = (self.stride as usize, self.w as usize, self.h as usize);
        if w == 0 || h == 0 || w > stride || stride > 0xfff || h > 0xfff {
            return false;
        }
        let fits = |len: usize, rows: usize| len >= stride * (rows - 1) + w;
        match self.pixels {
            Pixels::Rgb565(p) => fits(p.len(), h) && p.as_ptr() as usize % 4 == 0,
            Pixels::Yuv { luma, chroma, halved } => {
                fits(luma.len(), h)
                    && fits(chroma.len(), h.div_ceil(1 + halved as usize))
                    && w % 2 == 0
                    && luma.as_ptr() as usize % 4 == 0
                    && chroma.as_ptr() as usize % 4 == 0
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_must_hold_its_rows() {
        #[repr(align(4))]
        struct Aligned([u8; 64]);
        let b = Aligned([0; 64]);
        let layer = |luma, chroma, halved, h| Layer { pixels: Pixels::Yuv { luma, chroma, halved }, stride: 8, w: 6, h, x: 0, y: 0, turn: 1, dither: false };
        assert!(layer(&b.0[..30], &b.0[32..46], true, 4).valid());
        assert!(!layer(&b.0[..30], &b.0[32..46], false, 4).valid());
        assert!(!layer(&b.0[..29], &b.0[32..46], true, 4).valid());
        assert!(!layer(&b.0[1..], &b.0[32..], true, 4).valid());
        assert!(!layer(&b.0, &b.0, true, 0).valid());
        assert_eq!(layer(&b.0, &b.0, true, 4).size(), (4, 6));
    }
}
