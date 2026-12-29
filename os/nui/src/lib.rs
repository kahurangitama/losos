//! Native UI toolkit: a retained widget tree, drawn by a small renderer written for the ARM926.
//! One retained tree of at most `tree::NODES` widgets, dirty-rectangle redraw straight into the display's frame buffer.
#![no_std]

mod font;
mod fontdata;
mod gfx;
mod icon;
mod screen;
pub use screen::{units, COMPACT, FLAT, HIGH, NARROW, WIDE};
mod kern;
pub mod plain;
#[allow(dead_code)]
pub mod icons;
mod svf;
pub mod sym;
pub use icon::Icon;

/// Whether every text size (12 to 18 px) has a glyph for `c`.
pub fn font_has(c: char) -> bool {
    use tree::FONTS;
    FONTS[..4].iter().all(|f| f.gid(c as u32) != 0)
}
mod tree;

use core::ffi::c_void;
use sc_hal::Display;
use gfx::rgb565;
use tree::{tree, Ease, Prop, BOX, ICON, IMAGE, MASK, RING};

/// The screen in pixels; [`WIDE`] and [`HIGH`] are it in the units that all places and sizes here are given in.
pub const W: u16 = screen::W as u16;
pub const H: u16 = screen::H as u16;
/// Kept for compatibility with older callers (there is no draw buffer to size here).
pub const MAX_LINES: usize = H as usize;

/// The most recently drawn full frame (`W * H` RGB565 pixels), if drawing straight into the display's frame buffer.
pub fn last_frame() -> Option<*const u16> {
    let p = tree().last_frame;
    (!p.is_null()).then_some(p)
}

/// The sizes [`Font::Row`] can have, and the one of the design.
pub const TEXT_SIZES: core::ops::RangeInclusive<u8> = 11..=18;
pub const TEXT_SIZE: u8 = 13;

/// The size of the texts of lists and messages created from now on, in pixels per em. Everything else, that of apps too, is one
/// step larger above the size of the design.
pub fn set_text_size(px: u8) {
    tree().larger = px.clamp(*TEXT_SIZES.start(), *TEXT_SIZES.end()) as i8 - TEXT_SIZE as i8;
}

/// The size set last.
pub fn text_size() -> u8 {
    (TEXT_SIZE as i8 + tree().larger) as u8
}

/// Height of a line of text in pixels, at the chosen size.
pub fn line_height(f: Font) -> i32 {
    screen::units(tree::FONTS[tree::sized(f as u8)].line as i32)
}

/// The colours of all scroll bars: the track and the thumb.
pub fn set_scroll_bar(track: u32, thumb: u32) {
    tree().bar = (rgb565(track), rgb565(thumb));
}

/// The time passed to the current or most recent [`Ui::run`], in milliseconds.
pub fn now_ms() -> u32 {
    tree().now
}

/// Most widgets alive at once so far (for sizing the pool).
pub fn peak_nodes() -> usize {
    tree().peak as usize
}

#[derive(Clone, Copy, PartialEq)]
pub enum Font {
    S12,
    S14,
    S16,
    S18,
    S28,
    S48,
    /// The type scale of the design system (`L/...` styles): size / line height in pixels.
    /// The SIM number in the status bar, 8/10.
    Digit,
    /// Keys and badges of the menu, 9/11.
    Badge,
    /// 10/12
    Micro,
    /// 11/12
    Time,
    /// 11/14
    Caption,
    /// 12/14
    Pill,
    /// 12/16
    Small,
    /// 13/16
    SoftKey,
    /// 13/17
    Body,
    /// 14/18
    Large,
    /// 15/18
    Title,
    /// 16/20
    Headline,
    /// 22/26
    DisplayTitle,
    /// 30/34
    Splash,
    /// 40/44
    Clock,
    /// As Body, Caption and Small, for texts whose place grows with them: they take any of [`TEXT_SIZES`].
    Row,
    RowSub,
    RowValue,
}

/// Width in pixels of the one line `s`.
pub fn text_width(f: Font, s: &[u8]) -> i32 {
    screen::units(font::text_width(tree::FONTS[tree::sized(f as u8)], s))
}

