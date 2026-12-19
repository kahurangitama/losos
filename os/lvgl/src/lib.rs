//! Safe wrapper over the LVGL shim (`c/shim.c`). Single display, single thread.
#![no_std]

use core::ffi::{c_char, c_void};
use core::ptr::{addr_of, addr_of_mut};
use sc_hal::{Display, Rows};

pub const W: u16 = 240;
pub const H: u16 = 320;
/// Largest draw buffer, in lines. [`Ui::set_buffer_lines`] can use less.
pub const MAX_LINES: usize = 320;

type Raw = *mut c_void;

extern "C" {
    fn ui_init(w: i32, h: i32, buf: *mut u16, bytes: u32);
    fn ui_set_buffer(buf: *mut u16, bytes: u32);
    fn ui_set_direct(buf1: *mut u16, buf2: *mut u16, bytes: u32);
    fn ui_run() -> u32;
    fn ui_refresh_now();
    fn ui_animating() -> i32;
    fn ui_screen() -> Raw;
    fn ui_clean(o: Raw);
    fn ui_invalidate(o: Raw);
    fn ui_box(p: Raw, x: i32, y: i32, w: i32, h: i32) -> Raw;
    fn ui_fill(o: Raw, rgb: u32, opa: i32, radius: i32);
    fn ui_gradient(o: Raw, rgb: u32);
    fn ui_border(o: Raw, rgb: u32, width: i32, opa: i32);
    fn ui_scrollable(o: Raw);
    fn ui_scroll_to(o: Raw, y: i32, anim: i32);
    fn ui_label(p: Raw, x: i32, y: i32, w: i32, font: i32, rgb: u32, align: i32, text: *const c_char) -> Raw;
    fn ui_text(o: Raw, text: *const c_char);
    fn ui_ellipsis(o: Raw, h: i32);
    fn ui_set_y(o: Raw, y: i32);
    fn ui_set_size(o: Raw, w: i32, h: i32);
    fn ui_set_pos(o: Raw, x: i32, y: i32);
    fn ui_child_count(o: Raw) -> i32;
    fn ui_slide_in(p: Raw, n: i32, dx: i32, ms: i32);
    fn ui_slide_y(o: Raw, dy: i32, ms: i32);
    fn ui_slide_children_y(p: Raw, n: i32, dy: i32, ms: i32);
    fn ui_slide_from(o: Raw, dx: i32, dy: i32, ms: i32);
    fn ui_fade_fill(o: Raw, from: i32, to: i32, ms: i32);
    fn ui_set_large_text(on: i32);
    fn ui_app_screen() -> Raw;
    fn ui_app_active() -> i32;
    fn ui_app_end();
    fn ui_image(p: Raw, w: i32, h: i32, px: *const u8) -> Raw;
    fn ui_icon(p: Raw, w: i32, h: i32, px: *const u8) -> Raw;
}

#[repr(align(32))] // cache line: it is cleaned and DMA'd from in direct mode
#[allow(dead_code)] // only used through a raw pointer
struct DrawBuf([u16; W as usize * MAX_LINES]);
static mut BUF: DrawBuf = DrawBuf([0; W as usize * MAX_LINES]);

// Both are only set for the duration of a `Ui::run` / `Ui::refresh_now` call, which is the only time LVGL calls back.
static mut TARGET: Option<*mut dyn Display> = None;
static mut NOW: u32 = 0;
// Direct mode: LVGL draws into full-screen frames, and `CHANGED` collects the rows of the frame being drawn.
static mut DIRECT: bool = false;
static mut CHANGED: Rows = Rows::NONE;
/// The frame handed to the display last (direct mode only).
static mut LAST_FRAME: *const u16 = core::ptr::null();

/// The most recently shown full frame (`W * H` RGB565 pixels), if rendering straight into framebuffers.
pub fn last_frame() -> Option<*const u16> {
    let p = unsafe { addr_of!(LAST_FRAME).read() };
    (!p.is_null()).then_some(p)
}

