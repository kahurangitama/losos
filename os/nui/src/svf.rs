//! Outline text: the SVF v1 font `fonts/ui.svf` drawn at any size when a glyph is first needed, then kept in a small cache.
//! The interface icons (`icon.rs`) are drawn the same way.
//! Integers only: coordinates are 1/64 pixel, coverage is the exact area under the outline, reduced to 16 levels.
use crate::icon::Icon;
use core::ptr::addr_of_mut;

static UI: &[u8] = include_bytes!("../fonts/ui.svf");
/// Font units per em; a constant, because the CPU cannot divide.
const EM: i32 = {
    let d = include_bytes!("../fonts/ui.svf");
    d[8] as i32 | (d[9] as i32) << 8
};

/// Widest and highest glyph that can be drawn, in pixels.
const SIDE: usize = 64;
const CELLS: usize = 64 * 52;
/// Sizes the cache tells apart (`Font::slot`).
const SLOTS: usize = 16;
const MAX_GLYPHS: usize = 336;
const POOL: usize = 20 * 1024;
const ENTRIES: usize = 250;
/// The largest icon: `CELLS` has to hold its rows.
const MOST_ICON: u8 = 48;
const _: () = assert!((MOST_ICON as usize + 2) * MOST_ICON as usize <= CELLS);
/// Icons that are kept, each in one size.
const ICONS: usize = 48;
/// Bytes of an icon's outline to a pixel of its 16 px cell, and where the cell begins (`packed` in tools/icons.swift).
const UNIT: i32 = 13;
const EDGE: i32 = 2 * UNIT;
/// Area of a fully covered pixel: 64 rows of 64 columns, doubled.
const FULL: i32 = 2 * 64 * 64;

#[derive(Clone, Copy)]
pub struct Bitmap {
    /// 4 bpp, rows of `(w + 1) / 2` bytes, first pixel in the high nibble.
    pub bits: *const u8,
    pub w: u8,
    pub h: u8,
    /// Left edge from the pen and top edge above the baseline.
    pub x: i8,
    pub top: i8,
}

const NONE: Bitmap = Bitmap { bits: core::ptr::null(), w: 0, h: 0, x: 0, top: 0 };

struct Cache {
    /// Entry number + 1 by size and glyph, 0 = not drawn yet.
    at: [[u8; MAX_GLYPHS]; SLOTS],
    entries: [Bitmap; ENTRIES],
    count: usize,
    /// Outline, side and size of an icon, and its entry.
    icons: [(*const u8, u8, u8, u8); ICONS],
    nicons: usize,
    pool: [u8; POOL],
    used: usize,
    cells: [i16; CELLS],
    /// The size drawn last.
    scale: Scale,
}

impl Cache {
    /// Full: start over. What is on the screen comes back one by one.
    fn empty(&mut self) {
        self.at = [[0; MAX_GLYPHS]; SLOTS];
        (self.count, self.used, self.nicons) = (0, 0, 0);
    }
}

static mut CACHE: Cache = Cache { at: [[0; MAX_GLYPHS]; SLOTS], entries: [NONE; ENTRIES], count: 0, icons: [(core::ptr::null(), 0, 0, 0); ICONS], nicons: 0, pool: [0; POOL], used: 0, cells: [0; CELLS], scale: Scale { ppem: 0, k: 0, xh: 0, cap: 0, xh_px: 0, cap_px: 0, k_low: 0, k_mid: 0 } };

fn u16_at(d: &[u8], i: usize) -> u16 {
    d.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}
fn i16_at(d: &[u8], i: usize) -> i32 {
    u16_at(d, i) as i16 as i32
}
fn u32_at(d: &[u8], i: usize) -> usize {
    u16_at(d, i) as usize | (u16_at(d, i + 2) as usize) << 16
}

