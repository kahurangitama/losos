//! The three cars: how they drive (`Spec`) and what they look like (one body mesh and one wheel mesh each).
//! Palette slots of a body: 0 paint, 1 glass and trim, 2 tail lights and accents, 3 headlights.
use crate::shapes::*;
use sc_3d::*;

#[derive(Clone, Copy)]
pub struct Spec {
    pub name: &'static str,
    /// Top speed and off-road top speed (units/s), acceleration (units/s²), turn rate (angle units/s at full lock).
    pub vmax: i32,
    pub vmax_off: i32,
    pub accel: i32,
    pub turn: i32,
    /// Wheels: half track (x), front and rear axle (z), radius, width.
    pub wx: f32,
    pub wf: f32,
    pub wr: f32,
    pub wrad: f32,
    pub ww: f32,
    /// Where the exhaust is (for the nitro flame), the headlights.
    pub exhaust: [f32; 3],
    pub lamp: [f32; 3],
    /// Bars shown in the garage, 1..5: speed, acceleration, handling, off road.
    pub bars: [u8; 4],
}

pub const SPECS: [Spec; 3] = [
    Spec {
        name: "GT",
        vmax: 34,
        vmax_off: 13,
        accel: 26,
        turn: 1475,
        wx: 0.92,
        wf: 1.22,
        wr: -1.2,
        wrad: 0.38,
        ww: 0.3,
        exhaust: [0.45, 0.4, -1.95],
        lamp: [0.55, 0.45, 2.0],
        bars: [3, 3, 3, 2],
    },
    Spec {
        name: "RALLY",
        vmax: 32,
        vmax_off: 23,
        accel: 28,
        turn: 1560,
        wx: 0.9,
        wf: 1.12,
        wr: -1.1,
        wrad: 0.42,
        ww: 0.32,
        exhaust: [0.5, 0.42, -1.85],
        lamp: [0.55, 0.6, 1.85],
        bars: [2, 4, 4, 5],
    },
    Spec {
        name: "FORMULA",
        vmax: 38,
        vmax_off: 10,
        accel: 30,
        turn: 1620,
        wx: 1.0,
        wf: 1.55,
        wr: -1.25,
        wrad: 0.42,
        ww: 0.42,
        exhaust: [0.0, 0.55, -2.05],
        lamp: [0.25, 0.35, 2.3],
        bars: [5, 5, 4, 1],
    },
];

pub const PAINTS: [[u8; 3]; 8] = [
    [228, 44, 44],
    [44, 104, 228],
    [250, 200, 40],
    [52, 186, 84],
    [250, 130, 30],
    [150, 70, 210],
    [236, 236, 240],
    [44, 44, 52],
];
pub const PAINT_NAMES: [&str; 8] = ["RED", "BLUE", "YELLOW", "GREEN", "ORANGE", "PURPLE", "WHITE", "BLACK"];

pub fn palette(paint: [u8; 3]) -> Palette {
    let dark = if paint[0] as u16 + paint[1] as u16 + paint[2] as u16 > 200 { [46, 54, 70] } else { [150, 160, 176] };
    [paint, dark, [220, 30, 36], [255, 246, 200]]
}

pub const WHEEL: Palette = [[30, 30, 34], [176, 176, 184], [30, 30, 34], [30, 30, 34]];

#[derive(Clone, Copy, Default)]
pub struct CarMeshes {
    pub body: [Mesh; 3],
    pub wheel: [Mesh; 3],
    pub shadow: Mesh,
}

/// Two tail lights (slot 2) facing back at `rear` and two headlights (slot 3) facing forward at `front`, mirrored in
/// x; sizes are half width and half height.
fn lights(p: &mut Pool, rear: [f32; 3], rs: [f32; 2], front: [f32; 3], fs: [f32; 2]) {
    for sx in [-1.0, 1.0] {
        add_panel(p, [q(sx * rear[0]), q(rear[1]), q(rear[2])], q(rs[0]), q(rs[1]), 2, -1);
        add_panel(p, [q(sx * front[0]), q(front[1]), q(front[2])], q(fs[0]), q(fs[1]), 3, 1);
    }
}

fn sec(z: f32, y0: f32, y1: f32, w0: f32, w1: f32) -> Sec {
    Sec { z, y0, y1, w0, w1 }
}

