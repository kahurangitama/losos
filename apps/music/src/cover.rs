//! Album art -> a SIZE x SIZE RGB565 image (centre-cropped to a square). Baseline JPEG and non-interlaced 8-bit PNG.
use crate::src::Src;
use crate::tags::{Cover, CoverKind};
use miniz_oxide::inflate::core::{decompress, inflate_flags as flag, DecompressorOxide};
use miniz_oxide::inflate::TINFLStatus;

pub const SIZE: usize = 136;
pub type Image = [u16; SIZE * SIZE];

fn rgb565(r: u8, g: u8, b: u8) -> u16 {
    sc_sdk::rgb(r, g, b)
}

/// Source coordinate sampled by each output coordinate, for a centred square crop of a w x h image.
#[derive(Clone, Copy)]
struct Fit {
    x0: usize,
    y0: usize,
    side: usize,
}

impl Fit {
    fn new(w: usize, h: usize) -> Fit {
        let side = w.min(h);
        Fit { x0: (w - side) / 2, y0: (h - side) / 2, side }
    }
    fn src(&self, t: usize) -> usize {
        t * self.side / SIZE
    }
    /// Output coordinates whose source (relative to the crop) lies in `[a, b)`.
    fn targets(&self, a: usize, b: usize) -> core::ops::Range<usize> {
        let first = |v: usize| (v * SIZE).div_ceil(self.side).min(SIZE);
        first(a)..first(b)
    }
}

pub fn decode<S: Src>(s: &mut S, c: &Cover, out: &mut Image) -> bool {
    out.fill(0);
    let end = c.offset.saturating_add(c.len).min(s.size());
    match c.kind {
        CoverKind::Jpeg => jpeg(s, c.offset, end, out),
        CoverKind::Png => png(s, c.offset, end, out).is_some(),
    }
}

// ------------------------------------------------------------------ JPEG

struct Jpeg<'a, S: Src> {
    s: &'a mut S,
    at: u32,
    end: u32,
    out: &'a mut Image,
    fit: Fit,
}

type ReadFn = extern "C" fn(*mut core::ffi::c_void, *mut u8, usize) -> usize;
type SizeFn = extern "C" fn(*mut core::ffi::c_void, i32, i32) -> i32;
type RectFn = extern "C" fn(*mut core::ffi::c_void, *const u8, i32, i32, i32, i32);
extern "C" {
    fn music_jpeg(ctx: *mut core::ffi::c_void, read: ReadFn, size: SizeFn, rect: RectFn) -> i32;
}

extern "C" fn jpeg_read<S: Src>(ctx: *mut core::ffi::c_void, buf: *mut u8, n: usize) -> usize {
    let j = unsafe { &mut *(ctx as *mut Jpeg<S>) };
    let n = n.min((j.end - j.at) as usize);
    let got = if buf.is_null() { n } else { j.s.read_at(j.at, unsafe { core::slice::from_raw_parts_mut(buf, n) }) };
    j.at += got as u32;
    got
}

extern "C" fn jpeg_size<S: Src>(ctx: *mut core::ffi::c_void, w: i32, h: i32) -> i32 {
    let j = unsafe { &mut *(ctx as *mut Jpeg<S>) };
    let mut scale = 0;
    while scale < 3 && (w.min(h) >> (scale + 1)) as usize >= SIZE {
        scale += 1;
    }
    j.fit = Fit::new(((w >> scale) as usize).max(1), ((h >> scale) as usize).max(1));
    scale
}

extern "C" fn jpeg_rect<S: Src>(ctx: *mut core::ffi::c_void, rgb: *const u8, left: i32, top: i32, w: i32, h: i32) {
    let j = unsafe { &mut *(ctx as *mut Jpeg<S>) };
    let (left, top, w, h) = (left as usize, top as usize, w as usize, h as usize);
    let px = unsafe { core::slice::from_raw_parts(rgb, w * h * 3) };
    let f = j.fit;
    for ty in f.targets(top.saturating_sub(f.y0), (top + h).saturating_sub(f.y0)) {
        let sy = f.y0 + f.src(ty) - top;
        for tx in f.targets(left.saturating_sub(f.x0), (left + w).saturating_sub(f.x0)) {
            let p = (sy * w + f.x0 + f.src(tx) - left) * 3;
            j.out[ty * SIZE + tx] = rgb565(px[p], px[p + 1], px[p + 2]);
        }
    }
}

fn jpeg<S: Src>(s: &mut S, at: u32, end: u32, out: &mut Image) -> bool {
    let mut j = Jpeg { s, at, end, out, fit: Fit::new(1, 1) };
    unsafe { music_jpeg(&mut j as *mut _ as *mut _, jpeg_read::<S>, jpeg_size::<S>, jpeg_rect::<S>) == 0 }
}

// ------------------------------------------------------------------ PNG

const MAX_W: usize = 2048;
static mut ROWS: [[u8; MAX_W * 4 + 1]; 2] = [[0; MAX_W * 4 + 1]; 2];
static mut DICT: [u8; 32768] = [0; 32768];

fn png<S: Src>(s: &mut S, start: u32, end: u32, out: &mut Image) -> Option<()> {
    // SAFETY: the app is single-threaded and this is the only user of these buffers.
    let (rows, dict) = unsafe { (&mut *core::ptr::addr_of_mut!(ROWS), &mut *core::ptr::addr_of_mut!(DICT)) };
    let mut at = start + 8;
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
    if depth != 8 || interlace != 0 || w == 0 || h == 0 || w > MAX_W || h > 8192 {
        return None;
    }
    let fit = Fit::new(w, h);
    let stride = w * bpp;
    let mut palette = [0u8; 768];
    let mut inf = DecompressorOxide::new();
    let mut dict_pos = 0usize;
    let (mut y, mut x, mut cur) = (0usize, 0usize, 0usize);
    rows[1].fill(0);
    let mut chunk = [0u8; 2048];

    for _ in 0..100_000 {
        let mut hd = [0u8; 8];
        if at + 8 > end || !s.exact(at, &mut hd) {
            return None;
        }
        let len = u32::from_be_bytes(hd[..4].try_into().unwrap());
        let body = at + 8;
        match &hd[4..] {
            b"PLTE" => {
                s.read_at(body, &mut palette[..(len as usize).min(768)]);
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
                                for ty in fit.targets(y.saturating_sub(fit.y0), (y + 1).saturating_sub(fit.y0)) {
                                    if y < fit.y0 {
                                        break;
                                    }
                                    for tx in 0..SIZE {
                                        let p = 1 + (fit.x0 + fit.src(tx)) * bpp;
                                        let (r, g, b) = match color {
                                            0 | 4 => (row[p], row[p], row[p]),
                                            3 => {
                                                let i = row[p] as usize * 3;
                                                (palette[i], palette[i + 1], palette[i + 2])
                                            }
                                            _ => (row[p], row[p + 1], row[p + 2]),
                                        };
                                        out[ty * SIZE + tx] = rgb565(r, g, b);
                                    }
                                }
                                (x, y, cur) = (0, y + 1, cur ^ 1);
                                if y == h || y >= fit.y0 + fit.side {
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
