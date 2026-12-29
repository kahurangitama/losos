//! The retained widget tree, its animations and the dirty-rectangle renderer.
use crate::font::{self, text_width, Font};
use crate::gfx::{self, rgb565, Canvas, Corners, Rect};
use core::ptr::addr_of_mut;
use sc_hal::Display;

use crate::screen::{px, thin, units, H, HIGH, W, WIDE};

pub const NODES: usize = 272;
const ARENA: usize = 8192;
const ANIMS: usize = 96;
const DIRTY: usize = 6;
const BAND: usize = 16;

pub const BOX: u8 = 1;
pub const LABEL: u8 = 2;
pub const IMAGE: u8 = 3;
pub const ICON: u8 = 4;
/// An interface icon: a 4-bit opacity mask drawn in the node's colour.
pub const MASK: u8 = 5;
/// A ring with an arc: `color` is the arc, `grad` the rest, `fill` the disc inside, `radius` the width, `align` the percent.
pub const RING: u8 = 6;

const F_SCROLL: u8 = 1;
const F_FIXED_H: u8 = 2;
const F_GRAD: u8 = 4;
const F_DOTS: u8 = 8;
/// The border takes its room but is not drawn.
const F_INSET: u8 = 16;
/// The text of a label is wider than the label and moves (`Tree::slides`); `scroll` is how far.
const F_SLIDE: u8 = 32;

pub const SCREEN: u16 = 1;
pub const APP: u16 = 2;
/// Over both, while `Tree::window`.
pub const WINDOW: u16 = 3;
/// Nodes only the window gets.
const KEPT: usize = 16;

#[derive(Clone, Copy)]
pub struct Node {
    parent: u16,
    first: u16,
    last: u16,
    next: u16,
    prev: u16,
    kind: u8,
    flags: u8,
    x: i16,
    y: i16,
    w: i16,
    h: i16,
    tx: i16,
    ty: i16,
    scroll: i16,
    fill: u16,
    grad: u16,
    bcol: u16,
    color: u16,
    fill_opa: u8,
    radius: u8,
    bw: u8,
    font: u8,
    align: u8,
    off: u16,
    len: u16,
    cap: u16,
    src: *const u8,
}

const NODE0: Node = Node {
    parent: 0, first: 0, last: 0, next: 0, prev: 0, kind: 0, flags: 0, x: 0, y: 0, w: 0, h: 0, tx: 0, ty: 0, scroll: 0,
    fill: 0, grad: 0, bcol: 0, color: 0, fill_opa: 0, radius: 0, bw: 0, font: 0, align: 0, off: 0, len: 0, cap: 0,
    src: core::ptr::null(),
};

#[derive(Clone, Copy, PartialEq)]
pub enum Prop {
    Tx,
    Ty,
    Opa,
    Scroll,
    X,
    Y,
    W,
    H,
}

/// How a value gets from its start to its end.
#[derive(Clone, Copy, PartialEq)]
pub enum Ease {
    Out,
    /// Past the end and back.
    Spring,
    /// Rest at the end, go to the start and fall back, with a small second jump.
    Hop,
    /// Swing around the end, less and less.
    Shake,
}

#[derive(Clone, Copy)]
struct Anim {
    node: u16,
    prop: Prop,
    from: i16,
    to: i16,
    start: u32, // u32::MAX: starts at the next run
    dur: u32,
    delay: u16,
    ease: Ease,
}

/// A text that is too wide for its label and moves to show its end.
#[derive(Clone, Copy)]
struct Slide {
    node: u16,
    /// Pixels that do not fit.
    over: i16,
    start: u32, // u32::MAX: starts at the next step
}
/// Pixels a second, the rest at both ends, and how often it goes: a phone left alone comes to rest.
const SLIDE_SPEED: u32 = 36;
const SLIDE_REST_MS: u32 = 1100;
const SLIDE_ROUNDS: u32 = 6;

pub struct Tree {
    nodes: [Node; NODES],
    free: u16,
    live: u16,
    pub peak: u16,
    arena: [u8; ARENA],
    arena_end: usize,
    anims: [Anim; ANIMS],
    nanims: usize,
    slides: [Slide; 3],
    nslides: usize,
    dirty: [Rect; DIRTY],
    ndirty: usize,
    /// Pixels per em the text of the lists has more than its design (`BODY`), -2..=5.
    pub larger: i8,
    /// Colours of the scroll bars: the track and the thumb.
    pub bar: (u16, u16),
    pub now: u32,
    last_run: u32,
    pub app: bool,
    pub window: bool,
    corners: Corners,
    pub last_frame: *const u16,
}

static mut TREE: Tree = Tree {
    nodes: [NODE0; NODES],
    free: 0,
    live: 0,
    peak: 0,
    arena: [0; ARENA],
    arena_end: 0,
    anims: [Anim { node: 0, prop: Prop::Tx, from: 0, to: 0, start: 0, dur: 0, delay: 0, ease: Ease::Out }; ANIMS],
    nanims: 0,
    slides: [Slide { node: 0, over: 0, start: 0 }; 3],
    nslides: 0,
    dirty: [Rect::EMPTY; DIRTY],
    ndirty: 0,
    larger: 0,
    bar: (0, 0),
    now: 0,
    last_run: 0,
    app: false,
    window: false,
    corners: Corners::new(),
    last_frame: core::ptr::null(),
};

static mut BANDBUF: [u16; W as usize * BAND] = [0; W as usize * BAND];

#[inline(always)]
pub fn tree() -> &'static mut Tree {
    // SAFETY: the UI is single threaded and never re-enters itself.
    unsafe { &mut *addr_of_mut!(TREE) }
}

pub static FONTS: [&Font; 31] = [&crate::fontdata::F12, &crate::fontdata::F14, &crate::fontdata::F16, &crate::fontdata::F18, &crate::fontdata::F28, &crate::fontdata::F48,
    &font::F8, &font::F9, &font::F10, &font::F11_TIME, &font::F11, &font::F12_PILL, &font::F12_BODY, &font::F13_KEY, &font::F13, &font::F14_BODY, &font::F15,
    &font::F16_HEAD, &font::F22, &font::F30, &font::F40,
    &font::R9, &font::R10, &font::R11, &font::R12, &font::R13, &font::R14, &font::R15, &font::R16, &font::R17, &font::R18];
