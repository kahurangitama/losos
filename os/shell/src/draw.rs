//! Palette and the shared pieces of the reference design: status bar, title, soft keys, icons.
use core::fmt::Write;
use sc_lvgl::{Align, Font, Obj};

pub const TEXT: u32 = 0xf1f5f9;
pub const SUB: u32 = 0x93a4b5;

/// The colours that change with the theme.
pub struct Palette {
    pub name: &'static str,
    pub bg: u32,
    pub bg_bottom: u32,
    pub accent: u32,
    pub sel: u32,
    pub sel_bottom: u32,
    pub card: u32,
    pub line: u32,
    pub off: u32,
}

pub const THEMES: [Palette; 5] = [
    Palette { name: "Teal", bg: 0x0b1724, bg_bottom: 0x060d16, accent: 0x2dd4bf, sel: 0x109590, sel_bottom: 0x0b6e70, card: 0x1a2938, line: 0x1d2d3d, off: 0x3b4857 },
    Palette { name: "Blue", bg: 0x0b1228, bg_bottom: 0x060a18, accent: 0x60a5fa, sel: 0x2563c9, sel_bottom: 0x1c4796, card: 0x1a2440, line: 0x1e2a48, off: 0x3b4560 },
    Palette { name: "Violet", bg: 0x150f28, bg_bottom: 0x0b0717, accent: 0xa78bfa, sel: 0x7048d6, sel_bottom: 0x50309f, card: 0x261d40, line: 0x2c2249, off: 0x483e60 },
    Palette { name: "Amber", bg: 0x1d140b, bg_bottom: 0x100a05, accent: 0xfbbf24, sel: 0xb86e0b, sel_bottom: 0x8a4f06, card: 0x33261a, line: 0x3a2c1d, off: 0x57493a },
    Palette { name: "Graphite", bg: 0x101113, bg_bottom: 0x050506, accent: 0xcbd5e1, sel: 0x4b5563, sel_bottom: 0x374151, card: 0x202328, line: 0x272a30, off: 0x41464e },
];

// UI runs on one thread; the target has no atomics.
static mut THEME: u8 = 0;

pub fn set_theme(index: usize) {
    unsafe { THEME = index.min(THEMES.len() - 1) as u8 }
}
pub fn theme_index() -> usize {
    unsafe { THEME as usize }
}
fn palette() -> &'static Palette {
    &THEMES[theme_index()]
}
pub fn bg() -> u32 {
    palette().bg
}
pub fn bg_bottom() -> u32 {
    palette().bg_bottom
}
pub fn accent() -> u32 {
    palette().accent
}
pub fn sel() -> u32 {
    palette().sel
}
pub fn sel_bottom() -> u32 {
    palette().sel_bottom
}
pub fn card() -> u32 {
    palette().card
}
pub fn line() -> u32 {
    palette().line
}
pub fn off() -> u32 {
    palette().off
}

/// Apps have the default theme's colours compiled in. Given one of those, returns its counterpart in the current theme.
pub fn themed(rgb: u32) -> u32 {
    let (from, to) = (&THEMES[0], palette());
    let pairs = [
        (from.bg, to.bg), (from.bg_bottom, to.bg_bottom), (from.accent, to.accent), (from.sel, to.sel),
        (from.sel_bottom, to.sel_bottom), (from.card, to.card), (from.line, to.line), (from.off, to.off),
    ];
    pairs.into_iter().find(|p| p.0 == rgb).map_or(rgb, |p| p.1)
}

// UI runs on one thread; the target has no atomics.
static mut BATTERY: Option<(u8, bool)> = None;
static mut HEADSET: bool = false;
/// The battery's fill bar while charging, so that `charge_animation` can grow it without rebuilding the screen.
static mut FILL: Option<Obj> = None;
static mut FILL_STEP: u32 = u32::MAX;

/// Forget the fill bar: its screen is being replaced.
pub fn forget_battery_fill() {
    unsafe {
        FILL = None;
        FILL_STEP = u32::MAX;
    }
}

/// Charging animation: the fill climbs from the current level to full in four steps, then starts again.
pub fn charge_animation(now_ms: u32) {
    // SAFETY: UI runs on one thread.
    unsafe {
        let (Some(fill), Some((percent, true))) = (FILL, BATTERY) else { return };
        let step = now_ms / 450 % 5;
        if step == FILL_STEP {
            return;
        }
        FILL_STEP = step;
        let level = percent as u32 + (100 - percent as u32) * step / 4;
        fill.resize(((level * 15 + 50) / 100).max(1) as i32, 7);
    }
}

/// Whether a headset is plugged in (the status bar shows a speaker glyph). Returns whether it changed.
pub fn set_headset(on: bool) -> bool {
    unsafe { core::mem::replace(&mut *core::ptr::addr_of_mut!(HEADSET), on) != on }
}

/// What the status bar shows: charge in percent and whether power is connected. Returns whether it changed.
pub fn set_battery(value: Option<(u8, bool)>) -> bool {
    unsafe { core::mem::replace(&mut *core::ptr::addr_of_mut!(BATTERY), value) != value }
}

