//! The `UiApi` table apps get: thin `extern "C"` wrappers over `sc_nui`, plus the standard page look from `draw`.
use crate::draw;
use sc_abi::{UiApi, UiObj};
use sc_kernel::UiProvider;
use sc_nui::{app, Align, Font, Obj};

pub fn provider() -> UiProvider {
    UiProvider { api: &API, active: app::active, pump: app::pump, end: app::end, incoming: crate::bluetooth::incoming_window }
}

static API: UiApi = UiApi {
    size: core::mem::size_of::<UiApi>() as u32,
    screen,
    clear,
    rect,
    fill,
    gradient,
    border,
    scrollable,
    scroll_to,
    label,
    set_text,
    ellipsis,
    page,
    wall_clock,
    image,
    resize,
    set_pos,
    status_bar,
    text_size,
};

extern "C" fn text_size(font: u32, s: *const u8, len: usize) -> u32 {
    let (w, h) = sc_nui::line_size(of(font), text(s, len).as_bytes());
    (w.clamp(0, 0xffff) | h.clamp(0, 0x7fff) << 16) as u32
}

fn of(font: u32) -> Font {
    *[Font::S12, Font::S14, Font::S16, Font::S18, Font::S28, Font::S48].get(font as usize).unwrap_or(&Font::S14)
}

extern "C" fn image(p: UiObj, x: i32, y: i32, w: i32, h: i32, px: *const u16) -> UiObj {
    // SAFETY: the app guarantees `w * h` pixels that outlive the object (see `UiApi::image`).
    let px: &'static [u8] = unsafe { core::slice::from_raw_parts(px as *const u8, w.max(0) as usize * h.max(0) as usize * 2) };
    let i = o(p).image(w as u16, h as u16, px);
    i.set_pos(x, y);
    i.raw()
}
extern "C" fn status_bar(root: UiObj) {
    draw::status_bar(o(root));
}
extern "C" fn resize(p: UiObj, w: i32, h: i32) {
    o(p).resize(w, h)
}
extern "C" fn set_pos(p: UiObj, x: i32, y: i32) {
    o(p).set_pos(x, y)
}
extern "C" fn wall_clock() -> i64 {
    crate::clock::get(sc_nui::now_ms()).map_or(-1, |t| t.to_minutes() as i64 * 60)
}

fn text<'a>(p: *const u8, len: usize) -> &'a str {
    if p.is_null() {
        return "";
    }
    // SAFETY: the app promises `len` readable bytes at `p`.
    core::str::from_utf8(unsafe { core::slice::from_raw_parts(p, len) }).unwrap_or("?")
}

fn o(p: UiObj) -> Obj {
    Obj::from_raw(p)
}

extern "C" fn screen() -> UiObj {
    app::screen().raw()
}
extern "C" fn clear(p: UiObj) {
    o(p).clear()
}
extern "C" fn rect(p: UiObj, x: i32, y: i32, w: i32, h: i32) -> UiObj {
    o(p).rect(x, y, w, h).raw()
}
extern "C" fn fill(p: UiObj, rgb: u32, opa: u32, radius: i32) {
    o(p).fill_opa(draw::themed(rgb), opa.min(255) as u8, radius);
}
extern "C" fn gradient(p: UiObj, rgb: u32) {
    o(p).gradient(draw::themed(rgb));
}
extern "C" fn border(p: UiObj, rgb: u32, width: i32) {
    o(p).border(draw::themed(rgb), width);
}
extern "C" fn scrollable(p: UiObj) {
    o(p).scrollable();
}
extern "C" fn scroll_to(p: UiObj, y: i32, animated: u32) {
    o(p).scroll_to(y, animated != 0)
}
extern "C" fn label(p: UiObj, x: i32, y: i32, w: i32, font: u32, rgb: u32, align: u32, s: *const u8, len: usize) -> UiObj {
    let font = of(font);
    let align = *[Align::Left, Align::Center, Align::Right].get(align as usize).unwrap_or(&Align::Left);
    o(p).label(x, y, w, font, draw::themed(rgb), align, text(s, len)).raw()
}
extern "C" fn set_text(p: UiObj, s: *const u8, len: usize) {
    o(p).set_text(text(s, len))
}
extern "C" fn ellipsis(p: UiObj, h: i32) {
    o(p).ellipsis(h);
}
extern "C" fn page(root: UiObj, t: *const u8, tl: usize, l: *const u8, ll: usize, r: *const u8, rl: usize) {
    let root = o(root);
    root.fill(draw::bg(), 0);
    draw::title_text(root, text(t, tl));
    draw::softkeys_text(root, text(l, ll), text(r, rl));
    draw::status_bar(root);
}