/// Glyph id of a code point, 0 if the font has none.
pub fn gid(cp: u32) -> usize {
    let (n, map) = (u16_at(UI, 18) as usize, u32_at(UI, 20));
    let get = |i: usize| (u32_at(UI, map + i * 6) as u32, u16_at(UI, map + i * 6 + 4) as usize);
    // The map starts with the ASCII characters in a row.
    let guess = cp.wrapping_sub(0x20) as usize;
    if guess < n.min(0x5f) && get(guess).0 == cp {
        return get(guess).1;
    }
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let (c, g) = get(mid);
        if c == cp {
            return if g < MAX_GLYPHS { g } else { 0 };
        }
        if c < cp {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    0
}

fn record(g: usize) -> &'static [u8] {
    let at = u32_at(UI, 24) + g * 12;
    UI.get(at..at + 12).unwrap_or(&[])
}

/// Advance in 1/16 pixel at `ppem` pixels per em.
pub fn advance(ppem: u8, g: usize) -> i32 {
    (i16_at(record(g), 6) * ppem as i32 * 16 + EM / 2) / EM
}

/// Font units to 1/64 pixel. Heights are bent a little so that the tops of small and capital letters fall on whole pixels.
#[derive(Clone, Copy)]
struct Scale {
    ppem: u8,
    /// 1/64 pixel per font unit, 16.16.
    k: i32,
    xh: i32,
    cap: i32,
    xh_px: i32,
    cap_px: i32,
    /// The same as `k` below the small letters' top and between it and the capitals' top.
    k_low: i32,
    k_mid: i32,
}

impl Scale {
    fn new(ppem: u8) -> Scale {
        let k = ((ppem as i32 * 64) << 16) / EM;
        let height = |c: char| i16_at(record(gid(c as u32)), 10).max(1);
        let (xh, cap) = (height('x'), height('H'));
        let cap = cap.max(xh + 1);
        let snap = |v: i32| ((mul(v, k) + 32) & !63).max(64);
        let (xh_px, cap_px) = (snap(xh), snap(cap));
        Scale { ppem, k, xh, cap, xh_px, cap_px, k_low: (xh_px << 16) / xh, k_mid: ((cap_px - xh_px) << 16) / (cap - xh) }
    }
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn y(&self, v: i32) -> i32 {
        if v <= 0 {
            mul(v, self.k)
        } else if v <= self.xh {
            mul(v, self.k_low)
        } else if v <= self.cap {
            self.xh_px + mul(v - self.xh, self.k_mid)
        } else {
            self.cap_px + mul(v - self.cap, self.k)
        }
    }
}

#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn mul(v: i32, k: i32) -> i32 {
    ((v as i64 * k as i64 + 0x8000) >> 16) as i32
}

type P = (i32, i32);

/// Calls `f(from, control, to)` for every line (control = `None`) and curve of an outline, in font units. False if it is damaged.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn walk(g: usize, mut f: impl FnMut(P, Option<P>, P)) -> bool {
    let r = record(g);
    let start = u32_at(UI, 28) + u32_at(r, 0);
    let Some(d) = UI.get(start..start + u16_at(r, 4) as usize) else { return false };
    let pt = |i: usize| (i16_at(d, i), i16_at(d, i + 2));
    let (mut i, mut first, mut cur) = (0, (0, 0), (0, 0));
    while let Some(&op) = d.get(i) {
        let size = match op {
            0 => return true,
            1 | 2 => 5,
            3 => 9,
            4 => 1,
            _ => return false,
        };
        if i + size > d.len() {
            return false;
        }
        match op {
            1 => (first, cur) = (pt(i + 1), pt(i + 1)),
            2 => {
                f(cur, None, pt(i + 1));
                cur = pt(i + 1);
            }
            3 => {
                f(cur, Some(pt(i + 1)), pt(i + 5));
                cur = pt(i + 5);
            }
            _ => {
                f(cur, None, first);
                cur = first;
            }
        }
        i += size;
    }
    false
}

/// Signed area between the outline and the right edge, as differences along each row.
struct Area<'a> {
    cells: &'a mut [i16],
    w: usize,
    h: usize,
}