/// Time on the left, battery on the right. There is no signal indicator: the modem is not running.
pub fn status_bar(root: Obj) {
    let mut time = [0; 5];
    if let Some(t) = crate::clock::get(sc_lvgl::now_ms()) {
        root.label(12, 4, 52, Font::S12, TEXT, Align::Left, t.time(&mut time));
    }
    if unsafe { HEADSET } {
        root.label(128, 3, 16, Font::S12, TEXT, Align::Center, sc_lvgl::sym::VOLUME);
    }
    let Some((percent, charging)) = (unsafe { BATTERY }) else { return };
    let mut t = Text::new();
    let _ = write!(t, "{percent}%");
    root.label(150, 4, 54, Font::S12, TEXT, Align::Right, t.as_str());
    let b = root.rect(209, 6, 19, 11).fill_opa(TEXT, 0, 3).border(TEXT, 1);
    let color = match (charging, percent) {
        (true, _) => 0x35d07f,
        (false, 0..=15) => 0xff5a5a,
        _ => TEXT,
    };
    let w = (percent as i32 * 15 + 50) / 100;
    if w > 0 || charging {
        let fill = b.rect(1, 1, w.max(1), 7).fill(color, 1);
        // SAFETY: UI runs on one thread.
        unsafe { FILL = charging.then_some(fill) };
    }
    root.rect(228, 9, 2, 5).fill(TEXT, 1);
}

pub fn title(root: Obj, text: &str) -> Obj {
    root.label(0, 27, 240, Font::S16, TEXT, Align::Center, text)
}

pub fn softkeys(root: Obj, left: &str, right: &str) {
    root.rect(0, 292, 240, 28).fill_opa(bg_bottom(), 210, 0);
    root.rect(0, 292, 240, 1).fill(line(), 0);
    root.label(14, 298, 110, Font::S14, TEXT, Align::Left, left);
    root.label(116, 298, 110, Font::S14, TEXT, Align::Right, right);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Sym(&'static str),
    Person,
    People,
    Grid,
    Sun,
    Info,
    Search,
}

/// Draw an icon in a ~24x24 box at (x, y). Icons the built-in symbol font lacks are made of rounded rectangles.
pub fn icon(p: Obj, i: Icon, x: i32, y: i32, c: u32) {
    let b = p.rect(x, y, 24, 24);
    match i {
        Icon::Sym(s) => {
            b.label(0, 3, 24, Font::S18, c, Align::Center, s);
        }
        Icon::Person => {
            b.rect(7, 1, 10, 10).fill(c, 5);
            b.rect(3, 13, 18, 10).fill(c, 6);
        }
        Icon::People => {
            b.rect(4, 2, 9, 9).fill(c, 5);
            b.rect(0, 13, 17, 9).fill(c, 5);
            b.rect(15, 4, 7, 7).fill(c, 4);
            b.rect(19, 13, 5, 9).fill(c, 3);
        }
        Icon::Grid => {
            for k in 0..4 {
                b.rect(2 + (k % 2) * 11, 2 + (k / 2) * 11, 9, 9).fill(c, 3);
            }
        }
        Icon::Sun => sun(p, x, y, 24, c),
        Icon::Info => {
            let o = b.rect(2, 2, 20, 20).fill_opa(c, 0, 10).border(c, 2);
            o.rect(7, 3, 2, 2).fill(c, 1);
            o.rect(7, 7, 2, 6).fill(c, 1);
        }
        Icon::Search => {
            b.rect(3, 3, 13, 13).fill_opa(c, 0, 7).border(c, 2);
            b.rect(14, 14, 3, 3).fill(c, 1);
            b.rect(16, 16, 3, 3).fill(c, 1);
        }
    }
}

pub fn sun(p: Obj, x: i32, y: i32, size: i32, c: u32) {
    let b = p.rect(x, y, size, size);
    let core = size * 5 / 12;
    let t = (size / 16).max(2);
    b.rect((size - core) / 2, (size - core) / 2, core, core).fill_opa(c, 0, core / 2).border(c, t);
    let (m, len) = ((size - t) / 2, size / 6);
    b.rect(m, 0, t, len).fill(c, t / 2);
    b.rect(m, size - len, t, len).fill(c, t / 2);
    b.rect(0, m, len, t).fill(c, t / 2);
    b.rect(size - len, m, len, t).fill(c, t / 2);
    let d = size * 3 / 16;
    for (dx, dy) in [(d, d), (size - d - t, d), (d, size - d - t), (size - d - t, size - d - t)] {
        b.rect(dx, dy, t + 1, t + 1).fill(c, t);
    }
}

/// Round contact picture placeholder.
pub fn avatar(p: Obj, x: i32, y: i32, size: i32, bg: u32) {
    let a = p.rect(x, y, size, size).fill(bg, size / 2);
    let head = size * 3 / 10;
    a.rect((size - head) / 2, size / 5, head, head).fill(TEXT, head / 2);
    let bw = size * 11 / 20;
    a.rect((size - bw) / 2, size * 11 / 20, bw, size / 4).fill(TEXT, size / 8);
}

/// Small stack string for formatted labels.
pub struct Text {
    buf: [u8; 48],
    len: usize,
}

impl Text {
    pub fn new() -> Self {
        Text { buf: [0; 48], len: 0 }
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl core::fmt::Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}
