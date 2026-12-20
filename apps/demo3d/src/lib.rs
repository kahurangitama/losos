//! 3D test scene on the `sc-3d` engine: a checkered floor, a spinning cube, a ball, a torus and four crates, seen from a
//! camera that orbits the scene or can be flown by hand. Doubles as a CPU/fill-rate benchmark: the readout shows frames
//! per second and the number of triangles drawn.
//!
//! Keys: arrows fly (up/down = forward/back, left/right = turn), OK = back to the orbiting camera,
//! Soft-L = render at 240x320 or 120x160 (upscaled 2x), Soft-R = readout on/off, End = exit.
#![cfg_attr(not(test), no_std)]

use sc_3d::*;
use sc_sdk::*;

const ORBIT_R: i32 = 8 << 16;
const ORBIT_H: i32 = 3 << 16;
const PITCH_ORBIT: i32 = -220;
const PITCH_FREE: i32 = -120;
const MAX_OBJ: usize = 12;

#[derive(Clone, Copy)]
struct Obj {
    mesh: Mesh,
    pos: [i32; 3],
    spin_y: i32, // units/s
    spin_x: i32,
    bob: i32, // Q16 amplitude
    pal: Palette,
    spins: bool,
}

const ZERO_OBJ: Obj = Obj { mesh: Mesh { v0: 0, nv: 0, t0: 0, nt: 0, cen: [0; 3], rad: 0 }, pos: [0; 3], spin_y: 0, spin_x: 0, bob: 0, pal: [[0; 3]; 4], spins: false };

pub struct Scene {
    objs: [Obj; MAX_OBJ],
    nobj: usize,
}

fn pal2(a: [u8; 3], b: [u8; 3]) -> Palette {
    [a, b, a, b]
}

impl Scene {
    fn build(&mut self, e: &mut Engine) {
        let tr = &e.trig;
        let p = &mut e.pool;
        let floor = p.floor(16, 98304);
        let cube = p.boxm(49152, 49152, 49152, [0, 1, 0, 1, 0, 1]);
        let crate_ = p.boxm(49152, 49152, 49152, [0, 1, 0, 1, 0, 1]);
        let ball = p.sphere(tr, 16, 10, 65536);
        let ring = p.torus(tr, 16, 10, 65536, 26214);
        let q = |x: f32| (x * 65536.0) as i32;
        let mut list = [ZERO_OBJ; MAX_OBJ];
        list[0] = Obj { mesh: floor, pal: pal2([205, 205, 215], [80, 90, 120]), ..ZERO_OBJ };
        list[1] = Obj { mesh: cube, pos: [0, q(1.1), 0], spin_y: 280, spin_x: 160, bob: q(0.25), pal: pal2([235, 90, 70], [250, 190, 60]), spins: true, ..ZERO_OBJ };
        list[2] = Obj { mesh: ball, pos: [q(3.4), q(1.0), q(2.2)], spin_y: 360, bob: q(0.35), pal: pal2([60, 170, 90], [240, 240, 240]), spins: true, ..ZERO_OBJ };
        list[3] = Obj { mesh: ring, pos: [q(-3.4), q(1.3), q(2.0)], spin_y: 200, spin_x: 480, pal: pal2([90, 140, 240], [240, 120, 200]), spins: true, ..ZERO_OBJ };
        let pals = [pal2([170, 120, 70], [120, 80, 45]), pal2([110, 160, 120], [70, 110, 80]), pal2([160, 130, 190], [110, 90, 140]), pal2([200, 170, 90], [150, 120, 60])];
        for (i, (x, z)) in [(-6.0, -6.0), (6.0, -6.0), (-6.0, 6.0), (6.0, 6.0)].into_iter().enumerate() {
            list[4 + i] = Obj { mesh: crate_, pos: [q(x), q(0.75), q(z)], spin_y: 80 + 40 * i as i32, pal: pals[i], spins: true, ..ZERO_OBJ };
        }
        self.objs = list;
        self.nobj = 8;
    }

    fn render(&self, e: &mut Engine, cam: &Camera, t_ms: i64) {
        e.begin_frame(cam);
        for ob in &self.objs[..self.nobj] {
            let mut pos = ob.pos;
            if ob.bob != 0 {
                pos[1] += ((ob.bob as i64 * e.trig.sin((t_ms * 600 / 1000) as i32) as i64) >> 14) as i32;
            }
            let (ay, ax) = (((t_ms * ob.spin_y as i64) / 1000) as i32, ((t_ms * ob.spin_x as i64) / 1000) as i32);
            let model = if ob.spins { Mat::rot_y(&e.trig, ay).mul(&Mat::rot_x(&e.trig, ax)).at(pos) } else { Mat::IDENT.at(pos) };
            e.draw(&ob.mesh, &model, &ob.pal);
        }
    }
}

struct Slot {
    engine: EngineSlot,
    scene: Scene,
}

static mut SLOT: core::mem::MaybeUninit<Slot> = core::mem::MaybeUninit::zeroed();

