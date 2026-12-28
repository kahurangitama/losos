//! Drawing over the picture at the full size of the screen, a strip of rows at a time.
#[path = "../../kingdoms/core/src/ui_font.rs"]
mod font;
#[path = "../../kingdoms/core/src/ui_font_uk.rs"]
mod font_uk;
use sc_sdk::rgb;

// DejaVu Serif; see apps/kingdoms/core/assets/FONT-LICENSE.txt
const ATLAS: &[u8] = include_bytes!("../../kingdoms/core/assets/ui-font.a4");
const ATLAS_UK: &[u8] = include_bytes!("../../kingdoms/core/assets/ui-font-uk.a4");

pub const SMALL: usize = 0;
pub const MIDDLE: usize = 1;
pub const LARGE: usize = 2;

pub const INK: u16 = rgb(250, 236, 204);
pub const SOFT: u16 = rgb(186, 164, 136);
pub const GOLD: u16 = rgb(255, 214, 96);
pub const FLAME: u16 = rgb(255, 140, 40);
pub const RED: u16 = rgb(226, 60, 52);
pub const GREEN: u16 = rgb(120, 220, 110);
pub const BLUE: u16 = rgb(110, 180, 255);
pub const BOARD: u16 = rgb(34, 24, 30);
pub const EDGE: u16 = rgb(120, 84, 52);
pub const PICK: u16 = rgb(112, 40, 34);

fn cell(f: usize, c: char) -> (usize, usize, usize, &'static [u8], i32) {
    if let Some(j) = (c as u32 >= 128).then(|| font_uk::LETTERS.iter().position(|&l| l == c)).flatten() {
        let (w, h, stride, off, adv) = &font_uk::FONTS[f];
        return (*w, *h, *stride, &ATLAS_UK[off + j * stride * h..], adv[j] as i32);
    }
    let c = if (' '..='~').contains(&c) { c } else { '?' };
    let (w, h, stride, off, adv) = &font::FONTS[f];
    let j = c as usize - 32;
    (*w, *h, *stride, &ATLAS[off + j * stride * h..], adv[j] as i32)
}
pub fn height(f: usize) -> i32 {
    font::FONTS[f].1 as i32
}
pub fn width(f: usize, s: &str) -> i32 {
    s.chars().map(|c| cell(f, c).4).sum()
}
#[cfg(test)]
pub fn has(c: char) -> bool {
    (' '..='~').contains(&c) || font_uk::LETTERS.contains(&c)
}

fn mix(a: u16, b: u16, n: u32) -> u16 {
    // n of 16
    let (a, b) = (a as u32, b as u32);
    let part = |m: u32| ((a & m) * (16 - n) + (b & m) * n) / 16 & m;
    (part(0xf800) | part(0x07e0) | part(0x001f)) as u16
}

pub struct Pen<'a> {
    pub y0: i32,
    pub rows: &'a mut [u16],
    pub stride: usize,
}

const ROWS: i32 = 40;

impl Pen<'_> {
    fn each(&mut self, x: i32, y: i32, w: i32, h: i32, mut f: impl FnMut(&mut u16)) {
        let (x0, x1) = (x.max(0), (x + w).min(240));
        if x0 >= x1 {
            return;
        }
        for y in y.max(self.y0)..(y + h).min(self.y0 + ROWS) {
            let r = (y - self.y0) as usize * self.stride;
            self.rows[r + x0 as usize..r + x1 as usize].iter_mut().for_each(&mut f);
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u16) {
        self.each(x, y, w, h, |p| *p = c);
    }
    /// `n` of 16 of the colour over what is there.
    pub fn veil(&mut self, x: i32, y: i32, w: i32, h: i32, c: u16, n: u32) {
        self.each(x, y, w, h, |p| *p = mix(*p, c, n));
    }
    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, c: u16) {
        for (x, y, w, h) in [(x, y, w, 1), (x, y + h - 1, w, 1), (x, y, 1, h), (x + w - 1, y, 1, h)] {
            self.rect(x, y, w, h, c);
        }
    }
    pub fn board(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.veil(x, y, w, h, BOARD, 14);
        self.frame(x, y, w, h, EDGE);
        self.frame(x + 2, y + 2, w - 4, h - 4, rgb(62, 44, 36));
    }
    pub fn text(&mut self, x: i32, y: i32, f: usize, c: u16, s: &str) -> i32 {
        let h = height(f);
        if y >= self.y0 + ROWS || y + h <= self.y0 {
            return x + width(f, s);
        }
        let mut x = x;
        for ch in s.chars() {
            let (w, _, stride, bits, adv) = cell(f, ch);
            for ly in (self.y0 - y).max(0)..(self.y0 + ROWS - y).min(h) {
                let to = (y + ly - self.y0) as usize * self.stride;
                for gx in 0..w {
                    let a = bits[ly as usize * stride + gx / 2] >> (4 * (gx % 2)) & 15;
                    let sx = x + gx as i32;
                    if a > 0 && (0..240).contains(&sx) {
                        let p = &mut self.rows[to + sx as usize];
                        *p = mix(*p, c, a as u32 + 1);
                    }
                }
            }
            x += adv;
        }
        x
    }
    /// With a dark edge, for letters over the dungeon.
    pub fn carved(&mut self, x: i32, y: i32, f: usize, c: u16, s: &str) -> i32 {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            self.text(x + dx, y + dy, f, 0, s);
        }
        self.text(x, y, f, c, s)
    }
    pub fn centre(&mut self, x: i32, y: i32, f: usize, c: u16, s: &str) {
        self.carved(x - width(f, s) / 2, y, f, c, s);
    }
    pub fn right(&mut self, x: i32, y: i32, f: usize, c: u16, s: &str) {
        self.text(x - width(f, s), y, f, c, s);
    }
    /// In lines of `w` pixels; returns where the next line would begin.
    pub fn lines(&mut self, x: i32, y: i32, w: i32, f: usize, c: u16, s: &str) -> i32 {
        let (mut y, mut from, mut end, mut wide) = (y, 0, 0, 0);
        let space = width(f, " ");
        for word in s.split(' ') {
            let at = word.as_ptr() as usize - s.as_ptr() as usize;
            let n = width(f, word);
            if wide > 0 && wide + space + n > w {
                self.text(x, y, f, c, &s[from..end]);
                (y, from, wide) = (y + height(f) + 1, at, 0);
            }
            wide += n + if wide > 0 { space } else { 0 };
            end = at + word.len();
        }
        self.text(x, y, f, c, &s[from..end]);
        y + height(f) + 1
    }
    /// A picture of 12x12 points, each `k` pixels wide.
    pub fn icon(&mut self, x: i32, y: i32, k: i32, i: &[u16; 12], c: u16) {
        if y >= self.y0 + ROWS || y + 12 * k <= self.y0 {
            return;
        }
        for (r, row) in i.iter().enumerate() {
            for b in 0..12 {
                if row >> (11 - b) & 1 != 0 {
                    self.rect(x + b * k, y + r as i32 * k, k, k, c);
                }
            }
        }
    }
}

