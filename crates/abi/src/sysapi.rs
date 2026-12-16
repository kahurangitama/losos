//! The System API table handed to every app. Apps never touch hardware directly.
//! Every function takes `ctx` first (opaque, owned by the OS). Append-only: new
//! functions go at the end and `size` lets apps detect what is available.

use core::ffi::c_void;

pub type Color = u16; // RGB565

pub const EV_NONE: u16 = 0;
pub const EV_KEY_DOWN: u16 = 1;
pub const EV_KEY_UP: u16 = 2;
pub const EV_TIMER: u16 = 3;
/// OS asks the app to return from its entry point (End key / low memory).
pub const EV_QUIT: u16 = 4;

pub mod key {
    pub const UP: u16 = 1;
    pub const DOWN: u16 = 2;
    pub const LEFT: u16 = 3;
    pub const RIGHT: u16 = 4;
    pub const OK: u16 = 5;
    pub const SOFT_L: u16 = 6;
    pub const SOFT_R: u16 = 7;
    pub const CALL: u16 = 8;
    pub const END: u16 = 9;
    pub const STAR: u16 = 10;
    pub const POUND: u16 = 11;
    /// Side/special keys (matrix idx 30/31, vendor codes 0x2f/0x1d; which is camera and which is FM is unconfirmed).
    pub const EXT_A: u16 = 12;
    pub const EXT_B: u16 = 13;
    /// Digits '0'..='9' are DIGIT0 + n.
    pub const DIGIT0: u16 = 16;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Event {
    pub kind: u16,
    pub key: u16,
    pub arg: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ScreenInfo {
    pub width: u16,
    pub height: u16,
    pub font_w: u8,
    pub font_h: u8,
}

#[repr(C)]
pub struct SysApi {
    pub abi_version: u16,
    /// size_of::<SysApi>() as built by the OS.
    pub size: u16,
    pub ctx: *mut c_void,

    pub log: extern "C" fn(ctx: *mut c_void, msg: *const u8, len: usize),
    pub screen_info: extern "C" fn(ctx: *mut c_void, out: *mut ScreenInfo),
    pub fill_rect: extern "C" fn(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16, c: Color),
    pub draw_text: extern "C" fn(ctx: *mut c_void, x: u16, y: u16, s: *const u8, len: usize, fg: Color, bg: Color),
    /// Wait up to `timeout_ms` (0 = poll, u32::MAX = forever). Returns 1 if `*ev` was filled.
    pub poll_event: extern "C" fn(ctx: *mut c_void, ev: *mut Event, timeout_ms: u32) -> i32,
    pub millis: extern "C" fn(ctx: *mut c_void) -> u32,
    /// Read from a file (UTF-8 path, not NUL-terminated). Returns bytes read or <0 on error.
    pub file_read: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, offset: u32, buf: *mut u8, buf_len: usize) -> i32,

    // ---- appended in the same ABI version: apps must check `size` before using these ----
    /// Copy an RGB565 image (row-major, `w*h` pixels) to the screen at (x, y). Clipped to the screen.
    pub blit: extern "C" fn(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16, px: *const u16),
    /// Enumerate regular files in a directory: copies the name of entry `index` into `name`
    /// (up to `name_cap` bytes, no NUL) and stores its size in `*size`. Returns the name length,
    /// or <0 if `index` is past the end / the directory does not exist.
    pub dir_entry: extern "C" fn(ctx: *mut c_void, dir: *const u8, dir_len: usize, index: u32, name: *mut u8, name_cap: usize, size: *mut u32) -> i32,
    /// Like `dir_entry` but includes sub-directories and reports a type: `*flags` bit 0 = directory.
    pub dir_list: extern "C" fn(ctx: *mut c_void, dir: *const u8, dir_len: usize, index: u32, name: *mut u8, name_cap: usize, size: *mut u32, flags: *mut u32) -> i32,
}

/// Signature of an app entry point. Return value is the exit code.
/// `launch_uri` is a NUL-terminated intent URI (`""` when started from the menu). Apps written against the
/// one-argument form keep working: the extra register is ignored under the C ABI.
pub type AppEntry = extern "C" fn(api: *const SysApi, launch_uri: *const u8) -> i32;