pub fn build(p: &mut Pool, tr: &Trig) -> CarMeshes {
    let mut m = CarMeshes::default();

    // GT: a low coupe with a fastback and a small wing
    let b = p.begin();
    add_loft(
        p,
        &[sec(-1.95, 0.26, 0.82, 0.84, 0.76), sec(-1.35, 0.2, 0.94, 0.9, 0.82), sec(0.55, 0.2, 0.88, 0.92, 0.84), sec(1.45, 0.22, 0.7, 0.88, 0.78), sec(2.05, 0.28, 0.5, 0.78, 0.66)],
        0.0,
        [0, 1, 1, 0],
        &[0, 0, 0, 0],
    );
    lights(p, [0.5, 0.62, -1.96], [0.2, 0.08], [0.5, 0.4, 2.06], [0.16, 0.06]);
    add_loft(p, &[sec(-1.2, 0.9, 0.96, 0.76, 0.7), sec(-0.62, 0.92, 1.36, 0.76, 0.6), sec(0.18, 0.9, 1.36, 0.78, 0.6), sec(0.82, 0.86, 0.9, 0.8, 0.78)], 0.0, [1, 1, 1, 1], &[1, 0, 1]);
    add_box(p, [0, q(1.08), q(-1.78)], [q(0.82), q(0.04), q(0.2)], [1, 1, 1, 0, 1, 1]);
    for x in [-0.5, 0.5] {
        add_box(p, [q(x), q(0.97), q(-1.74)], [q(0.04), q(0.09), q(0.08)], [1; 6]);
    }
    add_box(p, [0, q(0.24), q(2.02)], [q(0.8), q(0.06), q(0.12)], [1; 6]); // splitter
    m.body[0] = p.end(b);

    // RALLY: a tall hatchback with a roof scoop, a big wing and mud flaps
    let b = p.begin();
    add_loft(
        p,
        &[sec(-1.8, 0.3, 1.0, 0.86, 0.8), sec(-1.2, 0.26, 1.02, 0.9, 0.84), sec(0.7, 0.26, 0.98, 0.9, 0.84), sec(1.5, 0.3, 0.78, 0.86, 0.78), sec(1.9, 0.34, 0.6, 0.8, 0.7)],
        0.0,
        [0, 1, 1, 0],
        &[0, 2, 0, 0],
    );
    lights(p, [0.55, 0.82, -1.81], [0.16, 0.12], [0.5, 0.48, 1.91], [0.18, 0.08]);
    add_panel(p, [0, q(0.5), q(1.915)], q(0.3), q(0.06), 1, 1); // grille
    for x in [-0.25, 0.25] {
        add_panel(p, [q(x), q(1.68), q(0.86)], q(0.14), q(0.1), 3, 1); // roof spotlights
    }
    add_loft(p, &[sec(-1.7, 0.98, 1.55, 0.78, 0.7), sec(-0.2, 0.98, 1.6, 0.8, 0.68), sec(0.82, 0.96, 1.0, 0.82, 0.8)], 0.0, [1, 1, 1, 1], &[0, 1]);
    add_box(p, [0, q(1.66), q(-0.3)], [q(0.22), q(0.06), q(0.3)], [1, 1, 0, 0, 0, 0]); // scoop
    add_box(p, [0, q(1.66), q(-1.78)], [q(0.84), q(0.04), q(0.2)], [2, 2, 2, 2, 2, 2]); // wing
    for x in [-0.6, 0.6] {
        add_box(p, [q(x), q(1.58), q(-1.74)], [q(0.04), q(0.06), q(0.1)], [1; 6]);
        add_box(p, [q(x * 1.35), q(0.36), q(-1.45)], [q(0.18), q(0.12), q(0.02)], [1; 6]); // mud flap
    }
    m.body[1] = p.end(b);

    // FORMULA: a needle nose, side pods, an open cockpit with a helmet, two wings
    let b = p.begin();
    add_loft(
        p,
        &[sec(-2.0, 0.3, 0.72, 0.28, 0.22), sec(-1.0, 0.24, 0.96, 0.42, 0.26), sec(0.2, 0.24, 0.8, 0.4, 0.3), sec(1.2, 0.26, 0.6, 0.26, 0.18), sec(2.3, 0.3, 0.42, 0.12, 0.08)],
        0.0,
        [0, 1, 2, 0],
        &[0, 1, 0, 0],
    );
    add_loft(p, &[sec(-1.25, 0.24, 0.62, 0.32, 0.3), sec(0.55, 0.24, 0.66, 0.32, 0.28), sec(0.85, 0.3, 0.5, 0.3, 0.2)], 0.66, [0, 1, 1, 1], &[0]);
    add_loft(p, &[sec(-1.25, 0.24, 0.62, 0.32, 0.3), sec(0.55, 0.24, 0.66, 0.32, 0.28), sec(0.85, 0.3, 0.5, 0.3, 0.2)], -0.66, [0, 1, 1, 1], &[0]);
    let mut seed = 7u32;
    add_blob(p, tr, [0, q(0.98), q(-0.05)], q(0.2), q(0.2), 6, 3, 0, &mut seed, [3, 3]); // helmet
    add_box(p, [0, q(0.3), q(2.2)], [q(1.0), q(0.04), q(0.22)], [2; 6]); // front wing
    add_box(p, [0, q(1.12), q(-1.95)], [q(0.78), q(0.05), q(0.22)], [2; 6]); // rear wing
    for x in [-0.8, 0.8] {
        add_box(p, [q(x), q(0.86), q(-1.95)], [q(0.03), q(0.3), q(0.24)], [1; 6]);
    }
    m.body[2] = p.end(b);

    for (k, s) in SPECS.iter().enumerate() {
        let w = p.begin();
        add_wheel(p, tr, [0; 3], q(s.wrad), q(s.ww), 9, [0, 1]);
        m.wheel[k] = p.end(w);
    }
    let s = p.begin();
    add_flat(p, [0; 3], q(1.15), q(2.15), 0);
    m.shadow = p.end(s);
    m
}

