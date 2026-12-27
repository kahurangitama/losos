//! The dungeon in 3D, by the light of the ember: every cell is as bright as it is near.
use crate::game::{heading, middle, mob, Act, Drop, Game, Mob, Thing, What, ONE, WARRIOR};
use crate::item::Item;
use crate::map::{at, N};
use sc_3d::{Axis, Camera, Engine, Mat, Mesh, Palette};

const fn q(thousandth: i32) -> i32 {
    (thousandth as i64 * 65536 / 1000) as i32
}

/// Figures are a little larger than life, or they would be lost on this screen.
const fn big(thousandth: i32) -> i32 {
    q(thousandth * 5 / 4)
}

/// All models are put together from these.
#[derive(Clone, Copy, Default)]
pub struct Models {
    floor: Mesh,
    wall: Mesh,
    shadow: Mesh,
    boxes: [Mesh; B],
    ball: Mesh,
    big_ball: Mesh,
    cone: Mesh,
    pole: Mesh,
    ring: Mesh,
}
const B: usize = 15;
const LEG: usize = 0;
const BODY: usize = 1;
const HEAD: usize = 2;
const ARM: usize = 3;
const BLADE: usize = 4;
const AXE: usize = 5;
const MAUL: usize = 6;
const STICK: usize = 7;
const GEM: usize = 8;
const DOT: usize = 9;
const WING: usize = 10;
const CHEST: usize = 11;
const LID: usize = 12;
const BEAM: usize = 13;
const HULK: usize = 14;
/// Half sizes in thousandths of a cell.
const BOXES: [[i32; 3]; B] = [
    [65, 130, 70], [150, 170, 100], [110, 105, 105], [50, 140, 55], [28, 270, 12], [120, 85, 20], [120, 80, 80], [20, 330, 20], [62, 62, 62],
    [38, 38, 38], [170, 12, 90], [230, 120, 160], [240, 50, 170], [16, 420, 16], [260, 250, 190],
];

/// Colours of items by rarity.
pub const RARITY: [[u8; 3]; 4] = [[196, 196, 200], [96, 150, 255], [255, 220, 70], [255, 132, 32]];

struct Place {
    floor: [[u8; 3]; 2],
    wall: [u8; 3],
    top: [u8; 3],
}
const PLACES: [Place; 4] = [
    Place { floor: [[122, 108, 96], [108, 96, 88]], wall: [128, 110, 100], top: [66, 58, 60] },
    Place { floor: [[104, 98, 70], [90, 88, 62]], wall: [112, 98, 66], top: [54, 50, 38] },
    Place { floor: [[96, 108, 128], [84, 96, 118]], wall: [104, 122, 150], top: [48, 58, 78] },
    Place { floor: [[122, 78, 70], [104, 64, 62]], wall: [136, 72, 58], top: [64, 34, 34] },
];

impl Models {
    pub fn build(&mut self, e: &mut Engine) {
        let t = &e.trig;
        let p = &mut e.pool;
        let h = q(500);
        self.floor = p.grid(1, 1, q(1000), -h, -h, 0, [0, 0], 0);
        self.wall = p.boxm(h, q(450), h, [0, 0, 1, 1, 0, 0]);
        self.shadow = p.grid(1, 1, q(560), -q(280), -q(280), 0, [0, 0], 0);
        for (m, b) in self.boxes.iter_mut().zip(BOXES) {
            *m = p.boxm(big(b[0]), big(b[1]), big(b[2]), [0, 0, 1, 0, 0, 0]);
        }
        self.ball = p.sphere(t, 8, 5, big(260));
        self.big_ball = p.sphere(t, 10, 7, big(520));
        self.cone = p.cone(t, big(190), big(330), 7, [0, 1]);
        self.pole = p.cylinder(t, Axis::Y, big(170), big(360), 7, [0, 1]);
        self.ring = p.torus(t, 10, 4, big(430), big(60));
    }
}

const fn flat(c: [u8; 3]) -> Palette {
    [c, [(c[0] as u16 * 3 / 4) as u8, (c[1] as u16 * 3 / 4) as u8, (c[2] as u16 * 3 / 4) as u8], c, c]
}
fn dim(c: [u8; 3], l: i32) -> [u8; 3] {
    c.map(|v| (v as i32 * l / 256).min(255) as u8)
}

