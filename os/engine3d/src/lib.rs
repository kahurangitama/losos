//! A small fixed-point 3D engine for apps (the SC6531E has no FPU and no 3D hardware).
//!
//! Set-up (once): `Engine::init`, then build meshes with `engine.pool` (`boxm`, `cylinder`, `grid`, …, or your own
//! `begin`/`vert`/`tri`/`end`). Each frame: `begin_frame(&Camera)` clears to a sky gradient; `draw(&mesh, &model, &palette)`
//! for every object (immediate mode; objects outside the view or beyond the fog distance are skipped by their bounding
//! sphere); optional 2D readout with `text`/`rect`; `present(&sys)` sends the frame to the display.
//!
//! Conventions: Q16 positions (65536 = 1 unit), angles 4096 per turn, y up, the camera looks along +z at yaw 0 and
//! negative pitch looks down. Models are rigid (rotation + translation, no scale: build meshes at the size you want).
//! Shading is flat: one colour per triangle from its palette slot, one directional light, ambient, and distance fog.
//! `draw_decal` biases depth slightly towards the camera for flat things that lie on another surface (road on ground).
//! `draw_with` adds see-through (dithered) drawing and self-lit palette slots (lamps, windows, lights at night).
//! The sky can carry a backdrop (`Sky`: ridges of hills, a sun or moon, clouds, stars) that turns with the camera;
//! `splat` draws depth-tested particles (smoke, dust, sparks, rain spray) and additive glows.
#![cfg_attr(not(test), no_std)]

pub mod font;
pub mod lit;
pub mod math;
pub mod mesh;
pub mod raster;
mod span;

pub use font::Txt;
pub use math::{isqrt, Mat, Trig, HALF, ONE, QUARTER, TURN};
pub use mesh::{Axis, Mesh, Pool};
use mesh::MAX_MESH_V;
use raster::{Pt, Target, MAX_H, MAX_W};
use sc_sdk::{rgb, Sys};

pub const SCREEN_W: usize = MAX_W;
pub const SCREEN_H: usize = MAX_H;
/// Depth of the near plane (Q16).
pub const NEAR: i32 = 32768;
const FOCAL_FULL: i32 = 170; // pixels at 240 wide: about 70 degrees across
const STRIP: usize = 40;

/// How large a picture is rendered; `present` always fills the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Size {
    /// 240 x 320
    Full,
    /// 240 x 160, each row twice: half of the pixels, and still sharp from left to right.
    Rows,
    /// 120 x 160, each pixel four times.
    Half,
}
/// Four colour slots per mesh: triangles pick one by index.
pub type Palette = [[u8; 3]; 4];
/// Depth bias shift for decals (the vertex 1/z is raised by 1/2^7).
const DECAL_SHIFT: u32 = 7;

/// How `draw_with` draws a mesh.
#[derive(Clone, Copy, Default)]
pub struct Opts {
    /// Lies on another surface: depth biased towards the camera (`draw_decal`).
    pub decal: bool,
    /// See-through: every other pixel in a checker pattern, no depth written (a ghost car).
    pub ghost: bool,
    /// Bit k set: palette slot k is self-lit (no light, no ambient; fog still applies).
    pub emit: u8,
}

/// One ridge of distant hills drawn on the sky: 32 heights around the full turn (pixels above the horizon at
/// 240x320), interpolated; above `cap_at` the ridge takes the `cap` colour (snow, sunlit rock). All zero = none.
#[derive(Clone, Copy)]
pub struct Ridge {
    pub h: [u8; 32],
    pub col: [u8; 3],
    pub cap: [u8; 3],
    pub cap_at: u8,
}

/// Backdrop of the sky, drawn by `begin_frame` and turning with the camera yaw. All zero = plain gradient.
#[derive(Clone, Copy)]
pub struct Sky {
    pub ridges: [Ridge; 2],
    /// Sun or moon: direction (angle units), height above the horizon and radius (pixels at 240x320; radius 0 = none).
    pub sun_yaw: i32,
    pub sun_up: i32,
    pub sun_r: i32,
    pub sun_col: [u8; 3],
    /// Halo around the sun, drawn see-through at twice its radius.
    pub glow_col: [u8; 3],
    pub stars: u16,
    pub clouds: u8,
    pub cloud_col: [u8; 3],
    pub seed: u32,
}

#[derive(Clone, Copy)]
pub struct Camera {
    pub pos: [i32; 3],
    pub yaw: i32,
    pub pitch: i32,
}