/// Everything about one car needed to draw it.
pub struct Look {
    pub kind: usize,
    pub pos: [i32; 3],
    /// Heading and pitch (angle units), steering -256..256, wheel spin (angle units).
    pub hd: i32,
    pub pitch: i32,
    pub steer: i32,
    pub spin: i32,
    pub pal: Palette,
    pub ghost: bool,
    /// Lights on (night): headlights and tail lights glow.
    pub lit: bool,
    pub braking: bool,
}

/// Model matrix of a car body.
pub fn body_mat(tr: &Trig, l: &Look) -> Mat {
    Mat::rot_y(tr, l.hd).mul(&Mat::rot_x(tr, -l.pitch)).at(l.pos)
}

pub fn draw(e: &mut Engine, m: &CarMeshes, shadow_pal: &Palette, l: &Look) {
    let s = &SPECS[l.kind];
    let car = body_mat(&e.trig, l);
    if !l.ghost {
        let sh = Mat::rot_y(&e.trig, l.hd).mul(&Mat::rot_x(&e.trig, -l.pitch)).at([l.pos[0], l.pos[1] + 2600, l.pos[2]]);
        e.draw_decal(&m.shadow, &sh, shadow_pal);
    }
    let mut pal = l.pal;
    if l.braking {
        pal[2] = [255, 60, 60];
    }
    let emit = if l.lit { 0b1100 } else if l.braking { 0b0100 } else { 0 };
    let o = Opts { ghost: l.ghost, emit, ..Opts::default() };
    e.draw_with(&m.body[l.kind], &car, &pal, o);
    let steer = l.steer * 130 / 256;
    for (x, z, front) in [(-s.wx, s.wf, true), (s.wx, s.wf, true), (-s.wx, s.wr, false), (s.wx, s.wr, false)] {
        let rot = if front { Mat::rot_y(&e.trig, steer).mul(&Mat::rot_x(&e.trig, l.spin)) } else { Mat::rot_x(&e.trig, l.spin) };
        let w = car.mul(&rot.at([q(x), q(s.wrad), q(z)]));
        e.draw_with(&m.wheel[l.kind], &w, &WHEEL, Opts { ghost: l.ghost, ..Opts::default() });
    }
}

/// World position of a point given in the car's own space (units).
pub fn point(tr: &Trig, l: &Look, p: [f32; 3]) -> [i32; 3] {
    body_mat(tr, l).apply([q(p[0]), q(p[1]), q(p[2])])
}