impl Area<'_> {
    /// `dy` rows of 1/64 pixel, at `x0..x1` in the row starting at cell `row`.
    #[inline]
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn add(&mut self, row: usize, x0: i32, x1: i32, dy: i32) {
        let cell = (x0.min(x1) >> 6).max(0) as usize;
        let mean = x0 + x1 - (cell as i32 * 128);
        let right = dy * mean;
        // The sums may wrap on the way; the running total does not.
        if let Some([a, b]) = self.cells.get_mut(row + cell..row + cell + 2) {
            *a = a.wrapping_add((dy * 128 - right) as i16);
            *b = b.wrapping_add(right as i16);
        }
    }

    /// The part of a line inside one pixel row.
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn row(&mut self, y: usize, x0: i32, x1: i32, dy: i32) {
        let row = y * self.w;
        let (c0, c1) = (x0.min(x1) >> 6, (x0.max(x1) - 1).max(x0.min(x1)) >> 6);
        if c0 == c1 || dy == 0 {
            return self.add(row, x0, x1, dy);
        }
        let (mut x, end) = (x0.min(x1), x0.max(x1));
        let slope = (dy << 12) / (end - x);
        let from = x;
        let mut done = 0;
        while x < end {
            let nx = ((x & !63) + 64).min(end);
            let upto = if nx == end { dy } else { (slope * (nx - from)) >> 12 };
            self.add(row, x, nx, upto - done);
            done = upto;
            x = nx;
        }
    }

    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn line(&mut self, a: P, b: P) {
        if a.1 == b.1 {
            return;
        }
        let (sign, a, b) = if a.1 < b.1 { (1, a, b) } else { (-1, b, a) };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let (mut x, mut y) = a;
        let steep = if dx == 0 { 0 } else { (dx << 12) / dy };
        while y < b.1 {
            let ny = ((y & !63) + 64).min(b.1);
            let nx = if ny == b.1 { b.0 } else { a.0 + ((steep * (ny - a.1)) >> 12) };
            if (y >> 6) as usize >= self.h {
                return;
            }
            self.row((y >> 6) as usize, x, nx, sign * (ny - y));
            (x, y) = (nx, ny);
        }
    }

    /// The rows, `w` px of each, as 4 bits of opacity a pixel.
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn levels(&self, w: usize, out: &mut [u8]) {
        for (row, line) in self.cells.chunks_exact(self.w).zip(out.chunks_exact_mut(w.div_ceil(2))) {
            let mut sum = 0i16;
            line.fill(0);
            for (x, d) in row[..w].iter().enumerate() {
                sum = sum.wrapping_add(*d);
                let level = ((sum as i32).abs().min(FULL) * 15 + FULL / 2) / FULL;
                line[x / 2] |= (level as u8) << (4 - 4 * (x & 1));
            }
        }
    }

    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn curve(&mut self, a: P, c: P, b: P) {
        let bend = (a.0 - 2 * c.0 + b.0).abs().max((a.1 - 2 * c.1 + b.1).abs());
        // At most 1/16 pixel off the curve; a power of two, to do without divisions.
        let mut log = 0;
        while log < 4 && (16 << (2 * log)) < bend {
            log += 1;
        }
        let n = 1 << log;
        let mut from = a;
        for t in 1..=n {
            let s = n - t;
            let at = |a: i32, c: i32, b: i32| (a * s * s + 2 * c * s * t + b * t * t + n * n / 2) >> (2 * log);
            let to = if t == n { b } else { (at(a.0, c.0, b.0), at(a.1, c.1, b.1)) };
            self.line(from, to);
            from = to;
        }
    }
}

/// Draw the outline of an icon, whose cell is `size` px, into a square of `side` px.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn draw_icon(shape: &[u8], side: usize, size: i32, odd: bool, cells: &mut [i16; CELLS], out: &mut [u8]) -> Option<Bitmap> {
    let (stride, bytes) = (side + 2, side.div_ceil(2));
    let out = out.get_mut(..bytes * side)?;
    let cells = cells.get_mut(..stride * side)?;
    cells.fill(0);
    let mut area = Area { cells, w: stride, h: side };
    // 1/64 pixel for a unit of the outline, 16.16; the cell is in the middle
    let k = (size << 18) / UNIT;
    let mid = (side as i32 - size) * 32;
    // what lies outside of the canvas is cut at its edges
    let most = side as i32 * 64;
    let at = |i: usize| -> P {
        let one = |i: usize, from: i32| (mul(shape.get(i).map_or(0, |&b| b as i32) - EDGE, k) + from).clamp(0, most);
        (one(i, if odd { 0 } else { mid }), one(i + 1, mid))
    };
    let (mut i, mut first, mut cur) = (0, (0, 0), (0, 0));
    loop {
        let op = shape.get(i).copied().unwrap_or(0);
        if op < 2 {
            area.line(cur, first);
        }
        match op {
            1 => {
                (first, cur) = (at(i + 1), at(i + 1));
                i += 3;
            }
            2 => {
                area.line(cur, at(i + 1));
                cur = at(i + 1);
                i += 3;
            }
            3 => {
                area.curve(cur, at(i + 1), at(i + 3));
                cur = at(i + 3);
                i += 5;
            }
            _ => break,
        }
    }
    area.levels(side, out);
    Some(Bitmap { bits: out.as_ptr(), w: side as u8, h: side as u8, x: 0, top: 0 })
}

