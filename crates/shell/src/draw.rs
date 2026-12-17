//! Palette and the shared pieces of the reference design: status bar, title, soft keys, icons.
use sc_lvgl::{Align, Font, Obj};

pub const BG: u32 = 0x0b1724;
pub const BG_BOTTOM: u32 = 0x060d16;
pub const TEXT: u32 = 0xf1f5f9;
pub const SUB: u32 = 0x93a4b5;
pub const ACCENT: u32 = 0x2dd4bf;
pub const SEL: u32 = 0x109590;
pub const SEL_BOTTOM: u32 = 0x0b6e70;
pub const CARD: u32 = 0x1a2938;
pub const LINE: u32 = 0x1d2d3d;
pub const OFF: u32 = 0x3b4857;

/// Placeholder status bar: there is no modem, battery or RTC driver yet.
pub fn status_bar(root: Obj) {
    for i in 0..4 {
        let h = 4 + i * 2;
        root.rect(12 + i * 4, 16 - h, 3, h).fill(TEXT, 1);
    }
    root.label(30, 4, 30, Font::S12, TEXT, Align::Left, "4G");
    root.label(150, 4, 52, Font::S12, TEXT, Align::Right, "12:30");
    let b = root.rect(209, 6, 19, 11).fill_opa(TEXT, 0, 3).border(TEXT, 1);
    b.rect(1, 1, 12, 7).fill(TEXT, 1);
    root.rect(228, 9, 2, 5).fill(TEXT, 1);
}

pub fn title(root: Obj, text: &str) -> Obj {
    root.label(0, 27, 240, Font::S16, TEXT, Align::Center, text)
}

pub fn softkeys(root: Obj, left: &str, right: &str) {
    root.rect(0, 292, 240, 28).fill_opa(BG_BOTTOM, 210, 0);
    root.rect(0, 292, 240, 1).fill(LINE, 0);
    root.label(14, 298, 110, Font::S14, TEXT, Align::Left, left);
    root.label(116, 298, 110, Font::S14, TEXT, Align::Right, right);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Sym(&'static str),
    Person,
    People,
    Camera,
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
        Icon::Camera => {
            let body = b.rect(0, 4, 24, 19).fill_opa(c, 0, 5).border(c, 2);
            body.rect(5, 2, 10, 10).fill_opa(c, 0, 5).border(c, 2);
            b.rect(7, 0, 10, 5).fill(c, 2);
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
