//! JPEG (baseline), PNG (up to 8 bits a sample, non-interlaced) and BMP (uncompressed 24/32-bit) -> a screen-sized RGB565 frame. All
//! three are decoded as a stream, so the size of the file does not matter.
#![cfg_attr(not(test), no_std)]
use core::ffi::c_void;
use miniz_oxide::inflate::core::{decompress, inflate_flags as flag, DecompressorOxide};
use miniz_oxide::inflate::TINFLStatus;

pub mod encode;

pub const W: usize = 240;
pub const H: usize = 320;
pub type Frame = [u16; W * H];

pub trait Src {
    /// Read up to `buf.len()` bytes at `off`; returns how many were read (less only at the end or on error).
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize;

    fn exact(&mut self, off: u32, buf: &mut [u8]) -> bool {
        self.read_at(off, buf) == buf.len()
    }
}

impl Src for &[u8] {
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize {
        let Some(s) = self.get(off as usize..) else { return 0 };
        let n = s.len().min(buf.len());
        buf[..n].copy_from_slice(&s[..n]);
        n
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    /// The whole picture, scaled down if needed and centred on black.
    Contain,
    /// The whole picture as big as fits, enlarged if needed.
    Whole,
    /// Fill the screen, cropping whatever sticks out.
    Cover,
}

/// Maps a crop of the source picture (`cw` x `ch` at `x0`, `y0`) onto a `dw` x `dh` area in the middle of the screen.
#[derive(Clone, Copy)]
struct Fit {
    tw: usize,
    th: usize,
    x0: usize,
    y0: usize,
    cw: usize,
    ch: usize,
    dw: usize,
    dh: usize,
}

impl Fit {
    fn new(w: usize, h: usize, mode: Mode, tw: usize, th: usize) -> Fit {
        let wider = w * th >= h * tw;
        let (cw, ch, dw, dh) = match mode {
            Mode::Contain if w <= tw && h <= th => (w, h, w, h),
            Mode::Contain | Mode::Whole if wider => (w, h, tw, (h * tw / w).max(1)),
            Mode::Contain | Mode::Whole => (w, h, (w * th / h).max(1), th),
            Mode::Cover if wider => ((h * tw / th).max(1), h, tw, th),
            Mode::Cover => (w, (w * th / tw).max(1), tw, th),
        };
        Fit { tw, th, x0: (w - cw) / 2, y0: (h - ch) / 2, cw, ch, dw, dh }
    }
    /// Let the decoder halve the picture up to `max` times, as long as it stays at least as big as what will be drawn.
    fn halved(self, max: i32) -> (Fit, i32) {
        let mut scale = 0;
        while scale < max && self.cw >> (scale + 1) >= self.dw && self.ch >> (scale + 1) >= self.dh {
            scale += 1;
        }
        (Fit { x0: self.x0 >> scale, y0: self.y0 >> scale, cw: (self.cw >> scale).max(1), ch: (self.ch >> scale).max(1), ..self }, scale)
    }
    fn sx(&self, t: usize) -> usize {
        self.x0 + t * self.cw / self.dw
    }
    fn sy(&self, t: usize) -> usize {
        self.y0 + t * self.ch / self.dh
    }
    /// Output columns whose source column lies in `[a, b)`.
    fn cols(&self, a: usize, b: usize) -> core::ops::Range<usize> {
        let first = |v: usize| (v.saturating_sub(self.x0) * self.dw).div_ceil(self.cw).min(self.dw);
        first(a)..first(b)
    }
    fn rows(&self, a: usize, b: usize) -> core::ops::Range<usize> {
        let first = |v: usize| (v.saturating_sub(self.y0) * self.dh).div_ceil(self.ch).min(self.dh);
        first(a)..first(b)
    }
    fn at(&self, tx: usize, ty: usize) -> usize {
        ((self.th - self.dh) / 2 + ty) * self.tw + (self.tw - self.dw) / 2 + tx
    }
}

fn rgb(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xf8) << 8) | ((g as u16 & 0xfc) << 3) | (b as u16 >> 3)
}

/// Working memory for [`decode`]. Any contents will do, including all zeroes.
pub struct Scratch {
    rows: [[u8; MAX_W * 4 + 1]; 2],
    dict: [u8; 32768],
}

impl Scratch {
    pub const fn new() -> Self {
        Scratch { rows: [[0; MAX_W * 4 + 1]; 2], dict: [0; 32768] }
    }
}

impl Scratch {
    /// The same memory as plain bytes, for a decoder that needs a buffer instead.
    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: the struct is only byte arrays, so it has no padding and any contents are valid.
        unsafe { core::slice::from_raw_parts_mut(self as *mut _ as *mut u8, core::mem::size_of::<Self>()) }
    }
}

