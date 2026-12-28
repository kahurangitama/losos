//! The figures of the dungeon, put together from rings while the app is built. Lengths in thousandths of a cell; `BIG` makes all of them a little
//! larger than life. Limbs hang from their joint at the origin; everything looks along +z.

type P = [f32; 3];
const BIG: f32 = 1.25 / 1000.0;

struct Tri {
    p: [P; 3],
    uv: [[f32; 2]; 3],
    slot: usize,
    /// Round all over, however few its sides are.
    soft: bool,
}
#[derive(Default)]
struct Shape(Vec<Tri>);

/// A ring of a body: height, half width, half depth, and how far its middle is off.
#[derive(Clone, Copy)]
struct Ring(f32, f32, f32, f32, f32);
const fn r(y: f32, w: f32, d: f32) -> Ring {
    Ring(y, w, d, 0.0, 0.0)
}
const fn rz(y: f32, w: f32, d: f32, z: f32) -> Ring {
    Ring(y, w, d, 0.0, z)
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: P, b: P) -> P {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn normal(a: P) -> P {
    let l = dot(a, a).sqrt().max(1e-9);
    a.map(|c| c / l)
}

impl Shape {
    /// Rings from below to above, closed at both ends. `square` 0 = round, 1 = a box.
    fn body(mut self, slot: usize, sides: usize, square: f32, rings: &[Ring]) -> Self {
        let first = self.0.len();
        let pow = 1.0 - square * 0.8;
        let point = |q: &Ring, j: usize| -> P {
            // a box has its edges at the corners
            let a = (j as f32 + 0.5) / sides as f32 * std::f32::consts::TAU;
            let bend = |v: f32| v.signum() * v.abs().powf(pow);
            [q.3 + q.1 * bend(a.sin()), q.0, q.4 + q.2 * bend(a.cos())]
        };
        // about a texel for 1/50 of a cell
        let round = rings.iter().map(|q| q.1.max(q.2)).fold(0.0, f32::max) * 6.0 / 20.0;
        let round = (round / 8.0).ceil().max(1.0) * 8.0;
        let uv = |q: &Ring, j: usize| [j as f32 / sides as f32 * round, 100.0 - q.0 / 20.0];
        let mut put = |p: [P; 3], uv: [[f32; 2]; 3]| {
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            if dot(n, n) > 1.0 { self.0.push(Tri { p, uv, slot, soft: false }) }
        };
        for (a, b) in rings.iter().zip(&rings[1..]) {
            for j in 0..sides {
                let q = [point(a, j), point(a, j + 1), point(b, j + 1), point(b, j)];
                let t = [uv(a, j), uv(a, j + 1), uv(b, j + 1), uv(b, j)];
                put([q[0], q[1], q[2]], [t[0], t[1], t[2]]);
                put([q[0], q[2], q[3]], [t[0], t[2], t[3]]);
            }
        }
        for (q, low) in [(&rings[0], true), (&rings[rings.len() - 1], false)] {
            let c = [q.3, q.0, q.4];
            for j in 0..sides {
                let (a, b) = (point(q, j), point(q, j + 1));
                let f = |p: P| [32.0 + p[0] / 20.0, 32.0 + p[2] / 20.0];
                if low { put([c, b, a], [f(c), f(b), f(a)]) } else { put([c, a, b], [f(c), f(a), f(b)]) }
            }
        }
        // outwards: the volume tells
        let volume: f32 = self.0[first..].iter().map(|t| dot(t.p[0], cross(t.p[1], t.p[2]))).sum();
        if volume < 0.0 {
            for t in &mut self.0[first..] {
                t.p.swap(1, 2);
                t.uv.swap(1, 2);
            }
        }
        self
    }
    /// Something round with half axes.
    fn ball(self, slot: usize, sides: usize, rings: usize, at: P, half: P) -> Self {
        let all: Vec<Ring> = (0..=rings).map(|i| {
            let a = (i as f32 / rings as f32 - 0.5) * std::f32::consts::PI;
            Ring(at[1] + half[1] * a.sin(), half[0] * a.cos(), half[2] * a.cos(), at[0], at[2])
        }).collect();
        let first = self.0.len();
        let mut s = self.body(slot, sides, 0.0, &all);
        s.0[first..].iter_mut().for_each(|t| t.soft = true);
        s
    }
    fn block(self, slot: usize, at: P, half: P) -> Self {
        self.body(slot, 4, 0.0, &[Ring(at[1] - half[1], half[0] * 1.414, half[2] * 1.414, at[0], at[2]), Ring(at[1] + half[1], half[0] * 1.414, half[2] * 1.414, at[0], at[2])])
    }
    /// A tube along points, with a thickness at each.
    fn tube(mut self, slot: usize, sides: usize, way: &[(P, f32)]) -> Self {
        let n = way.len();
        let rings: Vec<Vec<P>> = (0..n).map(|i| {
            let d = normal(sub(way[(i + 1).min(n - 1)].0, way[i.saturating_sub(1)].0));
            let side = normal(cross(d, if d[1].abs() > 0.8 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] }));
            let up = cross(side, d);
            (0..sides).map(|j| {
                let a = j as f32 / sides as f32 * std::f32::consts::TAU;
                let (s, c) = (a.sin() * way[i].1, a.cos() * way[i].1);
                [0, 1, 2].map(|k| way[i].0[k] + side[k] * c + up[k] * s)
            }).collect()
        }).collect();
        let first = self.0.len();
        for i in 0..n - 1 {
            for j in 0..sides {
                let k = (j + 1) % sides;
                let (a, b, c, d) = (rings[i][j], rings[i][k], rings[i + 1][k], rings[i + 1][j]);
                let t = |x: usize, y: usize| [x as f32 * 6.0, y as f32 * 8.0];
                self.0.push(Tri { p: [a, b, c], uv: [t(j, i), t(j + 1, i), t(j + 1, i + 1)], slot, soft: true });
                self.0.push(Tri { p: [a, c, d], uv: [t(j, i), t(j + 1, i + 1), t(j, i + 1)], slot, soft: true });
            }
        }
        for j in 1..sides - 1 {
            self.0.push(Tri { p: [rings[0][0], rings[0][j + 1], rings[0][j]], uv: [[0.0; 2]; 3], slot, soft: false });
            self.0.push(Tri { p: [rings[n - 1][0], rings[n - 1][j], rings[n - 1][j + 1]], uv: [[0.0; 2]; 3], slot, soft: false });
        }
        let mid = way[n / 2].0;
        let volume: f32 = self.0[first..].iter().map(|t| dot(sub(t.p[0], mid), cross(sub(t.p[1], mid), sub(t.p[2], mid)))).sum();
        if volume < 0.0 {
            for t in &mut self.0[first..] {
                t.p.swap(1, 2);
                t.uv.swap(1, 2);
            }
        }
        self.0.retain(|t| { let n = cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0])); dot(n, n) > 1.0 });
        self
    }
    /// A thin skin seen from both sides.
    fn skin(mut self, slot: usize, all: &[[P; 3]]) -> Self {
        for p in all {
            let uv = p.map(|c| [32.0 + c[0] / 20.0, 32.0 + (c[1] + c[2]) / 20.0]);
            self.0.push(Tri { p: *p, uv, slot, soft: false });
            self.0.push(Tri { p: [p[0], p[2], p[1]], uv: [uv[0], uv[2], uv[1]], slot, soft: false });
        }
        self
    }
    fn add(mut self, o: Shape) -> Self {
        self.0.extend(o.0);
        self
    }
    fn map(mut self, f: impl Fn(P) -> P) -> Self {
        for t in &mut self.0 {
            t.p = t.p.map(&f);
        }
        self
    }
    fn moved(self, d: P) -> Self {
        self.map(|p| [p[0] + d[0], p[1] + d[1], p[2] + d[2]])
    }
    /// About x: y goes to z.
    fn tipped(self, a: f32) -> Self {
        let (s, c) = a.sin_cos();
        self.map(|p| [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c])
    }
    /// About z: x goes to y.
    fn leant(self, a: f32) -> Self {
        let (s, c) = a.sin_cos();
        self.map(|p| [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]])
    }
    /// About y.
    fn turned(self, a: f32) -> Self {
        let (s, c) = a.sin_cos();
        self.map(|p| [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s])
    }
}
fn new() -> Shape {
    Shape::default()
}

