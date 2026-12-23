//! Whole frames, fast enough to animate. Same pictures as `scanline565` within a few levels, made cheaper by
//! - working out what depends only on the frame, or only on the column, once;
//! - computing colours on a coarse grid and interpolating in between; cells where that would be visibly wrong (edges, rims)
//!   are split, down to exact pixels;
//! - skipping the surfaces that are completely covered.
use crate::kernel::{self, pixel, Cell, Packed, Span, BIAS};
use crate::{hash, sine, Color, Colors, RenderError, Renderer, Style, Vertex, Q};

/// The size of a grid cell.
const N: usize = 8;
/// How far (Q12) the interpolated middle of a cell may be from the exact colour: two levels of green.
const TOLERANCE: i32 = 128;
/// The largest frame.
const MAX_WIDTH: usize = 240;
const MAX_HEIGHT: usize = 320;
/// On the border between two surfaces.
const EDGE: u32 = u32::MAX;

/// Memory for [`Renderer::frame565`]. Only integers, and what they are does not matter: any aligned memory will do.
#[repr(C)]
pub struct Work {
    facets: [Facet; 7 * 6 * 2],
    corners: [[Sample; MAX_WIDTH / N + 1]; 2],
    columns: [[i16; 13]; MAX_WIDTH + 1],
    rows: [i16; MAX_HEIGHT + 1],
    /// One row of cells: the processor's cache takes the single pixels, the frame gets them in one go.
    band: [u16; MAX_WIDTH * N],
}

impl Work {
    pub const fn new() -> Work {
        Work {
            facets: [Facet::NONE; 84],
            corners: [[Sample { color: Color([0; 3]), surface: 0 }; MAX_WIDTH / N + 1]; 2],
            columns: [[0; 13]; MAX_WIDTH + 1],
            rows: [0; MAX_HEIGHT + 1],
            band: [0; MAX_WIDTH * N],
        }
    }
}

impl Default for Work {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy)]
struct Facet {
    /// The edge functions, negative outside: the value at the left end of the top row, the step per pixel and `b` of `v * b`.
    edges: [(i32, i32, i32); 3],
    /// 2^32 / the step per pixel, rounded up.
    inverses: [u32; 3],
    /// The first and last column and row it can touch.
    x: (i32, i32),
    y: (i32, i32),
    /// 65536 / the number of columns.
    inverse: i32,
    color: Color,
    center: (i32, i32),
    shade: i32,
    glint: i32,
}

/// What the styles compute once per frame.
#[derive(Clone, Copy, Default)]
struct Wave {
    hi: Color,
    low: Color,
}

#[derive(Clone, Copy, Default)]
struct Orb {
    y: i32,
    r2: i32,
    inverse: i32,
    third: i32,
    main: Color,
    shade: Color,
}

struct Scene<'a> {
    style: Style,
    c: Colors,
    j: [i32; 6],
    phase: i32,
    aspect_y: i32,
    waves: [Wave; 4],
    orbs: [Orb; 4],
    columns: &'a [[i16; 13]],
    rows: &'a [i16],
    r: &'a Renderer,
}

#[derive(Clone, Copy, Default)]
struct Sample {
    color: Color,
    /// Colours change smoothly within one surface, except on an [`EDGE`].
    surface: u32,
}

/// How much the wave `layer` covers, instead of what its outline says.
#[derive(Clone, Copy)]
struct Forced {
    layer: usize,
    cover: i32,
}

const AS_IS: Forced = Forced { layer: usize::MAX, cover: 0 };