impl Default for Scratch {
    fn default() -> Self {
        Self::new()
    }
}

/// Decode the picture in `s` (the format is detected from its first bytes) into `out`. False if it cannot be shown.
pub fn decode<S: Src>(s: &mut S, mode: Mode, out: &mut Frame, scratch: &mut Scratch) -> bool {
    decode_to(s, mode, W, H, out, scratch)
}

/// Like [`decode`], into a `tw` x `th` picture (`out.len() >= tw * th`): thumbnails, or a viewer smaller than the screen.
pub fn decode_to<S: Src>(s: &mut S, mode: Mode, tw: usize, th: usize, out: &mut [u16], scratch: &mut Scratch) -> bool {
    decode_on(s, mode, tw, th, 0, out, scratch)
}

/// Like [`decode_to`], on a ground of this colour, which shows through where the picture is transparent.
pub fn decode_on<S: Src>(s: &mut S, mode: Mode, tw: usize, th: usize, ground: u16, out: &mut [u16], scratch: &mut Scratch) -> bool {
    if tw == 0 || th == 0 || out.len() < tw * th {
        return false;
    }
    let out = &mut out[..tw * th];
    out.fill(ground);
    let mut magic = [0u8; 4];
    if !s.exact(0, &mut magic) {
        return false;
    }
    match magic {
        [0xff, 0xd8, ..] => jpeg(s, mode, out, tw, th),
        [0x89, b'P', b'N', b'G'] => png(s, mode, out, tw, th, ground, scratch).is_some(),
        [b'B', b'M', ..] => bmp(s, mode, out, tw, th, scratch).is_some(),
        _ => false,
    }
}

/// Width and height of a picture, from its first bytes. `None` if it is none we know.
pub fn size<S: Src>(s: &mut S) -> Option<(usize, usize)> {
    let mut b = [0u8; 26];
    s.exact(0, &mut b).then_some(())?;
    let big = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize;
    let little = |o: usize| i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]).unsigned_abs() as usize;
    let (w, h) = match b {
        [0x89, b'P', b'N', b'G', ..] => (big(16), big(20)),
        [b'B', b'M', ..] => (little(18), little(22)),
        [0xff, 0xd8, ..] => {
            let mut at = 2u32;
            loop {
                let mut m = [0u8; 9];
                s.exact(at, &mut m).then_some(())?;
                match m {
                    [0xff, 0xff, ..] => at += 1,
                    [0xff, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb, ..] => break (usize::from(m[7]) << 8 | usize::from(m[8]), usize::from(m[5]) << 8 | usize::from(m[6])),
                    [0xff, 0xd9 | 0xda, ..] => return None,
                    [0xff, ..] => at = at.checked_add(2 + (u32::from(m[2]) << 8 | u32::from(m[3])))?,
                    _ => return None,
                }
            }
        }
        _ => return None,
    };
    (w > 0 && h > 0 && w <= 20_000 && h <= 20_000).then_some((w, h))
}

// ------------------------------------------------------------------ JPEG

struct Jpeg<'a, S: Src> {
    s: &'a mut S,
    at: u32,
    out: &'a mut [u16],
    mode: Mode,
    fit: Fit,
    tw: usize,
    th: usize,
}

type ReadFn = extern "C" fn(*mut c_void, *mut u8, usize) -> usize;
type SizeFn = extern "C" fn(*mut c_void, i32, i32) -> i32;
type RectFn = extern "C" fn(*mut c_void, *const u8, i32, i32, i32, i32);
extern "C" {
    fn music_jpeg(ctx: *mut c_void, read: ReadFn, size: SizeFn, rect: RectFn) -> i32;
}

extern "C" fn jpeg_read<S: Src>(ctx: *mut c_void, buf: *mut u8, n: usize) -> usize {
    let j = unsafe { &mut *(ctx as *mut Jpeg<S>) };
    let got = if buf.is_null() { n } else { j.s.read_at(j.at, unsafe { core::slice::from_raw_parts_mut(buf, n) }) };
    j.at += got as u32;
    got
}

extern "C" fn jpeg_size<S: Src>(ctx: *mut c_void, w: i32, h: i32) -> i32 {
    let j = unsafe { &mut *(ctx as *mut Jpeg<S>) };
    let (w, h) = (w as usize, h as usize);
    let (fit, scale) = Fit::new(w, h, j.mode, j.tw, j.th).halved(3);
    j.fit = fit;
    scale
}

extern "C" fn jpeg_rect<S: Src>(ctx: *mut c_void, px: *const u8, left: i32, top: i32, w: i32, h: i32) {
    let j = unsafe { &mut *(ctx as *mut Jpeg<S>) };
    let (left, top, w, h) = (left as usize, top as usize, w as usize, h as usize);
    let px = unsafe { core::slice::from_raw_parts(px, w * h * 3) };
    let f = j.fit;
    for ty in f.rows(top, top + h) {
        let sy = f.sy(ty) - top;
        for tx in f.cols(left, left + w) {
            let p = (sy * w + f.sx(tx) - left) * 3;
            j.out[f.at(tx, ty)] = rgb(px[p], px[p + 1], px[p + 2]);
        }
    }
}