fn leg() -> Shape {
    new().body(1, 6, 0.3, &[rz(-262.0, 58.0, 92.0, 26.0), rz(-226.0, 58.0, 88.0, 22.0), rz(-196.0, 50.0, 56.0, 2.0), r(-120.0, 58.0, 60.0), r(-104.0, 66.0, 68.0)])
        .body(0, 6, 0.0, &[r(-120.0, 48.0, 50.0), r(-40.0, 60.0, 64.0), r(12.0, 56.0, 60.0)])
}
fn arm() -> Shape {
    new().body(0, 6, 0.0, &[r(-180.0, 40.0, 42.0), r(-90.0, 46.0, 50.0), r(-10.0, 56.0, 58.0), r(24.0, 34.0, 36.0)])
        .body(1, 6, 0.2, &[r(-280.0, 30.0, 36.0), r(-236.0, 44.0, 48.0), r(-190.0, 38.0, 42.0), r(-168.0, 52.0, 54.0)])
}
fn shoulder() -> Shape {
    new().body(0, 7, 0.0, &[r(-50.0, 86.0, 92.0), r(-8.0, 82.0, 86.0), r(34.0, 56.0, 60.0), r(54.0, 8.0, 8.0)])
}
fn plate() -> Shape {
    // breastplate, belt, collar
    new().body(0, 8, 0.25, &[r(-150.0, 104.0, 80.0), r(-80.0, 104.0, 78.0), rz(40.0, 156.0, 112.0, 10.0), rz(120.0, 150.0, 100.0, 4.0), r(172.0, 70.0, 60.0)])
        .body(1, 8, 0.25, &[r(-122.0, 122.0, 94.0), r(-78.0, 118.0, 92.0)])
        .body(2, 4, 0.0, &[Ring(-116.0, 30.0, 12.0, 0.0, 94.0), Ring(-84.0, 30.0, 12.0, 0.0, 92.0)])
        .body(1, 8, 0.2, &[r(-236.0, 146.0, 118.0), r(-120.0, 112.0, 88.0)])
        .body(2, 7, 0.0, &[r(140.0, 86.0, 80.0), r(182.0, 72.0, 68.0)])
}
fn robe() -> Shape {
    new().body(0, 9, 0.0, &[r(-398.0, 176.0, 166.0), r(-300.0, 150.0, 140.0), r(-90.0, 98.0, 84.0), r(50.0, 134.0, 98.0), r(130.0, 126.0, 88.0), r(178.0, 62.0, 56.0)])
        .body(1, 9, 0.0, &[r(-410.0, 186.0, 176.0), r(-372.0, 182.0, 172.0)])
        .body(1, 8, 0.0, &[r(-110.0, 110.0, 96.0), r(-76.0, 108.0, 94.0)])
        .body(1, 4, 0.0, &[Ring(-390.0, 22.0, 10.0, 0.0, 168.0), Ring(-90.0, 24.0, 10.0, 0.0, 92.0), Ring(130.0, 22.0, 10.0, 0.0, 90.0)])
}
fn head() -> Shape {
    // skin; 1 the eyes; 2 the hair
    new().body(0, 8, 0.1, &[rz(-112.0, 40.0, 44.0, 14.0), rz(-78.0, 76.0, 82.0, 10.0), r(0.0, 98.0, 100.0), r(60.0, 88.0, 92.0), r(100.0, 40.0, 44.0)])
        .body(0, 4, 0.0, &[Ring(-34.0, 18.0, 26.0, 0.0, 100.0), Ring(12.0, 8.0, 8.0, 0.0, 98.0)])
        .ball(1, 5, 2, [-38.0, 8.0, 88.0], [15.0, 18.0, 16.0])
        .ball(1, 5, 2, [38.0, 8.0, 88.0], [15.0, 18.0, 16.0])
        .body(2, 8, 0.0, &[rz(-60.0, 80.0, 60.0, -40.0), rz(20.0, 104.0, 84.0, -26.0), rz(80.0, 92.0, 86.0, -14.0), rz(112.0, 30.0, 30.0, -10.0)])
}
fn beard() -> Shape {
    new().body(0, 6, 0.0, &[rz(-260.0, 6.0, 6.0, 110.0), rz(-190.0, 44.0, 26.0, 104.0), rz(-90.0, 72.0, 44.0, 74.0), rz(-40.0, 62.0, 30.0, 82.0)])
}
fn helm() -> Shape {
    // 1 trim, 2 crest
    new().body(0, 8, 0.1, &[r(-14.0, 116.0, 118.0), r(50.0, 114.0, 116.0), r(104.0, 78.0, 82.0), r(130.0, 14.0, 16.0)])
        .body(1, 8, 0.1, &[r(-22.0, 124.0, 126.0), r(4.0, 122.0, 124.0)])
        .body(1, 4, 0.0, &[Ring(-70.0, 12.0, 10.0, 0.0, 120.0), Ring(60.0, 16.0, 12.0, 0.0, 116.0)])
        .body(0, 4, 0.0, &[Ring(-90.0, 18.0, 62.0, -108.0, 0.0), Ring(0.0, 18.0, 78.0, -108.0, 0.0)])
        .body(0, 4, 0.0, &[Ring(-90.0, 18.0, 62.0, 108.0, 0.0), Ring(0.0, 18.0, 78.0, 108.0, 0.0)])
        .body(2, 6, 0.0, &[rz(60.0, 16.0, 90.0, -40.0), rz(150.0, 20.0, 116.0, -40.0), rz(206.0, 12.0, 80.0, -56.0)])
}
fn hat() -> Shape {
    new().body(0, 10, 0.0, &[r(-8.0, 206.0, 200.0), r(10.0, 196.0, 190.0), r(18.0, 104.0, 104.0), rz(120.0, 76.0, 74.0, -8.0), rz(230.0, 46.0, 44.0, -36.0), rz(310.0, 10.0, 10.0, -88.0)])
        .body(1, 10, 0.0, &[r(14.0, 112.0, 112.0), r(52.0, 102.0, 101.0)])
        .body(2, 4, 0.0, &[Ring(12.0, 22.0, 10.0, 0.0, 110.0), Ring(56.0, 22.0, 10.0, 0.0, 102.0)])
}
fn cape() -> Shape {
    // hangs from the shoulders
    new().body(0, 6, 0.5, &[rz(-470.0, 176.0, 18.0, -96.0), rz(-300.0, 162.0, 20.0, -56.0), rz(-120.0, 150.0, 20.0, -20.0), rz(8.0, 116.0, 26.0, 10.0)])
}
fn shield() -> Shape {
    new().body(0, 10, 0.0, &[r(0.0, 134.0, 134.0), r(20.0, 116.0, 116.0)]).body(1, 10, 0.0, &[r(-8.0, 150.0, 150.0), r(14.0, 146.0, 146.0), r(24.0, 122.0, 122.0)])
        .ball(1, 7, 4, [0.0, 22.0, 0.0], [40.0, 26.0, 40.0]).tipped(std::f32::consts::FRAC_PI_2)
}
/// Weapons stand on the hand and go up.
fn sword() -> Shape {
    new().body(0, 4, 0.0, &[r(40.0, 46.0, 14.0), r(330.0, 38.0, 12.0), r(440.0, 30.0, 10.0), r(520.0, 2.0, 2.0)])
        .body(1, 4, 0.0, &[r(16.0, 124.0, 32.0), r(48.0, 112.0, 30.0)])
        .body(2, 6, 0.0, &[r(-66.0, 17.0, 17.0), r(20.0, 17.0, 17.0)]).ball(1, 6, 3, [0.0, -80.0, 0.0], [30.0, 28.0, 30.0])
}
fn axe() -> Shape {
    let half = |s: f32| new().body(0, 4, 0.0, &[r(-104.0, 10.0, 4.0), r(-60.0, 12.0, 8.0), r(60.0, 12.0, 8.0), r(104.0, 10.0, 4.0)]).map(move |p| {
        // the edge is wide, the neck is narrow
        [s * (100.0 + p[0] * 1.2), p[1], p[2]]
    }).body(0, 4, 0.0, &[Ring(-44.0, 80.0, 18.0, s * 40.0, 0.0), Ring(44.0, 80.0, 18.0, s * 40.0, 0.0)]).moved([0.0, 390.0, 0.0]);
    new().body(2, 6, 0.0, &[r(-120.0, 20.0, 20.0), r(480.0, 16.0, 16.0)]).add(half(1.0)).add(half(-1.0)).body(1, 6, 0.0, &[r(320.0, 28.0, 28.0), r(460.0, 28.0, 28.0)])
}
fn maul() -> Shape {
    new().body(2, 6, 0.0, &[r(-120.0, 20.0, 20.0), r(400.0, 18.0, 18.0)])
        .add(new().body(0, 6, 0.0, &[r(-120.0, 74.0, 74.0), r(-100.0, 88.0, 88.0), r(100.0, 88.0, 88.0), r(120.0, 74.0, 74.0)]).body(1, 6, 0.0, &[r(-26.0, 96.0, 96.0), r(26.0, 96.0, 96.0)]).leant(std::f32::consts::FRAC_PI_2).moved([0.0, 430.0, 0.0]))
}
fn staff() -> Shape {
    let claw = |a: f32| new().tube(1, 4, &[([0.0, 430.0, 0.0], 18.0), ([54.0, 480.0, 0.0], 16.0), ([62.0, 550.0, 0.0], 12.0), ([30.0, 610.0, 0.0], 4.0)]).turned(a);
    new().tube(0, 6, &[([0.0, -300.0, 0.0], 18.0), ([8.0, 0.0, 0.0], 20.0), ([-6.0, 250.0, 0.0], 20.0), ([0.0, 460.0, 0.0], 26.0)]).add(claw(0.4)).add(claw(2.5)).add(claw(4.6))
}
fn wand() -> Shape {
    new().tube(0, 6, &[([0.0, -60.0, 0.0], 20.0), ([0.0, 120.0, 0.0], 16.0), ([0.0, 250.0, 0.0], 14.0)]).body(1, 6, 0.0, &[r(210.0, 26.0, 26.0), r(262.0, 34.0, 34.0)])
}
fn bow() -> Shape {
    let way: Vec<(P, f32)> = (0..7).map(|i| { let a = (i as f32 / 3.0 - 1.0) * 1.15; ([0.0, a.sin() * 330.0, a.cos() * 200.0 - 80.0], 20.0 - (a.abs() * 9.0)) }).collect();
    let (lo, hi) = (way[0].0, way[6].0);
    new().tube(0, 5, &way).tube(1, 3, &[(lo, 6.0), (hi, 6.0)])
}
fn gem() -> Shape {
    new().body(0, 6, 0.0, &[r(-78.0, 4.0, 4.0), r(-6.0, 62.0, 62.0), r(34.0, 54.0, 54.0), r(66.0, 22.0, 22.0)])
}
fn dot_() -> Shape {
    new().ball(0, 5, 3, [0.0; 3], [40.0; 3])
}