impl Scene<'_> {
    /// The column and row may lie just outside the frame.
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn sample(&self, x: usize, y: usize) -> Sample {
        self.sample_with(x, y, AS_IS)
    }

    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn sample_with(&self, x: usize, y: usize, forced: Forced) -> Sample {
        let v = place(y, self.r.y_step);
        match self.style {
            Style::Aurora => self.aurora(&self.columns[x], v, self.rows[y] as i32),
            Style::Ocean => self.ocean(&self.columns[x], v, forced),
            Style::Plasma => self.plasma(&self.columns[x], place(x, self.r.x_step), v, self.rows[y] as i32),
            Style::Orbs => self.orbs(&self.columns[x], v),
            Style::Crystal => Sample { color: Color([0; 3]), surface: 0 }, // drawn by `crystal565`
        }
    }

    #[inline(always)]
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn aurora(&self, col: &[i16; 13], v: i32, ambient: i32) -> Sample {
        let c = &self.c;
        let (sweep, far, veil, fold) = (col[0] as i32, col[1] as i32, col[2] as i32, col[3] as i32);
        let d = v - sweep;
        let mut out = mix(c.base, &c.shadow, ambient);
        let haze = falloff(d - 450, 5000);
        out = mix(out, &c.body, mul(haze, 2100));
        let sheet = falloff(d + 260, 10100);
        if sheet > 0 {
            out = mix(out, &c.accent, mul(sheet, 2700 + mul(sin(fold + d * 2), 700)));
        }
        out = glow(out, &c.light, d - 80, 24000, 2050);
        out = glow(out, &c.body, v - far, 12500, 2300);
        out = glow(out, &c.accent, v - far - 120, 29000, 850);
        Sample { color: glow(out, &c.body, v - veil, 6200, 900), surface: 0 }
    }

    #[inline(always)]
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn ocean(&self, col: &[i16; 13], v: i32, forced: Forced) -> Sample {
        let c = &self.c;
        // the frontmost wave that covers everything behind it
        let mut from = 4;
        while from > 0 {
            let i = from - 1;
            if if i == forced.layer { forced.cover == Q } else { (v - col[i * 3] as i32 + 17) * 110 >= Q } {
                break;
            }
            from = i;
        }
        let mut out = Sample { color: Color([0; 3]), surface: 0 };
        if from == 0 {
            out.color = mix(c.base, &c.shadow, mul(smooth(v + col[12] as i32), 2800));
        }
        let mut next = if from == 0 { 0 } else { from - 1 };
        while next < 4 {
            let i = next;
            next += 1;
            let d = v - col[i * 3] as i32;
            let alpha = if i == forced.layer { forced.cover } else { smooth((d + 17) * 110) };
            if alpha == 0 {
                continue;
            }
            let Wave { hi, low } = self.waves[i];
            let mut surface = gain(mix(hi, &low, smooth(d * 2)), col[i * 3 + 1] as i32);
            surface = glow(surface, &c.light, d - 35, 36000, 900 + i as i32 * 220);
            surface = glow(surface, &hi, d - col[i * 3 + 2] as i32, 15000, 1200);
            out = if alpha == Q { Sample { color: surface, surface: i as u32 + 1 } } else { Sample { color: mix(out.color, &surface, alpha), surface: EDGE } };
        }
        out
    }

    #[inline(always)]
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn plasma(&self, col: &[i16; 13], u: i32, v: i32, bend: i32) -> Sample {
        let c = &self.c;
        let (dy, patch, vignette) = (col[0] as i32, col[1] as i32, col[2] as i32);
        let (x, y) = (u + bend, v + dy);
        let field = 2100
            + mul(sin(mul(x, 2500) + mul(y, 2200) + self.j[4] / 3 + self.phase), 1900)
            + mul(cos(mul(y, 3900) - mul(x, 1200) + self.j[5] / 2), 850);
        let f = unit(field);
        let mut out = mix(c.base, &c.shadow, smooth(f * 2));
        if f > 650 {
            out = mix(out, &c.body, smooth((f - 650) * 2));
        }
        out = glow(out, &c.accent, field - 3280, 6200, 3500);
        out = glow(out, &c.light, field - 3900, 9200, 3100);
        let lobe = falloff(field - 1150, 8500);
        if lobe > 0 {
            out = mix(out, &c.body, mul(mul(lobe, patch), 2100));
        }
        out = glow(out, &c.base, field - 120, 12500, 2500);
        Sample { color: gain(out, Q - mul(vignette + mul(v - Q / 2, v - Q / 2), 850)), surface: 0 }
    }

    #[inline(always)]
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn orbs(&self, col: &[i16; 13], v: i32) -> Sample {
        let c = &self.c;
        let mut d2 = [0; 4];
        let mut dy = [0; 4];
        let mut from = 4;
        while from > 0 {
            let i = from - 1;
            let o = &self.orbs[i];
            dy[i] = mul(v - o.y, self.aspect_y);
            d2[i] = col[i * 2 + 1] as i32 + mul(dy[i], dy[i]);
            // completely covers the ones before
            if d2[i] <= 3 * o.r2 && (Q + 60 - mul(d2[i], o.inverse)) * 44 >= Q {
                break;
            }
            from = i;
        }
        let mut out = Sample { color: Color([0; 3]), surface: 0 };
        if from == 0 {
            out.color = mix(c.base, &c.shadow, mul(smooth(v), 2300));
        }
        let mut next = if from == 0 { 0 } else { from - 1 };
        while next < 4 {
            let i = next;
            next += 1;
            let o = &self.orbs[i];
            if d2[i] > 3 * o.r2 {
                continue;
            }
            let q2 = mul(d2[i], o.inverse);
            let coverage = smooth((Q + 60 - q2) * 44);
            if coverage < Q {
                let halo = if q2 > Q { smooth(Q - mul(q2 - Q, 5900)) } else { Q };
                out.color = mix(out.color, &o.main, mul(halo, if q2 > Q { 550 } else { 800 }));
                if coverage == 0 {
                    continue;
                }
            }
            let (dx, dy) = (col[i * 2] as i32, dy[i]);
            let light = unit(2350 - mul(dx, 2500) - mul(dy, 3000));
            let mut surface = mix(o.shade, &o.main, mul(light, 3400) + mul(smooth(Q - q2), 900));
            let (hx, hy) = (dx + o.third, dy + o.third);
            let hq = mul(mul(hx, hx) + mul(hy, hy), o.inverse);
            if hq * 2 < Q {
                surface = mix(surface, &c.light, mul(smooth(Q - hq * 2), 2000));
            }
            surface = glow(surface, &c.light, q2 - Q + 115, 20000, 1000 + light / 5);
            if q2 > 1500 {
                surface = mix(surface, &c.base, mul(smooth(q2 - 1500), 1000));
            }
            out = if coverage == Q { Sample { color: surface, surface: i as u32 + 1 } } else { Sample { color: mix(out.color, &surface, coverage), surface: EDGE } };
        }
        out
    }

    /// How much the wave `i` covers a pixel.
    #[inline(always)]
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn cover(&self, i: usize, x: usize, y: usize) -> i32 {
        smooth((place(y, self.r.y_step) - self.columns[x][i * 3] as i32 + 17) * 110)
    }

    /// Draw a cell the outline of one wave goes through: what is behind the wave and the wave itself, each interpolated, and
    /// mixed by how much the wave covers. `false` if there is more to it.
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn outline(&self, px: &mut [u16], w: usize, size: usize, x: usize, y: usize) -> bool {
        if !matches!(self.style, Style::Ocean) {
            return false;
        }
        let mut i = 4;
        loop {
            if i == 0 {
                return false;
            }
            i -= 1;
            if self.cover(i, x, y) | self.cover(i, x + size, y) | self.cover(i, x, y + size) | self.cover(i, x + size, y + size) != 0 {
                break;
            }
        }
        let mut over = [0; N * N];
        let mut side = 0;
        while side < 2 {
            let f = Forced { layer: i, cover: side * Q };
            let c = [self.sample_with(x, y, f), self.sample_with(x + size, y, f), self.sample_with(x, y + size, f), self.sample_with(x + size, y + size, f)];
            if !is_smooth(&c, &self.sample_with(x + size / 2, y + size / 2, f)) {
                return false;
            }
            if side == 0 {
                cell(px, w, size, &c);
            } else {
                cell(&mut over, N, size, &c);
            }
            side += 1;
        }
        let mut yy = 0;
        while yy < size {
            let (out, over) = (&mut px[yy * w..][..size], &over[yy * N..][..size]);
            let mut xx = 0;
            while xx < size {
                let t = (self.cover(i, x + xx, y + yy) + 64 >> 7) as u32;
                if t == 32 {
                    out[xx] = over[xx];
                } else if t != 0 {
                    // green in the upper half, so that all three can be multiplied at once
                    let (a, b) = (out[xx] as u32, over[xx] as u32);
                    let (a, b) = ((a | a << 16) & 0x07e0_f81f, (b | b << 16) & 0x07e0_f81f);
                    let m = (a * (32 - t) + b * t + 0x0200_8010) >> 5 & 0x07e0_f81f;
                    out[xx] = (m | m >> 16) as u16;
                }
                xx += 1;
            }
            yy += 1;
        }
        true
    }
}