/// Draw glyph `g` into `out`; `None` if it does not fit there.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn draw(s: &Scale, g: usize, cells: &mut [i16; CELLS], out: &mut [u8]) -> Option<Bitmap> {
    let map = |p: P| (mul(p.0, s.k), s.y(p.1));
    let (mut lo, mut hi) = ((i32::MAX, i32::MAX), (i32::MIN, i32::MIN));
    let ok = walk(g, |a, c, b| {
        for p in [Some(a), c, Some(b)].into_iter().flatten() {
            let p = map(p);
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
    });
    if !ok || hi.0 <= lo.0 || hi.1 <= lo.1 {
        return Some(NONE);
    }
    let (x0, top) = (lo.0 >> 6, (hi.1 + 63) >> 6);
    let (w, h) = (((hi.0 + 63) >> 6) - x0, top - (lo.1 >> 6));
    // Two more cells a row take what lies right of the last pixel.
    let stride = w as usize + 2;
    if w as usize > SIDE || stride * h as usize > CELLS || !(-128..128).contains(&x0) || !(-128..128).contains(&top) {
        return Some(NONE);
    }
    let bytes = (w as usize).div_ceil(2);
    let out = out.get_mut(..bytes * h as usize)?;
    let cells = &mut cells[..stride * h as usize];
    cells.fill(0);
    let mut area = Area { cells, w: stride, h: h as usize };
    let place = |p: P| {
        let p = map(p);
        (p.0 - (x0 << 6), (top << 6) - p.1)
    };
    walk(g, |a, c, b| match c {
        Some(c) => area.curve(place(a), place(c), place(b)),
        None => area.line(place(a), place(b)),
    });
    area.levels(w as usize, out);
    Some(Bitmap { bits: out.as_ptr(), w: w as u8, h: h as u8, x: x0 as i8, top: top as i8 })
}

/// Glyph `g` at `ppem` pixels per em; `slot` tells the sizes apart. The bits are good until the next call.
pub fn bitmap(slot: usize, ppem: u8, g: usize) -> Bitmap {
    // SAFETY: the UI is single threaded and the caller is done with a bitmap before it asks for the next one.
    let c = unsafe { &mut *addr_of_mut!(CACHE) };
    if slot >= SLOTS || g >= MAX_GLYPHS {
        return NONE;
    }
    if let Some(e) = (c.at[slot][g] as usize).checked_sub(1) {
        return c.entries[e];
    }
    if c.scale.ppem != ppem {
        c.scale = Scale::new(ppem);
    }
    for _ in 0..2 {
        if c.count < ENTRIES {
            if let Some(b) = draw(&c.scale, g, &mut c.cells, &mut c.pool[c.used..]) {
                c.used += (b.w as usize).div_ceil(2) * b.h as usize;
                c.entries[c.count] = b;
                c.count += 1;
                c.at[slot][g] = c.count as u8;
                return b;
            }
        }
        c.empty();
    }
    NONE
}

