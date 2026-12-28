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
    strip: [u16; MAX_W * STRIP],
    desk: lit::Desk,
}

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
        self.set_size(false);
    }

    pub fn set_size(&mut self, half: bool) {
        self.set_scale(if half { Size::Half } else { Size::Full });
    }

    pub fn set_scale(&mut self, s: Size) {
        let (x, y) = match s { Size::Full => (1, 1), Size::Rows => (1, 2), Size::Half => (2, 2) };
        (self.w, self.h) = (MAX_W / x, MAX_H / y);
        (self.focal, self.tall) = (FOCAL_FULL / x as i32, FOCAL_FULL / y as i32);
    }

    pub fn scale(&self) -> Size {
        match (self.w < MAX_W, self.h < MAX_H) { (true, _) => Size::Half, (_, true) => Size::Rows, _ => Size::Full }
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
    pub fn begin_frame(&mut self, c: &Camera) {
        self.view = self.view_matrix(c);
        self.cam = c.pos;
        self.drawn = 0;
        let (w, h) = (self.w, self.h);
        let horizon = (h as i32 * self.horizon / 256).max(1) as usize;
        for y in 0..h {
            let f = (y.min(horizon) * 256 / horizon) as i32;
            let ch = |i: usize| (self.sky_top[i] as i32 + (self.sky_horizon[i] as i32 - self.sky_top[i] as i32) * f / 256) as u8;
            self.fb[y * w..(y + 1) * w].fill(rgb(ch(0), ch(1), ch(2)));
        }
        self.z[..w * h].fill(0);
    }

    pub fn draw(&mut self, m: &Mesh, model: &Mat, pal: &Palette) {
        self.draw_ex(m, model, pal, 0);
    }

    /// Like `draw`, for flat things lying on another surface (no z-fighting).
    pub fn draw_decal(&mut self, m: &Mesh, model: &Mat, pal: &Palette) {
        self.draw_ex(m, model, pal, DECAL_SHIFT);
    }

    fn project(&self, v: [i32; 3], bias: u32) -> Pt {
        project_pt(v, self.w, self.h, (self.focal, self.tall), bias)
    }

    fn draw_ex(&mut self, m: &Mesh, model: &Mat, pal: &Palette, bias: u32) {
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
            let lit = (0..3).map(|i| n[i] as i32 * light[i]).sum::<i32>() >> 14;
            let col = self.shade(pal[(self.pool.col[k] & 3) as usize], lit, zavg, fog_scale);
            let mut tgt = Target { w: self.w, h: self.h, fb: &mut self.fb, z: &mut self.z };
            if inside == 3 {
                let p = [self.ps[ia[0]], self.ps[ia[1]], self.ps[ia[2]]];
                self.drawn += raster::tri(&mut tgt, p, col) as u32;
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
                self.drawn += raster::tri(&mut tgt, [pts[0], pts[j], pts[j + 1]], col) as u32;
            }
        }
    }

    /// Ambient + diffuse (`lit` is the cosine in Q14), then distance fog towards the horizon colour.
    fn shade(&self, base: [u8; 3], lit: i32, zavg: i32, fog_scale: i64) -> u16 {
        let f = self.ambient + ((lit.max(0) * (256 - self.ambient)) >> 14);
        let fog = (((zavg - self.fog_near) as i64 * fog_scale) >> 16).clamp(0, 256) as i32;
        let ch = |i: usize| {
            let c = (base[i] as i32 * f) >> 8;
            (c + (((self.sky_horizon[i] as i32 - c) * fog) >> 8)) as u8
        };
        rgb(ch(0), ch(1), ch(2))
    }

    /// Where a point of the world is in a picture of 240x320. `None`: behind the camera.
    pub fn to_screen(&self, p: [i32; 3]) -> Option<(i32, i32)> {
        let v = self.view.apply(p);
        (v[2] >= NEAR).then(|| {
            let p = self.project(v, 0);
            ((p.x >> 16) * (MAX_W / self.w) as i32, (p.y >> 16) * (MAX_H / self.h) as i32)
        })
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
    fn text_and_rect_land_in_the_frame() {
        let mut e = engine();
        e.begin_frame(&Camera { pos: [0; 3], yaw: 0, pitch: 0 });
        e.text(4, 4, "LAP 1/3", 2, 0xFFFF);
        e.rect(100, 100, 10, 10, 0xF800);
        assert_eq!(e.fb[105 * e.w + 105], 0xF800);
        assert!(e.fb[..e.w * 20].iter().any(|&p| p == 0xFFFF));
    }
}
