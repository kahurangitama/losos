//! Original low-poly 3D miniatures, baked with a software orthographic renderer.
//! Host-only floating point; target uses packed RGB666 + six-bit opacity.
use std::f32::consts::PI;
const N: usize = 144;
#[derive(Clone, Copy, Default)]
struct V {
    x: f32,
    y: f32,
    z: f32,
}
impl V {
    fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn sub(self, b: Self) -> Self {
        Self::new(self.x - b.x, self.y - b.y, self.z - b.z)
    }
    fn add(self, b: Self) -> Self {
        Self::new(self.x + b.x, self.y + b.y, self.z + b.z)
    }
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k, self.z * k)
    }
    fn dot(self, b: Self) -> f32 {
        self.x * b.x + self.y * b.y + self.z * b.z
    }
    fn cross(self, b: Self) -> Self {
        Self::new(
            self.y * b.z - self.z * b.y,
            self.z * b.x - self.x * b.z,
            self.x * b.y - self.y * b.x,
        )
    }
    fn norm(self) -> Self {
        self.mul(1. / self.dot(self).sqrt().max(0.00001))
    }
}
type Color = [f32; 3];
fn rgb(r: u8, g: u8, b: u8) -> Color {
    [r as f32 / 255., g as f32 / 255., b as f32 / 255.]
}
fn mix(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] * (1. - t) + b[i] * t)
}
#[derive(Clone, Copy)]
struct Tri {
    p: [V; 3],
    n: [V; 3],
    c: Color,
}
struct Model {
    tris: Vec<Tri>,
}
impl Model {
    fn new() -> Self {
        Self { tris: Vec::new() }
    }
    fn tri(&mut self, a: V, b: V, c: V, col: Color) {
        let n = b.sub(a).cross(c.sub(a)).norm();
        self.tris.push(Tri {
            p: [a, b, c],
            n: [n; 3],
            c: col,
        })
    }
    fn smooth(&mut self, p: [V; 3], n: [V; 3], c: Color) {
        self.tris.push(Tri { p, n, c })
    }
    fn quad(&mut self, a: V, b: V, c: V, d: V, col: Color) {
        self.tri(a, b, c, col);
        self.tri(a, c, d, col)
    }
    fn cube(&mut self, x: f32, y: f32, z: f32, w: f32, d: f32, h: f32, c: Color) {
        let a = V::new(x - w / 2., y - d / 2., z);
        let b = V::new(x + w / 2., y - d / 2., z);
        let e = V::new(x + w / 2., y + d / 2., z);
        let f = V::new(x - w / 2., y + d / 2., z);
        let v = V::new(0., 0., h);
        self.quad(a, b, b.add(v), a.add(v), c);
        self.quad(b, e, e.add(v), b.add(v), c);
        self.quad(e, f, f.add(v), e.add(v), c);
        self.quad(f, a, a.add(v), f.add(v), c);
        self.quad(a.add(v), b.add(v), e.add(v), f.add(v), c);
    }
    fn cylinder(&mut self, x: f32, y: f32, z: f32, r: f32, r2: f32, h: f32, n: usize, c: Color) {
        for i in 0..n {
            let a = i as f32 * 2. * PI / n as f32;
            let b = (i + 1) as f32 * 2. * PI / n as f32;
            let p = |t: f32, r: f32, z: f32| V::new(x + t.cos() * r, y + t.sin() * r, z);
            let q = [p(a, r, z), p(b, r, z), p(b, r2, z + h), p(a, r2, z + h)];
            self.quad(q[0], q[1], q[2], q[3], c);
            self.tri(q[3], q[2], V::new(x, y, z + h), c);
        }
    }
    fn sphere(&mut self, x: f32, y: f32, z: f32, rx: f32, ry: f32, rz: f32, c: Color) {
        let pt = |lat: f32, lon: f32| {
            let n = V::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
            (
                V::new(x + rx * n.x, y + ry * n.y, z + rz * n.z),
                V::new(n.x / rx, n.y / ry, n.z / rz).norm(),
            )
        };
        for i in 0..8 {
            let a = -PI / 2. + i as f32 * PI / 8.;
            let b = a + PI / 8.;
            for j in 0..12 {
                let s = j as f32 * 2. * PI / 12.;
                let t = s + 2. * PI / 12.;
                let q = [pt(a, s), pt(a, t), pt(b, t), pt(b, s)];
                self.smooth([q[0].0, q[1].0, q[2].0], [q[0].1, q[1].1, q[2].1], c);
                self.smooth([q[0].0, q[2].0, q[3].0], [q[0].1, q[2].1, q[3].1], c)
            }
        }
    }
    fn beam(&mut self, a: V, b: V, r: f32, c: Color) {
        let d = b.sub(a).norm();
        let v = if d.z.abs() < 0.9 {
            V::new(0., 0., 1.)
        } else {
            V::new(1., 0., 0.)
        };
        let u = d.cross(v).norm();
        let v = d.cross(u).norm();
        for i in 0..8 {
            let t = i as f32 * PI / 4.;
            let s = t + PI / 4.;
            let offset = |t: f32| u.mul(t.cos() * r).add(v.mul(t.sin() * r));
            let p = offset(t);
            let q = offset(s);
            self.quad(a.add(p), a.add(q), b.add(q), b.add(p), c);
        }
    }
    fn gable(&mut self, x: f32, y: f32, z: f32, w: f32, d: f32, h: f32, col: Color) {
        let a = V::new(x - w / 2., y - d / 2., z);
        let b = V::new(x + w / 2., y - d / 2., z);
        let c = V::new(x + w / 2., y + d / 2., z);
        let e = V::new(x - w / 2., y + d / 2., z);
        let p = V::new(x, y - d / 2., z + h);
        let q = V::new(x, y + d / 2., z + h);
        self.quad(a, p, q, e, col);
        self.quad(p, b, c, q, col);
        self.tri(a, b, p, col);
        self.tri(c, e, q, col)
    }
}
const OWN: [[f32; 3]; 4] = [
    [0.92, 0.57, 0.17],
    [0.16, 0.72, 0.41],
    [0.18, 0.54, 0.88],
    [0.88, 0.23, 0.30],
];
fn tree(m: &mut Model, id: usize) {
    let bark = rgb(101, 72, 43);
    m.cylinder(0., 0., 0., 0.075, 0.045, 0.68, 7, bark);
    if id < 3 {
        let base = [rgb(31, 102, 66), rgb(44, 121, 72), rgb(28, 91, 81)][id];
        for i in 0..4 {
            let z = 0.30 + i as f32 * 0.20;
            let r = (0.41 - i as f32 * 0.065) * (1. + (id as f32 - 1.) * 0.045);
            m.cylinder(
                (i as f32 - 1.5) * 0.014,
                0.,
                z,
                r,
                0.025,
                0.53 - i as f32 * 0.06,
                9,
                mix(base, rgb(139, 194, 100), i as f32 * 0.11),
            );
        }
    } else {
        let base = [rgb(63, 128, 63), rgb(85, 146, 69), rgb(48, 121, 79)][id - 3];
        for (x, y, z, r) in [
            (-0.21, -0.07, 0.75, 0.29),
            (0.16, -0.10, 0.85, 0.33),
            (0.10, 0.17, 0.72, 0.30),
            (-0.13, 0.16, 0.9, 0.27),
            (0., 0., 1.05, 0.32),
        ] {
            m.sphere(x, y, z, r, r * 0.87, r * 0.85, base);
        }
    }
}
fn house(m: &mut Model, x: f32, y: f32, w: f32, d: f32, h: f32, roof: Color, wall: Color) {
    m.cube(x, y, 0., w, d, h, wall);
    m.gable(x, y, h, w * 1.13, d * 1.14, h * 0.65, roof);
    // Narrow windows, masonry foundation, chimney and doorway.
    m.cube(
        x,
        y + d / 2. + 0.002,
        0.,
        w * 0.18,
        0.012,
        h * 0.46,
        rgb(71, 60, 49),
    );
    m.cube(
        x - w * 0.28,
        y + d / 2. + 0.004,
        h * 0.46,
        w * 0.14,
        0.013,
        h * 0.19,
        rgb(48, 78, 80),
    );
    m.cube(
        x + w * 0.28,
        y + d / 2. + 0.004,
        h * 0.46,
        w * 0.14,
        0.013,
        h * 0.19,
        rgb(48, 78, 80),
    );
    m.cube(
        x + w * 0.25,
        y - d * 0.22,
        h * 1.2,
        w * 0.10,
        d * 0.13,
        h * 0.56,
        rgb(130, 108, 84),
    );
}
fn tower(m: &mut Model, x: f32, y: f32, r: f32, h: f32, roof: Color, stone: Color, spire: bool) {
    m.cylinder(x, y, 0., r * 1.15, r, h * 0.11, 12, rgb(144, 133, 109));
    m.cylinder(x, y, h * 0.11, r, r, h * 0.89, 12, stone);
    m.cylinder(
        x,
        y,
        h * 0.89,
        r * 1.12,
        r * 1.12,
        h * 0.10,
        12,
        rgb(207, 194, 161),
    );
    if spire {
        m.cylinder(x, y, h, r * 1.28, 0.02, h * 0.57, 12, roof);
        m.cylinder(x, y, h * 1.57, 0.022, 0.022, 0.09, 6, rgb(228, 193, 104));
    } else {
        for i in 0..8 {
            let t = i as f32 * PI / 4.;
            m.cube(
                x + t.cos() * r * 0.83,
                y + t.sin() * r * 0.83,
                h,
                r * 0.42,
                r * 0.42,
                h * 0.16,
                stone,
            )
        }
    }
    for i in 0..4 {
        let t = i as f32 * PI / 2.;
        m.cube(
            x + t.cos() * r * 0.95,
            y + t.sin() * r * 0.95,
            h * 0.52,
            0.032,
            0.034,
            h * 0.16,
            rgb(54, 76, 77),
        );
    }
}
fn city(m: &mut Model, owner: usize, large: bool, variant: bool) {
    let roof = mix(OWN[owner], rgb(129, 85, 65), 0.38);
    let stone = rgb(220, 211, 184);
    m.cylinder(0., 0., -0.035, 0.60, 0.59, 0.035, 12, rgb(171, 164, 133));
    let central = if large { 0.91 } else { 0.72 };
    // Terraced stone foundations with an elevated inner ward, side stairs,
    // buttresses, parapets and narrow windows. Keep silhouette stays readable.
    let base = rgb(160, 148, 121);
    m.cube(0., 0., 0., 0.85, 0.71, 0.12, base);
    m.cube(-0.08, -0.13, 0.12, 0.67, 0.53, 0.13, stone);
    for j in 0..4 {
        m.cube(
            0.,
            0.39 - j as f32 * 0.064,
            j as f32 * 0.035,
            0.21,
            0.15,
            0.045,
            base,
        );
    }
    for x in [-0.36, 0.36] {
        for y in [-0.18, 0.09] {
            m.cube(x, y, 0.02, 0.095, 0.14, 0.31, stone);
            m.cube(x, y, 0.32, 0.13, 0.17, 0.035, base);
        }
    }
    // A real asymmetric settlement model: keep, outbuildings, wall segments and gate.
    if variant {
        // Taller narrow keep, twin round turrets and blue slate annex.
        m.cube(0.04, -0.16, 0.12, 0.48, 0.54, central * 0.56, stone);
        m.cube(0.04, -0.16, central * 0.56 + 0.12, 0.52, 0.58, 0.045, base);
        m.cube(
            0.04,
            -0.16,
            central * 0.56 + 0.16,
            0.31,
            0.38,
            central * 0.44 - 0.16,
            stone,
        );
        m.gable(
            0.04,
            -0.16,
            central,
            0.46,
            0.56,
            0.28,
            mix(roof, rgb(87, 116, 133), 0.4),
        );
        tower(m, -0.25, -0.10, 0.15, central * 0.85, roof, stone, true);
        house(
            m,
            0.24,
            0.22,
            0.20,
            0.24,
            0.35,
            mix(roof, rgb(87, 116, 133), 0.4),
            stone,
        );
    } else {
        m.cube(-0.10, -0.15, 0.10, 0.62, 0.50, central * 0.55, stone);
        m.cube(-0.10, -0.15, central * 0.55 + 0.10, 0.65, 0.53, 0.05, base);
        m.cube(
            -0.10,
            -0.15,
            central * 0.55 + 0.15,
            0.44,
            0.34,
            central * 0.45 - 0.15,
            stone,
        );
        m.gable(-0.10, -0.15, central, 0.61, 0.49, 0.29, roof);
    }
    let keep_x = if variant { 0.04 } else { -0.10 };
    let keep_y = if variant { -0.16 } else { -0.15 };
    for i in 0..3 {
        let xx = keep_x + (i as f32 - 1.) * 0.12;
        m.cube(
            xx,
            keep_y + 0.254,
            0.31,
            0.054,
            0.019,
            0.14,
            rgb(66, 82, 84),
        );
        m.cube(
            xx,
            keep_y + 0.195,
            central - 0.13,
            0.048,
            0.018,
            0.10,
            rgb(66, 82, 84),
        );
        m.cube(xx, keep_y + 0.27, 0.29, 0.081, 0.036, 0.027, base);
    }
    // Upper crown, roof lantern and gilded crest.
    m.cube(keep_x, keep_y, central + 0.14, 0.14, 0.15, 0.18, stone);
    m.cylinder(keep_x, keep_y, central + 0.32, 0.105, 0.008, 0.19, 8, roof);
    if large {
        m.cube(0.24, 0.09, 0., 0.27, 0.24, 0.40, stone);
        m.gable(0.24, 0.09, 0.40, 0.30, 0.27, 0.24, roof);
        m.cube(0.24, 0.22, 0.20, 0.08, 0.025, 0.17, rgb(70, 87, 88));
    }
    for (x, y, h) in [
        (-0.40, -0.25, 0.61),
        (0.38, -0.23, 0.69),
        (-0.41, 0.27, 0.53),
        (0.41, 0.28, 0.48),
    ] {
        tower(
            m,
            x,
            y,
            0.115,
            h + (if large { 0.12 } else { 0. }) + if variant && x > 0. { 0.1 } else { 0. },
            roof,
            stone,
            if variant { x < 0. } else { y < 0. },
        );
    }
    for (x, y, w, d, h) in [
        (-0.23, 0.18, 0.25, 0.22, 0.24),
        (0.19, 0.12, 0.28, 0.22, 0.31),
        (0.17, -0.35, 0.21, 0.20, 0.27),
    ] {
        house(m, x, y, w, d, h, roof, rgb(230, 212, 171));
    }
    if large {
        house(
            m,
            -0.04,
            0.40,
            0.20,
            0.16,
            0.25,
            mix(roof, rgb(91, 113, 130), 0.42),
            stone,
        );
        house(m, 0.35, -0.44, 0.20, 0.16, 0.21, roof, stone);
    }
    for (x, y, w, d) in [
        (-0.43, 0., 0.09, 0.5),
        (0.43, 0., 0.09, 0.5),
        (0., -0.39, 0.78, 0.075),
        (-0.24, 0.38, 0.34, 0.08),
        (0.24, 0.38, 0.34, 0.08),
    ] {
        m.cube(x, y, 0., w, d, 0.21, stone);
        let n = if w > d { 5 } else { 4 };
        for i in 0..n {
            let u = (i as f32 + 0.5) / n as f32 - 0.5;
            if w > d {
                m.cube(x + u * w, y, 0.21, w / n as f32 * 0.58, d, 0.065, stone)
            } else {
                m.cube(x, y + u * d, 0.21, w, d / n as f32 * 0.58, 0.065, stone)
            }
        }
    }
    // Gate arch and pennant above the keep. Architecture is modeled, not iconography.
    m.cube(0., 0.39, 0., 0.16, 0.06, 0.21, rgb(83, 67, 51));
    m.cube(0., 0.37, 0.21, 0.24, 0.11, 0.065, stone);
    m.beam(
        V::new(-0.10, -0.15, central + 0.28),
        V::new(-0.10, -0.15, central + 0.52),
        0.015,
        rgb(223, 222, 194),
    );
    let z = central + 0.50;
    m.quad(
        V::new(-0.10, -0.15, z),
        V::new(0.22, -0.15, z - 0.02),
        V::new(0.16, -0.15, z - 0.15),
        V::new(-0.10, -0.15, z - 0.12),
        OWN[owner],
    );
}
fn soldier(m: &mut Model, owner: usize, k: usize) {
    let cloth = OWN[owner];
    let leather = rgb(108, 75, 47);
    let metal = rgb(181, 203, 210);
    let face = rgb(219, 170, 116);
    let black = rgb(50, 43, 37);
    // Boots/legs, body, cape, head, equipment; physically shaded meshes.
    for x in [-0.105, 0.105] {
        m.cube(x, 0.015, 0., 0.15, 0.24, 0.16, black);
        m.cylinder(x, 0., 0.13, 0.071, 0.085, 0.36, 8, leather);
    }
    m.cube(0., 0., 0.40, 0.36, 0.25, 0.36, cloth);
    m.cube(0., 0., 0.42, 0.38, 0.27, 0.09, leather);
    m.sphere(0., 0., 0.88, 0.14, 0.135, 0.16, face);
    if k == 1 {
        m.sphere(0., -0.012, 0.98, 0.164, 0.15, 0.14, metal);
        m.cube(0., 0.105, 0.88, 0.18, 0.035, 0.12, metal);
        m.sphere(-0.18, 0., 0.72, 0.12, 0.12, 0.105, metal);
        m.sphere(0.18, 0., 0.72, 0.12, 0.12, 0.105, metal);
    } else {
        m.sphere(0., -0.035, 0.98, 0.17, 0.16, 0.145, cloth);
        m.cylinder(0., 0., 0.91, 0.16, 0.16, 0.045, 10, cloth);
    }
    m.beam(
        V::new(-0.19, 0., 0.70),
        V::new(-0.29, 0.10, 0.46),
        0.071,
        cloth,
    );
    m.beam(
        V::new(0.19, 0., 0.70),
        V::new(0.30, 0.10, 0.47),
        0.071,
        cloth,
    );
    m.sphere(-0.29, 0.10, 0.46, 0.063, 0.063, 0.065, face);
    m.sphere(0.30, 0.10, 0.47, 0.063, 0.063, 0.065, face);
    // Cloak with asymmetric hem.
    m.quad(
        V::new(-0.18, -0.13, 0.75),
        V::new(0.18, -0.13, 0.75),
        V::new(0.25, -0.24, 0.28),
        V::new(-0.23, -0.25, 0.25),
        mix(cloth, rgb(32, 48, 55), 0.25),
    );
    match k {
        0 => {
            m.beam(
                V::new(0.31, 0.10, 0.13),
                V::new(0.31, 0.10, 1.17),
                0.025,
                leather,
            );
            m.cylinder(0.31, 0.10, 1.15, 0.065, 0.005, 0.18, 6, metal);
            m.cube(-0.14, -0.20, 0.51, 0.27, 0.16, 0.34, leather);
        }
        1 => {
            m.beam(
                V::new(0.30, 0.10, 0.36),
                V::new(0.49, 0.10, 1.02),
                0.037,
                metal,
            );
            m.beam(
                V::new(0.22, 0.11, 0.57),
                V::new(0.42, 0.11, 0.50),
                0.035,
                rgb(218, 185, 100),
            );
            m.sphere(-0.26, 0.24, 0.55, 0.19, 0.065, 0.25, metal);
            m.sphere(-0.26, 0.30, 0.55, 0.145, 0.028, 0.19, cloth);
            m.sphere(-0.26, 0.33, 0.55, 0.045, 0.025, 0.045, metal);
        }
        2 => {
            let pts = [
                V::new(0.28, 0.11, 0.20),
                V::new(0.45, 0.16, 0.38),
                V::new(0.49, 0.16, 0.66),
                V::new(0.34, 0.11, 0.93),
            ];
            for i in 0..3 {
                m.beam(pts[i], pts[i + 1], 0.026, leather)
            }
            m.beam(pts[0], pts[3], 0.009, rgb(241, 226, 184));
            m.beam(
                V::new(-0.20, -0.18, 0.44),
                V::new(-0.10, -0.18, 1.07),
                0.075,
                leather,
            );
        }
        _ => {
            m.cube(0., -0.22, 0.39, 0.38, 0.23, 0.43, leather);
            m.cylinder(0., -0.30, 0.84, 0.13, 0.13, 0.11, 8, rgb(201, 186, 139));
            m.beam(
                V::new(0.31, 0.12, 0.),
                V::new(0.31, 0.12, 1.06),
                0.025,
                leather,
            );
        }
    }
}
fn advanced(m: &mut Model, owner: usize, k: usize) {
    let cloth = OWN[owner];
    let wood = rgb(117, 77, 42);
    let steel = rgb(171, 192, 205);
    match k {
        0 => {
            // horse with four articulated legs, rider and lance
            m.sphere(0., 0., 0.36, 0.20, 0.43, 0.23, wood);
            for x in [-0.13, 0.13] {
                for y in [-0.25, 0.24] {
                    m.beam(V::new(x, y, 0.36), V::new(x, y + 0.07, 0.02), 0.045, wood);
                }
            }
            m.beam(V::new(0., 0.23, 0.43), V::new(0., 0.37, 0.76), 0.13, wood);
            m.sphere(0., 0.46, 0.73, 0.12, 0.18, 0.11, wood);
            m.cube(0., 0., 0.52, 0.35, 0.36, 0.08, cloth);
            m.cube(0., 0., 0.58, 0.24, 0.21, 0.37, cloth);
            m.sphere(0., 0., 1.05, 0.13, 0.13, 0.15, steel);
            m.beam(
                V::new(0.23, 0., 0.74),
                V::new(0.23, 0.79, 0.96),
                0.035,
                steel,
            );
        }
        1 => {
            soldier(m, owner, 1);
            m.beam(
                V::new(0.33, -0.05, 0.05),
                V::new(0.33, 0.34, 1.38),
                0.025,
                wood,
            );
            m.beam(
                V::new(0.33, 0.34, 1.38),
                V::new(0.33, 0.41, 1.57),
                0.045,
                steel,
            );
        }
        2 | 3 => {
            m.cube(0., 0., 0.19, 0.53, 0.65, 0.15, wood);
            for x in [-0.30, 0.30] {
                for y in [-0.24, 0.24] {
                    m.sphere(x, y, 0.16, 0.07, 0.16, 0.16, wood);
                    m.sphere(x * 1.10, y, 0.16, 0.024, 0.07, 0.07, steel);
                }
            }
            if k == 2 {
                m.cube(0., 0., 0.34, 0.37, 0.37, 0.45, wood);
                m.beam(V::new(0., -0.2, 0.56), V::new(0., 0.55, 1.03), 0.062, wood);
                m.cube(0., -0.20, 0.45, 0.26, 0.20, 0.22, steel);
                m.cube(0., 0., 0.69, 0.40, 0.08, 0.07, cloth);
            } else {
                m.cube(0., 0., 0.34, 0.49, 0.62, 0.14, wood);
                m.gable(0., 0., 0.47, 0.55, 0.68, 0.35, cloth);
                m.cube(0., -0.34, 0.11, 0.28, 0.12, 0.26, rgb(212, 173, 104));
            }
        }
        _ => {}
    }
}
fn resource(m: &mut Model, k: usize) {
    match k {
        0 => {
            for i in 0..7 {
                let t = i as f32 * 2. * PI / 7.;
                let x = t.cos() * 0.14;
                let y = t.sin() * 0.14;
                m.beam(
                    V::new(x * 0.3, y * 0.3, 0.),
                    V::new(x, y, 0.54 + (i % 3) as f32 * 0.05),
                    0.026,
                    rgb(211, 170, 60),
                );
                m.sphere(
                    x,
                    y,
                    0.57 + (i % 3) as f32 * 0.05,
                    0.048,
                    0.048,
                    0.10,
                    rgb(245, 208, 92),
                );
            }
            m.cylinder(0., 0., 0.13, 0.12, 0.12, 0.06, 9, rgb(156, 102, 40));
        }
        1 => {
            for (x, y, z) in [(-0.1, 0., 0.09), (0.1, 0., 0.09), (0., 0., 0.24)] {
                m.beam(
                    V::new(x, y - 0.21, z),
                    V::new(x, y + 0.21, z),
                    0.1,
                    rgb(133, 80, 40),
                );
                m.beam(
                    V::new(x, y + 0.21, z),
                    V::new(x, y + 0.225, z),
                    0.085,
                    rgb(225, 179, 107),
                );
            }
        }
        _ => {
            for (x, y, z, r) in [
                (-0.11, -0.04, 0.12, 0.17),
                (0.10, 0.07, 0.18, 0.19),
                (0.02, -0.13, 0.11, 0.14),
            ] {
                m.sphere(x, y, z, r, r * 0.8, r * 1.1, rgb(139, 163, 173));
                m.sphere(
                    x - 0.04,
                    y + 0.04,
                    z + r * 0.6,
                    r * 0.39,
                    r * 0.3,
                    r * 0.36,
                    rgb(218, 224, 206),
                );
            }
        }
    }
}
fn project(p: V, scale: f32) -> (f32, f32, f32) {
    let x = 0.958 * p.x + 0.287 * p.y;
    let y = -0.287 * p.x + 0.958 * p.y;
    (
        N as f32 * (0.5 + x * scale),
        N as f32 * (0.77 + (0.64 * y - 0.768 * p.z) * scale),
        0.768 * y + 0.64 * p.z,
    )
}
fn raster(p: [(f32, f32, f32); 3], mut f: impl FnMut(usize, [f32; 3], f32)) {
    let edge = |a: (f32, f32, f32), b: (f32, f32, f32), x: f32, y: f32| {
        (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0)
    };
    let area = edge(p[0], p[1], p[2].0, p[2].1);
    if area.abs() < 0.00001 {
        return;
    }
    let minx = p
        .iter()
        .map(|p| p.0)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.) as usize;
    let maxx = p
        .iter()
        .map(|p| p.0)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .clamp(0., N as f32) as usize;
    let miny = p
        .iter()
        .map(|p| p.1)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.) as usize;
    let maxy = p
        .iter()
        .map(|p| p.1)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .clamp(0., N as f32) as usize;
    for y in miny..maxy {
        for x in minx..maxx {
            let xx = x as f32 + 0.5;
            let yy = y as f32 + 0.5;
            let a = edge(p[1], p[2], xx, yy) / area;
            let b = edge(p[2], p[0], xx, yy) / area;
            let c = 1. - a - b;
            if a >= 0. && b >= 0. && c >= 0. {
                f(y * N + x, [a, b, c], p[0].2 * a + p[1].2 * b + p[2].2 * c)
            }
        }
    }
}
fn bake(m: &Model, scale: f32, size: usize, out: &mut Vec<u8>) {
    let mut z = vec![f32::NEG_INFINITY; N * N];
    let mut pix = vec![[0.; 4]; N * N];
    let mut shadow = vec![0u8; N * N];
    for t in &m.tris {
        let p =
            t.p.map(|p| project(V::new(p.x + p.z * 0.43, p.y + p.z * 0.38, 0.), scale));
        raster(p, |i, _, _| shadow[i] = 1);
    }
    for y in 0..N {
        for x in 0..N {
            let mut v = 0;
            let mut count = 0;
            for j in -3..=3 {
                for i in -3..=3 {
                    let xx = (x as i32 + i).clamp(0, N as i32 - 1) as usize;
                    let yy = (y as i32 + j).clamp(0, N as i32 - 1) as usize;
                    v += shadow[yy * N + xx] as u32;
                    count += 1;
                }
            }
            pix[y * N + x] = [0.075, 0.12, 0.105, v as f32 / count as f32 * 0.43];
        }
    }
    let light = V::new(-0.51, 0.48, 0.75).norm();
    let view = V::new(-0.22, 0.735, 0.64).norm();
    let half = light.add(view).norm();
    for t in &m.tris {
        let p = t.p.map(|p| project(p, scale));
        raster(p, |i, b, d| {
            if d > z[i] {
                z[i] = d;
                let n = t.n[0]
                    .mul(b[0])
                    .add(t.n[1].mul(b[1]))
                    .add(t.n[2].mul(b[2]))
                    .norm();
                let lam = n.dot(light).max(0.);
                let spec = n.dot(half).max(0.).powi(24) * 0.17;
                let height = t.p[0].z * b[0] + t.p[1].z * b[1] + t.p[2].z * b[2];
                let ao = (0.74 + height * 0.40).min(1.);
                let lit = (0.46 + lam * 0.72) * ao;
                pix[i] = [
                    (t.c[0] * lit + spec + lam * 0.035).min(1.),
                    (t.c[1] * lit + spec + lam * 0.015).min(1.),
                    (t.c[2] * lit + spec + 0.035).min(1.),
                    1.,
                ];
            }
        })
    }
    for y in 0..size {
        for x in 0..size {
            let mut r = [0.; 4];
            for j in 0..4 {
                for i in 0..4 {
                    let u = ((x * 4 + i) * N / (size * 4)).min(N - 1);
                    let v = ((y * 4 + j) * N / (size * 4)).min(N - 1);
                    let p = pix[v * N + u];
                    for k in 0..3 {
                        r[k] += p[k] * p[3];
                    }
                    r[3] += p[3];
                }
            }
            let q = |x: f32| (x.clamp(0., 1.) * 63. + 0.5) as u32;
            let v = if r[3] > 0. {
                q(r[0] / r[3])
                    | (q(r[1] / r[3]) << 6)
                    | (q(r[2] / r[3]) << 12)
                    | (q(r[3] / 16.) << 18)
            } else {
                0
            };
            out.extend_from_slice(&[v as u8, (v >> 8) as u8, (v >> 16) as u8]);
        }
    }
}
pub const COUNT: usize = 57;
pub fn generate() -> Vec<u8> {
    let mut out = Vec::new();
    for id in 0..COUNT {
        let mut m = Model::new();
        let (scale, size) = match id {
            0..=5 => {
                tree(&mut m, id);
                (0.59, 24)
            }
            6..=21 => {
                city(&mut m, (id - 6) % 4, ((id - 6) / 4) & 1 != 0, id >= 14);
                (0.60, 48)
            }
            22..=37 => {
                soldier(&mut m, (id - 22) / 4, (id - 22) % 4);
                (0.70, 48)
            }
            38..=40 => {
                resource(&mut m, id - 38);
                (0.95, 24)
            }
            _ => {
                advanced(&mut m, (id - 41) / 4, (id - 41) % 4);
                (0.60, 24)
            }
        };
        bake(&m, scale, size, &mut out);
    }
    out
}