/// The first of the fonts for lists and long texts, and its size: from here on they are one pixel apart.
const READ: (usize, i32) = (21, 9);
/// The sizes `Font::Row`, `Font::RowSub` and `Font::RowValue` have by design.
const ROWS: [i32; 3] = [13, 11, 12];
/// What the large text setting puts in place of each size.
const LARGER: [u8; 21] = [0, 2, 3, 3, 4, 5, 6, 7, 8, 9, 12, 11, 15, 13, 15, 17, 17, 17, 18, 19, 20];

/// The entry of `FONTS` that stands for `font` (of `crate::Font`) at the chosen text size. Texts in lists take any size, since
/// their rows grow with them; all others have a fixed place and grow by one step at most.
pub fn sized(font: u8) -> usize {
    let larger = tree().larger as i32;
    match (font as usize).checked_sub(READ.0) {
        Some(row) => read(ROWS[row.min(2)] + larger),
        None if larger > 0 => small(LARGER[font as usize] as usize),
        None => small(font as usize),
    }
}

/// What stands for a size of the design on a small screen: three quarters of it, but nothing below 9 px (digits 8), and only sizes that the
/// cache of glyphs has a place for.
#[inline(always)]
fn small(font: usize) -> usize {
    //                     S12 S14 S16 S18 S28 S48 Dig Bad Mic Tim Cap Pil Sma Key Bod Lar Tit Hea Dis Spl Clo
    const SMALL: [u8; 21] = [21, 23, 24, 26, 18, 20, 6, 7, 7, 7, 21, 7, 21, 22, 22, 23, 23, 24, 29, 18, 19];
    if crate::COMPACT && font < SMALL.len() { SMALL[font] as usize } else { font }
}

/// The entry of `FONTS` for a list text of `ppem` pixels.
fn read(ppem: i32) -> usize {
    let ppem = if crate::COMPACT { (ppem * 3 + 2) / 4 } else { ppem };
    READ.0 + (ppem - READ.1).clamp(0, (FONTS.len() - READ.0) as i32 - 1) as usize
}

/// From units to pixels, edge by edge.
#[inline(always)]
fn pixels(r: &Rect) -> Rect {
    if !crate::COMPACT {
        return *r;
    }
    let to = |a: i32, b: i32| { let p = px(a); (p, if b > a { px(b).max(p + 1) } else { p }) };
    let ((x0, x1), (y0, y1)) = (to(r.x0, r.x1), to(r.y0, r.y1));
    Rect { x0, y0, x1, y1 }
}

// ------------------------------------------------------------------------------------------------ text layout

/// Number of bytes of `s` (at least one character) that fit in `w` pixels.
fn fit(f: &Font, s: &[u8], w: i32) -> usize {
    let (mut i, mut x) = (0, 0);
    let (mut last, mut before) = (0, 0);
    while i < s.len() {
        let start = i;
        let g = f.gid(font::next_char(s, &mut i));
        if g != 0 {
            x += f.kern(before, g) + f.advance(g);
        }
        before = g;
        if font::whole(x) > w && start > 0 {
            return start;
        }
        last = i;
    }
    last
}

pub fn text_block(f: &Font, s: &[u8], w: i32) -> (i32, i32) {
    let (mut lines, mut widest) = (0, 0);
    each_line(f, s, w, usize::MAX, |i, l| {
        lines = i as i32 + 1;
        widest = widest.max(text_width(f, l));
    });
    (lines, widest)
}

pub fn wrap_lines(f: &Font, s: &[u8], w: i32, cb: &mut dyn FnMut(usize, &[u8])) {
    each_line(f, s, w, usize::MAX, cb)
}

/// Calls `cb(line_index, text)` for each line of `s`. With `max_lines > 0` the text is wrapped at `w` and cut off with "..."
/// after that many lines; with 0 only `\n` starts a new line.
fn each_line(f: &Font, s: &[u8], w: i32, max_lines: usize, mut cb: impl FnMut(usize, &[u8])) {
    let mut pos = 0;
    let mut idx = 0;
    loop {
        let eol = s[pos..].iter().position(|&c| c == b'\n').map_or(s.len(), |p| pos + p);
        let seg = &s[pos..eol];
        if max_lines == 0 {
            cb(idx, seg);
        } else {
            let last_allowed = idx + 1 >= max_lines;
            let n = fit(f, seg, w);
            if n >= seg.len() {
                cb(idx, seg);
            } else if last_allowed {
                let mut buf = [0u8; 96];
                let dots = text_width(f, b"...");
                let mut k = fit(f, seg, (w - dots).max(1)).min(90);
                // whole characters only
                while k > 0 && seg.get(k).is_some_and(|c| c & 0xc0 == 0x80) {
                    k -= 1;
                }
                while k > 0 && seg[k - 1] == b' ' {
                    k -= 1;
                }
                buf[..k].copy_from_slice(&seg[..k]);
                buf[k..k + 3].copy_from_slice(b"...");
                cb(idx, &buf[..k + 3]);
                return;
            } else {
                let brk = seg[..n].iter().rposition(|&c| c == b' ').filter(|&p| p > 0);
                match brk {
                    Some(p) => {
                        cb(idx, &seg[..p]);
                        pos += p + 1;
                    }
                    None => {
                        cb(idx, &seg[..n]);
                        pos += n;
                    }
                }
                idx += 1;
                continue;
            }
        }
        if eol >= s.len() {
            return;
        }
        pos = eol + 1;
        idx += 1;
        if max_lines != 0 && idx >= max_lines {
            return;
        }
    }
}

// ------------------------------------------------------------------------------------------------ easing

/// Cubic bezier (0, 0, 0.58, 1) as LVGL's ease-out: progress 0..=1024 in, 0..=1024 out.
pub fn ease_out(t: i32) -> i32 {
    let t = t.clamp(0, 1024);
    let (mut lo, mut hi) = (0i32, 1024i32);
    for _ in 0..11 {
        let u = (lo + hi) / 2;
        let v = 1024 - u;
        // x(u) = 3 v u^2 * 0.58 + u^3
        let x = (3 * v * u / 1024 * u / 1024 * 594 / 1024) + (u * u / 1024 * u / 1024);
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
    }
    let u = (lo + hi) / 2;
    let v = 1024 - u;
    // y(u) = 3 v u^2 + u^3
    (3 * v * u / 1024 * u / 1024 + u * u / 1024 * u / 1024).clamp(0, 1024)
}