/// Something being put together: where it stands and how bright it is.
struct Figure<'a> {
    e: &'a mut Engine,
    m: &'a Models,
    base: Mat,
    light: i32,
}
impl Figure<'_> {
    fn put(&mut self, mesh: &Mesh, place: [i32; 3], turn: Option<Mat>, c: [u8; 3]) {
        let local = turn.unwrap_or(Mat::IDENT).at(place.map(big));
        let m = self.base.mul(&local);
        self.e.draw(mesh, &m, &flat(dim(c, self.light)));
    }
    fn part(&mut self, b: usize, place: [i32; 3], c: [u8; 3]) {
        let mesh = self.m.boxes[b];
        self.put(&mesh, place, None, c);
    }
    /// Hangs from `joint` and swings forward by `a`.
    fn limb(&mut self, b: usize, joint: [i32; 3], a: i32, c: [u8; 3]) {
        let mesh = self.m.boxes[b];
        let half = big(BOXES[b][1]);
        let m = self.base.mul(&Mat::rot_x(&self.e.trig, a).at(joint.map(big))).mul(&Mat::IDENT.at([0, -half, 0]));
        self.e.draw(&mesh, &m, &flat(dim(c, self.light)));
    }
    /// A thing in the hand of an arm that hangs from `joint`.
    fn held(&mut self, b: usize, joint: [i32; 3], a: i32, along: i32, c: [u8; 3]) {
        let mesh = self.m.boxes[b];
        let m = self.base.mul(&Mat::rot_x(&self.e.trig, a).at(joint.map(big))).mul(&Mat::IDENT.at([0, big(-250), big(along)]));
        let m = m.mul(&Mat::rot_x(&self.e.trig, 1024));
        self.e.draw(&mesh, &m, &flat(dim(c, self.light)));
    }
}

fn blend(a: [u8; 3], b: [u8; 3], n: i32) -> [u8; 3] {
    core::array::from_fn(|i| (a[i] as i32 + (b[i] as i32 - a[i] as i32) * n / 256) as u8)
}

/// The hero as he is dressed. `walk` ms on the way, `swing` 0..256 of a blow.
pub fn hero(e: &mut Engine, m: &Models, class: u8, worn: &[Option<Item>], place: [i32; 3], dir: i32, walk: i32, swing: i32, light: i32) {
    let base = Mat::rot_y(&e.trig, dir).at(place);
    let leg = if walk > 0 { e.trig.sin(walk * 7) / 28 } else { 0 };
    let bob = if walk > 0 { (e.trig.sin(walk * 14) / 900).abs() } else { 0 };
    let color = |s: usize, plain: [u8; 3]| worn[s].map_or(plain, |i| if i.rarity == 0 { blend(plain, RARITY[0], 150) } else { blend(plain, RARITY[i.rarity as usize], 170) });
    let warrior = class == WARRIOR;
    let cloth = color(2, if warrior { [150, 60, 48] } else { [70, 70, 170] });
    let boots = color(3, [92, 66, 46]);
    let skin = [232, 184, 148];
    let mut f = Figure { e, m, base, light };
    f.limb(LEG, [-80, 260, 0], leg, boots);
    f.limb(LEG, [80, 260, 0], -leg, boots);
    f.part(BODY, [0, 420 + bob, 0], cloth);
    f.part(HEAD, [0, 690 + bob, 0], skin);
    let blow = if swing > 0 { -1500 + swing * 1700 / 256 } else { -500 };
    f.limb(ARM, [-200, 570 + bob, 0], leg / 2, cloth);
    if warrior {
        let helm = color(1, [150, 150, 160]);
        f.part(LID, [0, 790 + bob, 0], helm);
        f.part(DOT, [0, 850 + bob, 0], helm);
    } else {
        let cone = m.cone;
        f.put(&cone, [0, 760 + bob, 0], None, color(1, [84, 76, 200]));
    }
    let joint = [200, 570 + bob, 0];
    let arm = if warrior { blow } else if swing > 0 { -1100 } else { -500 };
    f.limb(ARM, joint, arm, cloth);
    let weapon = color(0, [200, 204, 214]);
    let wood = [122, 84, 50];
    match worn[0].map_or(if warrior { 0 } else { 3 }, |i| i.base) {
        0 => f.held(BLADE, joint, arm, 250, weapon),
        1 => {
            f.held(STICK, joint, arm, 180, wood);
            f.held(AXE, joint, arm, 430, weapon);
        }
        2 => {
            f.held(STICK, joint, arm, 180, wood);
            f.held(MAUL, joint, arm, 450, weapon);
        }
        b => {
            if b != 5 {
                f.held(STICK, joint, arm, if b == 3 { 120 } else { -40 }, wood);
            }
            f.light = 300;
            f.held(GEM, joint, arm, if b == 3 { 440 } else { 300 }, blend(weapon, [255, 170, 70], if swing > 0 { 200 } else { 60 }));
        }
    }
}