/// `icon` in a square of `side` pixels: its own size, or another one. The bits are good until the next call.
pub fn icon(icon: &'static Icon, side: u8) -> Bitmap {
    // SAFETY: as in `bitmap`.
    let c = unsafe { &mut *addr_of_mut!(CACHE) };
    // at its own size as it was designed, else the cell takes the whole square
    let (size, odd) = if side == icon.side { (icon.size, icon.odd) } else { (side, false) };
    let key = (icon.shape.as_ptr(), side, size);
    if let Some(e) = c.icons[..c.nicons].iter().find(|e| (e.0, e.1, e.2) == key) {
        return c.entries[e.3 as usize];
    }
    if side > MOST_ICON {
        return NONE;
    }
    for _ in 0..2 {
        if c.count < ENTRIES && c.nicons < ICONS {
            if let Some(b) = draw_icon(icon.shape, side as usize, size as i32, odd, &mut c.cells, &mut c.pool[c.used..]) {
                c.used += (b.w as usize).div_ceil(2) * b.h as usize;
                c.entries[c.count] = b;
                c.icons[c.nicons] = (key.0, key.1, key.2, c.count as u8);
                (c.count, c.nicons) = (c.count + 1, c.nicons + 1);
                return b;
            }
        }
        c.empty();
    }
    NONE
}

