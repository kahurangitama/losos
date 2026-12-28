//! What `build.rs` made out of `art/`: stones, surfaces, models.
use sc_3d::lit::{Detail, Relief, Solid, Vert};

pub struct Skin {
    from: usize,
    wide: u32,
    high: u32,
    pub colours: [[u8; 3]; 32],
}
impl Skin {
    pub fn relief(&self) -> Relief<'static> {
        Relief { px: &STONE.0[self.from..self.from + (1 << (self.wide + self.high))], wide: self.wide, high: self.high }
    }
}
include!(concat!(env!("OUT_DIR"), "/art.rs"));

// SAFETY: every pattern of bits is a number; the sizes are compared by `transmute`; both the build and the phone are little endian.
static STONE: Stone = Stone(unsafe { core::mem::transmute::<[u8; STONES * 2], [u16; STONES]>(*include_bytes!(concat!(env!("OUT_DIR"), "/stone.bin"))) });
struct Stone([u16; STONES]);
// SAFETY: as above.
pub static DETAIL: [Detail; DETAILS] = unsafe { core::mem::transmute::<[u8; DETAILS * 4096], [Detail; DETAILS]>(*include_bytes!(concat!(env!("OUT_DIR"), "/detail.bin"))) };

pub const CLOTH: usize = 0;
pub const METAL: usize = 1;
pub const BONE: usize = 2;
pub const WOOD: usize = 3;
pub const FUR: usize = 4;
pub const STONY: usize = 5;
pub const ROUND: usize = 6;
pub const RAY: usize = 7;
pub const CIRCLE: usize = 8;