fn monster(e: &mut Engine, m: &Models, o: &Mob, light: i32) {
    let base = Mat::rot_y(&e.trig, o.dir).at([o.x, 0, o.z]);
    let raised = if o.act == Act::Raise { 1 } else { 0 };
    let hit = |c: [u8; 3]| {
        let c = if o.ice > 0 { blend(c, [170, 225, 255], 190) } else if o.slow > 0 { blend(c, [120, 180, 255], 110) } else { c };
        let c = if o.burn > 0 { blend(c, [255, 120, 20], 110 + (o.age / 60 % 3) * 40) } else { c };
        // the raised arm is to be seen in time
        let c = if raised == 1 { blend(c, [255, 70, 50], 60 + (o.t / 80 % 2) * 90) } else { c };
        if o.flash > 0 { blend(c, [255, 255, 255], 200) } else { c }
    };
    let step = if o.act == Act::Walk && o.ice <= 0 { e.trig.sin(o.age * 6) / 30 } else { 0 };
    let hop = (e.trig.sin(o.age * 4) / 130).abs();
    let arms = if raised == 1 { -1500 } else if o.act == Act::Rest { -200 } else { -900 };
    let mut f = Figure { e, m, base, light };
    let two_legs = |f: &mut Figure, c: [u8; 3]| {
        f.limb(LEG, [-80, 260, 0], step, c);
        f.limb(LEG, [80, 260, 0], -step, c);
    };
    let bone = hit([222, 214, 190]);
    match o.kind {
        mob::SLIME => {
            let c = hit(if o.small { [150, 220, 90] } else { [84, 200, 84] });
            let (b, y) = (m.ball, if o.act == Act::Sleep { 150 } else { 170 + hop });
            if o.small { f.part(GEM, [0, 90 + hop, 0], c); f.part(GEM, [0, 110 + hop, 60], c) } else { f.put(&b, [0, y, 0], None, c) }
            let k = if o.small { 1 } else { 2 };
            f.part(DOT, [-45 * k, 60 + 110 * k + hop, 110 * k], [20, 40, 20]);
            f.part(DOT, [45 * k, 60 + 110 * k + hop, 110 * k], [20, 40, 20]);
        }
        mob::BONES | mob::ARCHER | mob::SHAMAN => {
            let robe = hit(match o.kind { mob::BONES => [190, 180, 160], mob::ARCHER => [96, 120, 60], _ => [130, 50, 150] });
            two_legs(&mut f, bone);
            f.part(BODY, [0, 420, 0], robe);
            f.part(HEAD, [0, 680, 0], bone);
            f.part(DOT, [-45, 690, 90], [30, 10, 10]);
            f.part(DOT, [45, 690, 90], [30, 10, 10]);
            f.limb(ARM, [-200, 570, 0], arms, bone);
            f.limb(ARM, [200, 570, 0], arms, bone);
            match o.kind {
                mob::BONES => f.held(BLADE, [200, 570, 0], arms, 220, hit([170, 170, 160])),
                mob::ARCHER => f.held(STICK, [200, 570, 0], arms + 1024, 0, hit([150, 100, 50])),
                _ => {
                    let c = f.m.cone;
                    f.put(&c, [0, 760, 0], None, robe);
                    f.held(STICK, [200, 570, 0], arms, 100, hit([110, 70, 50]));
                }
            }
        }
        mob::BAT => {
            let y = 560 + hop * 2;
            let c = hit([120, 80, 130]);
            f.part(GEM, [0, y, 0], c);
            f.part(DOT, [0, y + 20, 60], [255, 80, 60]);
            let a = f.e.trig.sin(o.age * 24) / 20;
            for s in [-1, 1] {
                let turn = Mat::rot_z(&f.e.trig, a * s);
                let w = f.m.boxes[WING];
                f.put(&w, [s * 190, y + 30, 0], Some(turn), c);
            }
        }
        mob::GHOST | mob::SHADE => {
            let dark = o.kind == mob::SHADE;
            let c = hit(if dark { [26, 14, 40] } else { [170, 200, 220] });
            f.light = if dark { 256 } else { light.max(120) };
            let y = 160 + hop;
            f.part(BODY, [0, 300 + y, 0], c);
            f.part(HEAD, [0, 560 + y, 0], c);
            let cone = f.m.cone;
            f.put(&cone, [0, y, 0], None, c);
            let eye = if dark { [255, 30, 30] } else { [30, 40, 80] };
            f.light = 256;
            f.part(DOT, [-50, 580 + y, 90], eye);
            f.part(DOT, [50, 580 + y, 90], eye);
            f.limb(ARM, [-180, 420 + y, 0], arms, c);
            f.limb(ARM, [180, 420 + y, 0], arms, c);
        }
        mob::BRUTE => {
            let c = hit([170, 96, 60]);
            two_legs(&mut f, c);
            f.part(HULK, [0, 500, 0], c);
            f.part(HEAD, [0, 820, 80], c);
            for s in [-1, 1] {
                f.part(GEM, [s * 130, 900, 90], hit([230, 220, 190]));
                f.limb(ARM, [s * 310, 650, 0], arms / 2, c);
                f.limb(ARM, [s * 310, 480, 60], arms / 2, c);
            }
        }
        mob::BOMBER => {
            let c = hit([70, 70, 80]);
            two_legs(&mut f, hit([150, 90, 50]));
            let b = f.m.ball;
            f.put(&b, [0, 430, 0], None, c);
            f.light = 256;
            f.part(DOT, [0, 730, 0], if o.age / 100 % 2 == 0 { [255, 220, 90] } else { [255, 90, 20] });
        }
        mob::MIMIC => {
            chest(&mut f, hop * 3 + raised * 120, hit([150, 96, 44]), hit([240, 200, 80]));
            f.part(LEG, [-90, 230, 150], [250, 250, 240]);
            f.part(LEG, [90, 230, 150], [250, 250, 240]);
        }
        mob::KING => {
            two_legs(&mut f, bone);
            f.part(HULK, [0, 520, 0], hit([120, 40, 60]));
            f.part(HEAD, [0, 880, 0], bone);
            f.part(DOT, [-50, 890, 90], [255, 60, 30]);
            f.part(DOT, [50, 890, 90], [255, 60, 30]);
            for s in [-90, 0, 90] {
                f.part(DOT, [s, 1020, 60], [255, 210, 60]);
            }
            f.part(LID, [0, 980, 0], [230, 180, 50]);
            for s in [-1, 1] {
                f.limb(ARM, [s * 320, 700, 0], arms, bone);
                f.held(BLADE, [s * 320, 700, 0], arms, 280, hit([200, 210, 230]));
            }
        }
        mob::MOTHER => {
            let b = f.m.big_ball;
            f.put(&b, [0, 440 + hop, 0], None, hit([70, 170, 110]));
            for s in [-170, 170] {
                f.part(GEM, [s, 600 + hop, 440], [240, 240, 220]);
                f.part(DOT, [s, 600 + hop, 500], [40, 10, 10]);
            }
        }
        _ => {
            let b = f.m.big_ball;
            f.put(&b, [0, 700 + hop, 0], None, hit([210, 200, 210]));
            f.light = 256;
            f.part(MAUL, [0, 700 + hop, 480], [160, 30, 200]);
            f.part(GEM, [0, 700 + hop, 540], [20, 0, 20]);
            let r = f.m.ring;
            let turn = Mat::rot_x(&f.e.trig, 500).mul(&Mat::rot_y(&f.e.trig, o.age));
            f.put(&r, [0, 700, 0], Some(turn), hit([120, 40, 150]));
        }
    }
    if o.elite > 0 && !o.small {
        const MARK: [[u8; 3]; 6] = [[255, 255, 120], [190, 190, 200], [255, 110, 30], [230, 40, 60], [120, 255, 120], [130, 200, 255]];
        f.light = 256;
        let turn = Mat::rot_y(&f.e.trig, o.age * 2);
        let g = f.m.boxes[GEM];
        f.put(&g, [0, if o.kind == mob::BRUTE { 1120 } else { 1000 }, 0], Some(turn), MARK[(o.elite as usize - 1) % 6]);
    }
}