// ---- those who live below

fn skull() -> Shape {
    // 1 the holes
    new().body(0, 8, 0.1, &[rz(-20.0, 58.0, 66.0, 14.0), rz(10.0, 88.0, 98.0, 2.0), r(60.0, 96.0, 104.0), r(104.0, 70.0, 78.0), r(122.0, 16.0, 18.0)])
        .body(0, 6, 0.4, &[rz(-92.0, 46.0, 40.0, 46.0), rz(-40.0, 58.0, 52.0, 40.0), rz(-16.0, 56.0, 50.0, 40.0)])
        .ball(1, 6, 3, [-40.0, 26.0, 84.0], [26.0, 26.0, 22.0]).ball(1, 6, 3, [40.0, 26.0, 84.0], [26.0, 26.0, 22.0])
        .body(1, 4, 0.0, &[Ring(-14.0, 14.0, 10.0, 0.0, 94.0), Ring(6.0, 4.0, 8.0, 0.0, 96.0)])
        .body(1, 4, 0.0, &[Ring(-52.0, 42.0, 6.0, 0.0, 88.0), Ring(-44.0, 42.0, 6.0, 0.0, 88.0)])
}
fn ribs() -> Shape {
    let mut s = new().body(0, 5, 0.0, &[r(-170.0, 24.0, 24.0), r(150.0, 24.0, 24.0)])
        .body(0, 7, 0.2, &[r(-186.0, 74.0, 56.0), r(-150.0, 104.0, 70.0), r(-124.0, 60.0, 40.0)])
        .tube(0, 5, &[([-172.0, 140.0, 0.0], 24.0), ([0.0, 150.0, 20.0], 20.0), ([172.0, 140.0, 0.0], 24.0)]);
    for (y, w) in [(-60.0, 88.0), (-10.0, 112.0), (42.0, 126.0), (94.0, 120.0)] {
        s = s.body(0, 8, 0.1, &[r(y - 14.0, w * 0.93, w * 0.68), r(y, w, w * 0.74), r(y + 14.0, w * 0.93, w * 0.68)]);
    }
    s.body(1, 7, 0.0, &[r(-70.0, 60.0, 44.0), r(100.0, 100.0, 66.0)])
}
fn bone_leg() -> Shape {
    new().tube(0, 5, &[([0.0, 10.0, 0.0], 34.0), ([0.0, -22.0, 0.0], 24.0), ([0.0, -100.0, 6.0], 20.0), ([0.0, -130.0, 10.0], 32.0), ([0.0, -160.0, 6.0], 20.0), ([0.0, -232.0, 0.0], 24.0)])
        .body(0, 5, 0.3, &[rz(-262.0, 40.0, 84.0, 30.0), rz(-226.0, 30.0, 50.0, 14.0)])
}
fn bone_arm() -> Shape {
    new().tube(0, 5, &[([0.0, 20.0, 0.0], 34.0), ([0.0, -20.0, 0.0], 20.0), ([0.0, -110.0, 0.0], 18.0), ([0.0, -136.0, 0.0], 28.0), ([0.0, -160.0, 0.0], 18.0), ([0.0, -236.0, 0.0], 22.0)])
        .ball(0, 5, 3, [0.0, -258.0, 4.0], [32.0, 34.0, 28.0])
}
fn slime() -> Shape {
    new().body(0, 10, 0.0, &[r(-160.0, 236.0, 236.0), r(-140.0, 268.0, 268.0), r(-60.0, 252.0, 252.0), r(60.0, 196.0, 196.0), r(130.0, 120.0, 120.0), r(164.0, 20.0, 20.0)])
        .ball(1, 6, 4, [-74.0, 34.0, 176.0], [40.0, 48.0, 38.0]).ball(1, 6, 4, [74.0, 34.0, 176.0], [40.0, 48.0, 38.0])
        .ball(2, 5, 3, [-72.0, 32.0, 212.0], [20.0, 26.0, 14.0]).ball(2, 5, 3, [72.0, 32.0, 212.0], [20.0, 26.0, 14.0])
        .body(2, 5, 0.0, &[Ring(-52.0, 70.0, 12.0, 0.0, 244.0), Ring(-30.0, 82.0, 12.0, 0.0, 238.0)])
}
fn mother() -> Shape {
    let mut s = slime().map(|p| [p[0] * 2.0, p[1] * 2.1, p[2] * 2.0]);
    for (i, a) in [0.5f32, 1.6, 2.8, 3.9, 5.1].into_iter().enumerate() {
        let k = 60.0 + (i % 3) as f32 * 22.0;
        s = s.ball(0, 6, 4, [a.sin() * 440.0, 40.0 + 60.0 * (i % 2) as f32, a.cos() * 440.0], [k * 1.3, k * 1.3, k * 1.3]);
    }
    for (x, y) in [(-210.0, 200.0), (0.0, 236.0), (210.0, 200.0)] {
        s = s.ball(1, 6, 4, [x, y, 290.0], [46.0, 46.0, 40.0]).ball(2, 5, 3, [x, y, 326.0], [22.0, 24.0, 16.0]);
    }
    s
}
fn bat() -> Shape {
    let ear = |s: f32| new().body(0, 4, 0.0, &[Ring(50.0, 30.0, 18.0, s * 40.0, 10.0), Ring(130.0, 3.0, 3.0, s * 66.0, 0.0)]);
    new().ball(0, 7, 5, [0.0, 0.0, 0.0], [78.0, 84.0, 76.0]).add(ear(1.0)).add(ear(-1.0))
        .ball(1, 5, 3, [-32.0, 20.0, 62.0], [19.0, 19.0, 16.0]).ball(1, 5, 3, [32.0, 20.0, 62.0], [19.0, 19.0, 16.0])
        .body(2, 3, 0.0, &[Ring(-64.0, 2.0, 2.0, -18.0, 72.0), Ring(-24.0, 11.0, 9.0, -18.0, 66.0)]).body(2, 3, 0.0, &[Ring(-64.0, 2.0, 2.0, 18.0, 72.0), Ring(-24.0, 11.0, 9.0, 18.0, 66.0)])
}
fn wing() -> Shape {
    // to the right from its joint
    let (a, b, c, d) = ([0.0, 20.0, 40.0], [150.0, 90.0, 20.0], [360.0, 40.0, -10.0], [250.0, -20.0, -130.0]);
    let (e, f) = ([140.0, 0.0, -90.0], [0.0, -30.0, -90.0]);
    new().skin(0, &[[a, b, e], [b, c, d], [b, d, e], [a, e, f]]).tube(1, 3, &[(a, 16.0), (b, 14.0), (c, 5.0)]).tube(1, 3, &[(b, 11.0), (d, 4.0)])
}
fn wraith() -> Shape {
    // a hood over nothing, a cloth in rags
    let mut s = new().body(0, 10, 0.0, &[rz(-260.0, 128.0, 112.0, -50.0), rz(-150.0, 134.0, 116.0, -24.0), r(40.0, 124.0, 104.0), r(180.0, 172.0, 112.0), r(250.0, 104.0, 92.0), rz(330.0, 124.0, 124.0, 6.0), rz(420.0, 112.0, 116.0, 0.0), rz(490.0, 50.0, 60.0, -20.0), rz(520.0, 6.0, 8.0, -60.0)])
        .ball(1, 7, 4, [0.0, 350.0, 84.0], [82.0, 78.0, 56.0]);
    for i in 0..6 {
        let a = i as f32 * 1.047;
        s = s.body(0, 3, 0.0, &[Ring(-400.0 - (i % 3) as f32 * 40.0, 3.0, 3.0, a.sin() * 96.0, a.cos() * 84.0 - 100.0), Ring(-240.0, 58.0, 40.0, a.sin() * 90.0, a.cos() * 78.0 - 50.0)]);
    }
    s
}
fn hood() -> Shape {
    new().body(0, 8, 0.0, &[r(-90.0, 128.0, 112.0), rz(-10.0, 112.0, 100.0, -20.0), rz(70.0, 118.0, 106.0, -16.0), rz(124.0, 80.0, 84.0, -20.0), rz(160.0, 8.0, 10.0, -60.0)])
}
fn brute() -> Shape {
    // belly 1, belt 2
    new().body(0, 9, 0.2, &[r(-250.0, 180.0, 150.0), rz(-120.0, 262.0, 214.0, 24.0), rz(20.0, 278.0, 206.0, 16.0), r(160.0, 300.0, 176.0), r(240.0, 210.0, 130.0), r(270.0, 90.0, 80.0)])
        .ball(1, 8, 4, [0.0, -60.0, 120.0], [190.0, 170.0, 124.0])
        .body(2, 9, 0.2, &[r(-270.0, 214.0, 178.0), r(-180.0, 248.0, 206.0)])
        .body(3, 5, 0.0, &[Ring(-262.0, 52.0, 16.0, 0.0, 200.0), Ring(-190.0, 52.0, 16.0, 0.0, 214.0)])
}
fn brute_head() -> Shape {
    let horn = |s: f32| new().tube(1, 5, &[([s * 80.0, 40.0, 0.0], 34.0), ([s * 150.0, 80.0, 0.0], 26.0), ([s * 176.0, 150.0, 20.0], 15.0), ([s * 160.0, 210.0, 40.0], 3.0)]);
    let tusk = |s: f32| new().body(1, 4, 0.0, &[Ring(-66.0, 15.0, 13.0, s * 46.0, 96.0), Ring(10.0, 3.0, 3.0, s * 54.0, 118.0)]);
    new().body(0, 8, 0.2, &[rz(-100.0, 78.0, 70.0, 26.0), rz(-50.0, 104.0, 100.0, 14.0), r(20.0, 104.0, 100.0), r(76.0, 80.0, 80.0), r(100.0, 20.0, 20.0)])
        .body(0, 6, 0.2, &[Ring(28.0, 92.0, 24.0, 0.0, 88.0), Ring(52.0, 80.0, 20.0, 0.0, 80.0)])
        .add(horn(1.0)).add(horn(-1.0)).add(tusk(1.0)).add(tusk(-1.0))
        .ball(2, 5, 3, [-42.0, 14.0, 96.0], [18.0, 16.0, 14.0]).ball(2, 5, 3, [42.0, 14.0, 96.0], [18.0, 16.0, 14.0])
}
fn brute_arm() -> Shape {
    new().body(0, 7, 0.0, &[r(-420.0, 60.0, 64.0), r(-380.0, 92.0, 92.0), r(-250.0, 84.0, 86.0), r(-190.0, 70.0, 72.0), r(-90.0, 100.0, 100.0), r(20.0, 110.0, 104.0), r(70.0, 50.0, 50.0)])
        .body(1, 7, 0.0, &[r(-340.0, 100.0, 100.0), r(-270.0, 96.0, 96.0)])
}
fn bomb() -> Shape {
    new().ball(0, 10, 7, [0.0; 3], [240.0; 3]).body(1, 7, 0.0, &[r(222.0, 66.0, 66.0), r(272.0, 60.0, 60.0)]).tube(2, 4, &[([0.0, 260.0, 0.0], 16.0), ([20.0, 310.0, 0.0], 14.0), ([0.0, 350.0, 20.0], 12.0)])
        .ball(3, 5, 3, [-76.0, 40.0, 216.0], [34.0, 26.0, 20.0]).ball(3, 5, 3, [76.0, 40.0, 216.0], [34.0, 26.0, 20.0])
        .body(3, 5, 0.0, &[Ring(-74.0, 60.0, 14.0, 0.0, 226.0), Ring(-50.0, 92.0, 14.0, 0.0, 232.0)])
}
fn chest() -> Shape {
    let mut s = new().block(0, [0.0, 112.0, 0.0], [226.0, 106.0, 152.0]);
    for x in [-190.0, 0.0, 190.0] {
        s = s.block(1, [x, 114.0, 0.0], [26.0, 114.0, 164.0]);
    }
    s.block(1, [0.0, 14.0, 0.0], [236.0, 14.0, 162.0]).block(2, [0.0, 196.0, 166.0], [36.0, 40.0, 14.0])
}
fn lid() -> Shape {
    // turns about its back edge at the origin
    let half = |w: f32, k: f32| -> Vec<Ring> { [-w, w].iter().map(|&y| r(y, 152.0 * k, 152.0 * k)).collect() };
    let bow = |slot: usize, w: f32, k: f32| new().body(slot, 10, 0.0, &half(w, k)).leant(std::f32::consts::FRAC_PI_2).map(|p| [p[0], p[1].max(0.0) * 0.72, p[2]]).moved([0.0, 0.0, 152.0]);
    bow(0, 230.0, 1.0).add(bow(1, 26.0, 1.09).moved([-190.0, 0.0, 0.0])).add(bow(1, 26.0, 1.09)).add(bow(1, 26.0, 1.09).moved([190.0, 0.0, 0.0]))
}
fn teeth() -> Shape {
    let mut s = new();
    for i in 0..6 {
        s = s.body(0, 3, 0.0, &[Ring(0.0, 26.0, 18.0, i as f32 * 72.0 - 180.0, 150.0), Ring(76.0, 2.0, 2.0, i as f32 * 72.0 - 180.0, 160.0)]);
    }
    s.body(1, 6, 0.3, &[Ring(6.0, 90.0, 130.0, 0.0, 90.0), Ring(30.0, 70.0, 150.0, 0.0, 130.0)])
}
fn crown() -> Shape {
    let mut s = new().body(0, 8, 0.0, &[r(-24.0, 106.0, 110.0), r(24.0, 112.0, 116.0)]);
    for i in 0..8 {
        let a = (i as f32 + 0.5) * 0.785;
        s = s.body(0, 4, 0.0, &[Ring(20.0, 30.0, 16.0, a.sin() * 96.0, a.cos() * 98.0), Ring(96.0, 3.0, 3.0, a.sin() * 108.0, a.cos() * 110.0)]);
    }
    s.ball(1, 5, 3, [0.0, 2.0, 112.0], [22.0, 22.0, 14.0])
}
fn eye() -> Shape {
    // 1 iris, 2 the hole in it, 3 veins below
    let ring = |a: f32| rz(a.sin() * 500.0, a.cos() * 500.0, a.cos() * 500.0, 0.0);
    let from = |a: f32, b: f32, n: usize| -> Vec<Ring> { (0..=n).map(|i| ring(a + (b - a) * i as f32 / n as f32)).collect() };
    let lift = 1.012f32;
    let cap = |slot: usize, a: f32, k: f32| new().body(slot, 12, 0.0, &from(a, 1.5708, 3)).map(move |p| p.map(|c| c * k));
    new().body(0, 12, 0.0, &from(-1.5708, 1.2, 7)).add(cap(1, 0.92, lift)).add(cap(2, 1.24, lift * lift)).tipped(std::f32::consts::FRAC_PI_2).map(|p| [p[0], p[1], p[2]])
}
fn lidded() -> Shape {
    // the skin around the eye, and what hangs from it
    let ring = |a: f32| r(a.sin() * 540.0, a.cos() * 540.0, a.cos() * 540.0);
    let mut s = new().body(0, 12, 0.0, &[ring(-1.5708), ring(-1.1), ring(-0.6), ring(-0.15), ring(0.32), r(150.0, 470.0, 470.0)]).tipped(std::f32::consts::FRAC_PI_2).map(|p| [p[0], p[1] + 10.0, p[2]]);
    for i in 0..7 {
        let a = i as f32 * 0.9 + 0.3;
        let (x, z) = (a.sin() * 300.0, a.cos() * 260.0 - 120.0);
        s = s.tube(1, 4, &[([x, -360.0, z], 48.0), ([x * 1.2, -480.0, z * 1.15], 36.0), ([x * 1.1 + 40.0, -590.0, z], 22.0), ([x * 1.25, -680.0, z * 1.2], 4.0)]);
    }
    s
}