/// Progress 0..=1024 in; 0 at the start, 1024 at the end, about 1127 on the way.
pub fn spring(t: i32) -> i32 {
    let q = t.clamp(0, 1024) - 1024;
    let q2 = q * q / 1024;
    1024 + 2766 * (q2 * q / 1024) / 1024 + 1742 * q2 / 1024
}

/// Height of the jump, 0..=1024: a high one for the first two thirds, then one of a quarter.
fn hop(t: i32) -> i32 {
    let t = t.clamp(0, 1024);
    let (at, len, high) = if t < 683 { (t, 683, 1024) } else { (t - 683, 341, 256) };
    4 * at * (len - at) / len * high / len
}

/// Three swings, -1024..=1024.
fn shake(t: i32) -> i32 {
    let t = t.clamp(0, 1024);
    // a triangle wave that starts and ends at 0
    let p = (t * 3 + 256) % 1024;
    let wave = if p < 512 { p * 4 - 1024 } else { 3072 - p * 4 };
    wave * (1024 - t) / 1024
}

fn ease(e: Ease, from: i16, to: i16, t: i32) -> i16 {
    let (from, to) = (from as i32, to as i32);
    let p = match e {
        Ease::Out => ease_out(t),
        Ease::Spring => spring(t),
        Ease::Hop => 1024 - hop(t),
        Ease::Shake => 1024 - shake(t),
    };
    (from + (to - from) * p / 1024) as i16
}

// ------------------------------------------------------------------------------------------------ the tree

impl Tree {
    pub fn init(&mut self) {
        self.free = 0;
        for i in (4..NODES).rev() {
            self.nodes[i] = NODE0;
            self.nodes[i].next = self.free;
            self.free = i as u16;
        }
        for r in [SCREEN, APP] {
            let n = &mut self.nodes[r as usize];
            *n = NODE0;
            n.w = WIDE as i16;
            n.h = HIGH as i16;
            n.fill = 0;
            n.fill_opa = 255;
        }
        self.nodes[SCREEN as usize].kind = BOX;
        self.nodes[WINDOW as usize] = NODE0;
        self.window = false;
        self.live = 0;
        self.nanims = 0;
        self.ndirty = 0;
        self.arena_end = 0;
        self.invalidate_all();
    }

    pub fn app_screen(&mut self) -> u16 {
        if !self.app {
            self.app = true;
            self.nodes[APP as usize].kind = BOX;
            self.invalidate_all();
        }
        APP
    }

    /// The window, empty and without a background: what is behind it stays in sight.
    pub fn window(&mut self) -> u16 {
        self.clear(WINDOW);
        let n = &mut self.nodes[WINDOW as usize];
        *n = NODE0;
        (n.kind, n.w, n.h) = (BOX, WIDE as i16, HIGH as i16);
        self.window = true;
        self.invalidate_all();
        WINDOW
    }

    pub fn window_end(&mut self, repaint: bool) {
        self.clear(WINDOW);
        self.nodes[WINDOW as usize].kind = 0;
        self.window = false;
        if repaint {
            self.invalidate_all();
        } else {
            self.ndirty = 0;
        }
    }

    pub fn app_end(&mut self) {
        if !self.app {
            return;
        }
        self.clear(APP);
        self.nodes[APP as usize].kind = 0;
        self.app = false;
        self.invalidate_all();
    }

    pub fn alloc(&mut self, parent: u16, kind: u8) -> u16 {
        let id = self.free;
        if id == 0 || !self.window && self.live as usize + KEPT + 4 >= NODES {
            return 0; // out of nodes: the scratch node swallows whatever is done to it
        }
        self.free = self.nodes[id as usize].next;
        let mut n = NODE0;
        n.kind = kind;
        n.parent = parent;
        let last = self.nodes[parent as usize].last;
        n.prev = last;
        self.nodes[id as usize] = n;
        if last != 0 {
            self.nodes[last as usize].next = id;
        } else {
            self.nodes[parent as usize].first = id;
        }
        self.nodes[parent as usize].last = id;
        self.live += 1;
        self.peak = self.peak.max(self.live);
        id
    }

    /// Delete all children of `id`.
    pub fn clear(&mut self, id: u16) {
        self.invalidate(id);
        let mut c = self.nodes[id as usize].first;
        self.nodes[id as usize].first = 0;
        self.nodes[id as usize].last = 0;
        self.nodes[id as usize].scroll = 0;
        // free the whole subtree: walk it iteratively, pushing the free list as we go
        let mut stack = c;
        // `stack` chains through `next` of nodes whose children are still to be visited
        c = 0;
        let _ = c;
        while stack != 0 {
            let n = stack;
            stack = self.nodes[n as usize].next;
            let mut ch = self.nodes[n as usize].first;
            while ch != 0 {
                let nx = self.nodes[ch as usize].next;
                // push child on the work stack (reuse its `next`)
                self.nodes[ch as usize].next = stack;
                stack = ch;
                ch = nx;
            }
            self.nodes[n as usize].kind = 0;
            self.nodes[n as usize].next = self.free;
            self.free = n;
            self.live -= 1;
        }
        let mut k = 0;
        for i in 0..self.nanims {
            if self.nodes[self.anims[i].node as usize].kind != 0 {
                self.anims[k] = self.anims[i];
                k += 1;
            }
        }
        self.nanims = k;
        let mut k = 0;
        for i in 0..self.nslides {
            if self.nodes[self.slides[i].node as usize].kind != 0 {
                self.slides[k] = self.slides[i];
                k += 1;
            }
        }
        self.nslides = k;
    }

    /// Let the texts of the labels in `id` that do not fit on their one line move, or cut them with dots again.
    pub fn slide(&mut self, id: u16, on: bool) {
        let mut c = self.nodes[id as usize].first;
        while c != 0 {
            let n = self.nodes[c as usize];
            let f = FONTS[n.font as usize];
            if on && n.kind == LABEL && n.flags & F_DOTS != 0 && !self.slides[..self.nslides].iter().any(|s| s.node == c) && px(n.h as i32) < 2 * f.line as i32 && self.nslides < self.slides.len() {
                let text = &self.arena[n.off as usize..n.off as usize + n.len as usize];
                let over = text_width(f, text) - px(n.w as i32);
                if over > 0 && !text.contains(&b'\n') {
                    self.slides[self.nslides] = Slide { node: c, over: over.min(i16::MAX as i32) as i16, start: u32::MAX };
                    self.nslides += 1;
                }
            } else if !on {
                self.rest(c);
            }
            c = n.next;
        }
    }