fn chest(f: &mut Figure, open: i32, wood: [u8; 3], brass: [u8; 3]) {
    f.part(CHEST, [0, 120, 0], wood);
    f.part(LID, [0, 280 + open, -open / 2], blend(wood, [255, 255, 255], 24));
    f.part(DOT, [0, 230, 160], brass);
}

fn drop(e: &mut Engine, m: &Models, d: &Drop, light: i32) {
    let p = d.place();
    let base = Mat::rot_y(&e.trig, d.age).at(p);
    let mut f = Figure { e, m, base, light: light.max(130) };
    match d.what {
        What::Gold(_) => f.part(DOT, [0, 60, 0], [255, 205, 60]),
        What::Ember(_) => f.part(DOT, [0, 100, 0], [255, 130, 30]),
        What::Potion => {
            f.part(GEM, [0, 80, 0], [230, 40, 60]);
            f.part(DOT, [0, 170, 0], [230, 230, 230]);
        }
        What::Item(i) => {
            let c = RARITY[i.rarity as usize];
            f.light = 256;
            f.part(GEM, [0, 90, 0], c);
            // the better, the farther it is seen
            if i.rarity >= 2 {
                f.part(BEAM, [0, 420, 0], c);
            }
        }
    }
}

/// The camera over a place.
fn over(e: &Engine, x: i32, z: i32, shake: i32) -> Camera {
    let s = if shake > 0 { e.trig.sin(shake * 97) / 14 * shake / 220 } else { 0 };
    Camera { pos: [x + s, q(3850), z - q(2650) + s / 2], yaw: 0, pitch: -605 }
}