// ---- things

fn urn() -> Shape {
    new().body(0, 9, 0.0, &[r(0.0, 70.0, 70.0), r(24.0, 66.0, 66.0), r(120.0, 132.0, 132.0), r(210.0, 138.0, 138.0), r(290.0, 78.0, 78.0), r(330.0, 62.0, 62.0), r(360.0, 92.0, 92.0), r(372.0, 84.0, 84.0)])
        .body(1, 9, 0.0, &[r(150.0, 141.0, 141.0), r(186.0, 143.0, 143.0)]).body(2, 9, 0.0, &[r(371.0, 74.0, 74.0), r(376.0, 60.0, 60.0)])
}
fn brazier() -> Shape {
    let mut s = new().body(0, 9, 0.0, &[r(210.0, 40.0, 40.0), r(240.0, 110.0, 110.0), r(330.0, 180.0, 180.0), r(362.0, 188.0, 188.0)]).body(1, 9, 0.0, &[r(334.0, 192.0, 192.0), r(362.0, 196.0, 196.0)]).body(2, 9, 0.0, &[r(360.0, 168.0, 168.0), r(376.0, 110.0, 110.0)]);
    for i in 0..3 {
        let a = i as f32 * 2.094 + 0.5;
        s = s.tube(0, 4, &[([a.sin() * 180.0, 0.0, a.cos() * 180.0], 18.0), ([a.sin() * 70.0, 140.0, a.cos() * 70.0], 20.0), ([a.sin() * 120.0, 300.0, a.cos() * 120.0], 16.0)]);
    }
    s
}
fn spikes() -> Shape {
    let mut s = new();
    for (x, z) in [(-230.0, -230.0), (230.0, -230.0), (0.0, 0.0), (-230.0, 230.0), (230.0, 230.0), (0.0, -300.0), (0.0, 300.0), (-300.0, 0.0), (300.0, 0.0)] {
        s = s.body(0, 4, 0.0, &[Ring(0.0, 38.0, 38.0, x, z), Ring(250.0, 1.0, 1.0, x, z)]);
    }
    s
}
fn holes() -> Shape {
    let mut s = new();
    for (x, z) in [(-230.0, -230.0), (230.0, -230.0), (0.0, 0.0), (-230.0, 230.0), (230.0, 230.0), (0.0, -300.0), (0.0, 300.0), (-300.0, 0.0), (300.0, 0.0)] {
        s = s.body(0, 6, 0.0, &[Ring(0.0, 58.0, 58.0, x, z), Ring(6.0, 48.0, 48.0, x, z)]).body(1, 6, 0.0, &[Ring(6.0, 42.0, 42.0, x, z), Ring(8.0, 36.0, 36.0, x, z)]);
    }
    s
}
fn gate() -> Shape {
    // two pillars and an arch of stones; 1 the signs on them
    let mut s = new();
    for x in [-390.0, 390.0] {
        s = s.block(0, [x, 40.0, 0.0], [96.0, 40.0, 120.0]).block(0, [x, 200.0, 0.0], [70.0, 118.0, 88.0]).block(0, [x, 420.0, 0.0], [74.0, 98.0, 92.0]).block(0, [x, 590.0, 0.0], [70.0, 68.0, 88.0]).block(1, [x, 420.0, 92.0], [18.0, 46.0, 6.0]);
    }
    for i in 0..7 {
        let a = (i as f32 - 3.0) * 0.44;
        s = s.add(new().block(0, [0.0, 0.0, 0.0], [92.0, if i == 3 { 96.0 } else { 74.0 }, 94.0]).leant(-a).moved([a.sin() * 390.0, 650.0 + a.cos() * 250.0, 0.0]));
    }
    s.add(new().body(1, 4, 0.0, &[r(-40.0, 4.0, 8.0), r(0.0, 34.0, 8.0), r(40.0, 4.0, 8.0)]).moved([0.0, 900.0, 96.0]))
}
fn potion() -> Shape {
    new().body(0, 8, 0.0, &[r(0.0, 58.0, 58.0), r(30.0, 86.0, 86.0), r(90.0, 78.0, 78.0), r(130.0, 34.0, 34.0)]).body(1, 7, 0.0, &[r(126.0, 32.0, 32.0), r(176.0, 32.0, 32.0), r(190.0, 44.0, 44.0)]).body(2, 6, 0.0, &[r(188.0, 26.0, 26.0), r(224.0, 30.0, 30.0)])
}
fn gold() -> Shape {
    let mut s = new();
    for (i, (x, y, z)) in [(-50.0, 0.0, 10.0), (46.0, 0.0, 34.0), (6.0, 0.0, -56.0), (0.0, 22.0, 2.0), (30.0, 40.0, -10.0)].into_iter().enumerate() {
        s = s.add(new().body(i % 2, 7, 0.0, &[r(0.0, 56.0, 56.0), r(20.0, 56.0, 56.0)]).leant((i as f32 - 2.0) * 0.10).moved([x, y + 4.0, z]));
    }
    s
}
fn ring() -> Shape {
    let way: Vec<(P, f32)> = (0..=10).map(|i| { let a = i as f32 * 0.6283; ([a.sin() * 76.0, a.cos() * 76.0 + 80.0, 0.0], 20.0) }).collect();
    new().tube(0, 5, &way).add(gem().map(|p| p.map(|c| c * 0.62)).moved([0.0, 176.0, 0.0]).slot(1))
}
impl Shape {
    fn slot(mut self, n: usize) -> Self {
        self.0.iter_mut().for_each(|t| t.slot = n);
        self
    }
}
fn boots() -> Shape {
    let one = || Shape(leg().0.into_iter().filter(|t| t.slot == 1).collect()).slot(0).body(1, 6, 0.3, &[r(-124.0, 70.0, 72.0), r(-98.0, 70.0, 72.0)]);
    one().moved([-72.0, 262.0, 0.0]).add(one().moved([72.0, 262.0, 20.0]))
}
/// Round the edges of what stands alone: a pillar of the halls, a cell wide.
fn pillar() -> Shape {
    let k = 0.8; // these are in cells, not in the size of figures
    new().block(0, [0.0, 60.0 * k, 0.0], [440.0 * k, 60.0 * k, 440.0 * k])
        .body(0, 10, 0.0, &[r(120.0 * k, 400.0 * k, 400.0 * k), r(170.0 * k, 390.0 * k, 390.0 * k), r(210.0 * k, 320.0 * k, 320.0 * k), r(520.0 * k, 296.0 * k, 296.0 * k), r(780.0 * k, 312.0 * k, 312.0 * k), r(830.0 * k, 400.0 * k, 400.0 * k), r(860.0 * k, 410.0 * k, 410.0 * k)])
        .block(1, [0.0, 890.0 * k, 0.0], [450.0 * k, 40.0 * k, 450.0 * k])
}
/// By the fire at home.
fn column() -> Shape {
    new().block(0, [0.0, 60.0, 0.0], [250.0, 60.0, 250.0]).body(0, 10, 0.0, &[r(120.0, 215.0, 215.0), r(170.0, 200.0, 200.0), r(900.0, 176.0, 176.0), r(1480.0, 168.0, 168.0)])
        .body(0, 10, 0.0, &[Ring(1480.0, 170.0, 170.0, 0.0, 0.0), Ring(1560.0, 130.0, 150.0, -30.0, 0.0), Ring(1700.0, 40.0, 60.0, -90.0, 0.0)])
}
fn log() -> Shape {
    new().tube(0, 7, &[([-230.0, 0.0, 0.0], 52.0), ([0.0, 10.0, 6.0], 48.0), ([230.0, 0.0, 0.0], 54.0)])
}
fn rock() -> Shape {
    new().body(0, 7, 0.0, &[r(0.0, 92.0, 80.0), Ring(40.0, 98.0, 86.0, 8.0, 0.0), Ring(90.0, 58.0, 60.0, -10.0, 6.0), Ring(112.0, 14.0, 20.0, -14.0, 4.0)])
}
fn bones() -> Shape {
    let bone = |a: f32, x: f32, z: f32| new().tube(0, 4, &[([-110.0, 18.0, 0.0], 26.0), ([-84.0, 18.0, 0.0], 14.0), ([84.0, 18.0, 0.0], 14.0), ([110.0, 18.0, 0.0], 26.0)]).turned(a).moved([x, 0.0, z]);
    bone(0.6, 60.0, 0.0).add(bone(2.2, -20.0, 70.0)).add(Shape(skull().map(|p| p.map(|c| c * 0.95)).tipped(-0.3).moved([-70.0, 76.0, -30.0]).0))
}
fn mushrooms() -> Shape {
    let one = |x: f32, z: f32, k: f32| new().body(1, 5, 0.0, &[r(0.0, 20.0, 20.0), r(100.0, 14.0, 14.0)]).body(0, 7, 0.0, &[r(84.0, 70.0, 70.0), r(108.0, 62.0, 62.0), r(142.0, 10.0, 10.0)]).map(|p| p.map(|c| c * k)).moved([x, 0.0, z]);
    one(0.0, 0.0, 1.25).add(one(110.0, 40.0, 0.8)).add(one(-80.0, 70.0, 0.65))
}
fn crystals() -> Shape {
    let one = |x: f32, z: f32, k: f32, lean: f32| new().body(0, 5, 0.0, &[r(0.0, 40.0, 40.0), r(190.0, 46.0, 46.0), r(260.0, 3.0, 3.0)]).map(|p| p.map(|c| c * k)).leant(lean).moved([x, 0.0, z]);
    one(0.0, 0.0, 1.2, 0.05).add(one(70.0, 30.0, 0.8, -0.45)).add(one(-70.0, 20.0, 0.7, 0.5)).add(one(10.0, 70.0, 0.55, -0.15))
}
pub struct Model {
    pub name: &'static str,
    pub verts: Vec<([i16; 3], [i8; 3], [u8; 2])>,
    pub tris: Vec<[u16; 3]>,
    pub slots: [usize; 3],
    pub rad: i32,
}

