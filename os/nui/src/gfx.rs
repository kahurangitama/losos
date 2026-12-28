//! Pixel primitives on an RGB565 canvas. Everything here works on raw rows: callers clip first (or pass the clip in).
use crate::font::{self, Font};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    /// Exclusive.
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    pub const EMPTY: Rect = Rect { x0: 0, y0: 0, x1: 0, y1: 0 };
    #[inline]
    pub fn xywh(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x0: x, y0: y, x1: x + w, y1: y + h }
    }
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
    #[inline]
    pub fn intersect(&self, o: &Rect) -> Rect {
        Rect { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    /// Smallest rectangle containing both (an empty one does not count).
    pub fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        Rect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    #[inline]
    pub fn contains(&self, o: &Rect) -> bool {
        o.x0 >= self.x0 && o.y0 >= self.y0 && o.x1 <= self.x1 && o.y1 <= self.y1
    }
    pub fn touches(&self, o: &Rect) -> bool {
        self.x0 <= o.x1 && o.x0 <= self.x1 && self.y0 <= o.y1 && o.y0 <= self.y1
    }
    #[inline]
    pub fn w(&self) -> i32 {
        self.x1 - self.x0
    }
    #[inline]
    pub fn h(&self) -> i32 {
        self.y1 - self.y0
    }
}

/// The frame being drawn: `base` is where pixel (0, 0) of the screen would be, `stride` the distance between rows in pixels.
#[derive(Clone, Copy)]
pub struct Canvas {
    pub base: *mut u16,
    pub stride: isize,
}

impl Canvas {
    #[inline(always)]
    pub unsafe fn at(&self, x: i32, y: i32) -> *mut u16 {
        self.base.wrapping_offset(y as isize * self.stride + x as isize)
    }
}

// ---------------------------------------------------------------------------------------------------------- fill

#[cfg(target_arch = "arm")]
core::arch::global_asm!(
    r#"
    .section .text.sc_nui_fill16,"ax"
    .arm
    @ void sc_nui_fill16(uint16_t *p, size_t n, uint16_t color): 16 pixels per `stm`
    .global sc_nui_fill16
    .type sc_nui_fill16, %function
sc_nui_fill16:
    cmp r1, #0
    bxeq lr
    tst r0, #2
    beq 1f
    strh r2, [r0], #2
    subs r1, r1, #1
    bxeq lr
1:  orr r2, r2, r2, lsl #16
    cmp r1, #16
    blo 3f
    push {{r4-r8}}
    mov r3, r2
    mov r4, r2
    mov r5, r2
    mov r6, r2
    mov r7, r2
    mov r8, r2
    mov r12, r2
2:  stmia r0!, {{r2-r8, r12}}
    subs r1, r1, #16
    cmp r1, #16
    bhs 2b
    pop {{r4-r8}}
3:  cmp r1, #2
    blo 4f
    str r2, [r0], #4
    sub r1, r1, #2
    b 3b
4:  cmp r1, #0
    strhne r2, [r0]
    bx lr
"#
);

#[cfg(target_arch = "arm")]
extern "C" {
    fn sc_nui_fill16(p: *mut u16, n: usize, c: u16);
}

#[inline]
pub unsafe fn fill16(p: *mut u16, n: usize, c: u16) {
    #[cfg(target_arch = "arm")]
    sc_nui_fill16(p, n, c);
    #[cfg(not(target_arch = "arm"))]
    for i in 0..n {
        p.add(i).write(c);
    }
}

// ---------------------------------------------------------------------------------------------------------- blend

const MASK: u32 = 0x07E0_F81F;

/// A colour with its green field moved up: red/blue and green can then be mixed in one multiplication.
#[inline(always)]
pub fn spread(c: u16) -> u32 {
    let c = c as u32;
    (c | (c << 16)) & MASK
}

/// `bg` moved `w / 32` of the way to `fg` (spread colour), `w` in 0..=32.
#[inline(always)]
pub fn mix(fg: u32, bg: u16, w: u32) -> u16 {
    let b = spread(bg);
    let r = ((fg.wrapping_sub(b).wrapping_mul(w) >> 5).wrapping_add(b)) & MASK;
    ((r >> 16) | r) as u16
}

/// Weight of an 8-bit alpha in 0..=32.
#[inline(always)]
pub fn weight(a: u32) -> u32 {
    (a + 4) >> 3
}


#[cfg(target_arch = "arm")]
core::arch::global_asm!(
    r#"
    .section .text.sc_nui_blend16,"ax"
    .arm
    @ r0 = p, r1 = n, r2 = spread foreground, r3 = weight (1..=31).  out = bg + (fg - bg) * w / 32, red/blue and green in one multiply.
    .macro MIXPX out, in
    orr \out, \in, \in, lsl #16
    and \out, \out, r4
    sub r7, r2, \out
    mul r7, r3, r7
    add \out, \out, r7, lsr #5
    and \out, \out, r4
    orr \out, \out, \out, lsr #16
    .endm
    .global sc_nui_blend16
    .type sc_nui_blend16, %function
sc_nui_blend16:
    cmp r1, #0
    bxeq lr
    push {{r4-r9}}
    ldr r4, =0x07E0F81F
    tst r0, #2
    beq 2f
    ldrh r5, [r0]
    MIXPX r6, r5
    strh r6, [r0], #2
    subs r1, r1, #1
    beq 9f
2:  cmp r1, #2
    blo 4f
3:  ldr r5, [r0]
    mov r8, r5, lsl #16
    mov r8, r8, lsr #16
    mov r9, r5, lsr #16
    MIXPX r5, r8
    MIXPX r6, r9
    mov r5, r5, lsl #16
    mov r5, r5, lsr #16
    orr r5, r5, r6, lsl #16
    str r5, [r0], #4
    sub r1, r1, #2
    cmp r1, #2
    bhs 3b
4:  cmp r1, #0
    beq 9f
    ldrh r5, [r0]
    MIXPX r6, r5
    strh r6, [r0]
9:  pop {{r4-r9}}
    bx lr
    .ltorg
"#
);

#[cfg(target_arch = "arm")]
extern "C" {
    fn sc_nui_blend16(p: *mut u16, n: usize, fg: u32, w: u32);
}

/// Paint `n` pixels with colour `c` at alpha `a` (0..=255).
pub unsafe fn blend_row(p: *mut u16, n: usize, c: u16, a: u32) {
    let w = weight(a);
    if w == 0 {
        return;
    }
    if w >= 32 {
        fill16(p, n, c);
        return;
    }
    let fg = spread(c);
    #[cfg(target_arch = "arm")]
    {
        sc_nui_blend16(p, n, fg, w);
        return;
    }
    #[allow(unreachable_code)]
    let mut last_in = !p.read();
    let mut last_out = 0u16;
    for i in 0..n {
        let q = p.add(i);
        let v = q.read();
        if v != last_in {
            last_out = mix(fg, v, w);
            last_in = v;
        }
        q.write(last_out);
    }
}

#[inline(always)]
unsafe fn blend_px(p: *mut u16, c: u16, a: u32) {
    let w = weight(a);
    if w >= 32 {
        p.write(c);
    } else if w != 0 {
        p.write(mix(spread(c), p.read(), w));
    }
}

/// Linear mix of two RGB565 colours, `t` in 0..=255.
pub fn lerp565(a: u16, b: u16, t: i32) -> u16 {
    let ch = |x: u16, s: u32, m: u32| ((x as u32 >> s) & m) as i32;
    let f = |s: u32, m: u32| -> u32 { (ch(a, s, m) + (ch(b, s, m) - ch(a, s, m)) * t / 255) as u32 };
    ((f(11, 31) << 11) | (f(5, 63) << 5) | f(0, 31)) as u16
}

pub fn rgb565(rgb: u32) -> u16 {
    (((rgb >> 8) & 0xf800) | ((rgb >> 5) & 0x07e0) | ((rgb >> 3) & 0x001f)) as u16
}

// ---------------------------------------------------------------------------------------------------------- shapes

pub const MAX_RADIUS: usize = 32;
const SLOTS: usize = 6;

/// Anti-aliased quarter circles (top-left corner) for the radii in use, built on demand.
pub struct Corners {
    radius: [u8; SLOTS],
    alpha: [[u8; MAX_RADIUS * MAX_RADIUS]; SLOTS],
    /// Per row: first pixel with coverage, first fully covered pixel.
    lo: [[u8; MAX_RADIUS]; SLOTS],
    hi: [[u8; MAX_RADIUS]; SLOTS],
    next: usize,
}

fn isqrt(n: u32) -> u32 {
    let mut x = n;
    let mut r = 0u32;
    let mut bit = 1u32 << 30;
    while bit > x {
        bit >>= 2;
    }
    while bit != 0 {
        if x >= r + bit {
            x -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    r
}

impl Corners {
    pub const fn new() -> Corners {
        Corners {
            radius: [0; SLOTS],
            alpha: [[0; MAX_RADIUS * MAX_RADIUS]; SLOTS],
            lo: [[0; MAX_RADIUS]; SLOTS],
            hi: [[0; MAX_RADIUS]; SLOTS],
            next: 0,
        }
    }

    /// Slot holding the mask of radius `r` (1..=MAX_RADIUS).
    pub fn get(&mut self, r: usize) -> usize {
        if let Some(i) = self.radius.iter().position(|&x| x as usize == r) {
            return i;
        }
        let s = self.next;
        self.next = (self.next + 1) % SLOTS;
        self.radius[s] = r as u8;
        for cy in 0..r {
            let (mut lo, mut hi) = (r, r);
            for cx in 0..r {
                // pixel centre against the circle of radius r around (r, r), in 1/16 pixel
                let dx = (r as i32 - cx as i32) * 16 - 8;
                let dy = (r as i32 - cy as i32) * 16 - 8;
                let d = isqrt((dx * dx + dy * dy) as u32) as i32;
                let cov = (r as i32 * 16 + 8 - d).clamp(0, 16);
                let a = (cov * 255 / 16) as u8;
                self.alpha[s][cy * MAX_RADIUS + cx] = a;
                if a != 0 && lo == r {
                    lo = cx;
                }
                if a == 255 && hi == r && lo != r {
                    hi = cx;
                }
            }
            self.lo[s][cy] = lo as u8;
            self.hi[s][cy] = hi as u8;
        }
        s
    }

    #[inline]
    fn a(&self, s: usize, cy: usize, cx: usize) -> u32 {
        self.alpha[s][cy * MAX_RADIUS + cx] as u32
    }
}

#[inline]
unsafe fn span(cv: &Canvas, y: i32, xa: i32, xb: i32, vis: &Rect, c: u16, opa: u32) {
    let (xa, xb) = (xa.max(vis.x0), xb.min(vis.x1));
    if xb > xa {
        blend_row(cv.at(xa, y), (xb - xa) as usize, c, opa);
    }
}

#[inline]
unsafe fn px(cv: &Canvas, x: i32, y: i32, vis: &Rect, c: u16, a: u32) {
    if x >= vis.x0 && x < vis.x1 {
        blend_px(cv.at(x, y), c, a);
    }
}

/// Ordered dithering, 4 x 4: how many sixteenths of a colour level each pixel adds.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Row `y` of a vertical gradient, `num / den` of the way from `a` to `b`: the colours of the pixels with `x & 3` = 0..=3.
/// RGB565 alone shows bands in slow gradients.
fn gradient_row(a: u16, b: u16, num: i32, den: i32, y: i32) -> [u16; 4] {
    let level = |shift: u32, mask: u16| {
        let (p, q) = ((a >> shift & mask) as i32, (b >> shift & mask) as i32);
        p * 16 + (q - p) * 16 * num / den
    };
    let (r, g, b) = (level(11, 31), level(5, 63), level(0, 31));
    BAYER[(y & 3) as usize].map(|d| {
        let d = d as i32;
        // whole levels stay as they are, so the ends of the gradient are exact and nothing overflows
        (((r + d) >> 4) << 11 | ((g + d) >> 4) << 5 | (b + d) >> 4) as u16
    })
}

/// Paint the pixels `x0..x1` of row `y`, as far as they are in `vis`, with the four colours of [`gradient_row`].
unsafe fn dither_span(cv: &Canvas, y: i32, x0: i32, x1: i32, vis: &Rect, c: &[u16; 4]) {
    let (x0, x1) = (x0.max(vis.x0), x1.min(vis.x1));
    if x0 >= x1 {
        return;
    }
    if c.iter().all(|&v| v == c[0]) {
        fill16(cv.at(x0, y), (x1 - x0) as usize, c[0]);
        return;
    }
    let row = core::slice::from_raw_parts_mut(cv.at(x0, y), (x1 - x0) as usize);
    let c = [0, 1, 2, 3].map(|i| c[(x0 as usize + i) & 3]);
    let mut four = row.chunks_exact_mut(4);
    for p in &mut four {
        p.copy_from_slice(&c);
    }
    for (p, c) in four.into_remainder().iter_mut().zip(c) {
        *p = c;
    }
}

/// Fill rounded rectangle `r` (clipped to `clip`), optionally with a vertical gradient from `c0` to `c1`, at opacity `opa`.
/// Opaque gradients are dithered.
pub unsafe fn round_rect(cv: &Canvas, clip: &Rect, r: &Rect, radius: i32, c0: u16, c1: Option<u16>, opa: u8, cc: &mut Corners) {
    let vis = clip.intersect(r);
    if opa == 0 || vis.is_empty() {
        return;
    }
    let (w, h) = (r.w(), r.h());
    let rr = radius.min(w / 2).min(h / 2).clamp(0, MAX_RADIUS as i32);
    let slot = if rr > 0 { cc.get(rr as usize) } else { 0 };
    for y in vis.y0..vis.y1 {
        let ry = y - r.y0;
        let col = match c1 {
            None => c0,
            Some(c1) => lerp565(c0, c1, ry * 255 / (h - 1).max(1)),
        };
        let smooth = c1.filter(|_| opa == 255).map(|c1| gradient_row(c0, c1, ry, (h - 1).max(1), y));
        let fill = |x0, x1| match &smooth {
            Some(c) => dither_span(cv, y, x0, x1, &vis, c),
            None => span(cv, y, x0, x1, &vis, col, opa as u32),
        };
        let cy = if ry < rr {
            ry
        } else if ry >= h - rr {
            h - 1 - ry
        } else {
            -1
        };
        if cy < 0 {
            fill(r.x0, r.x1);
            continue;
        }
        let cy = cy as usize;
        let (lo, hi) = (cc.lo[slot][cy] as i32, cc.hi[slot][cy] as i32);
        for i in lo..hi {
            let a = cc.a(slot, cy, i as usize) * opa as u32 / 255;
            px(cv, r.x0 + i, y, &vis, col, a);
            px(cv, r.x1 - 1 - i, y, &vis, col, a);
        }
        fill(r.x0 + hi, r.x1 - hi);
    }
}

/// Sine of `i` hundredths of a turn, in 1/256, for the first quarter.
const SINE: [i32; 26] = [0, 16, 32, 48, 64, 79, 94, 109, 123, 137, 150, 163, 175, 187, 197, 207, 216, 224, 232, 238, 243, 248, 251, 254, 255, 256];

fn sine(i: i32) -> i32 {
    let i = i.rem_euclid(100);
    match i {
        0..=25 => SINE[i as usize],
        26..=50 => SINE[50 - i as usize],
        _ => -sine(i - 50),
    }
}

/// The colours of a [`ring`]: the arc, the rest of the ring and the disc inside it.
pub struct RingInk {
    pub arc: u16,
    pub track: u16,
    pub disc: u16,
}

/// A ring of width `bw` along the edge of the square `r`, `percent` of it as an arc clockwise from the top, and a disc
/// of 7/10 of its diameter in the middle.
pub unsafe fn ring(cv: &Canvas, clip: &Rect, r: &Rect, bw: i32, percent: i32, ink: &RingInk) {
    let vis = clip.intersect(r);
    let side = r.w();
    // all lengths in 1/16 pixel
    let (outer, inner, disc) = (side * 8, side * 8 - bw * 16, side * 28 / 5);
    let (ex, ey) = (sine(percent), -sine(percent + 25));
    for y in vis.y0..vis.y1 {
        let py = ((y - r.y0) * 2 + 1 - side) * 8;
        for x in vis.x0..vis.x1 {
            let qx = ((x - r.x0) * 2 + 1 - side) * 8;
            let d = isqrt((qx * qx + py * py) as u32) as i32;
            let within = |radius: i32| (radius + 8 - d).clamp(0, 16);
            let cover = within(outer) - within(inner);
            if cover > 0 {
                let past_start = (qx + 8).clamp(0, 16);
                let before_end = ((ey * qx - ex * py) / 256 + 8).clamp(0, 16);
                let on = match percent {
                    ..=0 => 0,
                    1..=50 => past_start.min(before_end),
                    51..=99 => past_start.max(before_end),
                    _ => 16,
                };
                px(cv, x, y, &vis, lerp565(ink.track, ink.arc, on * 255 / 16), (cover * 255 / 16) as u32);
            } else if d < disc + 8 {
                px(cv, x, y, &vis, ink.disc, (within(disc) * 255 / 16) as u32);
            }
        }
    }
}

/// A border one pixel wide inside `r` in dashes of 3 px: they begin and end where the corners do, and each corner has one.
pub unsafe fn dashes(cv: &Canvas, clip: &Rect, r: &Rect, radius: i32, c: u16, cc: &mut Corners) {
    let (w, h) = (r.w(), r.h());
    let far = |x: i32, y: i32, w: i32, h: i32| Rect::xywh(x, y, w, h).intersect(clip);
    // in 1/16 px
    for (len, across) in [(w, true), (h, false)] {
        let straight = (len - 2 * radius) * 16;
        let gaps = straight / (6 * 16);
        for i in 0..=gaps {
            if gaps == 0 {
                break;
            }
            let at = radius * 16 + straight * i / gaps;
            let (from, to) = (at - 24, at + 24);
            for p in from >> 4..=(to - 1) >> 4 {
                let cover = (to.min(p * 16 + 16) - from.max(p * 16)) * 255 / 16;
                for edge in [0, 1] {
                    let one = if across { far(r.x0 + p, r.y0 + edge * (h - 1), 1, 1) } else { far(r.x0 + edge * (w - 1), r.y0 + p, 1, 1) };
                    border(cv, &one, r, 0, 1, c, cover as u8, cc);
                }
            }
        }
    }
    // the middle of an arc is 3/10 of the radius from both edges
    let m = radius * 3 / 10;
    for (x, y) in [(r.x0 + m - 1, r.y0 + m - 1), (r.x1 - m - 2, r.y0 + m - 1), (r.x0 + m - 1, r.y1 - m - 2), (r.x1 - m - 2, r.y1 - m - 2)] {
        border(cv, &far(x, y, 3, 3), r, radius, 1, c, 255, cc);
    }
}

/// A border of width `bw` drawn inside `r`.
pub unsafe fn border(cv: &Canvas, clip: &Rect, r: &Rect, radius: i32, bw: i32, c: u16, opa: u8, cc: &mut Corners) {
    let vis = clip.intersect(r);
    if opa == 0 || bw <= 0 || vis.is_empty() {
        return;
    }
    let (w, h) = (r.w(), r.h());
    let rr = radius.min(w / 2).min(h / 2).clamp(0, MAX_RADIUS as i32);
    let ri = (rr - bw).max(0);
    let so = if rr > 0 { cc.get(rr as usize) } else { 0 };
    // the slot of the inner radius may evict the outer one when the cache is full: build both first, look them up again
    let si = if ri > 0 { cc.get(ri as usize) } else { 0 };
    let so = if rr > 0 && cc.radius[so] as i32 != rr { cc.get(rr as usize) } else { so };
    let o = opa as u32;
    for y in vis.y0..vis.y1 {
        let ry = y - r.y0;
        let cy = if ry < rr {
            ry
        } else if ry >= h - rr {
            h - 1 - ry
        } else {
            -1
        };
        if ry < bw || ry >= h - bw {
            // the whole row belongs to the border, apart from the rounded corners
            if cy < 0 {
                span(cv, y, r.x0, r.x1, &vis, c, o);
            } else {
                let cy = cy as usize;
                let (lo, hi) = (cc.lo[so][cy] as i32, cc.hi[so][cy] as i32);
                for i in lo..hi {
                    let a = cc.a(so, cy, i as usize) * o / 255;
                    px(cv, r.x0 + i, y, &vis, c, a);
                    px(cv, r.x1 - 1 - i, y, &vis, c, a);
                }
                span(cv, y, r.x0 + hi, r.x1 - hi, &vis, c, o);
            }
            continue;
        }
        // side bands, with the corner zone: outer coverage minus inner coverage
        let band = bw.max(rr);
        for i in 0..band.min(w / 2) {
            let outer = if cy >= 0 && i < rr { cc.a(so, cy as usize, i as usize) as i32 } else { 255 };
            let inner = {
                let (ix, iy) = (i - bw, if cy >= 0 { cy - bw } else { -1 });
                if ix < 0 {
                    0
                } else if iy >= 0 && ix < ri && iy < ri {
                    cc.a(si, iy as usize, ix as usize) as i32
                } else {
                    255
                }
            };
            let a = ((outer - inner).max(0) as u32) * o / 255;
            if a != 0 {
                px(cv, r.x0 + i, y, &vis, c, a);
                px(cv, r.x1 - 1 - i, y, &vis, c, a);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------- text

/// Alpha weights (0..=32) of the 16 levels of a 4 bpp glyph.
pub const GLYPH_W: [u8; 16] = [0, 2, 4, 6, 9, 11, 13, 15, 17, 19, 21, 23, 26, 28, 30, 32];

/// Draw one glyph (4 bpp, `w * h` pixels at `bm`) with its box starting at (`gx`, `gy`).
unsafe fn glyph(cv: &Canvas, clip: &Rect, bm: *const u8, w: i32, h: i32, gx: i32, gy: i32, c: u16, fg: u32) {
    let box_ = Rect::xywh(gx, gy, w, h).intersect(clip);
    if box_.is_empty() {
        return;
    }
    let stride = ((w + 1) / 2) as usize;
    for y in box_.y0..box_.y1 {
        let row = bm.add((y - gy) as usize * stride);
        let dst = cv.at(0, y);
        let mut x = box_.x0;
        while x < box_.x1 {
            let k = x - gx;
            let b = *row.add((k >> 1) as usize);
            let a = if k & 1 == 0 { b >> 4 } else { b & 15 };
            if a != 0 {
                let p = dst.offset(x as isize);
                if a == 15 {
                    p.write(c);
                } else {
                    p.write(mix(fg, p.read(), GLYPH_W[a as usize] as u32));
                }
            }
            x += 1;
        }
    }
}

/// Draw a square 4-bit opacity mask in one colour.
pub unsafe fn mask(cv: &Canvas, clip: &Rect, x: i32, y: i32, side: i32, c: u16, icon: &'static crate::Icon) {
    let b = crate::svf::icon(icon, side as u8);
    glyph(cv, clip, b.bits, b.w as i32, b.h as i32, x, y, c, spread(c));
}

/// Draw one line of text whose top-left corner is (`x`, `y`).
pub unsafe fn text_line(cv: &Canvas, clip: &Rect, f: &Font, x: i32, y: i32, c: u16, s: &[u8]) {
    if s.is_empty() || y >= clip.y1 || y + f.line as i32 <= clip.y0 || x >= clip.x1 {
        return;
    }
    let fg = spread(c);
    let top = y + f.line as i32 - f.base as i32;
    let mut i = 0;
    // in 1/16 pixel from `x`
    let mut pen = 0;
    let mut g = f.gid(font::next_char(s, &mut i));
    loop {
        let more = i < s.len();
        let n = if more { f.gid(font::next_char(s, &mut i)) } else { 0 };
        if g != 0 {
            let px_ = x + font::whole(pen);
            if g & font::OUTLINE != 0 {
                let b = crate::svf::bitmap(f.slot as usize, f.ppem, g ^ font::OUTLINE);
                glyph(cv, clip, b.bits, b.w as i32, b.h as i32, px_ + b.x as i32, top - b.top as i32, c, fg);
            } else {
                let gl = &f.glyphs[g];
                glyph(cv, clip, f.bitmap.as_ptr().add(gl.off as usize), gl.w as i32, gl.h as i32, px_ + gl.xo as i32, top - gl.h as i32 - gl.yo as i32, c, fg);
            }
            pen += f.advance(g) + f.kern(g, n);
            if x + font::whole(pen) >= clip.x1 {
                return;
            }
        }
        if !more {
            return;
        }
        g = n;
    }
}

// ---------------------------------------------------------------------------------------------------------- images

/// Copy an RGB565 picture (`w * h` little-endian pixels at `src`) with its top-left corner at (`x`, `y`).
pub unsafe fn image(cv: &Canvas, clip: &Rect, x: i32, y: i32, w: i32, h: i32, src: *const u8) {
    let vis = Rect::xywh(x, y, w, h).intersect(clip);
    if vis.is_empty() {
        return;
    }
    let n = (vis.x1 - vis.x0) as usize * 2;
    for yy in vis.y0..vis.y1 {
        let s = src.add(((yy - y) * w + (vis.x0 - x)) as usize * 2);
        core::ptr::copy_nonoverlapping(s, cv.at(vis.x0, yy) as *mut u8, n);
    }
}

/// An icon: `w * h` RGB565 pixels followed by `w * h` alpha bytes, blended over the canvas.
pub unsafe fn icon(cv: &Canvas, clip: &Rect, x: i32, y: i32, w: i32, h: i32, src: *const u8) {
    let vis = Rect::xywh(x, y, w, h).intersect(clip);
    if vis.is_empty() {
        return;
    }
    let alpha = src.add((w * h) as usize * 2);
    for yy in vis.y0..vis.y1 {
        let o = ((yy - y) * w) as usize;
        let mut d = cv.at(vis.x0, yy);
        for xx in vis.x0..vis.x1 {
            let k = o + (xx - x) as usize;
            let a = *alpha.add(k) as u32;
            if a != 0 {
                let c = (src.add(k * 2) as *const u16).read_unaligned();
                if a >= 252 {
                    d.write(c);
                } else {
                    d.write(mix(spread(c), d.read(), weight(a)));
                }
            }
            d = d.add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gradients_are_dithered_and_exact_at_the_ends() {
        let (a, b) = (rgb565(0x05070f), rgb565(0xf0ff60));
        assert_eq!(gradient_row(a, b, 0, 159, 7), [a; 4]);
        assert_eq!(gradient_row(a, b, 159, 159, 8), [b; 4]);
        assert_eq!(gradient_row(0xffff, 0xffff, 5, 9, 3), [0xffff; 4]);
        // halfway between two levels of blue: half of the pixels of a 4 x 4 tile get the upper one
        let upper = (0..4).flat_map(|y| gradient_row(10, 11, 1, 2, y)).filter(|&c| c == 11).count();
        assert_eq!(upper, 8);
    }

    /// Drawn in pieces, as after a partial change, the picture is the same.
    #[test]
    fn a_gradient_does_not_depend_on_the_clip() {
        let r = Rect::xywh(1, 2, 37, 30);
        let draw = |clips: &[Rect]| {
            let mut px = std::vec![0u16; 40 * 34];
            let cv = Canvas { base: px.as_mut_ptr(), stride: 40 };
            for c in clips {
                unsafe { round_rect(&cv, c, &r, 8, 0x18e7, Some(0x3a5f), 255, &mut Corners::new()) };
            }
            px
        };
        let whole = draw(&[Rect::xywh(0, 0, 40, 34)]);
        assert_eq!(whole, draw(&[Rect::xywh(0, 0, 14, 34), Rect::xywh(14, 0, 26, 11), Rect::xywh(14, 11, 26, 23)]));
    }
}