pub fn frame(e: &mut Engine, m: &Models, g: &Game, cam: &mut (i32, i32)) {
    // it follows softly
    (cam.0, cam.1) = (cam.0 + (g.x - cam.0) / 5, cam.1 + (g.z - cam.1) / 5);
    if (cam.0 - g.x).abs() > 4 * ONE || (cam.1 - g.z).abs() > 4 * ONE {
        *cam = (g.x, g.z);
    }
    let c = over(e, cam.0, cam.1, g.shake);
    (e.sky_top, e.sky_horizon, e.ambient, e.light) = ([4, 4, 8], [4, 4, 8], 140, [5200, 13900, -6900]);
    (e.fog_near, e.fog_far) = (q(60_000), q(64_000));
    e.begin_frame(&c);
    let place = &PLACES[(g.hero.floor as usize - 1) / 4 % 4];
    // a flame is never still
    let flicker = e.trig.sin(g.time) / 1400 + e.trig.sin(g.time * 3) / 2200;
    let radius = g.light() + ONE / 2;
    let lit = |x: i32, z: i32| -> i32 {
        let (dx, dz) = ((x - g.x) >> 8, (z - g.z) >> 8);
        let (d2, r) = (dx * dx + dz * dz, radius >> 8);
        let ember = (400 - (d2 / (r * r / 400).max(1))).max(0) + flicker;
        let fires = g.props.iter().filter(|p| p.what == Thing::Brazier { lit: true }).map(|p| {
            let (a, b) = middle(p.cell as usize);
            let (dx, dz) = ((x - a) >> 8, (z - b) >> 8);
            300 - (dx * dx + dz * dz) / 3400
        }).max().unwrap_or(0);
        ember.max(fires).clamp(0, 330)
    };
    let (hx, hz) = (cam.0 >> 16, cam.1 >> 16);
    for z in (hz - 4).max(0)..=(hz + 7).min(N as i32 - 1) {
        for x in (hx - 6).max(0)..=(hx + 6).min(N as i32 - 1) {
            let cell = at(x, z);
            let seen = g.map.seen[cell];
            if seen == 0 {
                continue;
            }
            let (a, b) = middle(cell);
            let l = if seen & 2 != 0 { lit(a, b).max(34) } else { 30 };
            // what is only remembered is cold
            let tint = |c: [u8; 3]| if seen & 2 != 0 { dim([c[0], (c[1] as i32 * 235 / 256) as u8, (c[2] as i32 * 200 / 256) as u8], l) } else { dim([c[0] / 2 + 10, c[1] / 2 + 20, c[2] / 2 + 60], 80) };
            if g.map.open[cell] != 0 {
                let c = place.floor[((x + z) & 1) as usize];
                // stones are not all alike
                let c = dim(c, 226 + (x * 7 + z * 13 + x * z) % 5 * 12);
                e.draw(&m.floor, &Mat::IDENT.at([a, 0, b]), &flat(tint(c)));
            } else {
                let (side, top) = (tint(place.wall), tint(place.top));
                e.draw(&m.wall, &Mat::IDENT.at([a, q(450), b]), &[side, top, side, side]);
            }
        }
    }
    let in_sight = |x: i32, z: i32| (0..N as i32).contains(&(x >> 16)) && (0..N as i32).contains(&(z >> 16)) && g.map.seen[at(x >> 16, z >> 16)] & 2 != 0;
    for (n, p) in g.props.iter().enumerate() {
        let c = p.cell as usize;
        if p.gone || g.map.seen[c] == 0 {
            continue;
        }
        let (x, z) = middle(c);
        if (x - cam.0).abs() > 8 * ONE || (z - cam.1).abs() > 9 * ONE {
            continue;
        }
        let l = if g.map.seen[c] & 2 != 0 { lit(x, z).max(50) } else { 40 };
        let mut f = Figure { e, m, base: Mat::IDENT.at([x, 0, z]), light: l };
        match p.what {
            Thing::Chest { open, .. } => {
                f.base = Mat::rot_y(&f.e.trig, 2048).at([x, 0, z]);
                chest(&mut f, if open { 140 } else { 0 }, [150, 96, 44], [240, 200, 80]);
            }
            Thing::Urn => {
                f.part(GEM, [0, 60, 0], [170, 110, 80]);
                f.part(HEAD, [0, 190, 0], [190, 120, 84]);
                f.part(GEM, [0, 330, 0], [150, 96, 70]);
            }
            Thing::Brazier { lit } => {
                let pole = m.pole;
                f.put(&pole, [0, 0, 0], None, [110, 104, 110]);
                if lit {
                    f.light = 256;
                    let cone = m.cone;
                    let s = f.e.trig.sin(g.time * 5 + n as i32 * 999) / 400;
                    f.put(&cone, [s, 360, 0], None, [255, 150 + (s / 2) as u8 % 60, 40]);
                }
            }
            Thing::Spikes => {
                let up = g.spikes_up(n);
                for (a, b) in [(-220, -220), (220, -220), (0, 0), (-220, 220), (220, 220)] {
                    if up { f.part(LEG, [a, 110, b], [190, 194, 206]) } else { f.part(DOT, [a, -10, b], [60, 60, 66]) }
                }
            }
            Thing::Gate => {
                let shut = g.boss.is_some();
                let stone = [150, 140, 150];
                for s in [-1, 1] {
                    f.part(BEAM, [s * 400, 420, 0], stone);
                    f.part(LEG, [s * 400, 130, 0], stone);
                    f.part(LEG, [s * 400, 390, 0], stone);
                    f.part(LEG, [s * 400, 650, 0], stone);
                }
                f.part(WING, [-230, 850, 0], stone);
                f.part(WING, [0, 850, 0], stone);
                f.part(WING, [230, 850, 0], stone);
                if !shut {
                    f.light = 256;
                    for k in 0..3 {
                        let a = g.time / 2 + k * 1365;
                        let (s, c) = (f.e.trig.sin(a) / 60, f.e.trig.cos(a) / 60);
                        f.part(GEM, [s, 420 + c, 0], [255, 190 - k as u8 * 40, 90]);
                    }
                }
            }
        }
    }
    let shadow = |e: &mut Engine, x: i32, z: i32| {
        let l = lit(x, z) / 3;
        e.draw_decal(&m.shadow, &Mat::rot_y(&e.trig, 512).at([x, q(6), z]), &flat(dim(place.floor[1], l)));
    };
    for d in g.drops.iter().filter(|d| in_sight(d.x, d.z)) {
        drop(e, m, d, lit(d.x, d.z));
    }
    for o in g.mobs.iter() {
        // ghosts are seen in the walls too
        if in_sight(o.x, o.z) || o.kind == mob::GHOST && lit(o.x, o.z) > 60 || o.kind == mob::SHADE {
            shadow(e, o.x, o.z);
            monster(e, m, o, lit(o.x, o.z).max(60));
        }
    }
    shadow(e, g.x, g.z);
    // wounds and safety blink
    if g.safe % 120 < 80 || g.hero.hp <= 0 {
        let dir = if g.spin > 0 { g.time * 9 } else { g.dir };
        let swing = if g.spin > 0 || g.dash > 0 { 200 } else if g.swing > 0 { g.swing * 256 / g.stats.swing.max(1) } else { 0 };
        hero(e, m, g.hero.class, &g.hero.worn, [g.x, 0, g.z], dir, g.step, swing, 330);
    }
    for s in g.shots.iter().filter(|s| in_sight(s.x, s.z)) {
        let base = Mat::rot_y(&e.trig, heading(s.v.0, s.v.1)).at([s.x, 0, s.z]);
        let mut f = Figure { e, m, base, light: 256 };
        f.part(GEM, [0, 420, 0], if s.ours { [120, 200, 255] } else { [255, 90, 60] });
        f.part(DOT, [0, 420, -110], if s.ours { [230, 250, 255] } else { [255, 200, 90] });
    }
    const SPARKS: [[u8; 3]; 7] = [[255, 140, 30], [220, 50, 40], [150, 220, 255], [255, 240, 160], [120, 60, 170], [150, 130, 110], [110, 210, 90]];
    for s in g.sparks.iter() {
        e.draw(&m.boxes[DOT], &Mat::rot_y(&e.trig, s.life * 6).at(s.p), &flat(SPARKS[s.color as usize % 7]));
    }
}

