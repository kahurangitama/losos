//! Extensions with code. Theirs is one entry, `ext_main`, which the OS calls with a request; between two calls they are not running
//! and must not count on their statics: the OS may load them anew.

/// What the OS asks a wallpaper extension (`Kind::Wallpaper`). Returns 1 if it was done, 0 if not.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct WallpaperCall {
    /// `wallpaper::NAME` or `wallpaper::PAINT`.
    pub op: u32,
    /// Which of its wallpapers, from 0; they are the ones before the first without a name.
    pub index: u32,
    /// `NAME`: English, zero padded.
    pub name: [u8; 24],
    /// `PAINT`: base, shadow, body, accent and light as 0xRRGGBB, or `wallpaper::OWN` in the first for its own colours.
    pub colors: [u32; 5],
    /// Decides the shapes.
    pub seed: u32,
    /// Where the movement is, 0..=65535, all the way round.
    pub phase: u32,
    pub width: u32,
    pub height: u32,
    /// `width * height` RGB565 pixels.
    pub frame: *mut u16,
    /// Memory to work in, on 8 bytes, with any contents.
    pub work: *mut u8,
    pub work_len: u32,
}

pub mod wallpaper {
    pub const NAME: u32 = 0;
    pub const PAINT: u32 = 1;
    pub const OWN: u32 = u32::MAX;
}

/// The entry of an extension; the argument is a `WallpaperCall` for a wallpaper.
pub type ExtEntry = unsafe extern "C" fn(call: *mut core::ffi::c_void) -> i32;