    /// The text of label `id` does not move any more.
    fn rest(&mut self, id: u16) {
        let Some(i) = self.slides[..self.nslides].iter().position(|s| s.node == id) else { return };
        self.nslides -= 1;
        self.slides[i] = self.slides[self.nslides];
        self.change(id, |n| {
            n.scroll = 0;
            n.flags &= !F_SLIDE;
        });
    }

    fn step_slides(&mut self, now: u32) {
        // from the last: one that comes to rest gives its place to the last
        for i in (0..self.nslides).rev() {
            if self.slides[i].start == u32::MAX {
                self.slides[i].start = now;
            }
            let s = self.slides[i];
            let way = s.over as u32 * 1000 / SLIDE_SPEED;
            let (el, round) = (now.wrapping_sub(s.start), way + 2 * SLIDE_REST_MS);
            if el / round >= SLIDE_ROUNDS {
                self.rest(s.node);
                continue;
            }
            // the first rest shows the text as it was, with its dots
            let at = el % round;
            let x = (at.saturating_sub(SLIDE_REST_MS) * SLIDE_SPEED / 1000).min(s.over as u32) as i16;
            let n = self.nodes[s.node as usize];
            if n.scroll != x || (x > 0) != (n.flags & F_SLIDE != 0) {
                self.change(s.node, |n| {
                    n.scroll = x;
                    n.flags = if x > 0 { n.flags | F_SLIDE } else { n.flags & !F_SLIDE };
                });
            }
        }
    }

    /// Where the longest text of the labels in `id` would end if nothing cut it.
    pub fn labels_end(&self, id: u16) -> i32 {
        let (mut c, mut end) = (self.nodes[id as usize].first, 0);
        while c != 0 {
            let n = &self.nodes[c as usize];
            if n.kind == LABEL {
                let text = &self.arena[n.off as usize..n.off as usize + n.len as usize];
                end = end.max(n.x as i32 + units(text_width(FONTS[n.font as usize], text)));
            }
            c = n.next;
        }
        end
    }

    /// End the labels in `id` left of `x`.
    pub fn labels_until(&mut self, id: u16, x: i32) {
        let mut c = self.nodes[id as usize].first;
        while c != 0 {
            let n = self.nodes[c as usize];
            if n.kind == LABEL && (n.x as i32) < x && n.x as i32 + n.w as i32 > x {
                self.change(c, |n| n.w = x as i16 - n.x);
            }
            c = n.next;
        }
    }

    pub fn child_count(&self, id: u16) -> usize {
        let (mut c, mut n) = (self.nodes[id as usize].first, 0);
        while c != 0 {
            n += 1;
            c = self.nodes[c as usize].next;
        }
        n
    }

    /// (own rectangle, rectangle clipped by all ancestors), in screen coordinates.
    fn abs(&self, id: u16) -> (Rect, Rect) {
        let n = &self.nodes[id as usize];
        if n.parent == 0 {
            let r = Rect::xywh(n.x as i32 + n.tx as i32, n.y as i32 + n.ty as i32, n.w as i32, n.h as i32);
            return (r, r);
        }
        let (pr, pc) = self.abs(n.parent);
        let p = &self.nodes[n.parent as usize];
        let ox = pr.x0 + p.bw as i32;
        let oy = pr.y0 + p.bw as i32 - p.scroll as i32;
        let r = Rect::xywh(ox + n.x as i32 + n.tx as i32, oy + n.y as i32 + n.ty as i32, n.w as i32, n.h as i32);
        (r, r.intersect(&pc))
    }

    pub fn add_dirty(&mut self, r: Rect) {
        let r = r.intersect(&Rect::xywh(0, 0, W, H));
        if r.is_empty() {
            return;
        }
        for i in 0..self.ndirty {
            if self.dirty[i].touches(&r) {
                self.dirty[i] = self.dirty[i].union(&r);
                // the grown rectangle may now reach others
                let mut j = 0;
                while j < self.ndirty {
                    if j != i && self.dirty[i].touches(&self.dirty[j]) {
                        self.dirty[i] = self.dirty[i].union(&self.dirty[j]);
                        self.ndirty -= 1;
                        self.dirty[j] = self.dirty[self.ndirty];
                        if i == self.ndirty {
                            return;
                        }
                        j = 0;
                        continue;
                    }
                    j += 1;
                }
                return;
            }
        }
        if self.ndirty < DIRTY {
            self.dirty[self.ndirty] = r;
            self.ndirty += 1;
        } else {
            let last = self.ndirty - 1;
            self.dirty[last] = self.dirty[last].union(&r);
        }
    }

    pub fn invalidate_all(&mut self) {
        self.ndirty = 0;
        self.add_dirty(Rect::xywh(0, 0, W, H));
    }

    pub fn invalidate(&mut self, id: u16) {
        let (_, c) = self.abs(id);
        self.add_dirty(pixels(&c));
    }

    /// Invalidate `id`'s rectangle, run `f`, invalidate again (the object moved, resized, ...).
    pub fn change(&mut self, id: u16, f: impl FnOnce(&mut Node)) {
        self.invalidate(id);
        f(&mut self.nodes[id as usize]);
        self.invalidate(id);
    }

    pub fn set_ring(&mut self, id: u16, width: i32, percent: i32, [arc, track, disc]: [u16; 3]) {
        let n = self.node(id);
        (n.color, n.grad, n.fill) = (arc, track, disc);
        (n.radius, n.align) = (width as u8, percent.clamp(0, 100) as u8);
    }

    pub fn node(&mut self, id: u16) -> &mut Node {
        &mut self.nodes[id as usize]
    }

    // ---- text

    fn compact(&mut self) {
        let mut end = 0usize;
        let mut from = 0usize;
        loop {
            let mut best = 0usize;
            let mut best_off = usize::MAX;
            for (i, n) in self.nodes.iter().enumerate() {
                if n.kind == LABEL && n.cap != 0 && (n.off as usize) >= from && (n.off as usize) < best_off {
                    best = i;
                    best_off = n.off as usize;
                }
            }
            if best == 0 {
                break;
            }
            let (off, cap) = (self.nodes[best].off as usize, self.nodes[best].cap as usize);
            self.arena.copy_within(off..off + cap, end);
            self.nodes[best].off = end as u16;
            end += cap;
            from = off + 1;
        }
        self.arena_end = end;
    }