/// By the fire at home: somebody of `class` on a round of stones.
pub fn camp(e: &mut Engine, m: &Models, class: u8, worn: &[Option<Item>], time: i32) {
    (e.sky_top, e.sky_horizon, e.ambient, e.light) = ([6, 8, 24], [26, 16, 30], 110, [-7000, 13100, -7000]);
    (e.horizon, e.fog_near, e.fog_far) = (150, q(60_000), q(64_000));
    let cam = Camera { pos: [0, q(1250), q(-2600)], yaw: 0, pitch: -110 };
    e.begin_frame(&cam);
    let flicker = e.trig.sin(time * 2) / 900 + e.trig.sin(time * 5) / 1400;
    for z in -2..6i32 {
        for x in -4..=4i32 {
            let l = 250 - (x * x + z * z) * 16 + flicker;
            if l > 10 {
                e.draw(&m.floor, &Mat::IDENT.at([x * ONE, 0, z * ONE]), &flat(dim(PLACES[0].floor[((x + z) & 1) as usize], l)));
            }
        }
    }
    for (x, z) in [(-2, 3), (2, 3), (-3, 1), (3, 1)] {
        let mut f = Figure { e, m, base: Mat::IDENT.at([x * ONE, 0, z * ONE]), light: 110 + flicker };
        for y in 0..4 {
            f.part(HULK, [0, 250 + y * 500, 0], [120, 104, 100]);
        }
    }
    let mut f = Figure { e, m, base: Mat::IDENT.at([q(780), 0, q(500)]), light: 200 };
    let (pole, cone) = (m.pole, m.cone);
    f.put(&pole, [0, 0, 0], None, [110, 104, 110]);
    f.light = 256;
    f.put(&cone, [flicker, 360, 0], None, [255, 160, 40]);
    f.part(GEM, [-flicker, 420, -120], [255, 220, 110]);
    let turn = 2048 + e.trig.sin(time / 3) / 24;
    hero(e, m, class, worn, [q(-180), 0, 0], turn, 0, if time % 4000 < 500 { time % 4000 * 256 / 500 } else { 0 }, 250 + flicker);
}