pub fn all() -> Vec<Model> {
    let list: Vec<(&'static str, Shape)> = vec![
        ("LEG", leg()), ("ARM", arm()), ("SHOULDER", shoulder()), ("PLATE", plate()), ("ROBE", robe()), ("HEAD", head()), ("BEARD", beard()), ("HELM", helm()), ("HAT", hat()), ("CAPE", cape()),
        ("SHIELD", shield()), ("SWORD", sword()), ("AXE", axe()), ("MAUL", maul()), ("STAFF", staff()), ("WAND", wand()), ("BOW", bow()), ("GEM", gem()), ("DOT", dot_()),
        ("SKULL", skull()), ("RIBS", ribs()), ("BONE_LEG", bone_leg()), ("BONE_ARM", bone_arm()), ("SLIME", slime()), ("MOTHER", mother()), ("BAT", bat()), ("WING", wing()), ("WRAITH", wraith()), ("HOOD", hood()),
        ("BRUTE", brute()), ("BRUTE_HEAD", brute_head()), ("BRUTE_ARM", brute_arm()), ("BOMB", bomb()), ("CHEST", chest()), ("LID", lid()), ("TEETH", teeth()), ("CROWN", crown()), ("EYE", eye()), ("LIDDED", lidded()),
        ("URN", urn()), ("BRAZIER", brazier()), ("SPIKES", spikes()), ("HOLES", holes()), ("GATE", gate()), ("POTION", potion()), ("GOLD", gold()), ("RING", ring()), ("BOOTS", boots()),
        ("PILLAR", pillar()), ("COLUMN", column()), ("LOG", log()), ("ROCK", rock()), ("BONES", bones()), ("MUSHROOMS", mushrooms()), ("CRYSTALS", crystals()),
    ];
    list.into_iter().map(|(name, s)| finish(name, s)).collect()
}