    pub fn set_text(&mut self, id: u16, text: &str) {
        let b = text.as_bytes();
        let n = self.nodes[id as usize];
        if n.kind != LABEL {
            return;
        }
        let mut len = b.len().min(ARENA / 2);
        while !text.is_char_boundary(len) {
            len -= 1;
        }
        if len > n.cap as usize {
            let cap = (len + 3) & !3;
            if self.arena_end + cap > ARENA {
                self.nodes[id as usize].cap = 0;
                self.compact();
            }
            if self.arena_end + cap > ARENA {
                return;
            }
            let nn = &mut self.nodes[id as usize];
            nn.off = self.arena_end as u16;
            nn.cap = cap as u16;
            self.arena_end += cap;
        } else if &self.arena[n.off as usize..n.off as usize + n.len as usize] == &b[..len] {
            return; // unchanged
        }
        self.invalidate(id);
        let nn = &mut self.nodes[id as usize];
        let off = nn.off as usize;
        nn.len = len as u16;
        self.arena[off..off + len].copy_from_slice(&b[..len]);
        let f = FONTS[nn.font as usize];
        if nn.flags & F_FIXED_H == 0 {
            let lines = 1 + self.arena[off..off + len].iter().filter(|&&c| c == b'\n').count();
            self.nodes[id as usize].h = units(lines as i32 * f.line as i32) as i16;
        }
        self.invalidate(id);
    }

    pub fn label(&mut self, parent: u16, x: i32, y: i32, w: i32, font: u8, rgb: u32, align: u8, text: &str) -> u16 {
        self.label_in(parent, x, y, w, sized(font), rgb, align, text)
    }

    /// A text of a list, `ppem` pixels high whatever the chosen size is.
    #[allow(clippy::too_many_arguments)]
    pub fn label_of(&mut self, parent: u16, x: i32, y: i32, w: i32, ppem: i32, rgb: u32, text: &str) -> u16 {
        self.label_in(parent, x, y, w, read(ppem), rgb, 0, text)
    }

    #[allow(clippy::too_many_arguments)]
    fn label_in(&mut self, parent: u16, x: i32, y: i32, w: i32, font: usize, rgb: u32, align: u8, text: &str) -> u16 {
        let id = self.alloc(parent, LABEL);
        if id == 0 {
            return 0;
        }
        let n = &mut self.nodes[id as usize];
        n.x = x as i16;
        n.y = y as i16;
        n.w = w as i16;
        n.font = font as u8;
        n.color = rgb565(rgb);
        n.align = align;
        n.h = units(FONTS[font].line as i32) as i16;
        self.set_text(id, text);
        self.invalidate(id);
        id
    }

    pub fn ellipsis(&mut self, id: u16, h: i32) {
        let line = units(FONTS[self.nodes[id as usize].font as usize].line as i32);
        self.change(id, |n| {
            n.h = h.max(line) as i16;
            n.flags |= F_FIXED_H | F_DOTS;
        });
    }

    /// Wrap the text of a label at its width and make it as high as that needs. Returns the height.
    pub fn wrap(&mut self, id: u16) -> i32 {
        let n = self.nodes[id as usize];
        let f = FONTS[n.font as usize];
        let mut lines = 0;
        each_line(f, &self.arena[n.off as usize..n.off as usize + n.len as usize], px(n.w as i32), usize::MAX, |i, _| lines = i + 1);
        let h = units(lines.max(1) as i32 * f.line as i32);
        self.ellipsis(id, h);
        h
    }

    pub fn resize(&mut self, id: u16, w: i32, h: i32) {
        self.change(id, |n| {
            n.w = w as i16;
            n.h = h as i16;
            n.flags |= F_FIXED_H;
        });
    }

    pub fn set_pos(&mut self, id: u16, x: i32, y: i32) {
        self.change(id, |n| {
            n.x = x as i16;
            n.y = y as i16;
        });
    }

    pub fn set_fill(&mut self, id: u16, rgb: u32, opa: u8, radius: i32) {
        self.change(id, |n| {
            n.fill = rgb565(rgb);
            n.fill_opa = opa;
            n.radius = radius.clamp(0, 255) as u8;
        });
    }

    pub fn set_gradient(&mut self, id: u16, rgb: u32) {
        self.change(id, |n| {
            n.grad = rgb565(rgb);
            n.flags |= F_GRAD;
        });
    }

    /// Without the gradient it may have.
    pub fn set_plain(&mut self, id: u16) {
        self.change(id, |n| n.flags &= !F_GRAD);
    }

    pub fn set_color(&mut self, id: u16, rgb: u32) {
        self.change(id, |n| n.color = rgb565(rgb));
    }

    pub fn recolor(&mut self, id: u16, from: u32, to: u32) {
        let mut c = self.nodes[id as usize].first;
        while c != 0 {
            if self.nodes[c as usize].color == rgb565(from) {
                self.set_color(c, to);
            }
            c = self.nodes[c as usize].next;
        }
    }

    /// Recolour the first child if it is an icon of the colour `from`.
    pub fn recolor_icon(&mut self, id: u16, from: u32, to: u32) {
        let c = self.nodes[id as usize].first;
        if c != 0 && self.nodes[c as usize].kind == MASK && self.nodes[c as usize].color == rgb565(from) {
            self.set_color(c, to);
        }
    }

    pub fn set_border(&mut self, id: u16, rgb: u32, width: i32) {
        self.change(id, |n| {
            n.bcol = rgb565(rgb);
            n.bw = width.clamp(0, 255) as u8;
            n.flags &= !F_INSET;
        });
    }

    /// Draw the border of a box in dashes.
    pub fn set_dashed(&mut self, id: u16) {
        self.change(id, |n| n.align = 1);
    }

    /// Room for a border of `width` without drawing one.
    pub fn set_inset(&mut self, id: u16, width: i32) {
        self.set_border(id, 0, width);
        self.nodes[id as usize].flags |= F_INSET;
    }

    pub fn set_scrollable(&mut self, id: u16) {
        self.nodes[id as usize].flags |= F_SCROLL;
        self.invalidate(id);
    }