/// Empty the cache, whatever state it is in.
pub fn forget() {
    // SAFETY: as in `bitmap`; nothing is being drawn.
    let c = unsafe { &mut *addr_of_mut!(CACHE) };
    c.empty();
    c.scale.ppem = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn pixels(b: &Bitmap) -> Vec<Vec<u8>> {
        let bytes = (b.w as usize).div_ceil(2);
        let bits = unsafe { core::slice::from_raw_parts(b.bits, bytes * b.h as usize) };
        bits.chunks(bytes).map(|r| (0..b.w as usize).map(|x| r[x / 2] >> (4 - 4 * (x & 1)) & 15).collect()).collect()
    }

    fn drawn(ppem: u8, ch: char, out: &mut [u8]) -> Bitmap {
        draw(&Scale::new(ppem), gid(ch as u32), &mut [0; CELLS], out).unwrap()
    }

    /// Coverage of a glyph by brute force: 16 x 16 samples a pixel, non-zero winding, on finely split curves.
    fn reference(ppem: u8, g: usize, b: &Bitmap) -> Vec<Vec<f64>> {
        let s = Scale::new(ppem);
        let mut edges: Vec<((f64, f64), (f64, f64))> = Vec::new();
        let place = |p: P| ((mul(p.0, s.k) - ((b.x as i32) << 6)) as f64 / 64.0, (((b.top as i32) << 6) - s.y(p.1)) as f64 / 64.0);
        walk(g, |a, c, e| {
            let (a, e) = (place(a), place(e));
            let c = c.map(place).unwrap_or(((a.0 + e.0) / 2.0, (a.1 + e.1) / 2.0));
            let at = |t: f64| ((1.0 - t) * (1.0 - t) * a.0 + 2.0 * t * (1.0 - t) * c.0 + t * t * e.0, (1.0 - t) * (1.0 - t) * a.1 + 2.0 * t * (1.0 - t) * c.1 + t * t * e.1);
            for i in 0..16 {
                edges.push((at(i as f64 / 16.0), at((i + 1) as f64 / 16.0)));
            }
        });
        let mut out = std::vec![std::vec![0.0; b.w as usize]; b.h as usize];
        for sy in 0..b.h as usize * 16 {
            let y = (sy as f64 + 0.5) / 16.0;
            let hits: Vec<(f64, i32)> = edges
                .iter()
                .filter(|(p, q)| (p.1 <= y) != (q.1 <= y))
                .map(|(p, q)| (p.0 + (y - p.1) * (q.0 - p.0) / (q.1 - p.1), if q.1 > p.1 { 1 } else { -1 }))
                .collect();
            for sx in 0..b.w as usize * 16 {
                let x = (sx as f64 + 0.5) / 16.0;
                if hits.iter().filter(|h| h.0 <= x).map(|h| h.1).sum::<i32>() != 0 {
                    out[sy / 16][sx / 16] += 1.0 / 256.0;
                }
            }
        }
        out
    }

    #[test]
    fn coverage_matches_brute_force() {
        for ppem in [12, 14, 16, 18, 28, 48] {
            for ch in "AgQ@&8%WilЖЩїґф/.".chars() {
                let mut out = [0; 4096];
                let b = drawn(ppem, ch, &mut out);
                assert!(b.w > 0, "{ch} at {ppem} does not fit");
                let want = reference(ppem, gid(ch as u32), &b);
                for (y, row) in pixels(&b).iter().enumerate() {
                    for (x, &v) in row.iter().enumerate() {
                        let d = (v as f64 / 15.0 - want[y][x]).abs();
                        assert!(d < 0.17, "{ch} at {ppem}, pixel {x},{y}: {v}/15, should be {}", want[y][x]);
                    }
                }
            }
        }
    }

    #[test]
    fn every_glyph_fits_at_every_size() {
        for ppem in [12, 14, 16, 18, 28, 48] {
            for g in 0..u16_at(UI, 16) as usize {
                let mut ink = false;
                assert!(walk(g, |_, _, _| ink = true));
                let b = draw(&Scale::new(ppem), g, &mut [0; CELLS], &mut [0; 4096]).unwrap();
                assert_eq!(b.w > 0, ink, "glyph {g} at {ppem}");
            }
        }
    }

    #[test]
    fn letters_stand_on_whole_pixels() {
        for ppem in [12, 14, 16, 18, 28, 48] {
            for ch in ['H', 'x'] {
                let mut out = [0; 4096];
                let p = pixels(&drawn(ppem, ch, &mut out));
                assert!(p[0].iter().any(|&v| v >= 12) && p[p.len() - 1].iter().any(|&v| v >= 12), "{ch} at {ppem}");
            }
        }
    }

    /// The cache is global: a test that uses it holds this.
    static CACHED: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn a_full_cache_starts_over() {
        let _cache = CACHED.lock();
        let _g = crate::tests::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for round in 0..3 {
            for (slot, ppem) in [12, 14, 16, 18, 28, 48].into_iter().enumerate() {
                for g in 0..u16_at(UI, 16) as usize {
                    let b = bitmap(slot, ppem, g);
                    let mut out = [0; 4096];
                    let want = draw(&Scale::new(ppem), g, &mut [0; CELLS], &mut out).unwrap();
                    assert_eq!((b.w, b.h, b.x, b.top), (want.w, want.h, want.x, want.top), "round {round}");
                    if b.w > 0 {
                        assert_eq!(pixels(&b), pixels(&want));
                    }
                }
            }
        }
    }

    #[test]
    fn icons_are_drawn_in_any_size_and_kept() {
        let _cache = CACHED.lock();
        use crate::icons::{CLOCK_SOLID_13, LOCK_BODY_16, PHONE_END_24, STAR_14, TRI_L_7};
        let icons = [&STAR_14, &LOCK_BODY_16, &CLOCK_SOLID_13, &TRI_L_7, &PHONE_END_24];
        for side in 7..=MOST_ICON {
            for i in icons {
                let b = icon(i, side);
                assert_eq!((b.w, b.h), (side, side));
                let ink: u32 = pixels(&b).iter().flatten().map(|&v| v as u32).sum();
                // more than a trace, less than the whole square
                let part = ink * 100 / (side as u32 * side as u32 * 15);
                assert!((2..95).contains(&part), "{side}: {part} %");
            }
        }
        // the body of the lock is a rounded box from 2.8 to 13.2 and from 6.8 to 15.2
        let b = pixels(&icon(&LOCK_BODY_16, 16));
        assert_eq!((b[10][8], b[10][1], b[10][14], b[4][8]), (15, 0, 0, 0));
        assert!((2..=4).contains(&b[10][2]) && (2..=4).contains(&b[10][13]) && (2..=4).contains(&b[6][8]), "{b:?}");
        // the same is not drawn again; letters and icons share the room
        let c = icon(&STAR_14, 14).bits;
        assert_eq!(icon(&STAR_14, 14).bits, c);
        bitmap(1, 14, gid('A' as u32));
        assert_eq!(icon(&STAR_14, 14).bits, c);
        // an outline that ends too early is drawn as far as it goes
        let mut out = [0; 128];
        for n in 0..STAR_14.shape.len() {
            assert!(draw_icon(&STAR_14.shape[..n], 14, 14, false, &mut [0; CELLS], &mut out).is_some());
        }
    }
}