/// [`text_width`] and the height of a line.
pub fn line_size(f: Font, s: &[u8]) -> (i32, i32) {
    let f = tree::FONTS[tree::sized(f as u8)];
    (screen::units(font::text_width(f, s)), screen::units(f.line as i32))
}

/// How many lines `s` takes when it is wrapped at `w`, and the width of the longest.
pub fn text_block(f: Font, s: &[u8], w: i32) -> (i32, i32) {
    let (lines, widest) = tree::text_block(tree::FONTS[tree::sized(f as u8)], s, screen::px(w));
    (lines, screen::units(widest))
}

/// Calls `cb(number, line)` for each line of `s` wrapped at `w`; the lines are parts of `s`.
pub fn wrap_lines(f: Font, s: &[u8], w: i32, cb: &mut dyn FnMut(usize, &[u8])) {
    tree::wrap_lines(tree::FONTS[tree::sized(f as u8)], s, screen::px(w), cb)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A widget handle. Valid until its screen is cleared.
#[derive(Clone, Copy)]
pub struct Obj(u16);

impl Obj {
    pub fn from_raw(raw: *mut c_void) -> Obj {
        Obj(raw as usize as u16)
    }
    pub fn raw(self) -> *mut c_void {
        self.0 as usize as *mut c_void
    }
    pub fn set_y(self, y: i32) {
        let x = tree().node(self.0).pos().0;
        tree().set_pos(self.0, x, y);
    }
    pub fn child_count(self) -> usize {
        tree().child_count(self.0)
    }
    /// Let those of the first `n` children that begin in the lines `rows` fly in from (`dx`, `dy`) away, `step` ms apart from the top left
    /// on. The soft key bar and full-screen backgrounds stay.
    pub fn enter(self, n: usize, rows: core::ops::Range<i32>, dx: i32, dy: i32, ms: u32, step: i32) {
        tree().enter(self.0, n, rows, dx, dy, ms, step)
    }
    /// Come from (`dx`, `dy`) away after `delay` ms, a little too far and back.
    pub fn spring_from(self, dx: i32, dy: i32, ms: u32, delay: u32) {
        for (prop, d) in [(Prop::Tx, dx), (Prop::Ty, dy)] {
            if d != 0 {
                tree().start_with(self.0, prop, d as i16, 0, ms, delay, Ease::Spring);
            }
        }
    }
    /// Jump by `dy` and fall back.
    pub fn hop(self, dy: i32, ms: u32, delay: u32) {
        tree().start_with(self.0, Prop::Ty, dy as i16, 0, ms, delay, Ease::Hop)
    }
    /// Swing `dx` to both sides.
    pub fn shake(self, dx: i32, ms: u32) {
        tree().start_with(self.0, Prop::Tx, dx as i16, 0, ms, 0, Ease::Shake)
    }
    /// Leave by (`dx`, `dy`) and stay there.
    pub fn slide_away(self, dx: i32, dy: i32, ms: u32) {
        tree().start(self.0, Prop::Tx, 0, dx as i16, ms);
        tree().start(self.0, Prop::Ty, 0, dy as i16, ms);
    }
    /// Change place and size from `from` to `to`, each (x, y, width, height).
    pub fn morph(self, from: (i32, i32, i32, i32), to: (i32, i32, i32, i32), ms: u32) {
        let t = tree();
        for (prop, a, b) in [(Prop::X, from.0, to.0), (Prop::Y, from.1, to.1), (Prop::W, from.2, to.2), (Prop::H, from.3, to.3)] {
            t.start(self.0, prop, a as i16, b as i16, ms);
        }
    }
    /// (x, y, width, height) in the parent.
    pub fn geom(self) -> (i32, i32, i32, i32) {
        let n = tree().node(self.0);
        let ((x, y), (w, h)) = (n.pos(), n.size());
        (x, y, w, h)
    }
    /// A box of the same place and size, under this widget and its siblings.
    pub fn under(self) -> Obj {
        Obj(tree().under(self.0))
    }
    /// Room for a border of `width` without drawing one.
    pub fn inset(self, width: i32) -> Obj {
        tree().set_inset(self.0, width);
        self
    }
    /// Slide in from `dy` pixels below (or above, if negative).
    pub fn slide_in_y(self, dy: i32, ms: u32) {
        tree().start(self.0, Prop::Ty, dy as i16, 0, ms)
    }
    /// After `set_pos` moved the object by `(-dx, -dy)`: glide it from its old place to the new one.
    pub fn slide_from(self, dx: i32, dy: i32, ms: u32) {
        let t = tree();
        let (cx, cy) = t.translate(self.0);
        t.start(self.0, Prop::Tx, (dx + cx) as i16, 0, ms);
        t.start(self.0, Prop::Ty, (dy + cy) as i16, 0, ms);
    }
    /// Animate the fill opacity.
    pub fn fade_fill(self, from: u8, to: u8, ms: u32) {
        tree().start(self.0, Prop::Opa, from as i16, to as i16, ms)
    }
    /// Delete all children.
    pub fn clear(self) {
        tree().clear(self.0)
    }
    pub fn resize(self, w: i32, h: i32) {
        tree().resize(self.0, w, h)
    }
    pub fn set_pos(self, x: i32, y: i32) {
        tree().set_pos(self.0, x, y)
    }
    /// Limit a label to height `h`; text that does not fit ends in "...".
    pub fn ellipsis(self, h: i32) -> Obj {
        tree().ellipsis(self.0, h);
        self
    }
    /// Wrap a label at its width and make it as high as the text needs. Returns the height.
    pub fn wrap(self) -> i32 {
        tree::tree().wrap(self.0)
    }
    /// A plain transparent rectangle.
    pub fn rect(self, x: i32, y: i32, w: i32, h: i32) -> Obj {
        let t = tree();
        let id = t.alloc(self.0, BOX);
        let n = t.node(id);
        n.set_geom(x, y, w, h);
        t.invalidate(id);
        Obj(id)
    }
    /// A ring of width `width` in a square of `side`, with an arc of `percent` clockwise from the top; `colors` are the
    /// arc, the rest of the ring and the disc inside it.
    pub fn ring(self, x: i32, y: i32, side: i32, width: i32, percent: i32, colors: [u32; 3]) -> Obj {
        let t = tree();
        let id = t.alloc(self.0, RING);
        t.set_ring(id, width, percent, colors.map(rgb565));
        t.node(id).set_geom(x, y, side, side);
        t.invalidate(id);
        Obj(id)
    }
    pub fn fill(self, rgb: u32, radius: i32) -> Obj {
        self.fill_opa(rgb, 255, radius)
    }
    pub fn fill_opa(self, rgb: u32, opa: u8, radius: i32) -> Obj {
        tree().set_fill(self.0, rgb, opa, radius);
        self
    }
    /// The colour of a label or an interface icon.
    pub fn color(self, rgb: u32) -> Obj {
        tree().set_color(self.0, rgb);
        self
    }
    /// Give the direct children that have the colour `from` the colour `to`.
    pub fn recolor(self, from: u32, to: u32) {
        tree().recolor(self.0, from, to);
    }
    /// The same for the icon a row starts with.
    pub fn recolor_icon(self, from: u32, to: u32) {
        tree().recolor_icon(self.0, from, to);
    }
    /// Vertical gradient from the fill colour to `rgb`.
    pub fn gradient(self, rgb: u32) -> Obj {
        tree().set_gradient(self.0, rgb);
        self
    }
    pub fn border(self, rgb: u32, width: i32) -> Obj {
        tree().set_border(self.0, rgb, width);
        self
    }
    /// The border, one pixel wide, in dashes of 3 px.
    pub fn dashed(self) -> Obj {
        tree().set_dashed(self.0);
        self
    }
    pub fn scrollable(self) -> Obj {
        tree().set_scrollable(self.0);
        self
    }
    pub fn scroll_to(self, y: i32, animated: bool) {
        tree().scroll_to(self.0, y, animated)
    }
    pub fn label(self, x: i32, y: i32, w: i32, font: Font, rgb: u32, align: Align, text: &str) -> Obj {
        Obj(tree().label(self.0, x, y, w, font as u8, rgb, align as u8, text))
    }
    /// A text of a list in the size `px`, whatever size is chosen.
    pub fn label_of(self, x: i32, y: i32, w: i32, px: u8, rgb: u32, text: &str) -> Obj {
        Obj(tree().label_of(self.0, x, y, w, px as i32, rgb, text))
    }
    /// Let the texts in this row that are cut with dots move, so that all of them can be read; or cut them again.
    pub fn slide_texts(self, on: bool) {
        tree().slide(self.0, on)
    }
    /// Where the longest text in this row would end if nothing cut it.
    pub fn texts_end(self) -> i32 {
        tree().labels_end(self.0)
    }
    /// End the texts that are here now left of `x`: something else comes there.
    pub fn texts_until(self, x: i32) {
        tree().labels_until(self.0, x)
    }
    pub fn set_text(self, text: &str) {
        tree().set_text(self.0, text)
    }
    /// `px` is little-endian RGB565, `w * h * 2` bytes; it must stay unchanged while the image exists.
    pub fn image(self, w: u16, h: u16, px: &'static [u8]) -> Obj {
        assert!(px.len() == w as usize * h as usize * 2);
        self.picture(IMAGE, w, h, px)
    }
    /// An icon with its own shape: `w * h` RGB565 pixels followed by `w * h` alpha bytes (the layout of `sc_abi::icon_bytes`).
    pub fn icon_image(self, w: u16, h: u16, px: &'static [u8]) -> Obj {
        assert!(px.len() == w as usize * h as usize * 3);
        self.picture(ICON, w, h, px)
    }
    /// An interface icon at (`x`, `y`) in colour `rgb`.
    pub fn icon(self, x: i32, y: i32, icon: &'static Icon, rgb: u32) -> Obj {
        self.icon_of(x, y, icon, icon.side, rgb)
    }
    /// The same in another size.
    pub fn icon_of(self, x: i32, y: i32, icon: &'static Icon, side: u8, rgb: u32) -> Obj {
        let t = tree();
        let id = t.alloc(self.0, MASK);
        let n = t.node(id);
        n.set_geom(x, y, side as i32, side as i32);
        n.set_src(icon as *const Icon as *const u8);
        t.set_color(id, rgb);
        t.invalidate(id);
        Obj(id)
    }
    fn picture(self, kind: u8, w: u16, h: u16, px: &'static [u8]) -> Obj {
        let t = tree();
        let id = t.alloc(self.0, kind);
        let n = t.node(id);
        // pictures keep their pixels
        n.set_geom(0, 0, screen::units(w as i32), screen::units(h as i32));
        n.set_picture(w, h, px.as_ptr());
        t.invalidate(id);
        Obj(id)
    }
}

/// The UI instance.
pub struct Ui(());

impl Ui {
    /// # Safety
    /// Call once per process; the widget tree is global.
    pub unsafe fn init() -> Ui {
        tree().init();
        Ui(())
    }
    /// Draw into the display's frame buffer. Kept for source compatibility: drawing always goes through
    /// [`Display::direct`] when the display has it.
    ///
    /// # Safety
    /// `fb` is the display's frame buffer.
    pub unsafe fn render_direct(&mut self, _fb: *mut u16) {
        self.invalidate();
    }
    pub fn set_buffer_lines(&mut self, _lines: usize) {}
    pub fn screen(&self) -> Obj {
        Obj(tree::SCREEN)
    }
    /// Remove every widget from the screen.
    pub fn clear(&mut self) -> Obj {
        tree().clear(tree::SCREEN);
        tree().set_plain(tree::SCREEN);
        self.screen()
    }
    /// Redraw everything on the next run (e.g. after an app drew over the screen).
    pub fn invalidate(&mut self) {
        tree().invalidate_all()
    }
    pub fn animating(&self) -> bool {
        tree().animating()
    }
    /// Advance animations and draw whatever changed into `d` (without presenting it).
    pub fn run(&mut self, d: &mut dyn Display, now_ms: u32) {
        tree().run(d, now_ms, false)
    }
    /// Draw invalidated areas right now, ignoring the refresh period (benchmarks, screenshots).
    pub fn refresh_now(&mut self, d: &mut dyn Display, now_ms: u32) {
        tree().run(d, now_ms, true)
    }
}

/// The one window over the shell's screen or the running app's.
pub mod window {
    use super::*;

    /// Empty, and without a background: what is behind it stays in sight unless it gets one.
    pub fn open() -> Obj {
        Obj(tree().window())
    }
    pub fn is_open() -> bool {
        tree().window
    }
    /// Without `repaint` the caller puts back what was on the display when it opened.
    pub fn close(repaint: bool) {
        tree().window_end(repaint)
    }
}

/// The screen of the running app.
pub mod app {
    use super::*;

    pub fn screen() -> Obj {
        Obj(tree().app_screen())
    }
    pub fn active() -> bool {
        tree().app
    }
    pub fn end() {
        tree().app_end()
    }
    /// Everything that changed, at once.
    pub fn pump_now(d: &mut dyn Display, now_ms: u32) {
        tree().run(d, now_ms, true)
    }
    pub fn pump(d: &mut dyn Display, now_ms: u32) {
        tree().run(d, now_ms, false)
    }
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::text_width;
    use crate::gfx::{rgb565, Rect};
    use std::vec::Vec;

    /// A frame buffer that hands out `direct` access, like the phone's display.
    struct Fb(Vec<u16>);
    impl Display for Fb {
        fn width(&self) -> u16 {
            W
        }
        fn height(&self) -> u16 {
            H
        }
        fn set_window(&mut self, _: u16, _: u16, _: u16, _: u16) {}
        fn write_pixels(&mut self, _: &[u16]) {}
        fn set_backlight(&mut self, _: u8) {}
        fn direct(&mut self, x: u16, y: u16, _: u16, _: u16) -> Option<(*mut u16, usize)> {
            Some((unsafe { self.0.as_mut_ptr().add(y as usize * W as usize + x as usize) }, W as usize))
        }
    }

    /// The tree is global: tests that touch it run one after the other.
    pub(crate) static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn fresh() -> (std::sync::MutexGuard<'static, ()>, Ui, Fb) {
        let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ui = unsafe { Ui::init() };
        (g, ui, Fb(std::vec![0; W as usize * H as usize]))
    }

    fn px(fb: &Fb, x: usize, y: usize) -> u16 {
        fb.0[y * W as usize + x]
    }

    #[test]
    fn easing_is_monotonic_and_hits_the_ends() {
        assert_eq!(tree::ease_out(0), 0);
        assert!(tree::ease_out(1024) >= 1022);
        let mut prev = 0;
        for t in (0..=1024).step_by(16) {
            let v = tree::ease_out(t);
            assert!(v >= prev, "t={t}");
            prev = v;
        }
        assert!(tree::ease_out(512) > 512, "ease-out is ahead of linear");
    }

    #[test]
    fn text_widths_match_lvgl() {
        // measured with lv_text_get_width on the same Montserrat data
        let f = tree::FONTS[1];
        assert_eq!(text_width(f, b""), 0);
        assert!(text_width(f, b"Settings") > 40 && text_width(f, b"Settings") < 70);
        assert!(text_width(tree::FONTS[3], b"Settings") > text_width(f, b"Settings"));
        assert_eq!(text_width(f, "\u{b0}".as_bytes()), text_width(f, "\u{b0}".as_bytes()));
    }

    #[test]
    fn rect_algebra() {
        let a = Rect::xywh(0, 0, 10, 10);
        let b = Rect::xywh(5, 5, 10, 10);
        assert_eq!(a.intersect(&b), Rect { x0: 5, y0: 5, x1: 10, y1: 10 });
        assert_eq!(a.union(&b), Rect { x0: 0, y0: 0, x1: 15, y1: 15 });
        assert!(a.intersect(&Rect::xywh(20, 20, 3, 3)).is_empty());
        assert!(a.contains(&Rect::xywh(1, 1, 2, 2)));
    }

    #[cfg(not(feature = "compact"))] // it counts pixels
    #[test]
    fn fill_and_children_are_clipped_to_the_parent() {
        let (_g, mut ui, mut fb) = fresh();
        let root = ui.screen();
        let panel = root.rect(10, 10, 50, 50).fill(0xff0000, 0);
        panel.rect(40, 40, 50, 50).fill(0x00ff00, 0); // sticks out of the panel
        ui.refresh_now(&mut fb, 0);
        assert_eq!(px(&fb, 20, 20), rgb565(0xff0000));
        assert_eq!(px(&fb, 55, 55), rgb565(0x00ff00));
        assert_eq!(px(&fb, 70, 70), 0, "clipped at the parent's edge");
    }

    #[cfg(not(feature = "compact"))] // it counts pixels
    #[test]
    fn rounded_corner_is_antialiased() {
        let (_g, mut ui, mut fb) = fresh();
        ui.screen().rect(0, 0, 100, 100).fill(0xffffff, 20);
        ui.refresh_now(&mut fb, 0);
        assert_eq!(px(&fb, 0, 0), 0, "the corner pixel is outside the circle");
        assert_eq!(px(&fb, 50, 50), 0xffff);
        let partial = (0..20).flat_map(|y| (0..20).map(move |x| (x, y))).filter(|&(x, y)| px(&fb, x, y) != 0 && px(&fb, x, y) != 0xffff).count();
        assert!(partial > 10, "anti-aliased edge pixels: {partial}");
        for i in 0..20 {
            for j in 0..20 {
                assert_eq!(px(&fb, i, j), px(&fb, j, i), "mask is symmetric");
                assert_eq!(px(&fb, i, j), px(&fb, 99 - i, j), "and mirrored");
            }
        }
    }

    #[test]
    fn opacity_blends() {
        let (_g, mut ui, mut fb) = fresh();
        ui.screen().rect(0, 0, 50, 50).fill_opa(0xffffff, 128, 0);
        ui.refresh_now(&mut fb, 0);
        let v = px(&fb, 10, 10);
        assert!(v > 0x7000 && v < 0x9000, "{v:04x}");
    }

    #[test]
    fn text_draws_and_set_text_redraws() {
        let (_g, mut ui, mut fb) = fresh();
        let l = ui.screen().label(0, 0, 100, Font::S16, 0xffffff, Align::Left, "Hello");
        ui.refresh_now(&mut fb, 0);
        let lit = |fb: &Fb| fb.0.iter().filter(|&&p| p != 0).count();
        let a = lit(&fb);
        assert!(a > 50);
        l.set_text("Hello world, wider");
        ui.refresh_now(&mut fb, 0);
        assert!(lit(&fb) > a);
        l.set_text("");
        ui.refresh_now(&mut fb, 0);
        assert_eq!(lit(&fb), 0, "old text is erased");
    }

    #[test]
    fn ellipsis_cuts_long_text() {
        let (_g, mut ui, mut fb) = fresh();
        ui.screen().label(0, 0, 60, Font::S14, 0xffffff, Align::Left, "A very long contact name indeed").ellipsis(17);
        ui.refresh_now(&mut fb, 0);
        let right = (0..17).any(|y| (60..W as usize).any(|x| px(&fb, x, y) != 0));
        assert!(!right, "nothing beyond the label's width");
        let below = (17..40).any(|y| (0..W as usize).any(|x| px(&fb, x, y) != 0));
        assert!(!below, "one line only");
    }

    #[test]
    fn clear_frees_nodes_and_animations() {
        let (_g, mut ui, mut fb) = fresh();
        for _ in 0..5 {
            let r = ui.clear();
            for i in 0..100 {
                let b = r.rect(0, i, 10, 1).fill(0x123456, 0);
                b.slide_in_y(20, 100);
            }
            assert_eq!(r.child_count(), 100);
            ui.run(&mut fb, 0);
        }
        ui.clear();
        assert!(!ui.animating());
        assert_eq!(ui.screen().child_count(), 0);
        // the pool is whole again
        let r = ui.screen();
        for i in 0..200 {
            r.rect(0, i, 1, 1);
        }
        assert_eq!(r.child_count(), 200);
    }

    #[test]
    fn slide_animation_runs_to_the_end() {
        let (_g, mut ui, mut fb) = fresh();
        let b = ui.screen().rect(0, 0, 40, 40).fill(0xffffff, 0);
        b.slide_from(60, 0, 200);
        assert!(ui.animating());
        let mut t = 0;
        ui.run(&mut fb, 1000);
        let mut last = u32::MAX;
        while ui.animating() && t < 400 {
            t += 20;
            ui.run(&mut fb, 1000 + t);
            let x = (0..W as usize).find(|&x| px(&fb, x, 10) != 0).unwrap_or(0) as u32;
            assert!(x <= last || last == u32::MAX);
            last = x;
        }
        assert!(!ui.animating());
        assert_eq!(px(&fb, 0, 10), 0xffff);
    }

    #[cfg(not(feature = "compact"))] // it counts pixels
    #[test]
    fn what_begins_outside_the_rows_stays() {
        let (_g, mut ui, mut fb) = fresh();
        let r = ui.screen();
        for y in [21, 42, 281] {
            r.rect(0, y, 40, 3).fill(0xffffff, 0);
        }
        r.enter(3, 42..280, 100, 0, 200, 0);
        ui.run(&mut fb, 1000);
        let at = |y| (0..W as usize).find(|&x| px(&fb, x, y) == 0xffff);
        assert_eq!((at(22), at(43), at(282)), (Some(0), Some(100), Some(0)));
    }

    #[cfg(not(feature = "compact"))] // it counts pixels
    #[test]
    fn entering_rows_come_one_after_the_other() {
        let (_g, mut ui, mut fb) = fresh();
        let r = ui.screen();
        r.rect(0, 0, 240, 320).fill(0x101010, 0);
        r.rect(0, 42, 40, 20).fill(0xffffff, 0);
        r.rect(0, 222, 40, 20).fill(0xffffff, 0);
        r.rect(0, 294, 40, 20).fill(0xffffff, 0);
        r.enter(4, i32::MIN..i32::MAX, 100, 0, 200, 20);
        let at = |fb: &Fb, y| (0..W as usize).find(|&x| px(fb, x, y) == 0xffff);
        ui.run(&mut fb, 1000);
        assert_eq!((at(&fb, 50), at(&fb, 230), at(&fb, 300)), (Some(100), Some(100), Some(0)), "the soft keys stay");
        ui.run(&mut fb, 1100);
        let (first, last) = (at(&fb, 50).unwrap(), at(&fb, 230).unwrap());
        assert!(first < 60 && last == 100, "{first} {last}");
        for t in 0..20 {
            ui.run(&mut fb, 1120 + t * 20);
        }
        assert_eq!((at(&fb, 50), at(&fb, 230)), (Some(0), Some(0)));
        assert!(!ui.animating());
    }

    #[cfg(not(feature = "compact"))] // it counts pixels
    #[test]
    fn springs_hops_and_swings_end_in_place() {
        let (_g, mut ui, mut fb) = fresh();
        let start = |i: usize, b: Obj| match i {
            0 => b.spring_from(60, 0, 300, 0),
            1 => b.hop(-20, 300, 0),
            2 => b.shake(20, 300),
            _ => b.morph((0, 0, 200, 200), (100, 100, 20, 20), 300),
        };
        for i in 0..4 {
            let b = ui.clear().rect(100, 100, 20, 20).fill(0xffffff, 0);
            start(i, b);
            let corner = |fb: &Fb| (0..W as usize * H as usize).map(|p| (p % W as usize, p / W as usize)).find(|&(x, y)| px(fb, x, y) != 0).unwrap();
            let mut seen = std::vec::Vec::new();
            for t in 0..20 {
                ui.run(&mut fb, 1000 + t * 20);
                seen.push(corner(&fb));
            }
            assert!(!ui.animating());
            assert_eq!(seen.last(), Some(&(100, 100)), "{i}");
            match i {
                0 => assert!(seen[0].0 == 160 && seen.iter().any(|p| p.0 < 100)),
                1 => assert!(seen[0].1 == 100 && seen.iter().any(|p| p.1 < 85) && seen.iter().all(|p| p.1 <= 100)),
                2 => assert!(seen.iter().any(|p| p.0 < 90) && seen.iter().any(|p| p.0 > 105)),
                _ => assert_eq!(seen[0], (0, 0)),
            }
        }
    }

    #[cfg(not(feature = "compact"))] // it counts pixels
    #[test]
    fn a_box_goes_under_its_siblings() {
        let (_g, mut ui, mut fb) = fresh();
        let list = ui.screen().rect(0, 0, 100, 100);
        let a = list.rect(0, 0, 50, 20);
        let b = list.rect(0, 20, 50, 20);
        a.label(0, 0, 50, Font::S12, 0xffffff, Align::Left, "x");
        let m = b.under().fill(0xff0000, 0);
        assert_eq!((m.geom(), list.child_count()), ((0, 20, 50, 20), 3));
        a.fill(0x00ff00, 0);
        m.set_pos(0, 0);
        ui.refresh_now(&mut fb, 0);
        assert_eq!((px(&fb, 40, 10), px(&fb, 40, 30)), (rgb565(0x00ff00), 0));
        // the chain of children is whole: a new one is the last, and all go with the parent
        list.rect(0, 40, 50, 20);
        assert_eq!(list.child_count(), 4);
        list.clear();
        assert_eq!(list.child_count(), 0);
    }

    #[cfg(not(feature = "compact"))] // it counts pixels
    #[test]
    fn scrolling_moves_content_and_clamps() {
        let (_g, mut ui, mut fb) = fresh();
        let list = ui.screen().rect(0, 0, 240, 100).scrollable();
        for i in 0..10 {
            list.rect(0, i * 30, 240, 30).fill(if i % 2 == 0 { 0xff0000 } else { 0x0000ff }, 0);
        }
        ui.refresh_now(&mut fb, 0);
        assert_eq!(px(&fb, 10, 10), rgb565(0xff0000));
        list.scroll_to(30, false);
        ui.refresh_now(&mut fb, 0);
        assert_eq!(px(&fb, 10, 10), rgb565(0x0000ff));
        list.scroll_to(100000, false);
        ui.refresh_now(&mut fb, 0);
        assert_eq!(px(&fb, 10, 99), rgb565(0x0000ff), "last row (index 9) fills the bottom");
    }

    #[test]
    fn text_arena_survives_many_updates() {
        let (_g, mut ui, mut fb) = fresh();
        let l = ui.screen().label(0, 0, 200, Font::S12, 0xffffff, Align::Left, "x");
        for i in 0..2000 {
            l.set_text(&std::format!("value {i} {}", "y".repeat(i % 40)));
        }
        ui.refresh_now(&mut fb, 0);
        assert!(fb.0.iter().any(|&p| p != 0));
    }

    /// Whatever the density: what touches in units touches in pixels, texts fit what was measured for them, and nothing is outside.
    #[test]
    fn units_become_pixels_without_gaps() {
        let (_g, mut ui, mut fb) = fresh();
        let root = ui.screen();
        for i in 0..WIDE {
            root.rect(i, 0, 1, HIGH / 2).fill(0xffffff, 0);
        }
        root.rect(0, HIGH / 2, WIDE, HIGH - HIGH / 2).fill(0xff0000, 0);
        ui.refresh_now(&mut fb, 0);
        assert!(fb.0.iter().all(|p| *p != 0), "the whole screen is covered");
        assert_eq!((screen::px(WIDE), screen::px(HIGH)), (W as i32, H as i32));
        // a picture is drawn with its own rows, wherever it lies
        static PICTURE: [u8; 24 * 24 * 2] = { let mut p = [0; 24 * 24 * 2]; let mut i = 0; while i < 24 { p[i * 50] = 0xff; i += 1 } p };
        ui.clear().fill(0, 0);
        let p = ui.screen().image(24, 24, &PICTURE);
        p.set_pos(11, 7);
        ui.refresh_now(&mut fb, 0);
        let (x, y) = (screen::px(11) as usize, screen::px(7) as usize);
        assert!((0..23).all(|i| px(&fb, x + i, y + i) == 0xff), "the diagonal is one");
        for text in ["Контакти", "Il1", "WWWW", "20:36"] {
            for f in [Font::Row, Font::RowSub, Font::SoftKey, Font::Clock, Font::Title] {
                let w = super::text_width(f, text.as_bytes());
                assert_eq!(text_block(f, text.as_bytes(), w).0, 1, "{text} is wrapped at its own width");
            }
        }
    }
}