#[no_mangle]
extern "C" fn sc_lvgl_millis() -> u32 {
    unsafe { addr_of!(NOW).read() }
}

#[no_mangle]
extern "C" fn sc_lvgl_flush(x0: i32, y0: i32, x1: i32, y1: i32, px: *mut u16, last: i32) {
    let Some(d) = (unsafe { addr_of!(TARGET).read() }) else { return };
    if unsafe { addr_of!(DIRECT).read() } {
        // `px` is the whole frame. Areas arrive one by one; the frame is shown once the last one is drawn.
        unsafe {
            (*addr_of_mut!(CHANGED)).add(y0 as u16, y1 as u16);
            if last != 0 {
                addr_of_mut!(LAST_FRAME).write(px);
                (*d).present(px, &addr_of!(CHANGED).read());
                addr_of_mut!(CHANGED).write(Rows::NONE);
            }
        }
        return;
    }
    let n = ((x1 - x0 + 1) * (y1 - y0 + 1)) as usize;
    unsafe {
        (*d).set_window(x0 as u16, y0 as u16, x1 as u16, y1 as u16);
        (*d).write_pixels(core::slice::from_raw_parts(px, n));
    }
}

/// Draw labels created from now on with larger text, the OS's and apps' alike.
pub fn set_large_text(on: bool) {
    unsafe { ui_set_large_text(on as i32) }
}