/// The picture and the depth come first and in this order: `span` finds the one by the other.
#[repr(C)]
pub struct Engine {
    pub fb: [u16; MAX_W * MAX_H],
    pub z: [u16; MAX_W * MAX_H],
    pub trig: Trig,
    pub pool: Pool,
    tv: [[i32; 3]; MAX_MESH_V],
    ps: [Pt; MAX_MESH_V],
    /// Render size, see `Size`.
    pub w: usize,
    pub h: usize,
    /// Pixels at the distance 1 for 1 unit, across and down.
    focal: i32,
    tall: i32,
    /// Triangles rasterised in the last frame.
    pub drawn: u32,
    view: Mat,
    cam: [i32; 3],
    cam_yaw: i32,
    hz: i32,
    /// Directional light, unit vector Q14, pointing towards the light.
    pub light: [i32; 3],
    /// Ambient light 0..256.
    pub ambient: i32,
    pub sky_top: [u8; 3],
    pub sky_horizon: [u8; 3],
    /// Where the horizon sits on screen, in 1/256 of the height.
    pub horizon: i32,
    /// Fog starts at `fog_near` and is complete at `fog_far` (Q16 distances); things beyond are skipped.
    pub fog_near: i32,
    pub fog_far: i32,
    /// Colour of the light per channel, 256 = white (a warm sunset, a cold night).
    pub tint: [i32; 3],
    /// Backdrop of the sky (hills, sun, clouds, stars).
    pub sky: Sky,
    /// Field of view as a percentage of the default (100); larger = wider. Takes effect at `begin_frame`.
    pub fov: i32,
    strip: [u16; MAX_W * STRIP],
    desk: lit::Desk,
}

/// No self-lit slots.
const ALL_LIT: u8 = 0;

impl Engine {
    /// Reset to defaults and build the sine table. The struct may start all-zero (a static).
    pub fn init(&mut self) {
        self.trig.init();
        self.pool.nv = 0;
        self.pool.nt = 0;
        self.light = [7400, 13100, 6500];
        self.ambient = 72;
        self.sky_top = [50, 100, 200];
        self.sky_horizon = [190, 214, 240];
        self.horizon = 140;
        self.fog_near = 6 << 16;
        self.fog_far = 22 << 16;
        self.tint = [256; 3];
        self.fov = 100;
        self.sky = unsafe { core::mem::zeroed() }; // SAFETY: plain integers; all zero = no backdrop
        self.set_size(false);
    }

    pub fn set_size(&mut self, half: bool) {
        self.set_scale(if half { Size::Half } else { Size::Full });
    }

    pub fn set_scale(&mut self, s: Size) {
        let (x, y) = match s { Size::Full => (1, 1), Size::Rows => (1, 2), Size::Half => (2, 2) };
        (self.w, self.h) = (MAX_W / x, MAX_H / y);
        self.update_focal();
    }

    pub fn scale(&self) -> Size {
        match (self.w < MAX_W, self.h < MAX_H) { (true, _) => Size::Half, (_, true) => Size::Rows, _ => Size::Full }
    }

    /// Focal lengths for x and y from the render size and `fov`.
    fn update_focal(&mut self) {
        let (x, y) = ((MAX_W / self.w.max(1)) as i32, (MAX_H / self.h.max(1)) as i32);
        let fov = if self.fov <= 0 { 100 } else { self.fov.clamp(50, 200) };
        let f = FOCAL_FULL * 100 / fov;
        (self.focal, self.tall) = ((f / x).max(8), (f / y).max(8));
    }

    /// Focal length in render pixels (across).
    pub fn focal(&self) -> i32 {
        self.focal
    }

    /// Screen row of the horizon in render pixels for the last `begin_frame`.
    pub fn horizon_row(&self) -> i32 {
        self.hz
    }

    pub fn is_half(&self) -> bool {
        self.w < MAX_W
    }

    /// Size of one font pixel for `text` so that it looks the same at both render sizes.
    pub fn unit(&self) -> i32 {
        if self.is_half() { 1 } else { 2 }
    }

    pub fn view_matrix(&self, c: &Camera) -> Mat {
        let mut m = Mat::rot_x(&self.trig, c.pitch).mul(&Mat::rot_y(&self.trig, -c.yaw));
        let p = m.apply(c.pos);
        m.t = [-p[0], -p[1], -p[2]];
        m
    }

    /// Start a frame: set the camera, clear colour to the sky and depth to "infinitely far".
    /// `horizon` 0 places the horizon from the camera pitch (so it stays right when the pitch changes).
    pub fn begin_frame(&mut self, c: &Camera) {
        self.update_focal();
        self.view = self.view_matrix(c);
        self.cam = c.pos;
        self.cam_yaw = c.yaw;
        self.drawn = 0;
        let (w, h) = (self.w, self.h);
        let hz = if self.horizon == 0 {
            // a point at infinity straight ahead appears at h/2 + focal tan(pitch)
            let (s, co) = (self.trig.sin(c.pitch) as i64, self.trig.cos(c.pitch).max(1) as i64);
            (h as i64 / 2 + self.tall as i64 * s / co).clamp(1, h as i64 - 1) as i32
        } else {
            (h as i32 * self.horizon / 256).max(1)
        };
        self.hz = hz;
        let horizon = hz as usize;
        for y in 0..h {
            let f = (y.min(horizon) * 256 / horizon) as i32;
            let ch = |i: usize| (self.sky_top[i] as i32 + (self.sky_horizon[i] as i32 - self.sky_top[i] as i32) * f / 256) as u8;
            self.fb[y * w..(y + 1) * w].fill(rgb(ch(0), ch(1), ch(2)));
        }
        self.backdrop();
        self.z[..w * h].fill(0);
    }

    /// Angle units per render pixel across the screen, Q16 (one column near the centre).
    fn units_per_px(&self) -> i64 {
        (4096i64 << 16) * 1000 / (6283 * self.focal as i64)
    }