    fn max_scroll(&self, id: u16) -> i32 {
        let n = &self.nodes[id as usize];
        let mut bottom = 0;
        let mut c = n.first;
        while c != 0 {
            let ch = &self.nodes[c as usize];
            bottom = bottom.max(ch.y as i32 + ch.h as i32);
            c = ch.next;
        }
        (bottom - (n.h as i32 - 2 * n.bw as i32)).max(0)
    }

    pub fn scroll_to(&mut self, id: u16, y: i32, animated: bool) {
        if self.nodes[id as usize].flags & F_SCROLL == 0 {
            return;
        }
        let y = y.clamp(0, self.max_scroll(id));
        let cur = self.nodes[id as usize].scroll as i32;
        if !animated {
            self.stop(id, Prop::Scroll);
            if y != cur {
                self.set_prop(id, Prop::Scroll, y as i16);
            }
        } else if y != cur {
            let ms = ((y - cur).abs() * 1000 / 160).clamp(200, 400);
            self.start(id, Prop::Scroll, cur as i16, y as i16, ms as u32);
        }
    }

    // ---- animation

    fn stop(&mut self, id: u16, prop: Prop) {
        let mut k = 0;
        for i in 0..self.nanims {
            if !(self.anims[i].node == id && self.anims[i].prop == prop) {
                self.anims[k] = self.anims[i];
                k += 1;
            }
        }
        self.nanims = k;
    }

    fn set_prop(&mut self, id: u16, prop: Prop, v: i16) {
        self.change(id, |n| match prop {
            Prop::Tx => n.tx = v,
            Prop::Ty => n.ty = v,
            Prop::Opa => n.fill_opa = v.clamp(0, 255) as u8,
            Prop::Scroll => n.scroll = v,
            Prop::X => n.x = v,
            Prop::Y => n.y = v,
            Prop::W => n.w = v,
            Prop::H => n.h = v,
        });
    }

    fn prop(&self, id: u16, prop: Prop) -> i16 {
        let n = &self.nodes[id as usize];
        match prop {
            Prop::Tx => n.tx,
            Prop::Ty => n.ty,
            Prop::Opa => n.fill_opa as i16,
            Prop::Scroll => n.scroll,
            Prop::X => n.x,
            Prop::Y => n.y,
            Prop::W => n.w,
            Prop::H => n.h,
        }
    }

    /// A box with the place and size of `id`, under it and its siblings.
    pub fn under(&mut self, id: u16) -> u16 {
        let n = self.nodes[id as usize];
        let b = self.alloc(n.parent, BOX);
        if b == 0 {
            return 0;
        }
        self.nodes[b as usize].set_geom(n.x as i32, n.y as i32, n.w as i32, n.h as i32);
        // from the last place among the children to the first; `id` is one too, so there are at least two
        let p = n.parent as usize;
        let (prev, first) = (self.nodes[b as usize].prev, self.nodes[p].first);
        self.nodes[prev as usize].next = 0;
        self.nodes[p].last = prev;
        self.nodes[b as usize].prev = 0;
        self.nodes[b as usize].next = first;
        self.nodes[first as usize].prev = b;
        self.nodes[p].first = b;
        self.invalidate(b);
        b
    }

    /// Let those of the first `n` children of `id` that begin in the lines `rows` fly in from (`dx`, `dy`) away, one after the other from the top and the left, `step`
    /// ms apart. Full-screen pictures, the page dots and the soft keys stay; of a list, its visible rows come one by one.
    #[allow(clippy::too_many_arguments)]
    pub fn enter(&mut self, id: u16, n: usize, rows: core::ops::Range<i32>, dx: i32, dy: i32, ms: u32, step: i32) {
        let mut c = self.nodes[id as usize].first;
        for _ in 0..n {
            if c == 0 {
                break;
            }
            let ch = self.nodes[c as usize];
            if (ch.y as i32) < HIGH - 36 && (ch.h as i32) < HIGH - 20 && rows.contains(&(ch.y as i32)) {
                if ch.flags & F_SCROLL != 0 {
                    let mut r = ch.first;
                    while r != 0 {
                        let row = self.nodes[r as usize];
                        let y = row.y as i32 - ch.scroll as i32;
                        if y + row.h as i32 > 0 && y < ch.h as i32 {
                            self.enter_one(r, row.x as i32, ch.y as i32 + y, dx, dy, ms, step);
                        }
                        r = row.next;
                    }
                } else {
                    self.enter_one(c, ch.x as i32, ch.y as i32, dx, dy, ms, step);
                }
            }
            c = ch.next;
        }
    }

    fn enter_one(&mut self, id: u16, x: i32, y: i32, dx: i32, dy: i32, ms: u32, step: i32) {
        let delay = ((y - 42).max(0) / 30 + x.max(0) / 80) * step;
        for (prop, d) in [(Prop::Tx, dx), (Prop::Ty, dy)] {
            // what already moves by itself keeps doing so
            if d != 0 && !self.anims[..self.nanims].iter().any(|a| a.node == id && a.prop == prop) {
                self.start_with(id, prop, d as i16, 0, ms, delay as u32, Ease::Out);
            }
        }
    }