/// The time passed to the current or most recent [`Ui::run`], in milliseconds.
pub fn now_ms() -> u32 {
    unsafe { addr_of!(NOW).read() }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Font {
    S12,
    S14,
    S16,
    S18,
    S28,
    S48,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Icons contained in the built-in Montserrat fonts.
pub mod sym {
    pub const AUDIO: &str = "\u{f001}";
    pub const LIST: &str = "\u{f00b}";
    pub const OK: &str = "\u{f00c}";
    pub const SETTINGS: &str = "\u{f013}";
    pub const HOME: &str = "\u{f015}";
    pub const VOLUME: &str = "\u{f028}";
    pub const IMAGE: &str = "\u{f03e}";
    pub const EDIT: &str = "\u{f304}";
    pub const LEFT: &str = "\u{f053}";
    pub const RIGHT: &str = "\u{f054}";
    pub const PLUS: &str = "\u{f067}";
    pub const MINUS: &str = "\u{f068}";
    pub const EYE: &str = "\u{f06e}";
    pub const DIRECTORY: &str = "\u{f07b}";
    pub const CALL: &str = "\u{f095}";
    pub const ENVELOPE: &str = "\u{f0e0}";
    pub const WIFI: &str = "\u{f1eb}";
    pub const TRASH: &str = "\u{f2ed}";
    pub const SD_CARD: &str = "\u{f7c2}";
    pub const LOOP: &str = "\u{f079}";
}

/// A widget. Valid until its screen is cleared; the shell rebuilds whole screens, so handles are never kept across that.
#[derive(Clone, Copy)]
pub struct Obj(Raw);

impl Obj {
    pub fn from_raw(raw: *mut c_void) -> Obj {
        Obj(raw)
    }
    pub fn raw(self) -> *mut c_void {
        self.0
    }
    pub fn set_y(self, y: i32) {
        unsafe { ui_set_y(self.0, y) }
    }
    pub fn child_count(self) -> usize {
        unsafe { ui_child_count(self.0) as usize }
    }
    /// Slide the first `n` children in from `dx` pixels to the side. The softkey bar and full-screen backgrounds stay.
    pub fn slide_children_in(self, n: usize, dx: i32, ms: u32) {
        unsafe { ui_slide_in(self.0, n as i32, dx, ms as i32) }
    }
    /// Like [`Obj::slide_children_in`], but vertically.
    pub fn slide_children_in_y(self, n: usize, dy: i32, ms: u32) {
        unsafe { ui_slide_children_y(self.0, n as i32, dy, ms as i32) }
    }
    /// Slide in from `dy` pixels below (or above, if negative).
    pub fn slide_in_y(self, dy: i32, ms: u32) {
        unsafe { ui_slide_y(self.0, dy, ms as i32) }
    }
    /// After `set_pos` moved the object by `(-dx, -dy)`: glide it from its old place to the new one.
    pub fn slide_from(self, dx: i32, dy: i32, ms: u32) {
        unsafe { ui_slide_from(self.0, dx, dy, ms as i32) }
    }
    /// Animate the fill opacity.
    pub fn fade_fill(self, from: u8, to: u8, ms: u32) {
        unsafe { ui_fade_fill(self.0, from as i32, to as i32, ms as i32) }
    }
    /// Delete all children.
    pub fn clear(self) {
        unsafe { ui_clean(self.0) }
    }
    /// Limit a label to height `h`; text that does not fit ends in "...".
    pub fn resize(self, w: i32, h: i32) {
        unsafe { ui_set_size(self.0, w, h) }
    }
    pub fn set_pos(self, x: i32, y: i32) {
        unsafe { ui_set_pos(self.0, x, y) }
    }
    pub fn ellipsis(self, h: i32) -> Obj {
        unsafe { ui_ellipsis(self.0, h) };
        self
    }
    /// A plain transparent rectangle.
    pub fn rect(self, x: i32, y: i32, w: i32, h: i32) -> Obj {
        Obj(unsafe { ui_box(self.0, x, y, w, h) })
    }
    pub fn fill(self, rgb: u32, radius: i32) -> Obj {
        self.fill_opa(rgb, 255, radius)
    }
    pub fn fill_opa(self, rgb: u32, opa: u8, radius: i32) -> Obj {
        unsafe { ui_fill(self.0, rgb, opa as i32, radius) };
        self
    }
    /// Vertical gradient from the fill colour to `rgb`.
    pub fn gradient(self, rgb: u32) -> Obj {
        unsafe { ui_gradient(self.0, rgb) };
        self
    }
    pub fn border(self, rgb: u32, width: i32) -> Obj {
        unsafe { ui_border(self.0, rgb, width, 255) };
        self
    }
    pub fn scrollable(self) -> Obj {
        unsafe { ui_scrollable(self.0) };
        self
    }
    pub fn scroll_to(self, y: i32, animated: bool) {
        unsafe { ui_scroll_to(self.0, y, animated as i32) }
    }
    pub fn label(self, x: i32, y: i32, w: i32, font: Font, rgb: u32, align: Align, text: &str) -> Obj {
        with_cstr(text, |t| Obj(unsafe { ui_label(self.0, x, y, w, font as i32, rgb, align as i32, t) }))
    }
    pub fn set_text(self, text: &str) {
        with_cstr(text, |t| unsafe { ui_text(self.0, t) })
    }
    /// `px` is little-endian RGB565, `w * h * 2` bytes; it must stay unchanged while the image exists. A screen can hold up
    /// to 64 images (the descriptors are reused in a ring).
    pub fn image(self, w: u16, h: u16, px: &'static [u8]) -> Obj {
        assert!(px.len() == w as usize * h as usize * 2);
        Obj(unsafe { ui_image(self.0, w as i32, h as i32, px.as_ptr()) })
    }
    /// An icon with its own shape: `w * h` RGB565 pixels followed by `w * h` alpha bytes (the layout of `sc_abi::icon_bytes`).
    /// It is blended over what is behind it; nothing clips it. Same lifetime rules and ring as `image`.
    pub fn icon_image(self, w: u16, h: u16, px: &'static [u8]) -> Obj {
        assert!(px.len() == w as usize * h as usize * 3);
        Obj(unsafe { ui_icon(self.0, w as i32, h as i32, px.as_ptr()) })
    }
}

fn with_cstr<R>(s: &str, f: impl FnOnce(*const c_char) -> R) -> R {
    let mut buf = [0u8; 128];
    let mut n = s.len().min(buf.len() - 1);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    buf[..n].copy_from_slice(&s.as_bytes()[..n]);
    f(buf.as_ptr() as *const c_char)
}

/// The LVGL instance.
pub struct Ui(());

impl Ui {
    /// # Safety
    /// Call once per process; LVGL state is global.
    pub unsafe fn init() -> Ui {
        ui_init(W as i32, H as i32, addr_of_mut!(BUF) as *mut u16, (W as u32) * 40 * 2);
        Ui(())
    }
    /// Render into `fb` and the internal buffer alternately and hand finished frames to [`Display::present`]: no copy,
    /// and the next frame is drawn while the previous one is still on its way to the panel.
    ///
    /// # Safety
    /// `fb` must be the display's `W * H` framebuffer (see [`Display::framebuffer`]), with no transfer running.
    pub unsafe fn render_direct(&mut self, fb: *mut u16) {
        addr_of_mut!(DIRECT).write(true);
        addr_of_mut!(CHANGED).write(Rows::NONE);
        ui_set_direct(addr_of_mut!(BUF) as *mut u16, fb, W as u32 * H as u32 * 2);
        self.invalidate();
    }
    /// Render into the internal buffer, `lines` at a time, and copy the result to the display.
    pub fn set_buffer_lines(&mut self, lines: usize) {
        unsafe { addr_of_mut!(DIRECT).write(false) };
        let lines = lines.clamp(1, MAX_LINES);
        unsafe { ui_set_buffer(addr_of_mut!(BUF) as *mut u16, (W as usize * lines * 2) as u32) }
    }
    pub fn screen(&self) -> Obj {
        Obj(unsafe { ui_screen() })
    }
    /// Remove every widget from the screen.
    pub fn clear(&mut self) -> Obj {
        let s = self.screen();
        unsafe { ui_clean(s.0) };
        s
    }
    /// Redraw everything on the next run (e.g. after an app drew over the screen).
    pub fn invalidate(&mut self) {
        unsafe { ui_invalidate(ui_screen()) }
    }
    pub fn animating(&self) -> bool {
        unsafe { ui_animating() != 0 }
    }
    fn with_target(d: &mut dyn Display, now_ms: u32, f: impl FnOnce()) {
        // SAFETY: the lifetime is erased only until the end of this call, after which TARGET is cleared.
        unsafe {
            let p: *mut dyn Display = core::mem::transmute::<&mut dyn Display, &'static mut dyn Display>(d);
            addr_of_mut!(TARGET).write(Some(p));
            addr_of_mut!(NOW).write(now_ms);
            f();
            addr_of_mut!(TARGET).write(None);
        }
    }
    /// Advance animations and draw whatever changed into `d` (without presenting it).
    pub fn run(&mut self, d: &mut dyn Display, now_ms: u32) {
        Self::with_target(d, now_ms, || unsafe {
            ui_run();
        })
    }
    /// Draw invalidated areas right now, ignoring the refresh period (benchmarks, screenshots).
    pub fn refresh_now(&mut self, d: &mut dyn Display, now_ms: u32) {
        Self::with_target(d, now_ms, || unsafe { ui_refresh_now() })
    }
}

/// libgcc helper LVGL's allocator needs; compiler-builtins does not provide it.
#[cfg(target_os = "none")]
#[no_mangle]
extern "C" fn __ffssi2(x: u32) -> i32 {
    if x == 0 {
        0
    } else {
        x.trailing_zeros() as i32 + 1
    }
}

/// The screen of the running app (see `ui_app_screen` in the shim).
pub mod app {
    use super::*;

    pub fn screen() -> Obj {
        Obj(unsafe { ui_app_screen() })
    }
    pub fn active() -> bool {
        unsafe { ui_app_active() != 0 }
    }
    pub fn end() {
        unsafe { ui_app_end() }
    }
    pub fn pump(d: &mut dyn Display, now_ms: u32) {
        Ui::with_target(d, now_ms, || unsafe {
            ui_run();
        })
    }
}