    /// Screen column of the direction `yaw` (None if well outside the view).
    fn sky_x(&self, yaw: i32) -> Option<i32> {
        let d = ((yaw - self.cam_yaw + 2048) & 4095) - 2048;
        let x = self.w as i64 / 2 + ((d as i64) << 16) / self.units_per_px();
        (x > -200 && x < self.w as i64 + 200).then_some(x as i32)
    }

    fn backdrop(&mut self) {
        let sky = self.sky;
        let s = if self.is_half() { 2 } else { 1 };
        let hz = self.hz;
        let (w, h) = (self.w as i32, self.h as i32);
        // stars: fixed in angle and height, brighter ones bigger
        let mut rng = sky.seed | 1;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            rng
        };
        for _ in 0..sky.stars {
            let r = next();
            let yaw = (r & 4095) as i32;
            let y = ((r >> 12) & 1023) as i32 * (hz - 3).max(1) / 1024;
            let bright = (r >> 22) & 7;
            if let Some(x) = self.sky_x(yaw) {
                let v = 120 + bright as u8 * 18;
                let c = rgb(v, v, (v as u16 + 20).min(255) as u8);
                font::fill(&mut self.fb, self.w, self.h, x, y, 1 + (bright == 7) as i32, 1, c);
            }
        }
        if sky.sun_r > 0 {
            if let Some(x) = self.sky_x(sky.sun_yaw) {
                let (y, r) = (hz - sky.sun_up / s, (sky.sun_r / s).max(1));
                let g = sky.glow_col;
                self.disc(x, y, r * 2, rgb(g[0], g[1], g[2]), true);
                let c = sky.sun_col;
                self.disc(x, y, r, rgb(c[0], c[1], c[2]), false);
            }
        }
        let mut rng = sky.seed.wrapping_mul(2654435761) | 1;
        let mut next = move || {
            rng ^= rng << 13;
            rng ^= rng >> 17;
            rng ^= rng << 5;
            rng
        };
        let cc = rgb(sky.cloud_col[0], sky.cloud_col[1], sky.cloud_col[2]);
        let shade = rgb((sky.cloud_col[0] as u16 * 7 / 8) as u8, (sky.cloud_col[1] as u16 * 7 / 8) as u8, (sky.cloud_col[2] as u16 * 15 / 16) as u8);
        for _ in 0..sky.clouds {
            let r = next();
            let yaw = (r & 4095) as i32;
            let y = hz * (14 + ((r >> 12) & 63) as i32) / 100;
            let cw = (24 + ((r >> 18) & 63) as i32) / s;
            let ch = (5 + ((r >> 24) & 7) as i32) / s;
            if let Some(x) = self.sky_x(yaw) {
                if x + cw < 0 || x - cw > w || y - ch < 0 {
                    continue;
                }
                font::fill(&mut self.fb, self.w, self.h, x - cw, y, 2 * cw, ch.max(1), cc);
                font::fill(&mut self.fb, self.w, self.h, x - cw * 2 / 3, y - ch, cw, ch, cc);
                font::fill(&mut self.fb, self.w, self.h, x - cw / 6, y - ch * 3 / 2, cw * 2 / 3, ch * 3 / 2, cc);
                font::fill(&mut self.fb, self.w, self.h, x - cw + 2, y + ch.max(1) - 1, 2 * cw - 4, 1, shade);
            }
        }
        // ridges, the far one first
        let upp = self.units_per_px();
        for rd in &sky.ridges {
            if rd.h.iter().all(|&v| v == 0) {
                continue;
            }
            let col = rgb(rd.col[0], rd.col[1], rd.col[2]);
            let cap = rgb(rd.cap[0], rd.cap[1], rd.cap[2]);
            let cap_at = if rd.cap_at == 0 { i32::MAX } else { rd.cap_at as i32 / s };
            for x in 0..w {
                let a = (self.cam_yaw as i64 + (((x - w / 2) as i64 * upp) >> 16)) & 4095;
                let (i, f) = ((a >> 7) as usize, (a & 127) as i32);
                let (h0, h1) = (rd.h[i & 31] as i32, rd.h[(i + 1) & 31] as i32);
                let ht = (h0 + (h1 - h0) * f / 128) / s;
                if ht <= 0 {
                    continue;
                }
                let top = (hz - ht).max(0);
                let split = if ht > cap_at { (hz - cap_at).max(top) } else { top };
                for y in top..hz.min(h) {
                    self.fb[(y * w + x) as usize] = if y < split { cap } else { col };
                }
            }
        }
    }

    /// Filled disc in render pixels; `see_through` fills every other pixel.
    fn disc(&mut self, cx: i32, cy: i32, r: i32, col: u16, see_through: bool) {
        let (w, h) = (self.w as i32, self.h as i32);
        for dy in -r..=r {
            let y = cy + dy;
            if y < 0 || y >= h {
                continue;
            }
            let half = math::isqrt((r * r - dy * dy) as u64) as i32;
            let (x0, x1) = ((cx - half).max(0), (cx + half + 1).min(w));
            for x in x0..x1 {
                if !see_through || (x + y) & 1 == 0 {
                    self.fb[(y * w + x) as usize] = col;
                }
            }
        }
    }

    /// A particle at world position `p` (Q16): a round blob of world radius `size`, depth-tested against what is
    /// drawn (it writes no depth). `mode` 0 solid (fogged), 1 see-through (fogged), 2 additive glow (fades with fog),
    /// 3 additive glow squashed to a third of its height (a pool of light on the ground).
    pub fn splat(&mut self, p: [i32; 3], size: i32, col: [u8; 3], mode: u8) {
        let v = self.view.apply(p);
        if v[2] < NEAR || v[2] > self.fog_far {
            return;
        }
        let pt = project_pt(v, self.w, self.h, (self.focal, self.tall), 0);
        let r = ((size as i64 * self.focal as i64) / v[2] as i64) as i32;
        let (cx, cy) = (pt.x >> 16, pt.y >> 16);
        let (w, h) = (self.w as i32, self.h as i32);
        if cx + r < 0 || cx - r >= w || cy + r < 0 || cy - r >= h {
            return;
        }
        let depth = (pt.d >> 12).clamp(0, 65535) as u16;
        let fog = (((v[2] - self.fog_near) as i64 * 256) / (self.fog_far - self.fog_near).max(1) as i64).clamp(0, 256) as i32;
        let c = if mode >= 2 {
            [0, 1, 2].map(|i| (col[i] as i32 * (256 - fog) >> 8) as u8)
        } else {
            [0, 1, 2].map(|i| (col[i] as i32 + ((self.sky_horizon[i] as i32 - col[i] as i32) * fog >> 8)) as u8)
        };
        let c16 = rgb(c[0], c[1], c[2]);
        let r = r.clamp(0, 60);
        let ry = if mode == 3 { r / 3 } else { r };
        for dy in -ry..=ry {
            let y = cy + dy;
            if y < 0 || y >= h {
                continue;
            }
            let half = if r < 2 { r } else if mode == 3 { math::isqrt((r * r - (3 * dy) * (3 * dy)).max(0) as u64) as i32 } else { math::isqrt((r * r - dy * dy) as u64) as i32 };
            let (x0, x1) = ((cx - half).max(0), (cx + half + 1).min(w));
            for x in x0..x1 {
                let k = (y * w + x) as usize;
                if self.z[k] > depth {
                    continue;
                }
                match mode {
                    1 if (x + y) & 1 != 0 => {}
                    2 | 3 => self.fb[k] = add565(self.fb[k], c16),
                    _ => self.fb[k] = c16,
                }
            }
        }
    }

    /// Additive see-through rectangle in render pixels (screen flashes, light shafts): `mode` 1 = darken every other
    /// pixel to `col`, 2 = add `col`.
    pub fn veil(&mut self, x: i32, y: i32, rw: i32, rh: i32, col: u16, mode: u8) {
        let (w, h) = (self.w as i32, self.h as i32);
        let (x0, x1) = (x.max(0), (x + rw).min(w));
        let (y0, y1) = (y.max(0), (y + rh).min(h));
        for yy in y0..y1 {
            for xx in x0..x1 {
                let k = (yy * w + xx) as usize;
                if mode == 2 {
                    self.fb[k] = add565(self.fb[k], col);
                } else if (xx + yy) & 1 == 0 {
                    self.fb[k] = col;
                }
            }
        }
    }

    pub fn draw(&mut self, m: &Mesh, model: &Mat, pal: &Palette) {
        self.draw_ex(m, model, pal, 0, 0, ALL_LIT);
    }

    /// Like `draw`, for flat things lying on another surface (no z-fighting).
    pub fn draw_decal(&mut self, m: &Mesh, model: &Mat, pal: &Palette) {
        self.draw_ex(m, model, pal, DECAL_SHIFT, 0, ALL_LIT);
    }

    /// `draw` with options: decal, see-through, self-lit palette slots.
    pub fn draw_with(&mut self, m: &Mesh, model: &Mat, pal: &Palette, o: Opts) {
        let dither = o.ghost as u8;
        self.draw_ex(m, model, pal, if o.decal { DECAL_SHIFT } else { 0 }, dither, o.emit);
    }

    fn project(&self, v: [i32; 3], bias: u32) -> Pt {
        project_pt(v, self.w, self.h, (self.focal, self.tall), bias)
    }

    fn draw_ex(&mut self, m: &Mesh, model: &Mat, pal: &Palette, bias: u32, dither: u8, emit: u8) {
        if m.nv == 0 || m.nv > MAX_MESH_V {
            return;
        }
        // bounding sphere against the near/far planes and the side planes of the view
        let c = self.view.apply(model.apply(m.cen));
        if c[2] + m.rad < NEAR || c[2] - m.rad > self.fog_far {
            return;
        }
        let side = (c[0].abs() as i64 - m.rad as i64) * self.focal as i64;
        if side > (c[2] as i64 + m.rad as i64) * (self.w as i64 / 2) {
            return;
        }
        let vm = self.view.mul(model);
        // light and eye in the model's own space: triangles are then shaded and culled without being transformed
        let light = model.apply_t(self.light);
        let eye = model.apply_t([self.cam[0] - model.t[0], self.cam[1] - model.t[1], self.cam[2] - model.t[2]]);
        let fog_scale = (256i64 << 16) / (self.fog_far - self.fog_near).max(1) as i64;

        for i in 0..m.nv {
            let v = vm.apply(self.pool.v[m.v0 + i]);
            self.tv[i] = v;
            if v[2] >= NEAR {
                self.ps[i] = self.project(v, bias);
            }
        }
        for k in m.t0..m.t0 + m.nt {
            let idx = self.pool.tri[k];
            let n = self.pool.nrm[k];
            let v0 = self.pool.v[idx[0] as usize];
            let facing: i64 = (0..3).map(|i| n[i] as i64 * (v0[i] as i64 - eye[i] as i64)).sum();
            if facing >= 0 {
                continue; // back face
            }
            let ia = [idx[0] as usize - m.v0, idx[1] as usize - m.v0, idx[2] as usize - m.v0];
            let (a, b, c) = (self.tv[ia[0]], self.tv[ia[1]], self.tv[ia[2]]);
            let inside = (a[2] >= NEAR) as u8 + (b[2] >= NEAR) as u8 + (c[2] >= NEAR) as u8;
            if inside == 0 {
                continue;
            }
            let zavg = (a[2] + b[2] + c[2]) / 3;
            let slot = self.pool.col[k] & 3;
            let col = if emit & (1 << slot) != 0 {
                self.shade_emit(pal[slot as usize], zavg, fog_scale)
            } else {
                let lit = (0..3).map(|i| n[i] as i32 * light[i]).sum::<i32>() >> 14;
                self.shade(pal[slot as usize], lit, zavg, fog_scale)
            };
            let mut tgt = Target { w: self.w, h: self.h, fb: &mut self.fb, z: &mut self.z };
            if inside == 3 {
                let p = [self.ps[ia[0]], self.ps[ia[1]], self.ps[ia[2]]];
                self.drawn += raster::tri_ex(&mut tgt, p, col, dither) as u32;
                continue;
            }
            // clip the polygon against the near plane, then fan it
            let vs = [a, b, c];
            let mut poly = [[0i32; 3]; 4];
            let mut np = 0;
            for i in 0..3 {
                let (p, q) = (vs[i], vs[(i + 1) % 3]);
                if p[2] >= NEAR {
                    poly[np] = p;
                    np += 1;
                }
                if (p[2] >= NEAR) != (q[2] >= NEAR) {
                    let t = (((NEAR - p[2]) as i64) << 16) / (q[2] - p[2]) as i64;
                    let lerp = |j: usize| p[j] + (((q[j] - p[j]) as i64 * t) >> 16) as i32;
                    poly[np] = [lerp(0), lerp(1), NEAR];
                    np += 1;
                }
            }
            let mut pts = [Pt::default(); 4];
            for j in 0..np {
                pts[j] = project_pt(poly[j], self.w, self.h, (self.focal, self.tall), bias);
            }
            for j in 1..np.saturating_sub(1) {
                self.drawn += raster::tri_ex(&mut tgt, [pts[0], pts[j], pts[j + 1]], col, dither) as u32;
            }
        }
    }

    /// Ambient + diffuse (`lit` is the cosine in Q14), then distance fog towards the horizon colour.
    fn shade(&self, base: [u8; 3], lit: i32, zavg: i32, fog_scale: i64) -> u16 {
        let f = self.ambient + ((lit.max(0) * (256 - self.ambient)) >> 14);
        let fog = (((zavg - self.fog_near) as i64 * fog_scale) >> 16).clamp(0, 256) as i32;
        let ch = |i: usize| {
            let c = (((base[i] as i32 * f) >> 8) * self.tint[i] >> 8).min(255);
            (c + (((self.sky_horizon[i] as i32 - c) * fog) >> 8)) as u8
        };
        rgb(ch(0), ch(1), ch(2))
    }

    /// A point of the world as the camera sees it (Q16): x to the right, y up, z ahead, as the fog counts the distance.
    pub fn eye(&self, p: [i32; 3]) -> [i32; 3] {
        self.view.apply(p)
    }

    /// Where a point of the world is in a picture of 240x320. `None`: behind the camera.
    pub fn to_screen(&self, p: [i32; 3]) -> Option<(i32, i32)> {
        let v = self.view.apply(p);
        (v[2] >= NEAR).then(|| {
            let p = self.project(v, 0);
            ((p.x >> 16) * (MAX_W / self.w) as i32, (p.y >> 16) * (MAX_H / self.h) as i32)
        })
    }

    /// Self-lit: the palette colour itself, fogged.
    fn shade_emit(&self, base: [u8; 3], zavg: i32, fog_scale: i64) -> u16 {
        let fog = (((zavg - self.fog_near) as i64 * fog_scale) >> 16).clamp(0, 256) as i32;
        let ch = |i: usize| (base[i] as i32 + (((self.sky_horizon[i] as i32 - base[i] as i32) * fog) >> 8)) as u8;
        rgb(ch(0), ch(1), ch(2))
    }

    /// Write text into the frame at render-pixel position (`x`, `y`); `unit` = size of a font pixel.
    pub fn text(&mut self, x: i32, y: i32, s: &str, unit: i32, col: u16) {
        font::draw(&mut self.fb, self.w, self.h, x, y, s, unit, col);
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, col: u16) {
        font::fill(&mut self.fb, self.w, self.h, x, y, w, h, col);
    }

    pub fn pixel(&mut self, x: i32, y: i32, col: u16) {
        font::fill(&mut self.fb, self.w, self.h, x, y, 1, 1, col);
    }

    /// Copy rows `y0..y0+n` of the screen image (240 pixels wide) to `dst` (`stride` pixels per row).
    ///
    /// # Safety
    /// `dst` must be valid for `n` rows of 240 pixels at `stride`; with a smaller frame `y0` must be even.
    unsafe fn emit(&self, y0: usize, n: usize, dst: *mut u16, stride: usize) {
        if self.w == MAX_W {
            let twice = (self.h < MAX_H) as usize;
            for r in 0..n {
                core::ptr::copy_nonoverlapping(self.fb.as_ptr().add(((y0 + r) >> twice) * MAX_W), dst.add(r * stride), MAX_W);
            }
        } else {
            // 2x2 upscale: each source pixel becomes two, each source row two rows
            for r in 0..n {
                let src = self.fb.as_ptr().add(((y0 + r) / 2) * self.w);
                let d = dst.add(r * stride);
                if (y0 + r) % 2 == 1 {
                    core::ptr::copy_nonoverlapping(d.sub(stride), d, MAX_W);
                } else if d as usize % 4 == 0 {
                    let d32 = d as *mut u32;
                    for x in 0..self.w {
                        let p = *src.add(x) as u32;
                        *d32.add(x) = p | p << 16;
                    }
                } else {
                    for x in 0..self.w {
                        let p = *src.add(x);
                        *d.add(2 * x) = p;
                        *d.add(2 * x + 1) = p;
                    }
                }
            }
        }
    }

    /// Send the finished frame to the display (straight into the frame if the app has `display.direct`).
    pub fn present(&mut self, sys: &Sys) {
        self.present_with(sys, &mut |_, _, _| {});
    }

    /// Like `present`, with something of the screen's own size drawn over the picture: `over(y0, rows, stride)` gets the rows from `y0` on,
    /// `stride` pixels apart, some 40 at a time. So letters stay sharp over a half-size frame.
    pub fn present_with(&mut self, sys: &Sys, over: &mut dyn FnMut(usize, &mut [u16], usize)) {
        for y0 in (0..MAX_H).step_by(STRIP) {
            // SAFETY: the OS hands out STRIP rows of 240 pixels at the given stride; `emit` writes only those. The 2x
            // upscale reads the row above (`d - stride`), inside the same strip because strips start on even rows.
            let ok = unsafe { sys.display_direct(0, y0 as u16, MAX_W as u16, STRIP as u16, |p, stride| {
                self.emit(y0, STRIP, p, stride);
                over(y0, core::slice::from_raw_parts_mut(p, stride * (STRIP - 1) + MAX_W), stride);
            }) };
            if !ok {
                let buf = self.strip.as_mut_ptr();
                unsafe { self.emit(y0, STRIP, buf, MAX_W) };
                over(y0, &mut self.strip, MAX_W);
                sys.blit(0, y0 as u16, MAX_W as u16, STRIP as u16, &self.strip[..MAX_W * STRIP]);
            }
        }
    }
}