fn jpeg<S: Src>(s: &mut S, mode: Mode, out: &mut [u16], tw: usize, th: usize) -> bool {
    let mut j = Jpeg { s, at: 0, out, mode, fit: Fit::new(1, 1, mode, tw, th), tw, th };
    unsafe { music_jpeg(&mut j as *mut _ as *mut c_void, jpeg_read::<S>, jpeg_size::<S>, jpeg_rect::<S>) == 0 }
}

const TILE_W: usize = 32;
const TILE_H: usize = 8;

/// `v.clamp(0, 255)` for v = -256..512.
static CLAMP: [u8; 768] = {
    let mut t = [0; 768];
    let mut i = 256;
    while i < 768 {
        t[i] = if i < 512 { (i - 256) as u8 } else { 255 };
        i += 1;
    }
    t
};

// The two loops over all pixels are ARM code, with nothing but plain arithmetic inside: the crate is Thumb, and Thumb helpers do not
// get inlined into ARM code.

/// `n` pixels from a row of luma and one of chroma pairs (null = grey). `at` = source column and its fraction, which grow by
/// `step` and `part` / `whole` from pixel to pixel; returns them for the pixel after the last.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
unsafe fn convert(luma: *const u8, chroma: *const u8, out: *mut u16, n: usize, at: (usize, usize), (step, part, whole): (usize, usize, usize)) -> (usize, usize) {
    let (luma, chroma, out, clamp) = (luma as usize, chroma as usize, out as usize, &raw const CLAMP as usize + 256);
    let (mut sx, mut over) = at;
    let (mut pair, mut r, mut g, mut b) = (usize::MAX, 0i32, 0i32, 0i32);
    let mut i = 0;
    while i < n {
        if chroma != 0 && sx >> 1 != pair {
            pair = sx >> 1;
            let cb = unsafe { *((chroma + (sx & !1)) as *const u8) } as i32 - 128;
            let cr = unsafe { *((chroma + (sx | 1)) as *const u8) } as i32 - 128;
            r = 359 * cr >> 8;
            g = 88 * cb + 183 * cr >> 8;
            b = 454 * cb >> 8;
        }
        unsafe {
            let v = clamp as isize + *((luma + sx) as *const u8) as isize;
            let red = *((v + r as isize) as *const u8) as u32;
            let green = *((v - g as isize) as *const u8) as u32;
            let blue = *((v + b as isize) as *const u8) as u32;
            *((out + 2 * i) as *mut u16) = ((red & 0xf8) << 8 | (green & 0xfc) << 3 | blue >> 3) as u16;
        }
        sx += step;
        over += part;
        if over >= whole {
            over -= whole;
            sx += 1;
        }
        i += 1;
    }
    (sx, over)
}

/// The tile's `h` rows of `w` pixels, turned clockwise, into `w` rows of `h` pixels that are `stride` apart.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
unsafe fn turn(tile: &[[u16; TILE_W]; TILE_H], out: *mut u16, w: usize, h: usize, stride: usize) {
    let (tile, out) = (tile as *const _ as usize, out as usize);
    let mut x = 0;
    while x < w {
        let to = out + 2 * x * stride;
        // the ARM926 does not allocate on write: without this read each pixel goes to the PSRAM by itself
        #[cfg(target_arch = "arm")]
        unsafe {
            core::arch::asm!("ldrh {t}, [{a}]", "ldrh {t}, [{b}]", a = in(reg) to, b = in(reg) to + 2 * (h - 1), t = out(reg) _,
                options(nostack, readonly, preserves_flags));
        }
        let mut i = 0;
        while i < h {
            unsafe { *((to + 2 * i) as *mut u16) = *((tile + 2 * ((h - 1 - i) * TILE_W + x)) as *const u16) };
            i += 1;
        }
        x += 1;
    }
}

/// Puts a picture that a hardware decoder delivers as luma and chroma rows into a `tw` x `th` RGB565 one, like [`decode_to`].
pub struct Planar<'a> {
    out: &'a mut [u16],
    fit: Fit,
    /// How many times the decoder is to halve the picture (0..=2).
    pub shrink: u8,
    turned: bool,
}