fn orbit_cam(e: &Engine, t_ms: i64) -> Camera {
    let yaw = (t_ms * 180 / 1000) as i32;
    let (s, c) = (e.trig.sin(yaw) as i64, e.trig.cos(yaw) as i64);
    Camera { pos: [-((s * ORBIT_R as i64) >> 14) as i32, ORBIT_H, -((c * ORBIT_R as i64) >> 14) as i32], yaw, pitch: PITCH_ORBIT }
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::<'static>::from_raw(api) }) else { return -1 };
    // SAFETY: single thread, the only reference; an all-zero Slot is valid (integers only).
    let slot = unsafe { &mut *(&raw mut SLOT).cast::<Slot>() };
    let e = unsafe { engine_in(&raw mut slot.engine) };
    e.init();
    let scene = &mut slot.scene;
    scene.build(e);

    let (mut held, mut free, mut hud_on) = (0u32, false, true);
    let mut cam = orbit_cam(e, 0);
    let start = sys.millis();
    let (mut last, mut fps_t, mut frames, mut fps10) = (start, start, 0u32, 0u32);
    loop {
        while let Some(ev) = sys.poll_event(0) {
            match ev.kind {
                EV_QUIT => return 0,
                EV_KEY_DOWN => match ev.key {
                    key::END => return 0,
                    key::OK => free = false,
                    key::SOFT_L => {
                        let half = !e.is_half();
                        e.set_size(half);
                    }
                    key::SOFT_R => hud_on = !hud_on,
                    k @ (key::UP | key::DOWN | key::LEFT | key::RIGHT) => {
                        free = true;
                        held |= 1 << k;
                    }
                    _ => {}
                },
                EV_KEY_UP if ev.key < 32 => held &= !(1 << ev.key),
                _ => {}
            }
        }
        let now = sys.millis();
        let (dt, t) = (now.wrapping_sub(last) as i32, now.wrapping_sub(start) as i64);
        last = now;

        if free {
            let turn = 520 * dt / 1000;
            if held & (1 << key::LEFT) != 0 {
                cam.yaw -= turn;
            }
            if held & (1 << key::RIGHT) != 0 {
                cam.yaw += turn;
            }
            let step = (4 << 16) * dt / 1000;
            let dir = (held & (1 << key::UP) != 0) as i32 - (held & (1 << key::DOWN) != 0) as i32;
            let (s, c) = (e.trig.sin(cam.yaw) as i64, e.trig.cos(cam.yaw) as i64);
            cam.pos[0] = (cam.pos[0] + ((s * (step * dir) as i64) >> 14) as i32).clamp(-11 << 16, 11 << 16);
            cam.pos[2] = (cam.pos[2] + ((c * (step * dir) as i64) >> 14) as i32).clamp(-11 << 16, 11 << 16);
            cam.pos[1] = 2 << 16;
            cam.pitch = PITCH_FREE;
        } else {
            cam = orbit_cam(e, t);
        }

        scene.render(e, &cam, t);
        if hud_on {
            let u = e.unit();
            let line = Txt::new().s("FPS ").tenths(fps10).s(" TRI ").n(e.drawn);
            e.text(u, u, line.as_str(), u, 0xFFFF);
        }
        e.present(&sys);

        frames += 1;
        if now.wrapping_sub(fps_t) >= 1000 {
            fps10 = frames * 10_000 / now.wrapping_sub(fps_t);
            frames = 0;
            fps_t = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> (Box<Engine>, Box<Scene>) {
        let layout = std::alloc::Layout::new::<Engine>();
        let mut e = unsafe { Box::from_raw(std::alloc::alloc_zeroed(layout) as *mut Engine) };
        e.init();
        let mut s = Box::new(Scene { objs: [ZERO_OBJ; MAX_OBJ], nobj: 0 });
        s.build(&mut e);
        (e, s)
    }

    #[test]
    fn orbit_frames_draw_a_scene_at_both_sizes() {
        let (mut e, s) = rig();
        for half in [false, true] {
            e.set_size(half);
            let mut drawn = 0;
            for t in [0, 1500, 4000, 9000] {
                let cam = orbit_cam(&e, t);
                s.render(&mut e, &cam, t);
                drawn += e.drawn;
            }
            assert!(drawn > 4 * 100 && drawn < 4 * 1400, "{drawn}");
            let colours: std::collections::HashSet<u16> = e.fb[..e.w * e.h].iter().copied().collect();
            assert!(colours.len() > 20);
        }
    }

    #[test]
    fn every_heading_and_the_inside_of_the_cube_survive() {
        let (mut e, s) = rig();
        for yaw in (0..4096).step_by(149) {
            s.render(&mut e, &Camera { pos: [0, 1 << 16, 0], yaw, pitch: 0 }, 700);
        }
    }

    /// `DEMO3D_PPM=/tmp/x.ppm DEMO3D_T=4000 cargo test -p app-demo3d dump_frame` writes one frame for a look.
    #[test]
    fn dump_frame() {
        let Ok(path) = std::env::var("DEMO3D_PPM") else { return };
        let (mut e, s) = rig();
        let t: i64 = std::env::var("DEMO3D_T").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        let cam = orbit_cam(&e, t);
        s.render(&mut e, &cam, t);
        let mut out = format!("P6\n{} {}\n255\n", e.w, e.h).into_bytes();
        for &p in &e.fb[..e.w * e.h] {
            out.extend([((p >> 11) << 3) as u8, (((p >> 5) & 63) << 2) as u8, ((p & 31) << 3) as u8]);
        }
        std::fs::write(path, out).unwrap();
    }
}
