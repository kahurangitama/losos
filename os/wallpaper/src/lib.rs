//! LOSOS procedural wallpaper engine. No allocator, dependencies or floating point.
//! All rendering is Q12 fixed point. Coordinates are normalized; orb geometry
//! compensates for viewport aspect ratio. Render directly into caller-owned scanlines.
#![no_std]

mod fast;
mod kernel;
mod sine;
pub use fast::Work;
const Q: i32 = 4096;
#[inline]
fn unit(v: i32) -> i32 {
    v.clamp(0, Q)
}
#[inline]
fn mul(a: i32, b: i32) -> i32 {
    (a * b) >> 12
}
#[inline]
fn smooth(v: i32) -> i32 {
    let t = unit(v);
    mul(mul(t, t), 3 * Q - 2 * t)
}
#[inline]
fn lerp(a: i32, b: i32, t: i32) -> i32 {
    a + mul(b - a, unit(t))
}
#[inline]
fn sin(p: i32) -> i32 {
    let p = (p & 4095) as usize;
    let a = sine::SINE[p >> 4] as i32;
    let b = sine::SINE[((p >> 4) + 1) & 255] as i32;
    a + (((b - a) * (p as i32 & 15)) >> 4)
}
#[inline]
fn cos(p: i32) -> i32 {
    sin(p + Q / 4)
}
#[inline]
fn falloff(d: i32, inv_width: i32) -> i32 {
    smooth(Q - mul(d.abs(), inv_width))
}
#[inline]
fn hash(mut v: u32) -> u32 {
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb352d);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846ca68b);
    v ^ (v >> 16)
}
#[inline]
fn rand(seed: u32, n: u32) -> i32 {
    (hash(seed ^ n.wrapping_mul(0x9e3779b9)) & 4095) as i32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}
impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub base: Rgb,
    pub shadow: Rgb,
    pub body: Rgb,
    pub accent: Rgb,
    pub light: Rgb,
}
impl Palette {
    pub const AURORA: Self = Self::new(
        [5, 9, 28],
        [26, 22, 88],
        [56, 54, 190],
        [13, 226, 174],
        [169, 255, 224],
    );
    pub const OCEAN: Self = Self::new(
        [7, 13, 45],
        [19, 33, 112],
        [18, 89, 198],
        [12, 194, 204],
        [166, 251, 226],
    );
    pub const PLASMA: Self = Self::new(
        [15, 6, 42],
        [49, 20, 131],
        [115, 38, 225],
        [240, 61, 159],
        [255, 172, 108],
    );
    pub const ORBS: Self = Self::new(
        [6, 12, 29],
        [33, 20, 106],
        [109, 69, 226],
        [12, 211, 217],
        [220, 240, 255],
    );
    pub const CRYSTAL: Self = Self::new(
        [9, 14, 39],
        [38, 34, 116],
        [55, 87, 200],
        [12, 201, 191],
        [185, 246, 231],
    );
    pub const SUNSET: Self = Self::new(
        [25, 8, 46],
        [85, 26, 111],
        [204, 48, 108],
        [255, 113, 67],
        [255, 224, 153],
    );
    pub const JADE: Self = Self::new(
        [4, 18, 22],
        [8, 58, 69],
        [18, 117, 116],
        [63, 214, 136],
        [224, 254, 166],
    );
    pub const ICE: Self = Self::new(
        [9, 17, 39],
        [28, 46, 114],
        [53, 121, 218],
        [93, 205, 247],
        [232, 250, 255],
    );
    pub const fn new(
        base: [u8; 3],
        shadow: [u8; 3],
        body: [u8; 3],
        accent: [u8; 3],
        light: [u8; 3],
    ) -> Self {
        Self {
            base: Rgb::new(base[0], base[1], base[2]),
            shadow: Rgb::new(shadow[0], shadow[1], shadow[2]),
            body: Rgb::new(body[0], body[1], body[2]),
            accent: Rgb::new(accent[0], accent[1], accent[2]),
            light: Rgb::new(light[0], light[1], light[2]),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Aurora,
    Ocean,
    Plasma,
    Orbs,
    Crystal,
}
impl Style {
    pub const ALL: [Self; 5] = [
        Self::Aurora,
        Self::Ocean,
        Self::Plasma,
        Self::Orbs,
        Self::Crystal,
    ];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Aurora => "aurora",
            Self::Ocean => "ocean",
            Self::Plasma => "plasma",
            Self::Orbs => "orbs",
            Self::Crystal => "crystal",
        }
    }
    pub const fn palette(self) -> Palette {
        match self {
            Self::Aurora => Palette::AURORA,
            Self::Ocean => Palette::OCEAN,
            Self::Plasma => Palette::PLASMA,
            Self::Orbs => Palette::ORBS,
            Self::Crystal => Palette::CRYSTAL,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub style: Style,
    pub palette: Palette,
    pub seed: u32,
    /// 0..=65535 is one complete animation cycle.
    pub phase: u16,
    pub dither: bool,
}
impl Config {
    pub const fn new(style: Style, seed: u32) -> Self {
        Self {
            style,
            palette: style.palette(),
            seed,
            phase: 0,
            dither: true,
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Color([i32; 3]);
impl Color {
    fn from_rgb(c: Rgb) -> Self {
        fn ch(v: u8) -> i32 {
            let v = v as i32;
            (v << 4) | (v >> 4)
        }
        Self([ch(c.r), ch(c.g), ch(c.b)])
    }
    #[inline]
    fn mix(self, b: Self, t: i32) -> Self {
        Self([
            lerp(self.0[0], b.0[0], t),
            lerp(self.0[1], b.0[1], t),
            lerp(self.0[2], b.0[2], t),
        ])
    }
    #[inline]
    fn gain(self, t: i32) -> Self {
        Self([
            mul(self.0[0], t).clamp(0, 4095),
            mul(self.0[1], t).clamp(0, 4095),
            mul(self.0[2], t).clamp(0, 4095),
        ])
    }
}
#[derive(Clone, Copy)]
struct Colors {
    base: Color,
    shadow: Color,
    body: Color,
    accent: Color,
    light: Color,
}
impl From<Palette> for Colors {
    fn from(p: Palette) -> Self {
        Self {
            base: Color::from_rgb(p.base),
            shadow: Color::from_rgb(p.shadow),
            body: Color::from_rgb(p.body),
            accent: Color::from_rgb(p.accent),
            light: Color::from_rgb(p.light),
        }
    }
}
/// Unshifted six-bit channel values (0..63).
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Rgb666 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}
impl Rgb666 {
    pub const fn packed(self) -> u32 {
        ((self.r as u32) << 12) | ((self.g as u32) << 6) | self.b as u32
    }
    /// Three bytes with color in each byte's upper six bits (check your LCD format).
    pub const fn msb_bytes(self) -> [u8; 3] {
        [self.r << 2, self.g << 2, self.b << 2]
    }
    pub const fn rgb888(self) -> [u8; 3] {
        [
            (self.r << 2) | (self.r >> 4),
            (self.g << 2) | (self.g >> 4),
            (self.b << 2) | (self.b >> 4),
        ]
    }
}
const BAYER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
#[inline]
fn quant(v: i32, levels: i32, threshold: i32) -> u8 {
    ((v.clamp(0, 4095) * levels + threshold) >> 12).min(levels) as u8
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderError {
    InvalidDimensions,
    OutOfBounds,
    BufferTooShort,
}
#[derive(Clone, Copy, Default)]
struct Vertex {
    x: i32,
    y: i32,
}
fn mesh(seed: u32) -> [[Vertex; 8]; 7] {
    let mut grid = [[Vertex::default(); 8]; 7];
    for y in 0..7 {
        for x in 0..8 {
            let n = (y * 8 + x) as u32;
            grid[y][x] = Vertex {
                x: (x as i32 - 1) * Q + (rand(seed, n * 2) - Q / 2) / 2,
                y: (y as i32 - 1) * Q + (rand(seed, n * 2 + 1) - Q / 2) / 2,
            };
        }
    }
    grid
}
#[inline]
fn cross(a: Vertex, b: Vertex, p: Vertex) -> i32 {
    (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x)
}

/// A prepared renderer for displays up to 4096×4096. Owns only configuration
/// and a few cached coefficients; does not own a framebuffer.
pub struct Renderer {
    cfg: Config,
    c: Colors,
    width: usize,
    height: usize,
    x_step: u32,
    y_step: u32,
    aspect_x: i32,
    aspect_y: i32,
    j: [i32; 6],
    mesh: [[Vertex; 8]; 7],
}
impl Renderer {
    pub fn new(cfg: Config, width: usize, height: usize) -> Result<Self, RenderError> {
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Err(RenderError::InvalidDimensions);
        }
        let longest = width.max(height) as i32;
        let mut j = [0; 6];
        for (i, r) in j.iter_mut().enumerate() {
            *r = rand(cfg.seed, i as u32 + 1);
        }
        Ok(Self {
            cfg,
            c: cfg.palette.into(),
            width,
            height,
            x_step: if width > 1 {
                (1u32 << 28) / (width as u32 - 1)
            } else {
                0
            },
            y_step: if height > 1 {
                (1u32 << 28) / (height as u32 - 1)
            } else {
                0
            },
            aspect_x: width as i32 * Q / longest,
            aspect_y: height as i32 * Q / longest,
            j,
            mesh: mesh(cfg.seed),
        })
    }
    pub fn config(&self) -> Config {
        self.cfg
    }
    pub fn set_phase(&mut self, phase: u16) {
        self.cfg.phase = phase
    }
    pub fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }
    #[inline]
    fn u(&self, x: usize) -> i32 {
        if self.width == 1 {
            Q / 2
        } else {
            ((x as u32 * self.x_step + 32768) >> 16) as i32
        }
    }
    #[inline]
    fn v(&self, y: usize) -> i32 {
        if self.height == 1 {
            Q / 2
        } else {
            ((y as u32 * self.y_step + 32768) >> 16) as i32
        }
    }
    #[inline]
    fn phase(&self) -> i32 {
        (self.cfg.phase >> 4) as i32
    }
    #[inline]
    fn threshold(&self, x: usize, y: usize) -> i32 {
        if self.cfg.dither {
            BAYER[((y & 3) << 2) | (x & 3)] * 256 + 128
        } else {
            2048
        }
    }
    pub fn pixel666(&self, x: usize, y: usize) -> Result<Rgb666, RenderError> {
        if x >= self.width || y >= self.height {
            return Err(RenderError::OutOfBounds);
        }
        Ok(self.to666(self.color(self.u(x), self.v(y)), self.threshold(x, y)))
    }
    #[inline]
    fn to666(&self, c: Color, t: i32) -> Rgb666 {
        Rgb666 {
            r: quant(c.0[0], 63, t),
            g: quant(c.0[1], 63, t),
            b: quant(c.0[2], 63, t),
        }
    }
    /// Render a full row or arbitrary dirty rectangle strip. Pixels outside
    /// the requested output slice are untouched; empty strips are allowed.
    pub fn span666(&self, y: usize, x: usize, out: &mut [Rgb666]) -> Result<(), RenderError> {
        self.span_check(y, x, out.len())?;
        let v = self.v(y);
        for (i, p) in out.iter_mut().enumerate() {
            let x = x + i;
            *p = self.to666(self.color(self.u(x), v), self.threshold(x, y));
        }
        Ok(())
    }
    pub fn span565(&self, y: usize, x: usize, out: &mut [u16]) -> Result<(), RenderError> {
        self.span_check(y, x, out.len())?;
        let v = self.v(y);
        for (i, p) in out.iter_mut().enumerate() {
            let x = x + i;
            let c = self.color(self.u(x), v);
            let t = self.threshold(x, y);
            *p = ((quant(c.0[0], 31, t) as u16) << 11)
                | ((quant(c.0[1], 63, t) as u16) << 5)
                | quant(c.0[2], 31, t) as u16;
        }
        Ok(())
    }
    pub fn scanline666(&self, y: usize, out: &mut [Rgb666]) -> Result<(), RenderError> {
        if out.len() < self.width {
            return Err(RenderError::BufferTooShort);
        }
        self.span666(y, 0, &mut out[..self.width])
    }
    pub fn scanline565(&self, y: usize, out: &mut [u16]) -> Result<(), RenderError> {
        if out.len() < self.width {
            return Err(RenderError::BufferTooShort);
        }
        self.span565(y, 0, &mut out[..self.width])
    }
    fn span_check(&self, y: usize, x: usize, len: usize) -> Result<(), RenderError> {
        if y >= self.height || x > self.width || len > self.width - x {
            Err(RenderError::OutOfBounds)
        } else {
            Ok(())
        }
    }
    #[inline]
    fn color(&self, u: i32, v: i32) -> Color {
        match self.cfg.style {
            Style::Aurora => self.aurora(u, v),
            Style::Ocean => self.ocean(u, v),
            Style::Plasma => self.plasma(u, v),
            Style::Orbs => self.orbs(u, v),
            Style::Crystal => self.crystal(u, v),
        }
    }

    // A sweeping luminous curtain with soft colored halos and fine silk folds.
    fn aurora(&self, u: i32, v: i32) -> Color {
        let c = self.c;
        let p = self.phase();
        let sweep = 2550 - mul(u, 1900)
            + mul(sin(mul(u, 3000) + self.j[0] / 3 + p), 520)
            + mul(sin(mul(u, 5600) + self.j[1] / 2 - p), 180);
        let d = v - sweep;
        let ambient = falloff(v - 2700, Q + 600);
        let mut out = c.base.mix(c.shadow, mul(ambient, 1900));
        let haze = falloff(d - 450, 5000);
        out = out.mix(c.body, mul(haze, 2100));
        // Broad translucent emerald curtain fading upward.
        let sheet = falloff(d + 260, 10100);
        let fold = 2700
            + mul(
                sin(u * 5 + mul(sin(u * 2 + self.j[2] + p), 800) + d * 2),
                700,
            );
        out = out.mix(c.accent, mul(sheet, fold));
        let ridge = falloff(d - 80, 24000);
        out = out.mix(c.light, mul(ridge, 2050));
        // A separate, more distant purple-blue ribbon.
        let far = sweep + 900 + mul(sin(u * 2 + self.j[3] - p), 360);
        let outer = falloff(v - far, 12500);
        out = out.mix(c.body, mul(outer, 2300));
        out = out.mix(c.accent, mul(falloff(v - far - 120, 29000), 850));
        // A faint diagonal veil of reflected light.
        let veil = falloff(v - (sweep - 970 + mul(sin(u * 2 + self.j[4]), 250)), 6200);
        out.mix(c.body, mul(veil, 900))
    }

    // Four individually shaded wave surfaces, composited back to front.
    fn ocean(&self, u: i32, v: i32) -> Color {
        let c = self.c;
        let p = self.phase();
        let sky = smooth(v + mul(cos(u + self.j[0]), 380));
        let mut out = c.base.mix(c.shadow, mul(sky, 2800));
        for i in 0..4 {
            let i = i as i32;
            let curve = 1050
                + i * 720
                + mul(
                    sin(mul(u, 2800 + i * 480) + self.j[(i as usize) % 6] / 2 + i * 700 + p),
                    360 + i * 45,
                )
                + mul(cos(mul(u, 5700) + i * 770 - p), 130)
                - mul(u, 270 - i * 90);
            let d = v - curve;
            let alpha = smooth((d + 17) * 110);
            if alpha == 0 {
                continue;
            }
            let depth = smooth(d * 2);
            let hi = c.body.mix(c.accent, 600 + i * 880);
            let low = c.shadow.mix(c.body, 450 + i * 470);
            let mut surface = hi.mix(low, depth);
            let illumination = 2500 + mul(cos(u + self.j[1] / 2 + i * 440), 850);
            surface = surface.gain(illumination + 900);
            let rim = falloff(d - 35, 36000);
            surface = surface.mix(c.light, mul(rim, 900 + i * 220));
            let sheen = falloff(d - 230 + mul(sin(u * 2 + i * 450), 85), 15000);
            surface = surface.mix(hi, mul(sheen, 1200));
            out = out.mix(surface, alpha);
        }
        out
    }

    // Soft, flowing folds: a domain-warped field with individually
    // shaped color masks, a dark valley, and a bright warm crest.
    fn plasma(&self, u: i32, v: i32) -> Color {
        let c = self.c;
        let p = self.phase();
        let x = u + mul(sin(v + self.j[0] / 2 + p), 1000) + mul(sin(v * 2 + self.j[1] - p), 300);
        let y = v + mul(cos(u + self.j[2] / 2 - p), 1100) + mul(sin(u * 2 + self.j[3] + p), 400);
        let field = 2100
            + mul(sin(mul(x, 2500) + mul(y, 2200) + self.j[4] / 3 + p), 1900)
            + mul(cos(mul(y, 3900) - mul(x, 1200) + self.j[5] / 2), 850);
        let f = unit(field);
        let mut out = c.base.mix(c.shadow, smooth(f * 2));
        out = out.mix(c.body, smooth((f - 650) * 2));
        let hot = falloff(field - 3280, 6200);
        out = out.mix(c.accent, mul(hot, 3500));
        let crest = falloff(field - 3900, 9200);
        out = out.mix(c.light, mul(crest, 3100));
        // Soft reflected light offset from the main crest. The two fields
        // produce asymmetrical folds instead of evenly repeating stripes.
        let lobe = falloff(field - 1150, 8500);
        let patch = smooth(Q - mul((u - 3300).abs(), 3700));
        out = out.mix(c.body, mul(mul(lobe, patch), 2100));
        let valley = falloff(field - 120, 12500);
        out = out.mix(c.base, mul(valley, 2500));
        let vignet = mul(u - Q / 2, u - Q / 2) + mul(v - Q / 2, v - Q / 2);
        out.gain(Q - mul(vignet, 850))
    }

    // Large layered glassy orbs. Aspect-correct radii, diffuse directional
    // highlights, soft glows and thin rim highlights without square roots.
    fn orbs(&self, u: i32, v: i32) -> Color {
        let c = self.c;
        let p = self.phase();
        let mut out = c.base.mix(c.shadow, mul(smooth(v), 2300));
        let orb = [
            (950, 2850, 1150, c.body, c.shadow),
            (3070, 1600, 1460, c.accent, c.shadow),
            (3500, 3950, 1050, c.body, c.accent),
            (850, 480, 570, c.accent, c.body),
        ];
        for (i, &(cx, cy, r, main, shade)) in orb.iter().enumerate() {
            let drift_x = mul(sin(p + self.j[i]), 180);
            let drift_y = mul(cos(p + self.j[i + 2]), 150);
            let dx = mul(u - cx - drift_x, self.aspect_x);
            let dy = mul(v - cy - drift_y, self.aspect_y);
            let d2 = mul(dx, dx) + mul(dy, dy);
            let r2 = mul(r, r);
            if d2 > 3 * r2 {
                continue;
            }
            let q2 = mul(d2, (Q * Q) / r2);
            let halo = smooth(Q - mul((q2 - Q).max(0), 5900));
            out = out.mix(main, mul(halo, if q2 > Q { 550 } else { 800 }));
            if q2 > Q + 90 {
                continue;
            }
            let coverage = smooth((Q + 60 - q2) * 44);
            let depth = smooth(Q - q2);
            let light_dir = unit(2350 - mul(dx, 2500) - mul(dy, 3000));
            let mut surface = shade.mix(main, mul(light_dir, 3400) + mul(depth, 900));
            // A broad displaced highlight resembling a satin glass sphere.
            let hx = dx + r / 3;
            let hy = dy + r / 3;
            let hq = mul(mul(hx, hx) + mul(hy, hy), (Q * Q) / r2);
            surface = surface.mix(c.light, mul(smooth(Q - hq * 2), 2000));
            let rim = falloff(q2 - Q + 115, 20000);
            surface = surface.mix(c.light, mul(rim, 1000 + light_dir / 5));
            surface = surface.mix(c.base, mul(smooth(q2 - 1500), 1000));
            out = out.mix(surface, coverage);
        }
        out
    }

    // Actual irregular triangular facets. Vertex positions are cached once,
    // and only the estimated cell plus its nearby neighbors are considered.
    fn crystal(&self, u: i32, v: i32) -> Color {
        let c = self.c;
        let p = Vertex { x: u * 5, y: v * 4 };
        let gx = (p.x >> 12) + 1;
        let gy = (p.y >> 12) + 1;
        const NEAR: [(i32, i32); 9] = [
            (0, 0),
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ];
        for &(ox, oy) in &NEAR {
            let x = gx + ox;
            let y = gy + oy;
            if !(0..7).contains(&x) || !(0..6).contains(&y) {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            let a = self.mesh[y][x];
            let b = self.mesh[y][x + 1];
            let d = self.mesh[y + 1][x];
            let e = self.mesh[y + 1][x + 1];
            let cell = hash(
                self.cfg.seed
                    ^ (x as u32).wrapping_mul(0x9e3779b9)
                    ^ (y as u32).wrapping_mul(0x85ebca6b),
            );
            let triangles = if cell & 1 == 0 {
                [(a, b, e), (a, e, d)]
            } else {
                [(a, b, d), (b, e, d)]
            };
            for (i, &(a, b, d)) in triangles.iter().enumerate() {
                let s1 = cross(a, b, p);
                let s2 = cross(b, d, p);
                let s3 = cross(d, a, p);
                if s1 < 0 || s2 < 0 || s3 < 0 {
                    continue;
                }
                let h = hash(cell ^ ((i as u32 + 1) * 0x6b2d31ad));
                let centroid_x = (a.x + b.x + d.x) / 15;
                let centroid_y = (a.y + b.y + d.y) / 12;
                let light = smooth(
                    3000 + mul(sin(centroid_x + self.j[4] / 3 + self.phase()), 1250)
                        - mul(centroid_y, 1700),
                );
                let hue = (h & 4095) as i32;
                let mut base = c.shadow.mix(c.body, light);
                base = base.mix(c.accent, mul(smooth(hue), 3300));
                // Soft light within each planar facet and a restrained bevel.
                let shade = 3150 + ((h >> 16) & 1023) as i32;
                let mut facet =
                    base.gain(shade + mul(u - centroid_x, 420) + mul(v - centroid_y, 350));
                let edge = (s1.min(s2).min(s3) >> 12).max(0);
                let glint = falloff(edge, 85000);
                facet = facet.mix(c.light, mul(glint, 360 + ((h >> 24) & 255) as i32));
                return facet.mix(c.base, mul(smooth(v), 550));
            }
        }
        c.base // unreachable for a well-formed, padded mesh
    }
}