/// The cells around the hero for the map: 0 unknown, 1 floor, 2 wall beside a floor.
pub fn plan(g: &Game, c: usize) -> u8 {
    if g.map.seen[c] == 0 {
        return 0;
    }
    if g.map.open[c] != 0 { 1 } else { 2 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{elite, power, Hero, Mode, Prop, MAGE};
    use std::io::Write;

    /// Pictures of all that lives below, into the folder `SHOTS`.
    #[test]
    fn a_gallery() {
        // SAFETY: as in the app: all-zero is valid for the engine.
        let mut e = unsafe { Box::from_raw(std::alloc::alloc_zeroed(std::alloc::Layout::new::<Engine>()) as *mut Engine) };
        e.init();
        let mut m = Models::default();
        m.build(&mut e);
        let mut g = crate::game::tests::game();
        for shot in 0..4 {
            let class = if shot % 2 == 0 { WARRIOR } else { MAGE };
            let worn = |slot, base, rarity| Some(Item { slot, base: base + class * 3 * (slot == 0) as u8, rarity, level: 5, power: 0, affix: [(1, 9), (0, 0), (0, 0), (0, 0)] });
            let mut h = Hero { floor: 1 + shot * 4, ..Hero::new(class, Mode::Code, 7) };
            h.gifts = 1 << power::SPLIT;
            h.worn = [worn(0, shot as u8 % 3, 3), worn(1, 0, 2), worn(2, 0, 1), worn(3, 0, 0), None, None];
            g.enter(h);
            g.map.open.fill(1);
            for z in 0..N { for x in 0..N { if x < 14 || x > 22 || z < 12 || z > 23 { g.map.open[at(x as i32, z as i32)] = 0; } } }
            g.map.seen.fill(3);
            (g.x, g.z, g.dir, g.swing, g.time) = (18 * ONE + ONE / 2, 17 * ONE, 0, 120, 1700);
            g.safe = 0;
            g.mobs.clear();
            g.props.clear();
            let row = |i: i32| (16 * ONE + i % 4 * ONE * 14 / 10, 18 * ONE + ONE / 2 + i / 4 * ONE * 13 / 10);
            for i in 0..8 {
                let (x, z) = row(i);
                let kind = if shot == 3 { 9 + i % 4 } else { (shot * 3 + i) % 9 } as u8;
                g.spawn(kind, if shot == 1 { elite::FAST + i as u8 % 6 } else { 0 }, x, z, false);
            }
            g.mobs.iter_mut().enumerate().for_each(|(i, m)| (m.dir, m.act, m.age, m.t) = (2048, [Act::Walk, Act::Raise][i / 6], 300 + i as i32 * 70, 100));
            for (i, what) in [Thing::Chest { mimic: false, open: true }, Thing::Brazier { lit: true }, Thing::Urn, Thing::Spikes, Thing::Gate].into_iter().enumerate() {
                g.props.push(Prop { cell: at(16 + i as i32, 15) as u16, what, gone: false });
            }
            for i in 0..4 {
                g.scatter((16 + i) * ONE + ONE / 2, 16 * ONE + ONE / 2, What::Item(Item { rarity: i as u8, ..worn(0, 0, 0).unwrap() }));
            }
            g.scatter(20 * ONE, 17 * ONE, What::Potion);
            g.drops.iter_mut().for_each(|d| d.age = 400);
            for half in [true, false] {
                e.set_size(half);
                let mut cam = (g.x, g.z);
                frame(&mut e, &m, &g, &mut cam);
                assert!(e.drawn > 300);
                if let Ok(d) = std::env::var("SHOTS") {
                    let mut f = std::fs::File::create(format!("{d}/view{shot}{}.ppm", half as u8)).unwrap();
                    write!(f, "P6 240 320 255\n").unwrap();
                    let k = 240 / e.w;
                    let px: Vec<u8> = (0..320 * 240).flat_map(|i| { let p = e.fb[i / 240 / k * e.w + i % 240 / k]; [(p >> 11 << 3) as u8, (p >> 5 << 2) as u8, (p << 3) as u8] }).collect();
                    f.write_all(&px).unwrap();
                }
            }
        }
        assert!(e.pool.nt < sc_3d::mesh::MAXT && e.pool.nv < sc_3d::mesh::MAXV);
    }
}