    pub fn start(&mut self, id: u16, prop: Prop, from: i16, to: i16, ms: u32) {
        self.start_with(id, prop, from, to, ms, 0, Ease::Out)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_with(&mut self, id: u16, prop: Prop, from: i16, to: i16, ms: u32, delay: u32, ease: Ease) {
        self.stop(id, prop);
        // the jumps and swings begin where they end
        let rest = matches!(ease, Ease::Hop | Ease::Shake);
        self.set_prop(id, prop, if rest { to } else { from });
        if ms == 0 || from == to {
            self.set_prop(id, prop, to);
            return;
        }
        if self.nanims == ANIMS {
            self.set_prop(id, prop, to);
            return;
        }
        self.anims[self.nanims] = Anim { node: id, prop, from, to, start: u32::MAX, dur: ms, delay: delay as u16, ease };
        self.nanims += 1;
    }

    pub fn animating(&self) -> bool {
        self.nanims != 0
    }

    pub fn translate(&self, id: u16) -> (i32, i32) {
        (self.nodes[id as usize].tx as i32, self.nodes[id as usize].ty as i32)
    }

    fn step(&mut self, now: u32) {
        let mut i = 0;
        while i < self.nanims {
            let mut a = self.anims[i];
            if a.start == u32::MAX {
                a.start = now.wrapping_add(a.delay as u32);
                self.anims[i].start = a.start;
            }
            let el = now.wrapping_sub(a.start);
            if el > u32::MAX / 2 {
                i += 1; // its delay has not passed
                continue;
            }
            let done = el >= a.dur;
            let v = if done {
                a.to
            } else {
                ease(a.ease, a.from, a.to, (el as i32 * 1024) / a.dur as i32)
            };
            if self.prop(a.node, a.prop) != v {
                self.set_prop(a.node, a.prop, v);
            }
            if done {
                self.nanims -= 1;
                self.anims[i] = self.anims[self.nanims];
            } else {
                i += 1;
            }
        }
    }

    /// Bring every animation to its end.
    fn settle(&mut self) {
        while self.nanims != 0 {
            self.nanims -= 1;
            let a = self.anims[self.nanims];
            self.set_prop(a.node, a.prop, a.to);
        }
    }

    // ---- drawing

    fn child_rect(&self, ox: i32, oy: i32, c: u16) -> Rect {
        let n = &self.nodes[c as usize];
        Rect::xywh(ox + n.x as i32 + n.tx as i32, oy + n.y as i32 + n.ty as i32, n.w as i32, n.h as i32)
    }

    unsafe fn draw(&mut self, cv: &Canvas, id: u16, r: Rect, clip: &Rect) {
        // `r` is in units, `clip` and what is drawn in pixels
        let mut at = pixels(&r);
        if crate::COMPACT {
            // what is round stays round, whichever way its edges were rounded
            let n = &self.nodes[id as usize];
            if n.w == n.h && (n.kind == RING || n.kind == BOX && 2 * n.radius as i32 >= n.w as i32) {
                let side = at.w().min(at.h());
                (at.x1, at.y1) = (at.x0 + side, at.y0 + side);
            }
        }
        let vis = at.intersect(clip);
        if vis.is_empty() {
            return;
        }
        let n = self.nodes[id as usize];
        let ox = r.x0 + n.bw as i32;
        let oy = r.y0 + n.bw as i32 - n.scroll as i32;
        // An opaque child that covers everything visible hides the parent and the children before it.
        let mut start = n.first;
        let mut covered = false;
        if n.kind == BOX {
            let mut c = n.last;
            while c != 0 {
                let ch = &self.nodes[c as usize];
                if ch.kind == BOX && ch.fill_opa == 255 && ch.radius == 0 && ch.bw == 0 && pixels(&self.child_rect(ox, oy, c)).contains(&vis) {
                    start = c;
                    covered = true;
                    break;
                }
                c = ch.prev;
            }
        }
        if !covered {
            match n.kind {
                BOX => {
                    if n.fill_opa != 0 {
                        let g = (n.flags & F_GRAD != 0).then_some(n.grad);
                        gfx::round_rect(cv, clip, &at, px(n.radius as i32), n.fill, g, n.fill_opa, &mut self.corners);
                    }
                    if n.bw != 0 && n.align != 0 {
                        gfx::dashes(cv, clip, &at, px(n.radius as i32), n.bcol, &mut self.corners);
                    } else if n.bw != 0 && n.flags & F_INSET == 0 {
                        gfx::border(cv, clip, &at, px(n.radius as i32), thin(n.bw as i32), n.bcol, 255, &mut self.corners);
                    }
                }
                LABEL => self.draw_label(cv, &n, &at, &vis),
                IMAGE => gfx::image(cv, &vis, at.x0, at.y0, n.len as i32, n.cap as i32, n.src),
                ICON => gfx::icon(cv, clip, at.x0, at.y0, n.len as i32, n.cap as i32, n.src),
                // SAFETY: `Obj::icon_of` sets it to an icon, which is static
                MASK if !n.src.is_null() => gfx::mask(cv, &vis, at.x0, at.y0, thin(n.w as i32), n.color, &*(n.src as *const crate::Icon)),
                RING => gfx::ring(cv, clip, &at, thin(n.radius as i32), n.align as i32, &gfx::RingInk { arc: n.color, track: n.grad, disc: n.fill }),
                _ => {}
            }
        }
        let mut c = start;
        while c != 0 {
            let cr = self.child_rect(ox, oy, c);
            if !pixels(&cr).intersect(&vis).is_empty() || self.nodes[c as usize].kind == ICON {
                self.draw(cv, c, cr, &vis);
            }
            c = self.nodes[c as usize].next;
        }
        if n.flags & F_SCROLL != 0 {
            self.draw_scrollbar(cv, id, &at, &vis);
        }
    }

    unsafe fn draw_label(&self, cv: &Canvas, n: &Node, r: &Rect, vis: &Rect) {
        let f = FONTS[n.font as usize];
        let text = &self.arena[n.off as usize..n.off as usize + n.len as usize];
        if n.flags & F_SLIDE != 0 {
            return gfx::text_line(cv, vis, f, r.x0 - n.scroll as i32, r.y0, n.color, text);
        }
        let max = if n.flags & F_DOTS != 0 { (px(n.h as i32) as usize / f.line as usize).max(1) } else { 0 };
        let w = r.w();
        each_line(f, text, w, max, |i, line| {
            let y = r.y0 + i as i32 * f.line as i32;
            if y >= vis.y1 || y + f.line as i32 <= vis.y0 {
                return;
            }
            let tw = text_width(f, line);
            let x = match n.align {
                1 => r.x0 + (w - tw) / 2,
                2 => r.x0 + w - tw,
                _ => r.x0,
            };
            gfx::text_line(cv, vis, f, x, y, n.color, line);
        });
    }

    unsafe fn draw_scrollbar(&mut self, cv: &Canvas, id: u16, r: &Rect, vis: &Rect) {
        let max = self.max_scroll(id);
        if max == 0 {
            return;
        }
        let n = &self.nodes[id as usize];
        let (h, max) = (r.h() - 2 * thin(n.bw as i32), px(max));
        if max == 0 {
            return;
        }
        let content = h + max;
        // 2 px from the edges of the list
        let long = h - 4;
        let sb = (long * h / content).max(10);
        let top = r.y0 + n.bw as i32 + 2 + (px(n.scroll as i32).min(max) * (long - sb)) / max;
        let x1 = r.x1 - n.bw as i32 - 2;
        let track = Rect { x0: x1 - 2, y0: r.y0 + n.bw as i32 + 2, x1, y1: r.y1 - n.bw as i32 - 2 };
        gfx::round_rect(cv, vis, &track, 1, self.bar.0, None, 255, &mut self.corners);
        let thumb = Rect { y0: top, y1: top + sb, ..track };
        gfx::round_rect(cv, vis, &thumb, 1, self.bar.1, None, 255, &mut self.corners);
    }

    unsafe fn paint(&mut self, cv: &Canvas, clip: &Rect) {
        let root = if self.app { APP } else { SCREEN };
        let r = Rect::xywh(0, 0, WIDE, HIGH);
        if !self.window || self.nodes[WINDOW as usize].fill_opa != 255 {
            self.draw(cv, root, r, clip);
        }
        if self.window {
            self.draw(cv, WINDOW, r, clip);
        }
    }

    pub fn render(&mut self, d: &mut dyn Display) {
        let mut i = 0;
        while i < self.ndirty {
            let r = self.dirty[i];
            i += 1;
            let (x, y, w, h) = (r.x0 as u16, r.y0 as u16, r.w() as u16, r.h() as u16);
            match d.direct(x, y, w, h) {
                Some((p, stride)) => {
                    let base = p.wrapping_offset(-(y as isize * stride as isize + x as isize));
                    let cv = Canvas { base, stride: stride as isize };
                    unsafe { self.paint(&cv, &r) };
                    d.direct_end(x, y, w, h);
                    if stride == W as usize {
                        self.last_frame = base;
                    }
                }
                None => {
                    let mut y0 = r.y0;
                    while y0 < r.y1 {
                        let y1 = (y0 + BAND as i32).min(r.y1);
                        let buf = addr_of_mut!(BANDBUF) as *mut u16;
                        let cv = Canvas { base: buf.wrapping_offset(-(y0 as isize * W as isize)), stride: W as isize };
                        let band = Rect { x0: 0, y0, x1: W, y1 };
                        unsafe { self.paint(&cv, &band) };
                        d.set_window(0, y0 as u16, (W - 1) as u16, (y1 - 1) as u16);
                        d.write_pixels(unsafe { core::slice::from_raw_parts(buf, W as usize * (y1 - y0) as usize) });
                        y0 = y1;
                    }
                }
            }
        }
        self.ndirty = 0;
    }

    pub fn run(&mut self, d: &mut dyn Display, now: u32, force: bool) {
        self.now = now;
        if !force {
            if now.wrapping_sub(self.last_run) < 16 {
                return;
            }
            self.last_run = now;
            self.step(now);
            self.step_slides(now);
        } else {
            // work that lets nothing move follows
            self.settle();
        }
        if self.ndirty != 0 {
            self.render(d);
        }
    }
}

impl Node {
    pub fn pos(&self) -> (i32, i32) {
        (self.x as i32, self.y as i32)
    }
    pub fn size(&self) -> (i32, i32) {
        (self.w as i32, self.h as i32)
    }
    pub fn set_geom(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.x = x as i16;
        self.y = y as i16;
        self.w = w as i16;
        self.h = h as i16;
    }
    pub fn set_src(&mut self, p: *const u8) {
        self.src = p;
    }
    /// A picture and its own size in pixels, which that of the node in units need not give back exactly.
    pub fn set_picture(&mut self, w: u16, h: u16, p: *const u8) {
        (self.len, self.cap, self.src) = (w, h, p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_text_keeps_whole_characters() {
        let f = FONTS[3];
        let s = "Невідомий пристрій".as_bytes();
        for w in 32..text_width(f, s) {
            each_line(f, s, w, 1, |_, l| {
                let l = core::str::from_utf8(l).unwrap();
                assert!(l.ends_with("...") && text_width(f, l.as_bytes()) <= w, "{l}");
            });
        }
    }

    #[test]
    fn pairs_are_kerned() {
        let f = FONTS[3];
        let w = |s: &str| text_width(f, s.as_bytes());
        assert!(w("ТеТеТе") + 4 <= 3 * (w("Т") + w("е")));
        assert_eq!(f.kern(f.gid('М' as u32), f.gid('о' as u32)), 0);
    }

    #[test]
    fn long_text_moves_to_its_end_and_comes_to_rest() {
        let mut t = Tree { slides: [Slide { node: 0, over: 0, start: 0 }; 3], ..unsafe { core::ptr::read(tree()) } };
        t.init();
        let row = t.alloc(SCREEN, BOX);
        t.node(row).set_geom(0, 0, 200, 28);
        let long = t.label_in(row, 0, 0, 60, 14, 0xffffff, 0, "Notices on the lock screen");
        let short = t.label_in(row, 80, 0, 60, 14, 0xffffff, 0, "Off");
        t.ellipsis(long, 17);
        t.ellipsis(short, 17);
        t.slide(row, true);
        t.slide(row, true);
        assert_eq!(t.nslides, 1);
        let over = t.slides[0].over;
        t.step_slides(1000);
        t.step_slides(1000 + SLIDE_REST_MS);
        assert_eq!((t.nodes[long as usize].scroll, t.nodes[long as usize].flags & F_SLIDE), (0, 0), "first its beginning");
        t.step_slides(1000 + SLIDE_REST_MS + 500);
        assert_eq!(t.nodes[long as usize].scroll, 18);
        let way = over as u32 * 1000 / SLIDE_SPEED;
        t.step_slides(1000 + SLIDE_REST_MS + way + 500);
        assert_eq!(t.nodes[long as usize].scroll, over);
        t.step_slides(1000 + SLIDE_ROUNDS * (way + 2 * SLIDE_REST_MS));
        assert_eq!((t.nslides, t.nodes[long as usize].scroll, t.nodes[long as usize].flags & F_SLIDE), (0, 0, 0));
        // a screen that goes takes its moving texts with it
        t.slide(row, true);
        t.clear(SCREEN);
        assert_eq!(t.nslides, 0);
    }

    #[cfg(not(feature = "compact"))]
    #[test]
    fn list_texts_have_their_design_size_and_grow_one_by_one() {
        for (font, ppem) in [(21, 13), (22, 11), (23, 12)] {
            assert_eq!(FONTS[read(ROWS[font - 21])].ppem, ppem);
        }
        for p in 9..=18 {
            let (f, next) = (FONTS[read(p)], FONTS[read(p + 1)]);
            assert_eq!(f.ppem as i32, p);
            assert!(next.line >= f.line && f.line > f.ppem);
        }
    }
}