impl<'a> Planar<'a> {
    /// `w` x `h` = the size of the picture in the file.
    pub fn new(w: usize, h: usize, mode: Mode, tw: usize, th: usize, out: &'a mut [u16]) -> Option<Self> {
        if w == 0 || h == 0 || tw == 0 || th == 0 {
            return None;
        }
        let out = out.get_mut(..tw * th)?;
        let (fit, shrink) = Fit::new(w, h, mode, tw, th).halved(2);
        if (fit.dw, fit.dh) != (tw, th) {
            out.fill(0);
        }
        Some(Planar { out, fit, shrink: shrink as u8, turned: false })
    }
    /// For a screen held on its side: `out` is `th` pixels wide and gets the `tw` x `th` picture turned clockwise.
    pub fn turned(self) -> Self {
        Planar { turned: true, ..self }
    }
    /// Rows from `y` on, `stride` bytes each. `chroma` = Cb, Cr pairs for two pixels, a row for each luma row or (`halved`) for
    /// two of them; empty = grey.
    pub fn rows(&mut self, y: usize, stride: usize, luma: &[u8], chroma: &[u8], halved: bool) {
        let f = self.fit;
        let rows = f.rows(y, y + luma.len() / stride);
        // `f.sx` without its division, which the phone does in software
        let (step, part) = (f.cw / f.dw, f.cw % f.dw);
        // By tiles: these stay in the data cache, and `out`, which is not in it, gets its pixels in bursts.
        let mut tile = [[0u16; TILE_W]; TILE_H];
        for top in rows.clone().step_by(TILE_H) {
            let th = TILE_H.min(rows.end - top);
            let mut start = (f.x0, 0);
            for left in (0..f.dw).step_by(TILE_W) {
                let tw = TILE_W.min(f.dw - left);
                let mut end = start;
                for (i, line) in tile[..th].iter_mut().enumerate() {
                    let sy = f.sy(top + i) - y;
                    let l = &luma[sy * stride..][..stride];
                    let c = if chroma.is_empty() { core::ptr::null() } else { chroma[(sy >> halved as u32) * stride..][..stride].as_ptr() };
                    assert!(left + tw <= f.dw && f.x0 + f.cw <= stride && stride % 2 == 0);
                    // SAFETY: the `dw` columns of the picture have their source below `x0 + cw`, so all reads are inside the two rows;
                    // `tw` pixels fit a line of the tile.
                    end = unsafe { convert(l.as_ptr(), c, line.as_mut_ptr(), tw, start, (step, part, f.dw)) };
                }
                start = end;
                if self.turned {
                    // the lowest row comes first
                    let to = f.at(left, top + th - 1);
                    let (row, col) = (to % f.tw, f.th - 1 - to / f.tw);
                    let out = &mut self.out[row * f.th + col..][..(tw - 1) * f.th + th];
                    // SAFETY: `tw` runs of `th` pixels, `f.th` apart, are inside `out`.
                    unsafe { turn(&tile, out.as_mut_ptr(), tw, th, f.th) };
                } else {
                    for (i, line) in tile[..th].iter().enumerate() {
                        self.out[f.at(left, top + i)..][..tw].copy_from_slice(&line[..tw]);
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ BMP

const MAX_W: usize = 4096;

fn bmp<S: Src>(s: &mut S, mode: Mode, out: &mut [u16], tw: usize, th: usize, scratch: &mut Scratch) -> Option<()> {
    let mut hd = [0u8; 34];
    if !s.exact(0, &mut hd) {
        return None;
    }
    let le = |o: usize| u32::from_le_bytes([hd[o], hd[o + 1], hd[o + 2], hd[o + 3]]);
    let (data, w, h) = (le(10), le(18) as i32, le(22) as i32);
    let bpp = match (u16::from_le_bytes([hd[28], hd[29]]), le(30)) {
        (24, 0) => 3,
        (32, 0 | 3) => 4,
        _ => return None,
    };
    if le(14) < 40 || w <= 0 || w as usize > MAX_W || h == 0 || h.unsigned_abs() > 16384 {
        return None;
    }
    let full_h = h.unsigned_abs() as usize;
    let fit = Fit::new(w as usize, full_h, mode, tw, th);
    let stride = (w as usize * bpp + 3) & !3;
    let row = &mut scratch.rows[0];
    for ty in 0..fit.dh {
        let sy = fit.sy(ty);
        let file_row = if h > 0 { full_h - 1 - sy } else { sy };
        let off = data.checked_add((file_row * stride) as u32)?;
        if !s.exact(off, &mut row[..w as usize * bpp]) {
            return None;
        }
        for tx in 0..fit.dw {
            let p = fit.sx(tx) * bpp;
            out[fit.at(tx, ty)] = rgb(row[p + 2], row[p + 1], row[p]);
        }
    }
    Some(())
}

// ------------------------------------------------------------------ PNG

fn png<S: Src>(s: &mut S, mode: Mode, out: &mut [u16], tw: usize, th: usize, ground: u16, scratch: &mut Scratch) -> Option<()> {
    let Scratch { rows, dict } = scratch;
    let mut at = 8u32;
    let mut ihdr = [0u8; 13];
    if !s.exact(at + 8, &mut ihdr) {
        return None;
    }
    let w = u32::from_be_bytes(ihdr[..4].try_into().unwrap()) as usize;
    let h = u32::from_be_bytes(ihdr[4..8].try_into().unwrap()) as usize;
    let (depth, color, interlace) = (ihdr[8], ihdr[9], ihdr[12]);
    let bpp = match color {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        6 => 4,
        _ => return None,
    };
    let small = matches!(depth, 1 | 2 | 4) && matches!(color, 0 | 3);
    if !(depth == 8 || small) || interlace != 0 || w == 0 || h == 0 || w > MAX_W || h > 16384 {
        return None;
    }
    let fit = Fit::new(w, h, mode, tw, th);
    let stride = if small { (w * depth as usize).div_ceil(8) } else { w * bpp };
    let mut palette = [0u8; 768];
    let mut clear = [255u8; 256];
    let under = [(ground >> 8 & 0xf8) as u8, (ground >> 3 & 0xfc) as u8, (ground << 3 & 0xf8) as u8];
    let mut inf = DecompressorOxide::new();
    let mut dict_pos = 0usize;
    let (mut y, mut x, mut cur) = (0usize, 0usize, 0usize);
    rows[1].fill(0);
    let mut chunk = [0u8; 2048];

    for _ in 0..100_000 {
        let mut hd = [0u8; 8];
        if !s.exact(at, &mut hd) {
            return None;
        }
        let len = u32::from_be_bytes(hd[..4].try_into().unwrap());
        let body = at + 8;
        match &hd[4..] {
            b"PLTE" => {
                s.read_at(body, &mut palette[..(len as usize).min(768)]);
            }
            b"tRNS" if color == 3 => {
                s.read_at(body, &mut clear[..(len as usize).min(256)]);
            }
            b"IEND" => return None,
            b"IDAT" => {
                let mut done = 0u32;
                while done < len {
                    let n = s.read_at(body + done, &mut chunk[..((len - done) as usize).min(2048)]);
                    if n == 0 {
                        return None;
                    }
                    done += n as u32;
                    let mut input = &chunk[..n];
                    loop {
                        let fl = flag::TINFL_FLAG_PARSE_ZLIB_HEADER | flag::TINFL_FLAG_HAS_MORE_INPUT;
                        let (status, used, made) = decompress(&mut inf, input, dict, dict_pos, fl);
                        input = &input[used..];
                        let mut bytes = &dict[dict_pos..dict_pos + made];
                        dict_pos = (dict_pos + made) & 32767;
                        // feed the inflated bytes into scanlines (each row: filter byte + stride bytes)
                        while !bytes.is_empty() {
                            let take = bytes.len().min(stride + 1 - x);
                            rows[cur][x..x + take].copy_from_slice(&bytes[..take]);
                            bytes = &bytes[take..];
                            x += take;
                            if x == stride + 1 {
                                let (a, b) = rows.split_at_mut(1);
                                let (row, prev) = if cur == 0 { (&mut a[0], &b[0]) } else { (&mut b[0], &a[0]) };
                                unfilter(row[0], &mut row[1..stride + 1], &prev[1..stride + 1], bpp)?;
                                for ty in fit.rows(y, y + 1) {
                                    for tx in 0..fit.dw {
                                        let sx = fit.sx(tx);
                                        let p = if small { 1 + sx * depth as usize / 8 } else { 1 + sx * bpp };
                                        // a sample of less than a byte
                                        let one = if small { row[p] >> (8 - depth as usize - sx * depth as usize % 8) & ((1 << depth) - 1) } else { row[p] };
                                        let (r, g, b, alpha) = match color {
                                            0 => {
                                                let v = if small { (one as u16 * 255 / ((1 << depth) - 1)) as u8 } else { one };
                                                (v, v, v, 255)
                                            }
                                            4 => (row[p], row[p], row[p], row[p + 1]),
                                            3 => {
                                                let i = one as usize * 3;
                                                (palette[i], palette[i + 1], palette[i + 2], clear[one as usize])
                                            }
                                            2 => (row[p], row[p + 1], row[p + 2], 255),
                                            _ => (row[p], row[p + 1], row[p + 2], row[p + 3]),
                                        };
                                        let m = |c: u8, u: u8| ((c as u16 * alpha as u16 + u as u16 * (255 - alpha as u16)) / 255) as u8;
                                        out[fit.at(tx, ty)] = rgb(m(r, under[0]), m(g, under[1]), m(b, under[2]));
                                    }
                                }
                                (x, y, cur) = (0, y + 1, cur ^ 1);
                                if y == h {
                                    return Some(());
                                }
                            }
                        }
                        match status {
                            TINFLStatus::HasMoreOutput => continue,
                            TINFLStatus::NeedsMoreInput => break,
                            _ => return None,
                        }
                    }
                }
            }
            _ => {}
        }
        at = body.checked_add(len)?.checked_add(4)?;
    }
    None
}

fn unfilter(kind: u8, row: &mut [u8], prev: &[u8], bpp: usize) -> Option<()> {
    let n = row.len();
    match kind {
        0 => {}
        1 => {
            for i in bpp..n {
                row[i] = row[i].wrapping_add(row[i - bpp]);
            }
        }
        2 => {
            for i in 0..n {
                row[i] = row[i].wrapping_add(prev[i]);
            }
        }
        3 => {
            for i in 0..n {
                let left = if i >= bpp { row[i - bpp] as u16 } else { 0 };
                row[i] = row[i].wrapping_add(((left + prev[i] as u16) / 2) as u8);
            }
        }
        4 => {
            for i in 0..n {
                let (a, c) = if i >= bpp { (row[i - bpp] as i32, prev[i - bpp] as i32) } else { (0, 0) };
                let b = prev[i] as i32;
                let p = a + b - c;
                let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                let pred = if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c };
                row[i] = row[i].wrapping_add(pred as u8);
            }
        }
        _ => return None,
    }
    Some(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{boxed::Box, vec, vec::Vec};

    fn run(bytes: &[u8]) -> Option<Box<Frame>> {
        run_as(bytes, Mode::Contain)
    }

    fn run_as(bytes: &[u8], mode: Mode) -> Option<Box<Frame>> {
        // TJpgDec's work area is static
        static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut f: Box<Frame> = vec![0u16; W * H].into_boxed_slice().try_into().unwrap();
        let mut scratch = Box::new(Scratch::new());
        let mut s = bytes;
        decode(&mut s, mode, &mut f, &mut scratch).then_some(f)
    }

    fn bmp_file(w: i32, h: i32, px: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let (aw, ah) = (w as usize, h.unsigned_abs() as usize);
        let stride = (aw * 3 + 3) & !3;
        let mut b = vec![0u8; 54 + stride * ah];
        b[..2].copy_from_slice(b"BM");
        b[10..14].copy_from_slice(&54u32.to_le_bytes());
        b[14..18].copy_from_slice(&40u32.to_le_bytes());
        b[18..22].copy_from_slice(&w.to_le_bytes());
        b[22..26].copy_from_slice(&h.to_le_bytes());
        b[28] = 24;
        for y in 0..ah {
            let row = if h > 0 { ah - 1 - y } else { y };
            for x in 0..aw {
                let [r, g, bl] = px(x, y);
                b[54 + row * stride + x * 3..][..3].copy_from_slice(&[bl, g, r]);
            }
        }
        b
    }

    const RED: u16 = 0xf800;
    const BLUE: u16 = 0x001f;
    fn halves(split: usize) -> impl Fn(usize, usize) -> [u8; 3] {
        move |_, y| if y < split { [255, 0, 0] } else { [0, 0, 255] }
    }

    #[test]
    fn wide_picture_is_letterboxed() {
        let f = run(&bmp_file(480, 320, halves(160))).unwrap();
        // 480x320 -> 240x160, rows 80..240
        assert_eq!(f[79 * W + 120], 0);
        assert_eq!(f[81 * W + 120], RED);
        assert_eq!(f[238 * W + 120], BLUE);
        assert_eq!(f[240 * W + 120], 0);
    }

    #[test]
    fn thumbnails_use_their_own_size() {
        // 4:3 picture, red top half / blue bottom half, into a 72x54 thumbnail with a 72-pixel row stride
        let file = bmp_file(640, 480, halves(240));
        let mut out = vec![0xffffu16; 72 * 54];
        let mut sc = Box::new(Scratch::new());
        assert!(decode_to(&mut &file[..], Mode::Cover, 72, 54, &mut out, &mut sc));
        assert_eq!((out[10 * 72 + 5], out[50 * 72 + 70]), (RED, BLUE));
        assert!(out.iter().all(|&p| p == RED || p == BLUE));
        // a buffer that is too small is refused, not overrun
        assert!(!decode_to(&mut &file[..], Mode::Cover, 72, 54, &mut out[..100], &mut sc));
        // Contain letterboxes inside the thumbnail
        let wide = bmp_file(640, 240, halves(120));
        assert!(decode_to(&mut &wide[..], Mode::Contain, 72, 54, &mut out, &mut sc));
        assert_eq!(out[0], 0);
        assert_eq!(out[27 * 72 + 36 - 20 * 72], 0);
    }

    #[test]
    fn cover_fills_the_screen_and_crops_the_sides() {
        // left quarter green, right quarter green, middle red: a 2:1 picture keeps only part of the middle
        let file = bmp_file(640, 320, |x, _| if (160..480).contains(&x) { [255, 0, 0] } else { [0, 255, 0] });
        let f = run_as(&file, Mode::Cover).unwrap();
        assert!(f.iter().all(|&p| p == RED));
    }

    #[test]
    fn cover_crops_top_and_bottom() {
        let file = bmp_file(240, 640, |_, y| if (160..480).contains(&y) { [255, 0, 0] } else { [0, 255, 0] });
        let f = run_as(&file, Mode::Cover).unwrap();
        assert!(f.iter().all(|&p| p == RED));
    }

    #[test]
    fn cover_enlarges_small_pictures() {
        let f = run_as(&bmp_file(30, 40, |_, _| [0, 0, 255]), Mode::Cover).unwrap();
        assert!(f.iter().all(|&p| p == BLUE));
    }

    #[test]
    fn damaged_bmp_never_panics() {
        // the firmware decodes wallpapers itself, so a bad file must not take the phone down
        let good = bmp_file(61, 47, halves(20));
        for i in 0..good.len().min(400) {
            for v in [0, 1, 0x7f, 0x80, 0xff] {
                let mut bad = good.clone();
                bad[i] = v;
                let _ = run_as(&bad, Mode::Cover);
                let _ = run_as(&bad, Mode::Contain);
            }
        }
    }

    #[test]
    fn planes_become_the_same_picture_as_a_file() {
        // red over blue, 640x480 padded to 640x480, delivered halved in strips of 8 rows
        let mut out = vec![0xffffu16; 72 * 54];
        let mut p = Planar::new(640, 480, Mode::Cover, 72, 54, &mut out).unwrap();
        assert_eq!(p.shrink, 2);
        for y in (0..120).step_by(4) {
            let (l, cb, cr) = if y < 60 { (76, 85, 255) } else { (29, 255, 107) };
            let chroma: Vec<u8> = (0..160 * 2).map(|i| if i % 2 == 0 { cb } else { cr }).collect();
            p.rows(y, 160, &[l; 160 * 4], &chroma, true);
        }
        assert_eq!((out[10 * 72 + 5], out[50 * 72 + 70]), (RED, BLUE));
        assert!(out.iter().all(|&p| p == RED || p == BLUE));
        // columns are picked exactly as in the software path: a ramp, enlarged and reduced
        for (w, tw) in [(100usize, 240usize), (250, 240), (333, 100)] {
            let mut out = vec![0; tw * 8];
            let mut p = Planar::new(w, 8, Mode::Contain, tw, 8, &mut out).unwrap();
            let (f, n) = (p.fit, w >> p.shrink);
            let ramp: Vec<u8> = (0..n * 8).map(|i| (i % n) as u8).collect();
            p.rows(0, n, &ramp, &[], false);
            for t in 0..f.dw {
                let v = f.sx(t) as u8;
                assert_eq!(out[f.at(t, 0)], rgb(v, v, v), "{w} {tw} {t}");
            }
        }
        // turned clockwise: the left end of the top row lands at the top of the right column
        let (mut flat, mut side) = (vec![0; 40 * 30], vec![0; 40 * 30]);
        let grey: Vec<u8> = (0..20 * 10).map(|i| i as u8).collect();
        Planar::new(20, 10, Mode::Whole, 40, 30, &mut flat).unwrap().rows(0, 20, &grey, &[], false);
        Planar::new(20, 10, Mode::Whole, 40, 30, &mut side).unwrap().turned().rows(0, 20, &grey, &[], false);
        assert_eq!((flat[4 * 40], flat[5 * 40 + 39], flat[24 * 40 + 39]), (0, rgb(19, 19, 19), rgb(199, 199, 199)));
        assert!((0..30).all(|y| (0..40).all(|x| flat[y * 40 + x] == side[x * 30 + 29 - y])));
        // grey, letterboxed
        let mut p = Planar::new(200, 50, Mode::Contain, 100, 100, &mut vec![0; 10000][..]).map(|_| ()).is_some();
        p &= Planar::new(200, 50, Mode::Contain, 100, 100, &mut [0; 10]).is_none();
        assert!(p);
    }

    #[test]
    fn top_down_bmp() {
        let f = run(&bmp_file(240, -320, halves(160))).unwrap();
        assert_eq!((f[0], f[319 * W]), (RED, BLUE));
    }

    #[test]
    fn small_picture_is_centred() {
        let f = run(&bmp_file(10, 10, halves(5))).unwrap();
        assert_eq!(f[155 * W + 115], RED);
        assert_eq!(f[164 * W + 124], BLUE);
        assert_eq!(f.iter().filter(|&&p| p != 0).count(), 100);
    }

    #[test]
    fn png_scales_down() {
        let (w, h) = (100usize, 640usize);
        let mut raw = Vec::new();
        for y in 0..h {
            raw.push(0);
            for _ in 0..w {
                raw.extend_from_slice(if y < 320 { &[255, 0, 0] } else { &[0, 0, 255] });
            }
        }
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |t: &[u8], d: &[u8]| {
            file.extend_from_slice(&(d.len() as u32).to_be_bytes());
            file.extend_from_slice(t);
            file.extend_from_slice(d);
            file.extend_from_slice(&[0; 4]);
        };
        let mut ihdr = [0u8; 13];
        ihdr[..4].copy_from_slice(&(w as u32).to_be_bytes());
        ihdr[4..8].copy_from_slice(&(h as u32).to_be_bytes());
        ihdr[8] = 8;
        ihdr[9] = 2;
        chunk(b"IHDR", &ihdr);
        // zlib stream of stored deflate blocks
        let mut z = vec![0x78, 0x01];
        for (i, b) in raw.chunks(65535).enumerate() {
            z.push(((i + 1) * 65535 >= raw.len()) as u8);
            z.extend_from_slice(&(b.len() as u16).to_le_bytes());
            z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
            z.extend_from_slice(b);
        }
        let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), &v| ((a + v as u32) % 65521, (b + (a + v as u32) % 65521) % 65521));
        z.extend_from_slice(&(b << 16 | a).to_be_bytes());
        chunk(b"IDAT", &z);
        chunk(b"IEND", &[]);
        let f = run(&file).unwrap();
        assert_eq!(f[5 * W + 120], RED);
        assert_eq!(f[315 * W + 120], BLUE);
        assert_eq!(f[5 * W + 5], 0);
    }

    /// A PNG with these rows, each beginning with its filter.
    fn small_png(w: u32, h: u32, depth: u8, color: u8, more: &[(&[u8], &[u8])], raw: &[u8]) -> Vec<u8> {
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |t: &[u8], d: &[u8]| {
            file.extend_from_slice(&(d.len() as u32).to_be_bytes());
            file.extend_from_slice(t);
            file.extend_from_slice(d);
            file.extend_from_slice(&[0; 4]);
        };
        chunk(b"IHDR", &[&w.to_be_bytes()[..], &h.to_be_bytes(), &[depth, color, 0, 0, 0]].concat());
        more.iter().for_each(|(t, d)| chunk(t, d));
        let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), &v| ((a + v as u32) % 65521, (b + (a + v as u32) % 65521) % 65521));
        let n = raw.len() as u16;
        chunk(b"IDAT", &[&[0x78, 1, 1][..], &n.to_le_bytes(), &(!n).to_le_bytes(), raw, &(b << 16 | a).to_be_bytes()].concat());
        chunk(b"IEND", &[]);
        file
    }

    #[test]
    fn small_and_transparent_pictures_on_a_ground() {
        let white = 0xffff;
        // 4 bits a pixel, of three colours the first is clear
        let palette = [9, 9, 9, 255, 0, 0, 0, 0, 255];
        let file = small_png(3, 1, 4, 3, &[(b"PLTE", &palette), (b"tRNS", &[0])], &[0, 0x01, 0x20]);
        let mut out = [1u16; 3];
        assert_eq!(size(&mut &file[..]), Some((3, 1)));
        assert!(decode_on(&mut &file[..], Mode::Contain, 3, 1, white, &mut out, &mut Scratch::new()));
        assert_eq!(out, [white, RED, BLUE]);
        // one bit
        let file = small_png(9, 1, 1, 0, &[], &[0, 0b1010_0000, 0x80]);
        let mut out = [1u16; 9];
        assert!(decode_on(&mut &file[..], Mode::Contain, 9, 1, white, &mut out, &mut Scratch::new()));
        assert_eq!(out, [white, 0, white, 0, 0, 0, 0, 0, white]);
        // half clear
        let file = small_png(1, 1, 8, 6, &[], &[0, 0, 0, 0, 128]);
        let mut out = [1u16; 1];
        assert!(decode_on(&mut &file[..], Mode::Contain, 1, 1, white, &mut out, &mut Scratch::new()));
        assert!((out[0] >> 11).abs_diff(16) <= 1);
        assert_eq!(size(&mut &[0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 1, 0xff, 0xc0, 0, 17, 8, 0, 90, 1, 44, 3, 0, 0, 0, 0, 0, 0, 0, 0][..]), Some((300, 90)));
        assert_eq!(size(&mut &[7u8; 40][..]), None);
    }

    #[test]
    fn rejects_junk_and_truncation() {
        assert!(run(b"not a picture").is_none());
        assert!(run(&bmp_file(100, 100, halves(50))[..500]).is_none());
        assert!(run(&[0xff, 0xd8, 0xff, 0xe0, 0, 4]).is_none());
    }
}