const fn icon(s: [&str; 12]) -> [u16; 12] {
    let mut o = [0; 12];
    let mut r = 0;
    while r < 12 {
        let b = s[r].as_bytes();
        let mut k = 0;
        while k < 12 {
            o[r] = o[r] << 1 | (b[k] == b'#') as u16;
            k += 1;
        }
        r += 1;
    }
    o
}
pub const POTION: [u16; 12] = icon(["....####....", ".....##.....", ".....##.....", "....#..#....", "...#....#...", "..#......#..", "..########..", "..########..", "..########..", "..########..", "...######...", "............"]);
pub const COIN: [u16; 12] = icon(["............", "....####....", "...######...", "..###..###..", "..##.##.##..", "..##.##.##..", "..##.##.##..", "..##.##.##..", "..###..###..", "...######...", "....####....", "............"]);
pub const FIRE: [u16; 12] = icon(["......#.....", ".....##.....", ".....###....", "....####....", "...######...", "..####.###..", "..###..###..", ".###....###.", ".###....###.", "..##....##..", "..########..", "....####...."]);
/// Sword, axe, hammer, staff, wand, orb; helmet, armour, boots, ring, amulet.
pub const THINGS: [[u16; 12]; 11] = [
    icon([".........###", "........####", ".......####.", "......####..", ".....####...", "....####....", ".#.####.....", ".#####......", "..###.......", ".#####......", "###.........", "##.........."]),
    icon(["....#..#....", "...######...", "..#######...", ".########...", ".########...", ".########...", "..###.##....", "...#..##....", "......##....", "......##....", "......##....", "......##...."]),
    icon([".##########.", ".##########.", ".##########.", ".##########.", ".....##.....", ".....##.....", ".....##.....", ".....##.....", ".....##.....", ".....##.....", ".....##.....", "............"]),
    icon(["....####....", "...#....#...", "...#.##.#...", "...#.##.#...", "...#....#...", "....####....", ".....##.....", ".....##.....", ".....##.....", ".....##.....", ".....##.....", ".....##....."]),
    icon(["..#...#.....", "...#.#...#..", "....#..##...", "..##.####...", ".....###....", "....###.....", "...###......", "..###.......", ".###........", "###.........", "##..........", "............"]),
    icon(["............", "....####....", "..##....##..", ".#..##....#.", ".#.##.....#.", "#..........#", "#..........#", ".#........#.", ".#........#.", "..##....##..", "...######...", "..########.."]),
    icon(["....####....", "..########..", ".##########.", ".##########.", ".##########.", ".##......##.", ".##.####.##.", ".##..##..##.", ".###.##.###.", "..##.##.##..", "............", "............"]),
    icon([".##......##.", "####.##.####", "############", "############", "##.######.##", "...######...", "...######...", "...######...", "...######...", "..########..", "..########..", "............"]),
    icon(["............", ".####.......", ".####.......", ".####.......", ".####.......", ".####.......", ".#####......", ".#########..", ".##########.", ".##########.", ".###....###.", "............"]),
    icon(["....####....", "...##..##...", "....####....", "...######...", "..##....##..", ".##......##.", ".##......##.", ".##......##.", ".##......##.", "..##....##..", "...######...", "............"]),
    icon([".##......##.", ".#........#.", "..#......#..", "..#......#..", "...#....#...", "....#..#....", ".....##.....", "....####....", "...######...", "...######...", "....####....", ".....##....."]),
];
pub fn thing(i: &crate::item::Item) -> &'static [u16; 12] {
    &THINGS[if i.slot == 0 { i.base as usize % 6 } else { 5 + i.slot as usize }]
}