impl Facet {
    const NONE: Facet =
        Facet { edges: [(0, 0, 0); 3], inverses: [0; 3], x: (0, 0), y: (0, 0), inverse: 0, color: Color([0; 3]), center: (0, 0), shade: 0, glint: 0 };
}

/// The coordinate of a column or row.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn place(i: usize, step: u32) -> i32 {
    ((i as u32 * step + 32768) >> 16) as i32
}

// The arithmetic of the engine for ARM code: the processor multiplies by 16 bits in one cycle.

/// `a * b >> 16` for a 16-bit `b`.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn mulw(a: i32, b: i32) -> i32 {
    #[cfg(target_arch = "arm")]
    // SAFETY: only arithmetic.
    unsafe {
        let r;
        core::arch::asm!("smulwb {r}, {a}, {b}", r = lateout(reg) r, a = in(reg) a, b = in(reg) b, options(pure, nomem, nostack, preserves_flags));
        r
    }
    #[cfg(not(target_arch = "arm"))]
    ((a as i64 * b as i16 as i64 >> 16) as i32)
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn mul(a: i32, b: i32) -> i32 {
    (a * b) >> 12
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn unit(v: i32) -> i32 {
    if v < 0 {
        0
    } else if v > Q {
        Q
    } else {
        v
    }
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn smooth(v: i32) -> i32 {
    if v <= 0 {
        return 0;
    }
    if v >= Q {
        return Q;
    }
    mul(mul(v, v), 3 * Q - 2 * v)
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn abs(v: i32) -> i32 {
    if v < 0 {
        -v
    } else {
        v
    }
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn falloff(d: i32, inverse_width: i32) -> i32 {
    smooth(Q - mul(abs(d), inverse_width))
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn sin(p: i32) -> i32 {
    let at = p >> 4;
    let a = sine::SINE[at as usize & 255] as i32;
    let b = sine::SINE[(at + 1) as usize & 255] as i32;
    a + (((b - a) * (p & 15)) >> 4)
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn cos(p: i32) -> i32 {
    sin(p + Q / 4)
}

/// `t` is 0..=4096.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn mix(a: Color, b: &Color, t: i32) -> Color {
    let ([r, g, b_], [r1, g1, b1]) = (a.0, b.0);
    Color([r + mulw((r1 - r) << 4, t), g + mulw((g1 - g) << 4, t), b_ + mulw((b1 - b_) << 4, t)])
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn gain(c: Color, t: i32) -> Color {
    let [r, g, b] = c.0;
    Color([unit(mul(r, t)), unit(mul(g, t)), unit(mul(b, t))])
}

/// Mix `with` in by how close `d` is to zero.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn glow(out: Color, with: &Color, d: i32, inverse_width: i32, amount: i32) -> Color {
    match falloff(d, inverse_width) {
        0 => out,
        t => mix(out, with, mul(t, amount)),
    }
}

/// A little away from the ends of the range, so that rounding in the kernels never leaves it.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn pack(c: Color) -> Packed {
    let [r, g, b] = c.0;
    let r = ((r * 31) >> 1) - (r >> 3) + 240;
    let g = ((g * 63) >> 2) - (g >> 4) + 120;
    let b = ((b * 31) >> 1) - (b >> 3) + 240;
    [(r << 16 | b) as u32, (g as u32) << 16]
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn fields(c: Packed) -> (i32, i32, i32) {
    ((c[0] >> 16) as i32, (c[1] >> 16) as i32, (c[0] & 0xffff) as i32)
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn both(r: i32, b: i32) -> u32 {
    ((r << 16) as u32).wrapping_add(b as u32)
}

/// The colours at the corners of a cell: top left, top right, bottom left, bottom right.
type Corners = [Sample; 4];

/// Whether a cell with these corners and this middle can be interpolated.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn is_smooth(c: &Corners, m: &Sample) -> bool {
    let [a, b, d, e] = c;
    if m.surface == EDGE || a.surface != m.surface || b.surface != m.surface || d.surface != m.surface || e.surface != m.surface {
        return false;
    }
    let mut i = 0;
    while i < 3 {
        let off = m.color.0[i] - ((a.color.0[i] + b.color.0[i] + d.color.0[i] + e.color.0[i]) >> 2);
        if off > TOLERANCE || off < -TOLERANCE {
            return false;
        }
        i += 1;
    }
    true
}

/// Draw an interpolated cell; `px` starts at its first pixel.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn cell(px: &mut [u16], width: usize, size: usize, c: &Corners) {
    let shift = if size == 8 { 3 } else { 2 };
    let (left, right) = (pack(c[0].color), pack(c[1].color));
    let ((r0, g0, b0), (r1, g1, b1)) = (fields(left), fields(right));
    let ((r2, g2, b2), (r3, g3, b3)) = (fields(pack(c[2].color)), fields(pack(c[3].color)));
    let (r, g, b) = ((r1 - r0) >> shift, g1 - g0, (b1 - b0) >> shift);
    let (rr, gg, bb) = ((r3 - r2) >> shift, g3 - g2, (b3 - b2) >> shift);
    let mut cell = Cell {
        left,
        left_step: [both((r2 - r0) >> shift, (b2 - b0) >> shift), ((g2 - g0) << (16 - shift)) as u32],
        // half a unit of the pixel format more, to round
        step: [both(r + BIAS + 16, b + BIAS + 32), ((g << (16 - shift)) as u32).wrapping_add(1 << 20)],
        step_step: [both((rr - r) >> shift, (bb - b) >> shift), ((gg - g) << (16 - 2 * shift)) as u32],
    };
    kernel::cell(px, width, size, &mut cell);
}

impl Renderer {
    /// Render the whole frame, `width * height` RGB565 pixels. The width and height are multiples of 8, at most 240 x 320.
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    pub fn frame565(&self, work: &mut Work, px: &mut [u16]) -> Result<(), RenderError> {
        let (w, h) = (self.width, self.height);
        if w % N != 0 || h % N != 0 || w > MAX_WIDTH || h > MAX_HEIGHT {
            return Err(RenderError::InvalidDimensions);
        }
        if px.len() < w * h {
            return Err(RenderError::BufferTooShort);
        }
        let Work { facets, corners: [top, bottom], columns, rows, band } = work;
        if self.cfg.style == Style::Crystal {
            self.facets(facets);
            self.crystal565(facets, &mut band[..w * N], px);
            return Ok(());
        }
        let scene = self.scene(columns, rows);
        let (mut top, mut bottom) = (top, bottom);
        let cells = w / N;
        for (i, c) in top[..=cells].iter_mut().enumerate() {
            *c = scene.sample(i * N, 0);
        }
        let band = &mut band[..w * N];
        for (row, out) in px[..w * h].chunks_exact_mut(w * N).enumerate() {
            let y = row * N;
            for (i, c) in bottom[..=cells].iter_mut().enumerate() {
                *c = scene.sample(i * N, y + N);
            }
            for i in 0..cells {
                split(&scene, band, w, i * N, y, &[top[i], top[i + 1], bottom[i], bottom[i + 1]]);
            }
            out.copy_from_slice(band);
            core::mem::swap(&mut top, &mut bottom);
        }
        Ok(())
    }

    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn scene<'a>(&'a self, columns: &'a mut [[i16; 13]; MAX_WIDTH + 1], rows: &'a mut [i16; MAX_HEIGHT + 1]) -> Scene<'a> {
        let (j, p, c) = (&self.j, self.phase(), self.c);
        let mut s = Scene {
            style: self.cfg.style, c, j: *j, phase: p, aspect_y: self.aspect_y, waves: Default::default(), orbs: Default::default(),
            columns: &[], rows: &[], r: self,
        };
        for (y, r) in rows[..=self.height].iter_mut().enumerate() {
            let v = self.v(y);
            *r = match self.cfg.style {
                Style::Aurora => mul(falloff(v - 2700, Q + 600), 1900),
                Style::Plasma => mul(sin(v + j[0] / 2 + p), 1000) + mul(sin(v * 2 + j[1] - p), 300),
                _ => 0,
            } as i16;
        }
        s.rows = rows;
        let mut centers = [0; 4];
        if self.cfg.style == Style::Ocean {
            for (i, w) in s.waves.iter_mut().enumerate() {
                let i = i as i32;
                *w = Wave { hi: c.body.mix(c.accent, 600 + i * 880), low: c.shadow.mix(c.body, 450 + i * 470) };
            }
        } else if self.cfg.style == Style::Orbs {
            let orbs = [
                (950, 2850, 1150, c.body, c.shadow),
                (3070, 1600, 1460, c.accent, c.shadow),
                (3500, 3950, 1050, c.body, c.accent),
                (850, 480, 570, c.accent, c.body),
            ];
            for (i, (cx, cy, r, main, shade)) in orbs.into_iter().enumerate() {
                centers[i] = cx + mul(sin(p + j[i]), 180);
                let r2 = mul(r, r);
                s.orbs[i] = Orb { y: cy + mul(cos(p + j[i + 2]), 150), r2, inverse: Q * Q / r2, third: r / 3, main, shade };
            }
        }
        for (x, col) in columns[..=self.width].iter_mut().enumerate() {
            let u = self.u(x);
            match self.cfg.style {
                Style::Aurora => {
                    let sweep = 2550 - mul(u, 1900) + mul(sin(mul(u, 3000) + j[0] / 3 + p), 520) + mul(sin(mul(u, 5600) + j[1] / 2 - p), 180);
                    let far = sweep + 900 + mul(sin(u * 2 + j[3] - p), 360);
                    let veil = sweep - 970 + mul(sin(u * 2 + j[4]), 250);
                    let fold = u * 5 + mul(sin(u * 2 + j[2] + p), 800);
                    (col[0], col[1], col[2], col[3]) = (sweep as i16, far as i16, veil as i16, fold as i16);
                }
                Style::Ocean => {
                    col[12] = mul(cos(u + j[0]), 380) as i16;
                    for i in 0..4 {
                        let k = i as i32;
                        let curve = 1050 + k * 720 + mul(sin(mul(u, 2800 + k * 480) + j[i] / 2 + k * 700 + p), 360 + k * 45)
                            + mul(cos(mul(u, 5700) + k * 770 - p), 130)
                            - mul(u, 270 - k * 90);
                        col[i * 3] = curve as i16;
                        col[i * 3 + 1] = (3400 + mul(cos(u + j[1] / 2 + k * 440), 850)) as i16;
                        col[i * 3 + 2] = (230 - mul(sin(u * 2 + k * 450), 85)) as i16;
                    }
                }
                Style::Plasma => {
                    col[0] = (mul(cos(u + j[2] / 2 - p), 1100) + mul(sin(u * 2 + j[3] + p), 400)) as i16;
                    col[1] = smooth(Q - mul((u - 3300).abs(), 3700)) as i16;
                    col[2] = mul(u - Q / 2, u - Q / 2) as i16;
                }
                _ => {
                    for i in 0..4 {
                        let dx = mul(u - centers[i], self.aspect_x);
                        (col[i * 2], col[i * 2 + 1]) = (dx as i16, mul(dx, dx) as i16);
                    }
                }
            }
        }
        s.columns = columns;
        s
    }

    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn facets(&self, out: &mut [Facet; 84]) {
        let (c, w) = (&self.c, self.width as i32);
        for (n, two) in out.chunks_exact_mut(2).enumerate() {
            let (x, y) = (n % 7, n / 7);
            let [a, b, d, e] = [self.mesh[y][x], self.mesh[y][x + 1], self.mesh[y + 1][x], self.mesh[y + 1][x + 1]];
            let cell = hash(self.cfg.seed ^ (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b));
            let triangles = if cell & 1 == 0 { [(a, b, e), (a, e, d)] } else { [(a, b, d), (b, e, d)] };
            for (i, (f, (a, b, d))) in two.iter_mut().zip(triangles).enumerate() {
                let h = hash(cell ^ ((i as u32 + 1) * 0x6b2d31ad));
                let center = ((a.x + b.x + d.x) / 15, (a.y + b.y + d.y) / 12);
                let light = smooth(3000 + mul(sin(center.0 + self.j[4] / 3 + self.phase()), 1250) - mul(center.1, 1700));
                let color = c.shadow.mix(c.body, light).mix(c.accent, mul(smooth((h & 4095) as i32), 3300));
                // cross(a, b, p) as a function of p, in the units of the mesh: 5 per `u`, 4 per `v`
                let edge = |a: Vertex, b: Vertex| {
                    let (dx, dy) = (b.x - a.x, b.y - a.y);
                    (dy.wrapping_mul(a.x).wrapping_sub(dx.wrapping_mul(a.y)), -dy * 5 * (Q / 8) / (w - 1) * 8, dx * 4)
                };
                let range = |v: [i32; 3], cells: i32, last: i32| {
                    let pixel = |v: i32| (v / 8 * last / (cells * (Q / 8))).clamp(0, last);
                    (pixel(v[0].min(v[1]).min(v[2])).max(1) - 1, (pixel(v[0].max(v[1]).max(v[2])) + 1).min(last))
                };
                let columns = range([a.x, b.x, d.x], 5, w - 1);
                let edges = [edge(a, b), edge(b, d), edge(d, a)];
                *f = Facet {
                    edges,
                    inverses: edges.map(|e| if e.1 == 0 { 0 } else { u32::MAX / e.1.unsigned_abs() + 1 }),
                    x: columns,
                    y: range([a.y, b.y, d.y], 4, self.height as i32 - 1),
                    inverse: 65536 / (columns.1 - columns.0).max(1),
                    color,
                    center,
                    shade: 3150 + (h >> 16 & 1023) as i32,
                    glint: 360 + (h >> 24 & 255) as i32,
                };
            }
        }
    }

    /// The facets are triangles with a linear gradient: find where each starts and ends in a row; only the glint along the edges
    /// is mixed in by pixel.
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn crystal565(&self, facets: &[Facet; 84], band: &mut [u16], px: &mut [u16]) {
        let (c, w) = (&self.c, self.width);
        for (n, out) in px[..w * self.height].chunks_exact_mut(w * N).enumerate() {
            let top = n * N;
            let v = [place(top, self.y_step), place(top + N, self.y_step)];
            let fade = [mul(smooth(v[0]), 550), mul(smooth(v[1]), 550)];
            let light = fields(pack(mix(c.light, &c.base, fade[0])));
            for f in facets {
                if f.y.0 >= (top + N) as i32 || f.y.1 < top as i32 {
                    continue;
                }
                let left = f.shade - mul(f.center.0, 420) + mul(place(f.x.0 as usize, self.x_step), 420);
                let right = f.shade - mul(f.center.0, 420) + mul(place(f.x.1 as usize, self.x_step), 420);
                let down = [mul(v[0] - f.center.1, 350), mul(v[1] - f.center.1, 350)];
                let first = pack(mix(gain(f.color, left + down[0]), &c.base, fade[0]));
                let (r0, g0, b0) = fields(first);
                let (r1, g1, b1) = fields(pack(mix(gain(f.color, right + down[0]), &c.base, fade[0])));
                let (r2, g2, b2) = fields(pack(mix(gain(f.color, left + down[1]), &c.base, fade[1])));
                let below = [both((r2 - r0) >> 3, (b2 - b0) >> 3), ((g2 - g0) << 13) as u32];
                let (r, b) = (((r1 - r0) >> 4) * f.inverse >> 12, ((b1 - b0) >> 4) * f.inverse >> 12);
                let step = [both(r, b), ((((g1 - g0) >> 4) * f.inverse) << 4) as u32];
                let mut span = Span {
                    first,
                    step: ((((r + 16) >> 5) << 10) as u32).wrapping_add(((b + 32) >> 6) as u32).wrapping_add(step[1].wrapping_add(1 << 20) & 0xffe0_0000),
                    step8: [step[0].wrapping_mul(8), step[1].wrapping_mul(8)],
                };
                let from = if f.y.0 > top as i32 { f.y.0 as usize - top } else { 0 };
                let to = if f.y.1 < (top + N - 1) as i32 { f.y.1 as usize - top } else { N - 1 };
                let mut y = from;
                while y <= to {
                    let row = y;
                    y += 1;
                    let Some(at) = f.row(place(top + row, self.y_step)) else { continue };
                    let x0 = f.x.0 as usize;
                    let out = &mut band[row * w..][..w];
                    let color = |x: i32| {
                        let k = |i: usize| first[i].wrapping_add(below[i].wrapping_mul(row as u32)).wrapping_add(step[i].wrapping_mul(x as u32));
                        [k(0), k(1)]
                    };
                    let (mut x, end) = at.shown;
                    let plain = if at.plain.0 <= at.plain.1 { at.plain } else { (end + 1, end) };
                    loop {
                        let stop = if x < plain.0 { plain.0 } else { end + 1 };
                        if x < stop {
                            glints(f, &at.s, color(x), step, light, &mut out[x0 + x as usize..x0 + stop as usize], x as usize, x0, top + row);
                        }
                        if stop > end {
                            break;
                        }
                        span.first = color(plain.0);
                        kernel::span(&mut out[x0 + plain.0 as usize..=x0 + plain.1 as usize], x0 + plain.0 as usize, top + row, &span);
                        x = plain.1 + 1;
                        if x > end {
                            break;
                        }
                    }
                }
            }
            out.copy_from_slice(band);
        }
    }
}

/// How close to an edge, in the units of the edge functions, facets glint.
const GLINT: i32 = 198 << 12;

/// By how much, by distance.
static GLINTS: [u16; 198] = {
    let mut out = [0; 198];
    let mut i = 0;
    while i < 198 {
        let t = Q - ((i as i32 * 85000) >> 12);
        out[i] = if t > 0 { ((((t * t) >> 12) * (3 * Q - 2 * t)) >> 12) as u16 } else { 0 };
        i += 1;
    }
    out
};

/// Where a facet is in a row, first and last pixel counted from the facet's first column.
struct Row {
    /// The edge functions in that first column.
    s: [i32; 3],
    shown: (i32, i32),
    /// Without glint. Empty if the end is before the start.
    plain: (i32, i32),
}

impl Facet {
    #[inline(always)]
    #[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
    fn row(&self, v: i32) -> Option<Row> {
        let mut s = [0; 3];
        let (mut from, mut to) = (0, self.x.1 - self.x.0);
        let (mut a, mut b) = (0, to);
        let mut i = 0;
        while i < 3 {
            let (c, dx, dy) = self.edges[i];
            let e = c.wrapping_add(dy.wrapping_mul(v)).wrapping_add(dx.wrapping_mul(self.x.0));
            let inverse = self.inverses[i];
            s[i] = e;
            i += 1;
            if dx > 0 {
                // comes in
                if e < 0 {
                    from = larger(from, divide(dx - 1 - e, dx, inverse));
                }
                if e < GLINT {
                    a = larger(a, divide(GLINT + dx - 1 - e, dx, inverse));
                }
            } else {
                if e < 0 {
                    return None;
                }
                if dx < 0 {
                    to = -larger(-to, -divide(e, -dx, inverse));
                }
                if e < GLINT {
                    b = -1;
                } else if dx < 0 {
                    b = -larger(-b, -divide(e - GLINT, -dx, inverse));
                }
            }
        }
        if from <= to {
            Some(Row { s, shown: (from, to), plain: (a, b) })
        } else {
            None
        }
    }
}

#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn larger(a: i32, b: i32) -> i32 {
    if a > b {
        a
    } else {
        b
    }
}

/// `a / b`; `a` is not negative and `inverse` is 2^32 / `b`, rounded up.
#[inline(always)]
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn divide(a: i32, b: i32, inverse: u32) -> i32 {
    let q = ((a as u32 as u64 * inverse as u64) >> 32) as i32;
    if q * b > a {
        q - 1
    } else {
        q
    }
}

/// The pixels `x`.. of a facet whose first column is `x0`, close to an edge.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
#[allow(clippy::too_many_arguments)]
fn glints(f: &Facet, s: &[i32; 3], mut c: Packed, step: Packed, light: (i32, i32, i32), px: &mut [u16], x: usize, x0: usize, y: usize) {
    let (d0, d1, d2) = (f.edges[0].1, f.edges[1].1, f.edges[2].1);
    let k = x as i32;
    let (mut s0, mut s1, mut s2) = (s[0] + d0 * k, s[1] + d1 * k, s[2] + d2 * k);
    let mut x = x0 + x;
    let mut i = 0;
    while i < px.len() {
        let mut e = s0;
        if s1 < e {
            e = s1;
        }
        if s2 < e {
            e = s2;
        }
        let mut shown = c;
        let at = (e >> 12) as usize;
        if at < GLINTS.len() {
            let t = (GLINTS[at] as i32 * f.glint) >> 12;
            let (r, g, b) = fields(c);
            shown = [both(r + mulw((light.0 - r) << 4, t), b + mulw((light.2 - b) << 4, t)), ((g + mulw((light.1 - g) << 4, t)) as u32) << 16];
        }
        px[i] = pixel(shown, x, y);
        i += 1;
        x += 1;
        c = [c[0].wrapping_add(step[0]), c[1].wrapping_add(step[1])];
        s0 += d0;
        s1 += d1;
        s2 += d2;
    }
}

/// Draw the cell at (`x`, `y`) into the band, in smaller pieces where it is not smooth.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
fn split(s: &Scene, band: &mut [u16], w: usize, x: usize, y: usize, c: &Corners) {
    const H: usize = N / 2;
    let m = s.sample(x + H, y + H);
    if is_smooth(c, &m) {
        return cell(&mut band[x..], w, N, c);
    }
    if s.outline(&mut band[x..], w, N, x, y) {
        return;
    }
    let (t, b) = (s.sample(x + H, y), s.sample(x + H, y + N));
    let (l, r) = (s.sample(x, y + H), s.sample(x + N, y + H));
    let quarters = [(0, 0, [c[0], t, l, m]), (H, 0, [t, c[1], m, r]), (0, H, [l, m, c[2], b]), (H, H, [m, r, b, c[3]])];
    let mut q = 0;
    while q < 4 {
        let (dx, dy, ref c) = quarters[q];
        q += 1;
        let px = &mut band[dy * w + x + dx..];
        let e = s.sample(x + dx + H / 2, y + dy + H / 2);
        if is_smooth(c, &e) {
            cell(px, w, H, c);
            continue;
        }
        if s.outline(px, w, H, x + dx, y + dy) {
            continue;
        }
        let mut n = 0;
        while n < H * H {
            let (xx, yy) = (n % H, n / H);
            px[yy * w + xx] = pixel(pack(s.sample(x + dx + xx, y + dy + yy).color), xx, yy);
            n += 1;
        }
    }
}