fn project_pt(v: [i32; 3], w: usize, h: usize, focal: (i32, i32), bias: u32) -> Pt {
    let inv = lit::far_inverse(v[2] as u32) as i64; // 2^40 / z
    let (rx, ry) = ((v[0] as i64 * inv) >> 24, (v[1] as i64 * inv) >> 24);
    let lim = 16000i64 << 16;
    let d = (inv << 2) as i32;
    Pt {
        x: (((w as i64 / 2) << 16) + rx * focal.0 as i64).clamp(-lim, lim) as i32,
        y: (((h as i64 / 2) << 16) - ry * focal.1 as i64).clamp(-lim, lim) as i32,
        d: if bias > 0 { d + (d >> bias) } else { d },
    }
}

/// Saturating per-channel sum of two RGB565 colours.
pub fn add565(a: u16, b: u16) -> u16 {
    let r = ((a >> 11) + (b >> 11)).min(31);
    let g = (((a >> 5) & 63) + ((b >> 5) & 63)).min(63);
    let bl = ((a & 31) + (b & 31)).min(31);
    r << 11 | g << 5 | bl
}

/// Zeroed storage for an engine (all fields are plain integers, so all-zero is valid): `static mut E: EngineSlot`.
pub type EngineSlot = core::mem::MaybeUninit<Engine>;
pub const fn engine_slot() -> EngineSlot {
    core::mem::MaybeUninit::zeroed()
}