/// Round where the sides meet flatly, sharp where they do not; equal corners are one.
fn finish(name: &'static str, s: Shape) -> Model {
    let sharp = 0.55; // cosine
    let face: Vec<P> = s.0.iter().map(|t| cross(sub(t.p[1], t.p[0]), sub(t.p[2], t.p[0]))).collect();
    let same = |a: P, b: P| (0..3).all(|i| (a[i] - b[i]).abs() < 0.5);
    let mut m = Model { name, verts: vec![], tris: vec![], slots: [0; 3], rad: 0 };
    let mut far = 0.0f32;
    for slot in 0..4 {
        for (i, t) in s.0.iter().enumerate().filter(|(_, t)| t.slot == slot) {
            let own = normal(face[i]);
            // the texture may begin anywhere, but must fit into a byte
            let low = [0, 1].map(|k| if t.uv.iter().all(|c| (0.0..=255.0).contains(&c[k])) { 0.0 } else { (t.uv.iter().map(|c| c[k]).fold(f32::MAX, f32::min) / 64.0).floor() * 64.0 });
            let c = [0, 1, 2].map(|k| {
                let p = t.p[k];
                let mut n = [0.0; 3];
                for (j, o) in s.0.iter().enumerate() {
                    if o.slot == slot && o.p.iter().any(|&q| same(p, q)) && (dot(own, normal(face[j])) > sharp || t.soft && o.soft && dot(own, normal(face[j])) > -0.7) {
                        (0..3).for_each(|a| n[a] += face[j][a]);
                    }
                }
                let n = normal(n);
                far = far.max(dot(p, p).sqrt());
                let v = (p.map(|c| (c * BIG * 4096.0).round() as i16), n.map(|c| (c * 127.0).round() as i8), [0, 1].map(|a| (t.uv[k][a] - low[a]).round().clamp(0.0, 255.0) as u8));
                m.verts.iter().position(|o| *o == v).unwrap_or_else(|| { m.verts.push(v); m.verts.len() - 1 })
            });
            assert!(m.verts.len() <= 600, "{name}: too many corners for `sc_3d::lit::MOST`");
            m.tris.push(c.map(|c| c as u16));
        }
        if slot < 3 {
            m.slots[slot] = m.tris.len();
        }
    }
    m.rad = (far * BIG * 65536.0) as i32;
    m
}