/// # Safety
/// The slot must not be borrowed elsewhere; the returned reference is the only one.
pub unsafe fn engine_in(slot: *mut EngineSlot) -> &'static mut Engine {
    &mut *slot.cast::<Engine>()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn engine() -> Box<Engine> {
        let layout = std::alloc::Layout::new::<Engine>();
        // SAFETY: Engine is plain integers; all-zero is valid.
        let mut e = unsafe { Box::from_raw(std::alloc::alloc_zeroed(layout) as *mut Engine) };
        e.init();
        e
    }

    const PAL: Palette = [[220, 60, 60], [60, 60, 220], [60, 220, 60], [220, 220, 60]];

    #[test]
    fn a_box_in_front_of_the_camera_is_drawn_and_one_behind_is_not() {
        let mut e = engine();
        let b = e.pool.cube();
        let cam = Camera { pos: [0, 0, 0], yaw: 0, pitch: 0 };
        e.begin_frame(&cam);
        e.draw(&b, &Mat::IDENT.at([0, 0, 4 << 16]), &PAL);
        assert_eq!(e.drawn, 2, "one face seen head-on");
        let sky = e.fb[0];
        assert_ne!(e.fb[e.h / 2 * e.w + e.w / 2], sky);
        e.begin_frame(&cam);
        e.draw(&b, &Mat::IDENT.at([0, 0, -4 << 16]), &PAL);
        assert_eq!(e.drawn, 0);
        // far beyond the fog distance and far to the side are skipped as well
        e.draw(&b, &Mat::IDENT.at([0, 0, 40 << 16]), &PAL);
        e.draw(&b, &Mat::IDENT.at([30 << 16, 0, 4 << 16]), &PAL);
        assert_eq!(e.drawn, 0);
    }

    #[test]
    fn a_thing_is_at_the_same_place_at_every_size() {
        let mut e = engine();
        let b = e.pool.cube();
        let mut seen = vec![];
        for s in [Size::Full, Size::Rows, Size::Half] {
            e.set_scale(s);
            assert_eq!(e.scale(), s);
            e.begin_frame(&Camera { pos: [0, 0, 0], yaw: 60, pitch: -60 });
            e.draw(&b, &Mat::IDENT.at([0, 0, 4 << 16]), &PAL);
            let mut out = vec![0u16; 240 * 320];
            // SAFETY: rows and pixels as `out` has them.
            unsafe { e.emit(0, 320, out.as_mut_ptr(), 240) };
            let (x, y) = e.to_screen([0, 0, 7 << 15]).unwrap();
            let face = out[y as usize * 240 + x as usize];
            let first = out.iter().position(|p| *p == face).unwrap();
            let count = out.iter().filter(|p| **p == face).count();
            seen.push((first / 240, count, e.to_screen([0, 0, 4 << 16]).unwrap()));
        }
        for s in &seen[1..] {
            assert!(s.0.abs_diff(seen[0].0) <= 2 && s.1.abs_diff(seen[0].1) < 300, "{seen:?}");
            assert!((s.2 .0 - seen[0].2 .0).abs() <= 2 && (s.2 .1 - seen[0].2 .1).abs() <= 2, "{seen:?}");
        }
    }

    #[test]
    fn camera_yaw_turns_the_view() {
        let mut e = engine();
        let b = e.pool.cube();
        // object to the right (+x): visible after turning right (positive yaw), not after turning left
        let m = Mat::IDENT.at([6 << 16, 0, 0]);
        e.begin_frame(&Camera { pos: [0; 3], yaw: QUARTER, pitch: 0 });
        e.draw(&b, &m, &PAL);
        assert!(e.drawn > 0);
        e.begin_frame(&Camera { pos: [0; 3], yaw: -QUARTER, pitch: 0 });
        e.draw(&b, &m, &PAL);
        assert_eq!(e.drawn, 0);
    }

    #[test]
    fn decal_wins_against_the_surface_it_lies_on() {
        let mut e = engine();
        let ground = e.pool.grid(1, 1, 40 << 16, -20 << 16, 0, 0, [0, 0], 0);
        let strip = e.pool.grid(1, 1, 4 << 16, -2 << 16, 6 << 16, 0, [1, 1], 0);
        let cam = Camera { pos: [0, 2 << 16, -2 << 16], yaw: 0, pitch: -100 };
        e.begin_frame(&cam);
        e.draw(&ground, &Mat::IDENT, &PAL);
        e.draw_decal(&strip, &Mat::IDENT, &PAL);
        let px: std::collections::HashSet<u16> = e.fb[..e.w * e.h].iter().copied().collect();
        assert!(px.len() >= 3, "ground, strip and sky expected, got {}", px.len());
    }

    #[test]
    fn a_biased_surface_wins_against_the_same_plane() {
        use crate::lit::{Corner, Lum, Relief, Tones, LEVEL};
        let mut e = engine();
        let px = [0u16; 128 * 32];
        let tex = Relief { px: &px, wide: 7, high: 5 };
        let mut tones: Vec<Tones> = (0..2).map(|_| Tones([0; 128 * 32])).collect();
        tones[0].0.fill(rgb(200, 0, 0));
        tones[1].0.fill(rgb(0, 0, 200));
        let c = |x: i32, z: i32| Corner { p: [x << 16, 0, z << 16], u: (x + 8) << 20, v: (z & 1) << 20, light: Lum { l: 40 * LEVEL, u: 0, v: 0 } };
        let quad = [c(-8, 2), c(-8, 30), c(8, 30), c(8, 2)];
        e.begin_frame(&Camera { pos: [0, 2 << 16, 0], yaw: 0, pitch: -100 });
        e.surface(&quad, &tex, &tones[0]);
        let red = e.fb[..e.w * e.h].iter().filter(|&&p| p == rgb(200, 0, 0)).count();
        assert!(red > 1000, "the land is seen from above: {red} pixels");
        e.surface_biased(&quad, &tex, &tones[1], 8);
        let blue = e.fb[..e.w * e.h].iter().filter(|&&p| p == rgb(0, 0, 200)).count();
        assert!(blue * 100 >= red * 99, "{blue} of {red} pixels are covered");
    }

    #[test]
    fn inside_a_box_clipping_survives() {
        let mut e = engine();
        let b = e.pool.boxm(2 << 16, 2 << 16, 2 << 16, [0, 1, 2, 3, 0, 1]);
        for yaw in (0..4096).step_by(211) {
            e.begin_frame(&Camera { pos: [0; 3], yaw, pitch: 0 });
            e.draw(&b, &Mat::IDENT, &PAL);
        }
    }

    #[test]
    fn fog_fades_to_the_horizon_colour() {
        let e = engine();
        let sc = (256i64 << 16) / (e.fog_far - e.fog_near) as i64;
        let far = e.shade([200, 40, 40], 16384, 30 << 16, sc);
        assert_eq!(far, rgb(e.sky_horizon[0], e.sky_horizon[1], e.sky_horizon[2]));
        assert!(e.shade([200, 40, 40], 16384, 1 << 16, sc) >> 11 > 20);
    }

    #[test]
    fn backdrop_ridge_sun_and_stars_draw_above_the_horizon() {
        let mut e = engine();
        e.horizon = 0;
        e.sky.ridges[0].h = [40; 32];
        e.sky.ridges[0].col = [10, 20, 30];
        e.sky.sun_r = 8;
        e.sky.sun_up = 60;
        e.sky.sun_col = [255, 255, 0];
        e.sky.stars = 50;
        e.sky.clouds = 4;
        e.sky.cloud_col = [250, 250, 250];
        e.begin_frame(&Camera { pos: [0; 3], yaw: 0, pitch: -160 });
        let hz = e.horizon_row();
        assert!(hz > 60 && hz < 160, "{hz}");
        let ridge = rgb(10, 20, 30);
        assert_eq!(e.fb[(hz as usize - 5) * e.w + 3], ridge);
        assert_ne!(e.fb[(hz as usize - 45) * e.w + 3], ridge);
        assert_eq!(e.fb[(hz as usize - 60) * e.w + e.w / 2], rgb(255, 255, 0));
        // turning the camera half a turn hides the sun
        e.begin_frame(&Camera { pos: [0; 3], yaw: 2048, pitch: -160 });
        assert!(!e.fb[..e.w * e.h].contains(&rgb(255, 255, 0)));
    }

    #[test]
    fn splats_are_hidden_behind_nearer_things_and_glows_add() {
        let mut e = engine();
        let b = e.pool.cube();
        let cam = Camera { pos: [0; 3], yaw: 0, pitch: 0 };
        e.begin_frame(&cam);
        e.draw(&b, &Mat::IDENT.at([0, 0, 3 << 16]), &PAL);
        let mid = e.h / 2 * e.w + e.w / 2;
        let before = e.fb[mid];
        e.splat([0, 0, 8 << 16], 1 << 16, [255, 0, 255], 0);
        assert_eq!(e.fb[mid], before, "behind the cube");
        e.splat([0, 0, 2 << 16], 1 << 15, [255, 0, 255], 0);
        assert_ne!(e.fb[mid], before, "in front of it");
        assert_eq!(add565(0xF800, 0xF800), 0xF800);
        assert_eq!(add565(0x0001, 0x0800), 0x0801);
    }

    #[test]
    fn ghosts_and_self_lit_slots() {
        let mut e = engine();
        let b = e.pool.cube();
        e.ambient = 0;
        e.light = [0, 16384, 0]; // from above: the face towards the camera is unlit
        let cam = Camera { pos: [0; 3], yaw: 0, pitch: 0 };
        let m = Mat::IDENT.at([0, 0, 3 << 16]);
        e.begin_frame(&cam);
        e.draw(&b, &m, &PAL);
        let mid = e.h / 2 * e.w + e.w / 2;
        let dark = e.fb[mid];
        e.begin_frame(&cam);
        e.draw_with(&b, &m, &PAL, Opts { emit: 0b1111, ..Opts::default() });
        assert_ne!(e.fb[mid], dark);
        e.begin_frame(&cam);
        let sky = e.fb[mid];
        e.draw_with(&b, &m, &PAL, Opts { ghost: true, ..Opts::default() });
        assert!(e.fb[mid] == sky || e.fb[mid + 1] == sky);
        assert!(e.fb[mid] != sky || e.fb[mid + 1] != sky);
    }

    #[test]
    fn text_and_rect_land_in_the_frame() {
        let mut e = engine();
        e.begin_frame(&Camera { pos: [0; 3], yaw: 0, pitch: 0 });
        e.text(4, 4, "LAP 1/3", 2, 0xFFFF);
        e.rect(100, 100, 10, 10, 0xF800);
        assert_eq!(e.fb[105 * e.w + 105], 0xF800);
        assert!(e.fb[..e.w * 20].iter().any(|&p| p == 0xFFFF));
    }
}
