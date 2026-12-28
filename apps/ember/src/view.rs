//! The dungeon in 3D, by the light of the ember.
//!
//! Every half cell has a corner of the light: how much comes there from the ember and the fires, from where, and what stands in between. The
//! stones between the corners bend that light by themselves (`sc_3d::lit`). Order of a picture: floor, what shines on it, shadows, walls from
//! far to near, figures, flames.
use crate::art::{self, BONE, CIRCLE, CLOTH, DETAIL, FUR, GLOWING, METAL, RAY, ROUND, SKINS, STONY, WOOD};
use crate::game::{heading, middle, mob, Act, Drop, Game, Mob, Thing, What, ONE, SKILL_COOL, WARRIOR};
use crate::item::Item;
use crate::map::{at, N};
use sc_3d::lit::{Corner, Detail, Edge, Lamp, Lum, Mood, Paint, Ramp, Solid, Tones, LEVEL};
use sc_3d::{Camera, Engine, Mat};
use sc_sdk::rgb;

const fn q(thousandth: i32) -> i32 {
    (thousandth as i64 * 65536 / 1000) as i32
}

/// Figures are a little larger than life, or they would be lost on this screen. `art/shape.rs` has the same.
const fn big(thousandth: i32) -> i32 {
    q(thousandth * 5 / 4)
}

type Rgb = [u8; 3];

/// Colours of items by rarity.
pub const RARITY: [Rgb; 4] = [[196, 196, 200], [96, 150, 255], [255, 220, 70], [255, 132, 32]];

/// Cells drawn around the camera, and corners of light: two a cell.
const WIDE: usize = 13;
const DEEP: usize = 12;
const COLS: usize = WIDE * 2 + 1;
const ROWS: usize = DEEP * 2 + 1;
const WALL: i32 = q(900);
/// Texels of a cell.
const TEXELS: i32 = 32;
const RAMPS: usize = 64;

/// Light that is only added to the picture.
const FIRE: usize = 0;
const BLUE: usize = 1;
const RED: usize = 2;
const GOLD: usize = 3;
const VIOLET: usize = 4;
const GREEN: usize = 5;
const SHINES: usize = 6;

/// All that the pictures need besides the engine. All-zero until `build`.
pub struct Models {
    tones: [Tones; 3],
    /// The place the tones are for, + 1.
    place: usize,
    ramps: [Ramp; RAMPS],
    /// Colour of each ramp, with a high bit for "is there".
    keys: [u32; RAMPS],
    next: usize,
    shines: [Ramp; SHINES],
    flame: Detail,
    burnt: i32,
    noise: u32,
    floor: [[Lum; COLS]; ROWS],
    tops: [[Lum; COLS]; ROWS],
    /// Length for a square of a length, both in 1/256 cells; index in steps of 2048.
    len: [u16; 2048],
}

const MOOD: Mood = Mood { cold: [120, 150, 240], warm: [292, 262, 214] };
const MOODS: [Mood; 4] = [
    MOOD,
    Mood { cold: [96, 170, 190], warm: [290, 268, 206] },
    Mood { cold: [110, 150, 260], warm: [276, 262, 240] },
    Mood { cold: [190, 90, 130], warm: [300, 252, 206] },
];

impl Models {
    pub fn build(&mut self, _: &mut Engine) {
        for (i, l) in self.len.iter_mut().enumerate() {
            *l = sc_3d::isqrt((i as u64) * 2048 + 1024) as u16;
        }
        for (r, [a, b, c]) in self.shines.iter_mut().zip([
            [[120, 22, 0], [250, 110, 14], [255, 226, 130]],
            [[0, 30, 90], [40, 130, 240], [220, 246, 255]],
            [[80, 0, 6], [220, 30, 24], [255, 170, 130]],
            [[70, 44, 0], [220, 160, 40], [255, 246, 190]],
            [[50, 0, 80], [160, 50, 220], [244, 210, 255]],
            [[0, 60, 20], [50, 200, 90], [220, 255, 210]],
        ]) {
            r.shine(a, b, c);
        }
        self.noise = 0x1357_9bdf;
        (0..60).for_each(|_| self.burn());
    }

    fn enter(&mut self, place: usize) {
        if self.place != place + 1 {
            self.place = place + 1;
            for (t, s) in self.tones.iter_mut().zip(&SKINS[place]) {
                t.fill(&s.colours, GLOWING, &MOODS[place]);
            }
        }
    }

    /// Ramps of four colours. They are kept: a colour is mixed once.
    fn mix(&mut self, c: [Rgb; 4]) -> [usize; 4] {
        c.map(|c| {
            let key = 1 << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
            self.keys.iter().position(|&k| k == key).unwrap_or_else(|| {
                let n = self.next;
                self.next = (n + 1) % RAMPS;
                self.keys[n] = key;
                self.ramps[n].fill(c, &MOOD);
                n
            })
        })
    }

    /// One step of the flame: heat rises, spreads and dies away.
    fn burn(&mut self) {
        let mut r = self.noise;
        for x in 0..64usize {
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            let side = (x as i32 - 32).abs();
            let hot = 136 - side * side / 6 - (r & 31) as i32;
            self.flame[63 * 64 + x] = hot.clamp(0, 127) as i8;
        }
        for y in 0..63usize {
            for x in 1..63usize {
                if x & 7 == 1 {
                    r ^= r << 13;
                    r ^= r >> 17;
                    r ^= r << 5;
                }
                let k = r >> ((x & 7) * 3);
                let from = (y + 1) * 64 + x + (k & 1) as usize - (k >> 1 & 1) as usize;
                let below = self.flame[from] as i32 * 2 + self.flame[(y + 1) * 64 + x] as i32 + self.flame[((y + 2).min(63)) * 64 + x] as i32;
                self.flame[y * 64 + x] = ((below >> 2) - (k >> 2 & 3) as i32 - (y & 1) as i32).max(0) as i8;
            }
        }
        self.noise = r;
    }
    fn burn_until(&mut self, time: i32) {
        if (time - self.burnt).abs() > 30 {
            self.burnt = time;
            self.burn();
        }
    }
}

const fn four(c: Rgb) -> [Rgb; 4] {
    [c, c, c, c]
}
const DARK: Rgb = [26, 18, 20];
const LEATHER: Rgb = [96, 66, 44];
const BRASS: Rgb = [214, 164, 70];
const IRON: Rgb = [140, 144, 156];
const TIMBER: Rgb = [140, 94, 54];

fn blend(a: Rgb, b: Rgb, n: i32) -> Rgb {
    core::array::from_fn(|i| (a[i] as i32 + (b[i] as i32 - a[i] as i32) * n / 256) as u8)
}

#[derive(Clone, Copy, PartialEq)]
enum Pass {
    Shadow,
    Body,
}

/// Something being put together: where it stands, and the light there.
struct Figure<'a> {
    e: &'a mut Engine,
    m: &'a mut Models,
    base: Mat,
    pass: Pass,
    /// Where the shadow falls from.
    sun: [i32; 3],
    ambient: i32,
    lamps: [Lamp; 2],
    rim: i32,
    gloss: i32,
    ghost: bool,
    detail: usize,
}
impl Figure<'_> {
    fn solid(&mut self, s: &Solid, m: &Mat, c: [Rgb; 4]) {
        if self.pass == Pass::Shadow {
            return self.e.cast(s, m, self.sun);
        }
        let r = self.m.mix(c);
        let ramps = r.map(|i| &self.m.ramps[i]);
        self.e.solid(s, m, &Paint { ramps, detail: &DETAIL[self.detail], ambient: self.ambient, lamps: self.lamps, rim: self.rim, gloss: self.gloss, ghost: self.ghost });
    }
    fn of(&mut self, detail: usize, gloss: i32) -> &mut Self {
        (self.detail, self.gloss) = (detail, gloss);
        self
    }
    fn put(&mut self, s: &Solid, place: [i32; 3], turn: Mat, c: [Rgb; 4]) {
        let m = self.base.mul(&turn.at(place.map(big)));
        self.solid(s, &m, c);
    }
    fn part(&mut self, s: &Solid, place: [i32; 3], c: [Rgb; 4]) {
        self.put(s, place, Mat::IDENT, c);
    }
    /// Hangs from `joint` and swings forward by `a`.
    fn limb(&mut self, s: &Solid, joint: [i32; 3], a: i32, c: [Rgb; 4]) {
        let turn = Mat::rot_x(&self.e.trig, a);
        self.put(s, joint, turn, c);
    }
    /// A thing in the hand of an arm that hangs from `joint`.
    fn held(&mut self, s: &Solid, joint: [i32; 3], a: i32, c: [Rgb; 4]) {
        let m = self.hand(joint, a, 0);
        self.solid(s, &m, c);
    }
    fn hand(&self, joint: [i32; 3], a: i32, along: i32) -> Mat {
        self.base.mul(&Mat::rot_x(&self.e.trig, a).at(joint.map(big))).mul(&Mat::rot_x(&self.e.trig, 1024).at([0, big(-250), big(along)]))
    }
    /// It gives light itself: the same from all sides.
    fn shining(&mut self, s: &Solid, m: &Mat, c: [Rgb; 4]) {
        if self.pass == Pass::Body {
            let (a, l, r) = (self.ambient, self.lamps, self.rim);
            (self.ambient, self.lamps, self.rim) = (92, [Lamp::default(); 2], 10);
            self.of(ROUND, 0);
            self.detail = CLOTH;
            self.solid(s, m, c);
            (self.ambient, self.lamps, self.rim) = (a, l, r);
        }
    }
    fn flare(&mut self, place: [i32; 3], size: i32, shine: usize, dim: i32) {
        if self.pass == Pass::Body {
            let p = self.base.apply(place.map(big));
            self.e.flare(p, [big(size), big(size)], 0, &DETAIL[ROUND], [0, 0, 63, 63], &self.m.shines[shine], dim);
        }
    }
    fn flame(&mut self, place: [i32; 3], wide: i32, high: i32, mirror: bool, shine: usize) {
        if self.pass == Pass::Body {
            let p = self.base.apply(place.map(big));
            let part = if mirror { [62, 0, 1, 63] } else { [1, 0, 62, 63] };
            self.e.flare(p, [big(wide), big(high)], big(high), &self.m.flame, part, &self.m.shines[shine], 0);
        }
    }
    /// A round light on the ground, turned by `turn`; `r` in thousandths of a cell. For the first pass: it lies under all that stands.
    fn ground(&mut self, r: i32, turn: i32, detail: usize, shine: usize, dim: i32) {
        if self.pass == Pass::Shadow {
            flat(self.e, self.base.t, q(r), turn, &DETAIL[detail], &self.m.shines[shine], dim);
        }
    }
}

/// A square of light on the ground around a point.
fn flat(e: &mut Engine, p: [i32; 3], r: i32, turn: i32, detail: &Detail, ramp: &Ramp, dim: i32) {
    let (s, c) = (sc_3d::mesh::mulq(r, e.trig.sin(turn)), sc_3d::mesh::mulq(r, e.trig.cos(turn)));
    let one = |x: i32, z: i32| [p[0] + x, 0, p[2] + z];
    e.glow([one(-c - s, s - c), one(c - s, -s - c), one(c + s, c - s), one(s - c, c + s)], detail, [[0, 0], [63, 0], [63, 63], [0, 63]], ramp, dim, true);
}

/// The hero as he is dressed. `walk` ms on the way, `swing` 0..256 of a blow.
fn hero(f: &mut Figure, class: u8, worn: &[Option<Item>], walk: i32, swing: i32, time: i32) {
    let leg = if walk > 0 { f.e.trig.sin(walk * 7) / 28 } else { 0 };
    let bob = if walk > 0 { (f.e.trig.sin(walk * 14) / 900).abs() } else { f.e.trig.sin(time) / 2600 };
    let color = |s: usize, plain: Rgb| worn[s].map_or(plain, |i| if i.rarity == 0 { blend(plain, RARITY[0], 130) } else { blend(plain, RARITY[i.rarity as usize], 170) });
    let trim = |s: usize| worn[s].map_or(IRON, |i| if i.rarity == 0 { IRON } else { blend(BRASS, RARITY[i.rarity as usize], 90) });
    let warrior = class == WARRIOR;
    let cloth = color(2, if warrior { [168, 172, 186] } else { [84, 82, 200] });
    let boots = color(3, LEATHER);
    let skin = [236, 186, 150];
    let red = [172, 40, 36];
    let blow = if swing > 0 { -1500 + swing * 1700 / 256 } else { -500 };
    let arm = if warrior { blow } else if swing > 0 { -1100 } else { -500 };
    let joint = [if warrior { 200 } else { 170 }, 570 + bob, 0];
    let left = [-joint[0], joint[1], 0];
    f.of(CLOTH, 0);
    f.limb(&art::LEG, [-80, 262, 0], leg, [[92, 74, 66], boots, boots, boots]);
    f.limb(&art::LEG, [80, 262, 0], -leg, [[92, 74, 66], boots, boots, boots]);
    if warrior {
        f.limb(&art::CAPE, [0, 580 + bob, -70], 90 + leg.abs() / 2 + f.e.trig.sin(time * 2) / 500, four(red));
        f.of(METAL, 22).part(&art::PLATE, [0, 420 + bob, 0], [cloth, LEATHER, trim(2), LEATHER]);
        f.of(CLOTH, 0).limb(&art::ARM, left, leg / 2 - 420, [red, trim(3), red, red]);
        f.limb(&art::ARM, joint, arm, [red, trim(3), red, red]);
        f.of(METAL, 26).limb(&art::SHOULDER, left, leg / 4, four(cloth));
        f.limb(&art::SHOULDER, joint, arm / 5, four(cloth));
        let shield = f.base.mul(&Mat::rot_x(&f.e.trig, leg / 2 - 420).at(left.map(big))).mul(&Mat::rot_x(&f.e.trig, 420 - leg / 2).mul(&Mat::rot_y(&f.e.trig, -620)).at([big(-50), big(-190), big(40)]));
        f.of(WOOD, 14).solid(&art::SHIELD, &shield, [red, trim(2), red, red]);
        f.of(CLOTH, 6).part(&art::HEAD, [0, 690 + bob, 0], [skin, DARK, [104, 66, 38], skin]);
        let helm = color(1, [176, 180, 194]);
        f.of(METAL, 34).part(&art::HELM, [0, 716 + bob, 0], [helm, trim(1), red, helm]);
    } else {
        let robe = [cloth, blend(BRASS, cloth, 40), cloth, cloth];
        f.of(CLOTH, 4).part(&art::ROBE, [0, 420 + bob, 0], robe);
        f.limb(&art::ARM, left, leg / 2 - 300, [cloth, robe[1], cloth, cloth]);
        f.limb(&art::ARM, joint, arm, [cloth, robe[1], cloth, cloth]);
        f.of(CLOTH, 6).part(&art::HEAD, [0, 690 + bob, 0], [skin, DARK, [214, 212, 208], skin]);
        f.of(FUR, 0).part(&art::BEARD, [0, 690 + bob, 0], four([222, 220, 214]));
        let hat = color(1, [84, 82, 200]);
        f.of(CLOTH, 4).part(&art::HAT, [0, 752 + bob, 0], [hat, robe[1], BRASS, hat]);
    }
    let weapon = color(0, [206, 212, 226]);
    match worn[0].map_or(if warrior { 0 } else { 3 }, |i| i.base) {
        0 => f.of(METAL, 44).held(&art::SWORD, joint, arm, [weapon, BRASS, LEATHER, weapon]),
        1 => f.of(METAL, 40).held(&art::AXE, joint, arm, [weapon, IRON, TIMBER, weapon]),
        2 => f.of(METAL, 36).held(&art::MAUL, joint, arm, [weapon, BRASS, TIMBER, weapon]),
        b => {
            let up = match b { 3 => 540, 4 => 310, _ => 90 };
            match b {
                3 => f.of(WOOD, 6).held(&art::STAFF, joint, arm, [TIMBER, BRASS, TIMBER, TIMBER]),
                4 => f.of(WOOD, 10).held(&art::WAND, joint, arm, [TIMBER, BRASS, TIMBER, TIMBER]),
                _ => {}
            }
            let m = f.hand(joint, arm, up);
            f.shining(&art::GEM, &m, four(blend(weapon, [255, 170, 70], if swing > 0 { 200 } else { 60 })));
            let at = m.t;
            if f.pass == Pass::Body {
                let s = big(if swing > 0 { 330 } else { 190 });
                let shine = worn[0].map_or(BLUE, |i| [BLUE, BLUE, GOLD, FIRE][i.rarity as usize & 3]);
                f.e.flare(at, [s, s], 0, &DETAIL[ROUND], [0, 0, 63, 63], &f.m.shines[shine], if swing > 0 { 0 } else { -30 });
            }
        }
    }
}

fn monster(f: &mut Figure, o: &Mob) {
    let raised = if o.act == Act::Raise { 1 } else { 0 };
    let hit = |c: Rgb| {
        let c = if o.ice > 0 { blend(c, [150, 214, 255], 190) } else if o.slow > 0 { blend(c, [120, 180, 255], 110) } else { c };
        let c = if o.burn > 0 { blend(c, [255, 120, 20], 110 + (o.age / 60 % 3) * 40) } else { c };
        // the raised arm is to be seen in time
        let c = if raised == 1 { blend(c, [255, 70, 50], 50 + (o.t / 80 % 2) * 90) } else { c };
        if o.flash > 0 { blend(c, [255, 255, 255], 200) } else { c }
    };
    let ice = if o.ice > 0 { 40 } else { 0 };
    let step = if o.act == Act::Walk && o.ice <= 0 { f.e.trig.sin(o.age * 6) / 30 } else { 0 };
    let hop = (f.e.trig.sin(o.age * 4) / 130).abs();
    let arms = if raised == 1 { -1500 } else if o.act == Act::Rest { -200 } else { -900 };
    let bone = hit([226, 214, 186]);
    let coal = hit([40, 20, 20]);
    if raised == 1 {
        f.ground(520, o.age, CIRCLE, RED, -20 - (o.t / 80 % 2) * 40);
    }
    if o.elite > 0 && !o.small {
        const MARK: [usize; 6] = [GOLD, BLUE, FIRE, RED, GREEN, BLUE];
        f.ground(620, o.age * 2, CIRCLE, MARK[(o.elite as usize - 1) % 6], -24);
        f.ground(700, 0, ROUND, MARK[(o.elite as usize - 1) % 6], -70);
        f.flare([0, 420, 0], 620, MARK[(o.elite as usize - 1) % 6], -78);
    }
    // eyes that are seen in the dark
    let eyes = |f: &mut Figure, y: i32, z: i32, x: i32, size: i32, shine: usize| {
        for s in [-x, x] {
            f.flare([s, y, z], size, shine, 0);
        }
    };
    match o.kind {
        mob::SLIME => {
            let c = hit(if o.small { [170, 232, 90] } else { [70, 206, 84] });
            // it is soft: high when it jumps, flat when it lands
            let up = if o.act == Act::Sleep { 0 } else { hop };
            let k = if o.small { 9000 } else { 16384 };
            let (w, h) = (k - up * 30, k + up * 50 - 1500);
            let turn = Mat { r: [[w, 0, 0], [0, h, 0], [0, 0, w]], t: [0; 3] };
            f.of(CLOTH, 70 + ice).rim = 46;
            f.put(&art::SLIME, [0, h * 160 / 16384 + up, 0], turn, [c, [250, 252, 240], [16, 34, 16], c]);
        }
        mob::BONES | mob::ARCHER | mob::SHAMAN => {
            let joint = [184, 560, 0];
            let left = [-184, 560, 0];
            f.of(BONE, 10 + ice);
            f.limb(&art::BONE_LEG, [-72, 258, 0], step, four(bone));
            f.limb(&art::BONE_LEG, [72, 258, 0], -step, four(bone));
            f.limb(&art::BONE_ARM, left, if o.kind == mob::ARCHER { arms.max(-1000) } else { arms * 2 / 3 }, four(bone));
            f.limb(&art::BONE_ARM, joint, arms, four(bone));
            if o.kind == mob::SHAMAN {
                let robe = hit([128, 46, 156]);
                f.of(CLOTH, ice).part(&art::ROBE, [0, 420, 0], [robe, hit([220, 170, 60]), robe, robe]);
                f.part(&art::HOOD, [0, 690, 0], four(robe));
            } else {
                f.part(&art::RIBS, [0, 420, 0], [bone, coal, bone, bone]);
            }
            f.of(BONE, 14 + ice).part(&art::SKULL, [0, 676, if o.kind == mob::BONES { 0 } else { 24 }], [bone, DARK, bone, bone]);
            match o.kind {
                mob::BONES => {
                    f.of(METAL, 26).held(&art::SWORD, joint, arms, [hit([176, 160, 140]), hit([130, 96, 60]), LEATHER, LEATHER]);
                    eyes(f, 702, 96, 40, 56, RED);
                }
                mob::ARCHER => {
                    let green = hit([84, 116, 54]);
                    f.of(CLOTH, 0).part(&art::HOOD, [0, 690, 0], four(green));
                    let m = f.hand(left, arms.max(-1000), 0).mul(&Mat::rot_x(&f.e.trig, -1024));
                    f.of(WOOD, 4).solid(&art::BOW, &m, [hit(TIMBER), hit([220, 214, 190]), TIMBER, TIMBER]);
                    eyes(f, 702, 120, 40, 56, GREEN);
                }
                _ => {
                    f.of(WOOD, 4).held(&art::STAFF, joint, arms, [hit([104, 72, 52]), bone, bone, bone]);
                    let m = f.hand(joint, arms, 540);
                    f.shining(&art::GEM, &m, four([214, 110, 255]));
                    if f.pass == Pass::Body {
                        f.e.flare(m.t, [big(280), big(280)], 0, &DETAIL[ROUND], [0, 0, 63, 63], &f.m.shines[VIOLET], if raised == 1 { 10 } else { -20 });
                    }
                    eyes(f, 702, 120, 40, 60, VIOLET);
                }
            }
        }
        mob::BAT => {
            let y = 560 + hop * 2;
            let c = hit([122, 78, 132]);
            f.of(FUR, ice).part(&art::BAT, [0, y, 0], [c, [255, 90, 60], [240, 236, 220], c]);
            let a = f.e.trig.sin(o.age * 24) / 20;
            let skin = hit([150, 66, 92]);
            for s in [0, 2048] {
                let turn = Mat::rot_z(&f.e.trig, if s == 0 { a } else { -a }).mul(&Mat::rot_y(&f.e.trig, s));
                f.put(&art::WING, [if s == 0 { 56 } else { -56 }, y + 20, 0], turn, [skin, c, c, c]);
            }
            eyes(f, y + 20, 66, 32, 50, RED);
        }
        mob::GHOST | mob::SHADE => {
            let dark = o.kind == mob::SHADE;
            let c = hit(if dark { [44, 20, 66] } else { [176, 220, 244] });
            let wave = f.e.trig.sin(o.age * 2) / 200;
            let turn = Mat::rot_x(&f.e.trig, 60).mul(&Mat::rot_z(&f.e.trig, wave));
            let y = 440 + hop;
            if f.pass == Pass::Body {
                let (a, r) = (f.ambient, f.rim);
                f.ghost = !dark;
                (f.ambient, f.rim) = if dark { (18, 60) } else { (a.max(44), 90) };
                f.of(CLOTH, 0).put(&art::WRAITH, [0, y, 0], turn, [c, if dark { [6, 2, 10] } else { [30, 50, 90] }, c, c]);
                for s in [-1, 1] {
                    let swing = Mat::rot_x(&f.e.trig, arms).at([s * 170, y + 170, 20].map(big));
                    let m = f.base.mul(&swing);
                    f.solid(&art::BONE_ARM, &m, four(blend(c, [220, 220, 230], 60)));
                }
                (f.ghost, f.ambient, f.rim) = (false, a, r);
            } else if dark {
                f.ground(900, o.age, ROUND, VIOLET, -50);
            }
            eyes(f, y + 366, 140, 40, if dark { 110 } else { 80 }, if dark { RED } else { BLUE });
            f.flare([0, y, 0], if dark { 800 } else { 600 }, if dark { RED } else { BLUE }, -84);
        }
        mob::BRUTE => {
            let c = hit([176, 104, 66]);
            let hide = hit([112, 76, 50]);
            f.of(FUR, 6 + ice);
            f.limb(&art::LEG, [-110, 262, 0], step, [hide, c, c, c]);
            f.limb(&art::LEG, [110, 262, 0], -step, [hide, c, c, c]);
            f.part(&art::BRUTE, [0, 510, 0], [c, hit([208, 150, 104]), hide, hit(BRASS)]);
            f.of(BONE, 10 + ice).part(&art::BRUTE_HEAD, [0, 822, 90], [c, hit([232, 222, 192]), DARK, c]);
            f.of(FUR, 6 + ice).limb(&art::BRUTE_ARM, [-320, 650, 0], arms / 3, [c, hide, c, c]);
            f.limb(&art::BRUTE_ARM, [320, 650, 0], arms / 2, [c, hide, c, c]);
            let m = f.base.mul(&Mat::rot_x(&f.e.trig, arms / 2).at([320, 650, 0].map(big))).mul(&Mat::rot_x(&f.e.trig, 900).at([0, big(-390), 0]));
            f.of(METAL, 20).solid(&art::MAUL, &m, [hit([120, 118, 126]), hit([84, 80, 88]), hit(TIMBER), DARK]);
            eyes(f, 838, 190, 42, 50, GOLD);
        }
        mob::BOMBER => {
            let c = hit([64, 66, 82]);
            let skin = hit([112, 150, 66]);
            f.of(CLOTH, 0).limb(&art::LEG, [-90, 262, 0], step, [skin, hit(LEATHER), skin, skin]);
            f.limb(&art::LEG, [90, 262, 0], -step, [skin, hit(LEATHER), skin, skin]);
            f.limb(&art::ARM, [-230, 500, 0], arms, [skin, hit(LEATHER), skin, skin]);
            f.limb(&art::ARM, [230, 500, 0], arms, [skin, hit(LEATHER), skin, skin]);
            f.of(METAL, 60 + ice).part(&art::BOMB, [0, 460, 0], [c, hit(BRASS), hit([200, 180, 130]), [255, 120, 30]]);
            f.flare([0, 820, 20], 130 + o.age / 50 % 3 * 40, FIRE, 0);
            f.flare([0, 820, 20], 420, FIRE, -60);
            eyes(f, 500, 224, 76, 80, FIRE);
        }
        mob::MIMIC => {
            let up = 200 + hop * 14 + raised * 420;
            chest(f, up, hit([160, 100, 48]), hit(BRASS));
            let ivory = hit([246, 240, 220]);
            f.of(BONE, 20).part(&art::TEETH, [0, 216, 0], [ivory, hit([200, 50, 70]), ivory, ivory]);
            let m = Mat::rot_x(&f.e.trig, -up).at([0, 222, -152].map(big));
            let m = f.base.mul(&m).mul(&Mat::rot_x(&f.e.trig, 2048).at([0, 0, big(302)]));
            f.solid(&art::TEETH, &m, [ivory, DARK, ivory, ivory]);
            eyes(f, 330, 90, 80, 90, GOLD);
        }
        mob::KING => {
            let purple = hit([116, 36, 70]);
            let gold = hit([255, 206, 70]);
            let k = 20600;
            f.base = Mat { r: f.base.r.map(|r| r.map(|c| c * (k >> 4) >> 10)), t: f.base.t };
            f.of(BONE, 10 + ice);
            f.limb(&art::BONE_LEG, [-90, 262, 0], step, four(bone));
            f.limb(&art::BONE_LEG, [90, 262, 0], -step, four(bone));
            f.of(CLOTH, 0).limb(&art::CAPE, [0, 590, -70], 110 + step.abs() / 2, four(purple));
            f.of(METAL, 30).part(&art::PLATE, [0, 426, 0], [hit([92, 84, 104]), purple, gold, gold]);
            f.of(BONE, 14 + ice).part(&art::SKULL, [0, 690, 0], [bone, DARK, bone, bone]);
            f.of(METAL, 50).part(&art::CROWN, [0, 772, 0], [gold, [255, 50, 60], gold, gold]);
            for s in [-1, 1] {
                let j = [s * 204, 566, 0];
                f.of(BONE, 10).limb(&art::BONE_ARM, j, arms, four(bone));
                f.of(METAL, 30).limb(&art::SHOULDER, j, arms / 5, four(hit([92, 84, 104])));
                f.of(METAL, 44).held(&art::SWORD, j, arms, [hit([190, 206, 236]), gold, purple, gold]);
            }
            eyes(f, 716, 100, 40, 80, RED);
        }
        mob::MOTHER => {
            let c = hit([58, 176, 112]);
            f.of(CLOTH, 74 + ice).rim = 46;
            let (w, h) = (16384 - hop * 16, 16384 + hop * 26 - 1200);
            f.put(&art::MOTHER, [0, 330 * h / 16384, 0], Mat { r: [[w, 0, 0], [0, h, 0], [0, 0, w]], t: [0; 3] }, [c, [250, 250, 230], [40, 8, 16], c]);
            f.flare([0, 400, 0], 900, GREEN, -80);
        }
        _ => {
            let c = hit([150, 62, 110]);
            let y = 740 + hop;
            f.of(FUR, 30 + ice).part(&art::LIDDED, [0, y, 0], four(c));
            f.of(BONE, 80 + ice).part(&art::EYE, [0, y, 0], [hit([236, 220, 220]), hit([196, 60, 232]), [10, 0, 14], c]);
            f.flare([0, y, 460], if raised == 1 { 640 } else { 420 }, VIOLET, if raised == 1 { 0 } else { -50 });
        }
    }
    if o.ice > 0 && f.pass == Pass::Body {
        f.ghost = true;
        (f.ambient, f.rim) = (40, 80);
        let turn = Mat::rot_y(&f.e.trig, o.id as i32 * 700);
        f.of(BONE, 80).put(&art::CRYSTALS, [0, 0, 120], turn, four([140, 214, 255]));
        let turn = Mat::rot_y(&f.e.trig, o.id as i32 * 700 + 1900);
        f.put(&art::CRYSTALS, [30, 0, -120], turn, four([140, 214, 255]));
        f.ghost = false;
    }
    if o.burn > 0 {
        f.flame([0, 100, 0], 240, 380, o.id & 1 != 0, FIRE);
    }
}

/// `open`: the turn of the lid.
fn chest(f: &mut Figure, open: i32, wood: Rgb, brass: Rgb) {
    let iron = blend(brass, [90, 84, 90], 120);
    f.of(WOOD, 8).part(&art::CHEST, [0, 0, 0], [wood, iron, brass, wood]);
    f.limb(&art::LID, [0, 222, -152], -open, [wood, iron, brass, wood]);
}

fn drop(f: &mut Figure, d: &Drop) {
    f.base = Mat::rot_y(&f.e.trig, d.age).at(d.place());
    match d.what {
        What::Gold(_) => {
            f.of(METAL, 60).part(&art::GOLD, [0, 6, 0], [[255, 200, 60], [240, 170, 40], BRASS, BRASS]);
            f.flare([0, 40, 0], 190, GOLD, -50);
        }
        What::Ember(_) => {
            let m = f.base.mul(&Mat::IDENT.at([0, big(110), 0]));
            f.shining(&art::DOT, &m, four([255, 170, 60]));
            f.flare([0, 110, 0], 260, FIRE, -6);
            f.ground(420, 0, ROUND, FIRE, -40);
        }
        What::Potion => {
            f.of(CLOTH, 90).part(&art::POTION, [0, 10, 0], [[226, 34, 56], [220, 226, 236], TIMBER, TIMBER]);
            f.flare([0, 90, 0], 210, RED, -50);
        }
        What::Item(i) => {
            let c = RARITY[i.rarity as usize];
            let shine = [BLUE, BLUE, GOLD, FIRE][i.rarity as usize & 3];
            f.ambient = f.ambient.max(50);
            let up = 60 + f.e.trig.sin(d.age * 3) / 700;
            f.of(METAL, 40);
            // the thing itself, on its point or on its feet
            let small = |k: i32| Mat { r: [[k, 0, 0], [0, k, 0], [0, 0, k]], t: [0; 3] };
            match (i.slot, i.base) {
                (0, 0) => f.part(&art::SWORD, [0, up + 80, 0], [c, BRASS, LEATHER, c]),
                (0, 1) => f.part(&art::AXE, [0, up + 100, 0], [c, IRON, TIMBER, c]),
                (0, 2) => f.part(&art::MAUL, [0, up + 100, 0], [c, BRASS, TIMBER, c]),
                (0, 3) => f.put(&art::STAFF, [0, up + 260, 0], small(13000), [TIMBER, c, c, c]),
                (0, 4) => f.part(&art::WAND, [0, up + 60, 0], [TIMBER, c, c, c]),
                (1, _) => f.part(&art::HELM, [0, up + 90, 0], [c, BRASS, [172, 40, 36], c]),
                (2, _) => f.put(&art::PLATE, [0, up + 180, 0], small(12500), [c, LEATHER, BRASS, LEATHER]),
                (3, _) => f.part(&art::BOOTS, [0, up, 0], [blend(c, LEATHER, 90), c, c, c]),
                (4, _) => f.part(&art::RING, [0, up, 0], [BRASS, c, c, c]),
                _ => f.part(&art::GEM, [0, up + 80, 0], four(c)),
            }
            f.ground(480, d.age, ROUND, shine, -44 + i.rarity as i32 * 8);
            f.flare([0, 160, 0], 300, shine, -64 + i.rarity as i32 * 8);
            // the better, the farther it is seen
            if i.rarity >= 2 && f.pass == Pass::Body {
                let p = f.base.t;
                f.e.flare([p[0], 0, p[2]], [q(150), q(800)], q(800), &DETAIL[RAY], [0, 0, 63, 63], &f.m.shines[shine], -24);
            }
        }
    }
}

// ---- light

/// Something that shines: place, reach, strength (256 = full).
#[derive(Clone, Copy, Default)]
struct Fire {
    p: [i32; 3],
    reach: i32,
    power: i32,
    /// It has a width: its shadows get soft.
    soft: bool,
}
const FIRES: usize = 6;

/// A side of the stones: outwards, and along u and v of its texture.
#[derive(Clone, Copy)]
struct Side([[i32; 3]; 3]);
const FLOOR: Side = Side([[0, 1, 0], [1, 0, 0], [0, 0, -1]]);
const FRONT: Side = Side([[0, 0, -1], [1, 0, 0], [0, -1, 0]]);
const LEFT: Side = Side([[-1, 0, 0], [0, 0, -1], [0, -1, 0]]);
const RIGHT: Side = Side([[1, 0, 0], [0, 0, 1], [0, -1, 0]]);

/// How much of the light of `f` comes as far as (x, z): 0..256.
fn reaches(f: &Fire, x: i32, z: i32) -> i32 {
    let (dx, dz, r) = ((x - f.p[0]) >> 8, (z - f.p[2]) >> 8, f.reach >> 8);
    let d = dx * dx + dz * dz;
    if d >= r * r {
        return 0;
    }
    let t = 256 - (d >> 4) * 256 / (r * r >> 4).max(1);
    (((t * t >> 8) * 200 + t * 56) >> 8) * f.power >> 8
}

/// Nothing but floor on the straight way? In 1/256 cells.
fn free(open: &[u8], from: (i32, i32), to: (i32, i32)) -> bool {
    let (dx, dz) = (to.0 - from.0, to.1 - from.1);
    let (mut x, mut z) = (from.0 >> 8, from.1 >> 8);
    let (ex, ez) = (to.0 >> 8, to.1 >> 8);
    let (sx, sz) = (dx.signum(), dz.signum());
    let (ax, az) = (dx.abs(), dz.abs());
    // which side of the cell comes first, without a division
    let mut tx = if dx > 0 { 256 - (from.0 & 255) } else { from.0 & 255 } * az;
    let mut tz = if dz > 0 { 256 - (from.1 & 255) } else { from.1 & 255 } * ax;
    for _ in 0..(ex - x).abs() + (ez - z).abs() {
        if (tx < tz && x != ex) || z == ez {
            x += sx;
            tx += az << 8;
        } else {
            z += sz;
            tz += ax << 8;
        }
        if open.get((z * N as i32 + x) as usize).is_none_or(|o| *o == 0) {
            return false;
        }
    }
    true
}
/// The part of a fire that is seen from a point on the ground, 0..256.
fn seen_from(open: &[u8], f: &Fire, x: i32, z: i32) -> i32 {
    let (fx, fz) = (f.p[0] >> 8, f.p[2] >> 8);
    let (px, pz) = (x >> 8, z >> 8);
    // a point at the foot of a wall belongs to the side that the light comes from
    let to = (px + (fx - px).signum() * 6, pz + (fz - pz).signum() * 6);
    if !f.soft {
        return if free(open, (fx, fz), to) { 256 } else { 0 };
    }
    let (dx, dz) = (fx - px, fz - pz);
    let m = dx.abs().max(dz.abs()).max(1);
    let (ox, oz) = (-dz * 44 / m, dx * 44 / m);
    [(0, 0), (ox, oz), (-ox, -oz)].iter().map(|o| free(open, (fx + o.0, fz + o.1), to) as i32 * 85).sum::<i32>() + 1
}

struct Lights<'a> {
    all: &'a [Fire],
    len: &'a [u16; 2048],
}
impl Lights<'_> {
    /// Light of the fires at `p` on a `side`; `part`: how much of each fire is seen there, 0..256.
    fn on(&self, p: [i32; 3], side: &Side, part: &[i32; FIRES], ambient: i32) -> Lum {
        let mut o = Lum { l: ambient * LEVEL, u: 0, v: 0 };
        for (f, part) in self.all.iter().zip(part) {
            let a = if *part == 0 { 0 } else { reaches(f, p[0], p[2]) * part >> 8 };
            if a == 0 {
                continue;
            }
            let d = [0, 1, 2].map(|i| (f.p[i] - p[i]) >> 8);
            let len = self.len[((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) >> 11).clamp(0, 2047) as usize] as i32;
            let to = |n: &[i32; 3]| (d[0] * n[0] + d[1] * n[1] + d[2] * n[2]) * 256 / len.max(1);
            let straight = to(&side.0[0]);
            if straight <= 0 {
                o.l += a * 24;
                continue;
            }
            o.l += a * (70 + (186 * straight >> 8)) * 220 >> 8;
            o.u += a * to(&side.0[1]) >> 6;
            o.v += a * to(&side.0[2]) >> 6;
        }
        o
    }
}

/// The camera over a place.
fn over(e: &Engine, x: i32, z: i32, shake: i32) -> Camera {
    let s = if shake > 0 { e.trig.sin(shake * 97) / 14 * shake / 220 } else { 0 };
    Camera { pos: [x + s, q(3850), z - q(2650) + s / 2], yaw: 0, pitch: -605 }
}

/// A number that a cell always has.
fn chance(x: i32, z: i32, seed: u32) -> u32 {
    let h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (z as u32).wrapping_mul(0x85eb_ca6b) ^ seed.wrapping_mul(0xc2b2_ae35);
    let h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h ^ (h >> 13)
}

/// What a cell looks like.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Unknown,
    Floor,
    /// Wall with floor all around it.
    Pillar,
    Wall,
}
fn look(g: &Game, x: i32, z: i32) -> Look {
    if !(0..N as i32).contains(&x) || !(0..N as i32).contains(&z) || g.map.seen[at(x, z)] == 0 {
        return Look::Unknown;
    }
    if g.map.open[at(x, z)] != 0 {
        return Look::Floor;
    }
    if (-1..=1).all(|a| (-1..=1).all(|b| (a, b) == (0, 0) || g.map.is_open(x + a, z + b))) { Look::Pillar } else { Look::Wall }
}

pub fn frame(e: &mut Engine, m: &mut Models, g: &Game, cam: &mut (i32, i32)) {
    // it follows softly
    (cam.0, cam.1) = (cam.0 + (g.x - cam.0) / 5, cam.1 + (g.z - cam.1) / 5);
    if (cam.0 - g.x).abs() > 4 * ONE || (cam.1 - g.z).abs() > 4 * ONE {
        *cam = (g.x, g.z);
    }
    let c = over(e, cam.0, cam.1, g.shake);
    (e.sky_top, e.sky_horizon) = ([0; 3], [0; 3]);
    e.begin_frame(&c);
    let place = (g.hero.floor as usize - 1) / 4 % 4;
    m.enter(place);
    m.burn_until(g.time);

    // the ember goes with the hero, at his shoulder
    let a = g.time * 3 / 2;
    let ember = [g.x - q(330) + e.trig.sin(a) * 2 / 7, q(1130) + e.trig.sin(a * 2) / 4, g.z + q(60) + e.trig.cos(a) * 2 / 7];
    // a flame is never still
    let flicker = 246 + e.trig.sin(g.time) / 1900 + e.trig.sin(g.time * 3) / 3000;
    let mut fires = [Fire::default(); FIRES];
    fires[0] = Fire { p: [ember[0], q(1300), ember[2]], reach: g.light() + ONE * 9 / 10, power: flicker, soft: true };
    let mut n = 1;
    for (i, p) in g.props.iter().enumerate().filter(|(_, p)| !p.gone && p.what == Thing::Brazier { lit: true }) {
        let (x, z) = middle(p.cell as usize);
        if n < FIRES && (x - cam.0).abs() < 9 * ONE && (z - cam.1).abs() < 9 * ONE {
            fires[n] = Fire { p: [x, q(1000), z], reach: 3 * ONE, power: 230 + e.trig.sin(g.time * 2 + i as i32 * 999) / 900, soft: false };
            n += 1;
        }
    }
    let fires = &fires[..n];
    let (x0, z0) = ((cam.0 >> 16) - 6, (cam.1 >> 16) - 4);
    let mut cells = [[Look::Unknown; WIDE + 2]; DEEP + 2];
    for (j, row) in cells.iter_mut().enumerate() {
        for (i, c) in row.iter_mut().enumerate() {
            *c = look(g, x0 + i as i32 - 1, z0 + j as i32 - 1);
        }
    }

    // the light at all corners
    let half = ONE / 2;
    let lights = Lights { all: fires, len: &m.len };
    let mut parts = [[[0i32; FIRES]; COLS]; ROWS];
    for j in 0..ROWS {
        for i in 0..COLS {
            // the cells that meet here: one, two or four of them
            let (ia, ib, ja, jb) = ((i + 1) / 2, i / 2 + 1, (j + 1) / 2, j / 2 + 1);
            let around = [cells[ja][ia], cells[ja][ib], cells[jb][ia], cells[jb][ib]];
            let known = around.iter().filter(|c| **c != Look::Unknown).count() as i32;
            if known == 0 {
                (m.floor[j][i], m.tops[j][i]) = (Lum::default(), Lum::default());
                continue;
            }
            let (x, z) = (x0 * ONE + i as i32 * half, z0 * ONE + j as i32 * half);
            let closed = around.iter().filter(|c| **c == Look::Wall).count() as i32;
            let dim = |l: Lum, k: i32| Lum { l: (l.l >> 4) * k >> 4, u: l.u * k >> 8, v: l.v * k >> 8 };
            if closed < 4 {
                for (p, f) in parts[j][i].iter_mut().zip(fires) {
                    *p = if reaches(f, x, z) > 0 { seen_from(&g.map.open, f, x, z) } else { 0 };
                }
                // corners are darker
                m.floor[j][i] = dim(lights.on([x, 0, z], &FLOOR, &parts[j][i], 8), known * 64 * (256 - closed * 34) >> 8);
            }
            if closed > 0 {
                m.tops[j][i] = dim(lights.on([x, WALL / 2, z], &FLOOR, &[150; FIRES], 5), known * 64);
            }
        }
    }

    // the floor
    let skins = &SKINS[place];
    let stone = skins[0].relief();
    for j in (0..ROWS - 1).rev() {
        let row = &cells[j / 2 + 1];
        let mask = (0..WIDE).filter(|&i| matches!(row[i + 1], Look::Floor | Look::Pillar)).fold(0u64, |a, i| a | 3 << (2 * i));
        let edge = |j: usize| {
            let z = z0 * ONE + j as i32 * half;
            Edge { y: 0, z, v: -(z * TEXELS), light: &[] }
        };
        let (far, near) = (Edge { light: &m.floor[j + 1], ..edge(j + 1) }, Edge { light: &m.floor[j], ..edge(j) });
        e.strip(x0 * ONE, half, TEXELS / 2, x0 * TEXELS, &far, &near, mask, &stone, &m.tones[0], false);
    }

    // what lies on it: light first, then shadows
    figures(e, m, g, fires, ember, &cells, (x0, z0), Pass::Shadow);

    // walls, from far to near; in a row those at the sides first
    let (stone, top) = (skins[1].relief(), skins[2].relief());
    let heights = [WALL, WALL / 2, 0];
    for j in (0..DEEP).rev() {
        let z = (z0 + j as i32) * ONE;
        let wall = |i: usize| cells[j + 1][i + 1] == Look::Wall;
        let is = |c: Look| matches!(c, Look::Floor | Look::Pillar);
        for k in 0..WIDE {
            // 0, 12, 1, 11 ...
            let i = if k % 2 == 0 { k / 2 } else { WIDE - 1 - k / 2 };
            if !wall(i) {
                continue;
            }
            let x = (x0 + i as i32) * ONE;
            let (side, x, col, seen) = if x > c.pos[0] { (&LEFT, x, 2 * i, is(cells[j + 1][i])) } else { (&RIGHT, x + ONE, 2 * i + 2, x + ONE < c.pos[0] && is(cells[j + 1][i + 2])) };
            if !seen {
                continue;
            }
            for a in [1, 0] {
                for b in 0..2 {
                    let corner = |a: usize, b: usize| {
                        let r = 2 * j + a;
                        let z = z + a as i32 * half;
                        let mut light = m.lights(fires).on([x, heights[b], z], side, &parts[r][col], 7);
                        light.l = light.l * [9, 8, 5][b] >> 3;
                        Corner { p: [x, heights[b], z], u: z * TEXELS * side.0[1][2], v: (WALL - heights[b]) * TEXELS, light }
                    };
                    e.relief(&[corner(a, b), corner(a + 1, b), corner(a + 1, b + 1), corner(a, b + 1)], &stone, &m.tones[1]);
                }
            }
        }
        let mask = (0..WIDE).filter(|&i| wall(i)).fold(0u64, |a, i| a | 3 << (2 * i));
        for h in [1, 0] {
            let z = z + h as i32 * half;
            let (far, near) = (Edge { y: WALL, z: z + half, v: -((z + half) * TEXELS), light: &m.tops[2 * j + h + 1] }, Edge { y: WALL, z, v: -(z * TEXELS), light: &m.tops[2 * j + h] });
            e.strip(x0 * ONE, half, TEXELS / 2, x0 * TEXELS, &far, &near, mask, &top, &m.tones[2], true);
        }
        let mask = (0..WIDE).filter(|&i| wall(i) && is(cells[j][i + 1])).fold(0u64, |a, i| a | 3 << (2 * i));
        if mask != 0 {
            let mut light = [[Lum::default(); COLS]; 3];
            for (b, row) in light.iter_mut().enumerate() {
                for (i, l) in row.iter_mut().enumerate() {
                    // only corners of a front that is drawn
                    if (mask << 1 | mask) >> i & 1 != 0 {
                        *l = m.lights(fires).on([(x0 * 2 + i as i32) * half, heights[b], z], &FRONT, &parts[2 * j][i], 8);
                        l.l = l.l * [9, 8, 5][b] >> 3;
                    }
                }
            }
            for b in 0..2 {
                let edge = |b: usize| Edge { y: heights[b], z, v: (WALL - heights[b]) * TEXELS, light: &[] };
                e.strip(x0 * ONE, half, TEXELS / 2, x0 * TEXELS, &Edge { light: &light[b], ..edge(b) }, &Edge { light: &light[b + 1], ..edge(b + 1) }, mask, &stone, &m.tones[1], true);
            }
        }
    }
    figures(e, m, g, fires, ember, &cells, (x0, z0), Pass::Body);
}

impl Models {
    fn lights<'a>(&'a self, all: &'a [Fire]) -> Lights<'a> {
        Lights { all, len: &self.len }
    }
}

/// All that stands on the floor: once for its light and shadow on the ground, once for itself.
#[allow(clippy::too_many_arguments)]
fn figures(e: &mut Engine, m: &mut Models, g: &Game, fires: &[Fire], ember: [i32; 3], cells: &[[Look; WIDE + 2]; DEEP + 2], corner: (i32, i32), pass: Pass) {
    let place = (g.hero.floor as usize - 1) / 4 % 4;
    // the light for a figure: the ember, and the best of the fires or a little from the front
    let figure = |e: &mut Engine, x: i32, z: i32, least: i32| -> (i32, [Lamp; 2], [i32; 3]) {
        let from = |f: &Fire| if free(&g.map.open, (f.p[0] >> 8, f.p[2] >> 8), (x >> 8, z >> 8)) { reaches(f, x, z) * 104 >> 8 } else { 0 };
        let first = Lamp { at: [fires[0].p[0], q(1500), fires[0].p[2] - q(250)], power: from(&fires[0]) };
        let best = fires[1..].iter().map(|f| Lamp { at: f.p, power: from(f) }).max_by_key(|l| l.power).filter(|l| l.power > 12);
        let sun = match best { Some(b) if b.power > first.power => [b.at[0], q(2400), b.at[2]], _ => [fires[0].p[0], q(2500), fires[0].p[2]] };
        let eye = Lamp { at: [x + q(1500), q(3500), z - q(3000)], power: 26 };
        let _ = e;
        (least + (first.power / 9), [first, best.unwrap_or(eye)], sun)
    };
    macro_rules! stand {
        ($x:expr, $z:expr, $base:expr, $least:expr) => {{
            let (ambient, lamps, sun) = figure(e, $x, $z, $least);
            Figure { base: $base, e, m, pass, sun, ambient, lamps, rim: 26, gloss: 0, ghost: false, detail: CLOTH }
        }};
    }
    let in_sight = |x: i32, z: i32| (0..N as i32).contains(&(x >> 16)) && (0..N as i32).contains(&(z >> 16)) && g.map.seen[at(x >> 16, z >> 16)] & 2 != 0;
    const PILLARS: [[Rgb; 2]; 4] = [[[178, 154, 130], [150, 130, 114]], [[134, 136, 98], [104, 126, 58]], [[128, 160, 200], [214, 230, 246]], [[150, 84, 74], [112, 66, 64]]];

    // the stones themselves
    for (j, row) in cells.iter().enumerate() {
        for (i, c) in row.iter().enumerate() {
            let (x, z) = (corner.0 + i as i32 - 1, corner.1 + j as i32 - 1);
            if !matches!(c, Look::Floor | Look::Pillar) || i == 0 || j == 0 || i > WIDE || j > DEEP {
                continue;
            }
            let (a, b) = (x * ONE + ONE / 2, z * ONE + ONE / 2);
            if *c == Look::Pillar {
                // its own cell is closed to the light: ask in front of it
                let near = |f: i32, p: i32| p + (f - p).signum() * q(560);
                let (lx, lz) = (near(fires[0].p[0], a), near(fires[0].p[2], b));
                let mut f = stand!(lx, lz, Mat::IDENT.at([a, 0, b]), 12);
                if pass == Pass::Body {
                    let [c, t] = PILLARS[place];
                    f.rim = 8;
                    f.of(STONY, 0).part(&art::PILLAR, [0, 0, 0], [c, t, c, c]);
                }
                continue;
            }
            // small things at the walls
            let h = chance(x, z, g.hero.seed ^ g.hero.floor as u32);
            let beside = [(1, 0), (-1, 0), (0, 1)].into_iter().find(|&(dx, dz)| cells[(j as i32 + dz) as usize][(i as i32 + dx) as usize] == Look::Wall);
            let Some((dx, dz)) = beside.filter(|_| h % 100 < 24 && g.props.iter().all(|p| p.cell as usize != at(x, z))) else { continue };
            let (px, pz) = (a + dx * q(300) + dz * ((h >> 8 & 255) as i32 - 128) * 90, b + dz * q(300) + dx * ((h >> 8 & 255) as i32 - 128) * 90);
            let turn = Mat::rot_y(&e.trig, (h >> 16) as i32 & 4095).at([px, 0, pz]);
            let mut f = stand!(px, pz, turn, 12);
            f.rim = 8;
            let base = f.base;
            match (h >> 4 & 3, place) {
                (0, _) => f.of(BONE, 6).solid(&art::BONES, &base, [[206, 194, 166], DARK, DARK, DARK]),
                (1, 1) | (2, 1) => {
                    let c = if h & 1 == 0 { [110, 240, 180] } else { [240, 140, 90] };
                    let shine = if h & 1 == 0 { GREEN } else { FIRE };
                    f.ambient = 70;
                    f.of(CLOTH, 20).solid(&art::MUSHROOMS, &base, [c, [214, 210, 180], c, c]);
                    f.ground(700, 0, ROUND, shine, -58);
                    f.flare([0, 110, 0], 300, shine, -66);
                }
                (1, 2) | (2, 2) => {
                    f.ambient = 46;
                    f.of(BONE, 90).solid(&art::CRYSTALS, &base, four([120, 200, 255]));
                    f.ground(600, 0, ROUND, BLUE, -62);
                }
                (1, 3) => {
                    f.of(STONY, 60).solid(&art::CRYSTALS, &base, four([120, 40, 44]));
                    f.ground(560, 0, ROUND, FIRE, -60);
                }
                _ => {
                    let c = PILLARS[place][0];
                    f.of(STONY, 0).solid(&art::ROCK, &base, four(blend(c, [80, 76, 76], 90)));
                }
            }
        }
    }

    for (n, p) in g.props.iter().enumerate() {
        let c = p.cell as usize;
        let (x, z) = middle(c);
        if p.gone || g.map.seen[c] == 0 || (x - g.x).abs() > 9 * ONE || (z - g.z).abs() > 10 * ONE {
            continue;
        }
        let mut f = stand!(x, z, Mat::IDENT.at([x, 0, z]), 16);
        f.rim = 14;
        match p.what {
            Thing::Chest { open, .. } => {
                f.base = Mat::rot_y(&f.e.trig, 2048).at([x, 0, z]);
                chest(&mut f, if open { 1150 } else { 0 }, [168, 106, 50], [240, 190, 76]);
                if !open {
                    f.flare([0, 200, 170], 170, GOLD, -60);
                }
            }
            Thing::Urn => f.of(STONY, 26).part(&art::URN, [0, 0, 0], [[186, 112, 78], [60, 90, 120], DARK, DARK]),
            Thing::Brazier { lit } => {
                f.of(METAL, 20).part(&art::BRAZIER, [0, 0, 0], [[112, 106, 116], [150, 120, 80], if lit { [255, 130, 40] } else { [50, 44, 46] }, DARK]);
                if lit {
                    f.flame([0, 340, 0], 210, 300, n & 1 != 0, FIRE);
                    f.flame([0, 350, -40], 130, 210, n & 1 == 0, FIRE);
                    f.flare([0, 520, 0], 1000, FIRE, -74);
                }
            }
            Thing::Spikes => {
                f.of(METAL, 0).part(&art::HOLES, [0, 0, 0], [[96, 92, 100], [8, 6, 8], DARK, DARK]);
                // they shake before they come
                let ms = (g.time + n as i32 * 370) % 2400;
                let up = if g.spikes_up(n) { (ms - 1500) * 4 } else if ms < 200 { (200 - ms) * 5 } else if ms > 1250 { 160 } else { 0 }.clamp(0, 1000);
                if up > 0 {
                    let k = up * 16384 / 1000;
                    f.of(METAL, 50).put(&art::SPIKES, [0, 4, 0], Mat { r: [[16384, 0, 0], [0, k, 0], [0, 0, 16384]], t: [0; 3] }, four([206, 210, 226]));
                }
            }
            Thing::Gate => {
                let shut = g.boss.is_some();
                f.of(STONY, 0).part(&art::GATE, [0, 0, 0], [PILLARS[place][0], if shut { [150, 30, 30] } else { [255, 190, 90] }, DARK, DARK]);
                let shine = if shut { RED } else { FIRE };
                f.ground(1100, 0, ROUND, shine, -50);
                if pass == Pass::Body {
                    // a whirl of light between the pillars
                    for (k, (r, detail)) in [(q(520), &m.flame), (q(470), &DETAIL[CIRCLE]), (q(330), &DETAIL[CIRCLE]), (q(560), &DETAIL[ROUND])].into_iter().enumerate() {
                        if shut && k == 0 {
                            continue;
                        }
                        let t = if k == 3 { 0 } else { g.time * (if k % 2 == 0 { 2 } else { -3 }) / (k as i32 + 1) };
                        let (s, c) = (sc_3d::mesh::mulq(r, e.trig.sin(t)), sc_3d::mesh::mulq(r, e.trig.cos(t)));
                        let one = |a: i32, b: i32| [x + a, q(560) + b, z];
                        e.glow([one(-c - s, c - s), one(c - s, c + s), one(c + s, s - c), one(s - c, -c - s)], detail, [[0, 0], [63, 0], [63, 63], [0, 63]], &m.shines[shine], if shut { -50 } else { -26 }, false);
                    }
                }
            }
        }
    }

    for d in g.drops.iter().filter(|d| in_sight(d.x, d.z)) {
        let mut f = stand!(d.x, d.z, Mat::IDENT.at([d.x, 0, d.z]), 34);
        drop(&mut f, d);
    }
    for o in g.mobs.iter() {
        // ghosts are seen in the walls too
        if in_sight(o.x, o.z) || o.kind == mob::GHOST && reaches(&fires[0], o.x, o.z) > 40 || o.kind == mob::SHADE {
            let mut f = stand!(o.x, o.z, Mat::rot_y(&e.trig, o.dir).at([o.x, 0, o.z]), 18);
            monster(&mut f, o);
        }
    }

    // wounds and safety blink
    if g.safe % 120 < 80 || g.hero.hp <= 0 {
        let dir = if g.spin > 0 { g.time * 9 } else { g.dir };
        let swing = if g.spin > 0 || g.dash > 0 { 200 } else if g.swing > 0 { g.swing * 256 / g.stats.swing.max(1) } else { 0 };
        let mut f = stand!(g.x, g.z, Mat::rot_y(&e.trig, dir).at([g.x, 0, g.z]), 30);
        // his own ember lights him from the side of the eye
        f.lamps[0] = Lamp { at: [ember[0] - q(300), q(1700), ember[2] - q(900)], power: 86 };
        f.rim = 34;
        hero(&mut f, g.hero.class, &g.hero.worn, g.step, swing, g.time);
    }
    let skill = |k: usize| if g.cool[k] > 0 { SKILL_COOL[k] - g.cool[k] } else { 99_999 };
    if pass == Pass::Shadow {
        for s in g.shots.iter().filter(|s| in_sight(s.x, s.z)) {
            flat(e, [s.x, 0, s.z], q(800), 0, &DETAIL[ROUND], &m.shines[if s.ours { BLUE } else { RED }], -36);
        }
        if g.hero.class != WARRIOR {
            // the frost goes out in a ring, the leap leaves a round of fire
            for (k, shine, far) in [(1, BLUE, 3400), (0, FIRE, 1900)] {
                let t = skill(k);
                if t < 450 {
                    let r = q(300 + (far - 300) * t / 450);
                    flat(e, [g.x, 0, g.z], r, t, &DETAIL[CIRCLE], &m.shines[shine], -t / 6);
                    flat(e, [g.x, 0, g.z], r, 0, &DETAIL[ROUND], &m.shines[shine], -40 - t / 6);
                }
            }
        }
        return;
    }

    // light over all: the way of a blow, shots, sparks, the ember itself
    if g.hero.class == WARRIOR {
        let reach = q(if g.hero.has(crate::game::power::REACH) { 1900 } else { 1400 });
        let ring = &DETAIL[CIRCLE];
        // a quarter of a ring in the air, `a` its middle
        let mut arc = |a: i32, r: i32, shine: usize, dim: i32| {
            let one = |a: i32, r: i32| [g.x + sc_3d::mesh::mulq(r, e.trig.sin(a)), q(560), g.z + sc_3d::mesh::mulq(r, e.trig.cos(a))];
            e.glow([one(a, 0), one(a - 512, r), one(a, r * 181 / 128), one(a + 512, r)], ring, [[32, 32], [32, 0], [63, 0], [63, 32]], &m.shines[shine], dim, false);
        };
        let shine = g.hero.worn[0].map_or(BLUE, |i| [BLUE, BLUE, GOLD, FIRE][i.rarity as usize & 3]);
        if g.spin > 0 {
            for k in 0..4 {
                arc(g.time * 9 + k * 1024, reach * 12 / 10, FIRE, -12 - k * 16);
            }
        } else if g.swing > 0 {
            let t = g.swing * 256 / g.stats.swing.max(1);
            if (50..200).contains(&t) {
                let a = g.dir + 700 - (t - 50) * 9;
                arc(a, reach, shine, -10 - (t - 50) / 3);
                arc(a + 500, reach, shine, -60 - (t - 50) / 3);
            }
        }
        if g.dash > 0 {
            for k in 1..6 {
                let back = |v: i32| sc_3d::mesh::mulq(q(k * 190), v);
                e.flare([g.x - back(e.trig.sin(g.dir)), q(500), g.z - back(e.trig.cos(g.dir))], [q(420), q(560)], 0, &DETAIL[ROUND], [0, 0, 63, 63], &m.shines[FIRE], -30 - k * 12);
            }
        }
    }
    for s in g.shots.iter().filter(|s| in_sight(s.x, s.z)) {
        let shine = &m.shines[if s.ours { BLUE } else { RED }];
        for k in 0..5 {
            let p = [s.x - s.v.0 * k, q(520), s.z - s.v.1 * k];
            let r = q(250 - k * 34);
            e.flare(p, [r, r], 0, &DETAIL[ROUND], [0, 0, 63, 63], shine, if k == 0 { 20 } else { -k * 18 });
        }
        let base = Mat::rot_y(&e.trig, heading(s.v.0, s.v.1)).mul(&Mat::rot_x(&e.trig, 1024)).at([s.x, q(520), s.z]);
        let mut f = Figure { base, e, m, pass, sun: ember, ambient: 90, lamps: [Lamp::default(); 2], rim: 0, gloss: 0, ghost: false, detail: CLOTH };
        f.shining(&art::GEM, &base, four(if s.ours { [200, 240, 255] } else { [255, 190, 130] }));
    }
    const SPARKS: [usize; 7] = [FIRE, RED, BLUE, GOLD, VIOLET, GOLD, GREEN];
    for s in g.sparks.iter() {
        let r = q(50 + s.life.min(400) / 4);
        e.flare(s.p, [r, r], 0, &DETAIL[ROUND], [0, 0, 63, 63], &m.shines[SPARKS[s.color as usize % 7]], if s.color == 5 { -40 } else { 10 });
    }
    let left = (g.hero.ember * 256 / crate::game::EMBER).clamp(0, 256);
    if left > 0 {
        let r = q(70 + left / 4) + e.trig.sin(g.time * 5) / 14;
        e.flare(ember, [q(150 + left / 3), q(260 + left / 2)], q(200 + left / 3), &m.flame, [1, 0, 62, 63], &m.shines[FIRE], -40);
        e.flare(ember, [r, r], 0, &DETAIL[ROUND], [0, 0, 63, 63], &m.shines[GOLD], 30);
        e.flare(ember, [r * 5, r * 5], 0, &DETAIL[ROUND], [0, 0, 63, 63], &m.shines[FIRE], -72);
    }
}

/// By the fire at home: somebody of `class` in an old hall under the stars.
pub fn camp(e: &mut Engine, m: &mut Models, class: u8, worn: &[Option<Item>], time: i32) {
    (e.sky_top, e.sky_horizon, e.horizon) = ([5, 7, 26], [52, 34, 62], 104);
    let cam = Camera { pos: [0, q(1250), q(-2600)], yaw: 0, pitch: -110 };
    e.begin_frame(&cam);
    m.enter(0);
    m.burn_until(time);
    heaven(e, time);

    let flicker = 250 + e.trig.sin(time * 2) / 1300 + e.trig.sin(time * 5) / 2000;
    let hearth = [q(820), 0, q(420)];
    let fires = [Fire { p: [hearth[0], q(700), hearth[2]], reach: 9 * ONE / 2, power: flicker, soft: false }];
    let (half, x0) = (ONE / 2, -6);
    let z = |j: usize| q(-1650) + j as i32 * half;
    const LINES: usize = 17;
    for j in 0..LINES {
        for i in 0..COLS {
            let l = m.lights(&fires).on([x0 * ONE + i as i32 * half, 0, z(j)], &FLOOR, &[256; FIRES], 5);
            // far away it is lost in the night
            let k = (LINES - 1 - j).min(5) as i32 * 51;
            m.floor[j][i] = Lum { l: (l.l >> 4) * k >> 4, u: l.u * k >> 8, v: l.v * k >> 8 };
        }
    }
    let stone = SKINS[0][0].relief();
    for j in (0..LINES - 1).rev() {
        let (far, near) = (Edge { y: 0, z: z(j + 1), v: -(z(j + 1) * TEXELS), light: &m.floor[j + 1] }, Edge { y: 0, z: z(j), v: -(z(j) * TEXELS), light: &m.floor[j] });
        e.strip(x0 * ONE, half, TEXELS / 2, x0 * TEXELS, &far, &near, u64::MAX, &stone, &m.tones[0], false);
    }
    for pass in [Pass::Shadow, Pass::Body] {
        let fire = Lamp { at: [hearth[0], q(620), hearth[2] - q(500)], power: 96 * flicker >> 8 };
        let moon = Lamp { at: [q(-6000), q(7000), q(-3000)], power: 26 };
        for (x, z, k) in [(-1900, 2900, 1), (1900, 3000, 0), (-2100, 900, 2), (2250, 1200, 3)] {
            let base = Mat::rot_y(&e.trig, k * 1100).at([q(x), 0, q(z)]);
            let mut f = Figure { e, m, base, pass, sun: [hearth[0], q(3000), hearth[2]], ambient: 8, lamps: [Lamp { power: 74, ..fire }, moon], rim: 10, gloss: 0, ghost: false, detail: STONY };
            f.solid(&art::COLUMN, &base, four([170, 148, 128]));
        }
        let mut f = Figure { e, m, base: Mat::IDENT.at(hearth), pass, sun: [q(-600), q(4000), q(-2000)], ambient: 20, lamps: [Lamp { at: [hearth[0], q(500), hearth[2]], power: 90 }, moon], rim: 8, gloss: 0, ghost: false, detail: STONY };
        if pass == Pass::Shadow {
            f.ground(1500, 0, ROUND, FIRE, -30);
        } else {
            for k in 0..7 {
                let a = k * 585;
                let at = [f.e.trig.sin(a) * 300 / 16384, 0, f.e.trig.cos(a) * 300 / 16384];
                let turn = Mat::rot_y(&f.e.trig, a * 3);
                f.of(STONY, 0).put(&art::ROCK, at, turn, four([134, 122, 116]));
            }
            for a in [300, 1700, 2900] {
                let turn = Mat::rot_y(&f.e.trig, a).mul(&Mat::rot_z(&f.e.trig, 160));
                f.of(WOOD, 0).put(&art::LOG, [0, 70, 0], turn, four([124, 78, 46]));
            }
            f.flame([-60, 60, 60], 230, 330, true, FIRE);
            f.flame([50, 50, 0], 260, 440, false, FIRE);
            f.flame([0, 50, -70], 160, 260, true, FIRE);
            f.flare([0, 300, 0], 1300, FIRE, -66);
            // sparks go up
            for k in 0..9 {
                let t = (time + k * 347) % 3000;
                let x = f.e.trig.sin(time / 2 + k * 900) * 90 / 16384 + (k * 53 % 160) - 80;
                f.flare([x, 200 + t * 2 / 5, 0], 34, FIRE, 40 - t / 30);
            }
        }
        let turn = 2048 + e.trig.sin(time / 3) / 24 + 60;
        let base = Mat::rot_y(&e.trig, turn).at([q(-180), 0, 0]);
        let mut f = Figure { e, m, base, pass, sun: [hearth[0], q(2600), hearth[2]], ambient: 24, lamps: [fire, Lamp { at: [q(-2500), q(3000), q(-3000)], power: 44 }], rim: 40, gloss: 0, ghost: false, detail: CLOTH };
        hero(&mut f, class, worn, 0, if time % 4000 < 500 { time % 4000 * 256 / 500 } else { 0 }, time);
    }
}

/// Stars, the moon and the hills before them.
fn heaven(e: &mut Engine, time: i32) {
    let (w, h, k) = (e.w as i32, e.h as i32, (240 / e.w) as i32);
    for n in 0..90u32 {
        let r = chance(n as i32, 7, 99);
        let (x, y) = ((r % 240) as i32 / k, (r >> 10) as i32 % 120 / k);
        let b = 90 + (r >> 20 & 127) as i32 + e.trig.sin(time * 2 + n as i32 * 700) / 420;
        let b = b.clamp(40, 255) as u8;
        e.pixel(x, y, rgb(b, b, (b as u16 * 9 / 8).min(255) as u8));
    }
    // a thin moon
    let (mx, my, r) = (46 / k, 62 / k, 13 / k);
    for y in -r..=r {
        for x in -r..=r {
            if x * x + y * y <= r * r && (x + 5 / k).pow(2) + (y + 3 / k).pow(2) > r * r * 9 / 10 {
                e.pixel(mx - x, my + y, rgb(236, 232, 206));
            }
        }
    }
    let ground = h * 140 / 320;
    for x in 0..w {
        let a = x * k;
        for (c, base, one, two) in [(rgb(30, 22, 48), 26, 13, 31), (rgb(16, 12, 28), 12, 21, 47)] {
            let top = (base + e.trig.sin(a * one + base * 90) / 1100 + e.trig.sin(a * two) / 2600) / k;
            e.rect(x, ground - top.max(0), 1, top.max(0) + 4, c);
        }
    }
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

    fn shoot(e: &Engine, name: &str) {
        let Ok(d) = std::env::var("SHOTS") else { return };
        let mut f = std::fs::File::create(format!("{d}/{name}.ppm")).unwrap();
        write!(f, "P6 240 320 255\n").unwrap();
        let k = 240 / e.w;
        let px: Vec<u8> = (0..320 * 240).flat_map(|i| { let p = e.fb[i / 240 / k * e.w + i % 240 / k]; [(p >> 11 << 3) as u8, (p >> 5 << 2) as u8, (p << 3) as u8] }).collect();
        f.write_all(&px).unwrap();
    }

    /// Pictures of all that lives below, into the folder `SHOTS`.
    #[test]
    fn a_gallery() {
        // SAFETY: as in the app: all-zero is valid for the engine.
        let mut e = unsafe { Box::from_raw(std::alloc::alloc_zeroed(std::alloc::Layout::new::<Engine>()) as *mut Engine) };
        e.init();
        // SAFETY: numbers only.
        let mut m = unsafe { Box::from_raw(std::alloc::alloc_zeroed(std::alloc::Layout::new::<Models>()) as *mut Models) };
        m.build(&mut e);
        let mut g = crate::game::tests::game();
        for half in [true, false] {
            for (class, pose) in [(WARRIOR, 1000), (WARRIOR, 4200), (MAGE, 1000), (MAGE, 4300)] {
                e.set_size(half);
                camp(&mut e, &mut m, class, &[None; 6], pose);
                shoot(&e, &format!("camp{class}{}{}", (pose > 4000) as u8, half as u8));
            }
        }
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
                frame(&mut e, &mut m, &g, &mut cam);
                assert!(e.drawn > 300);
                shoot(&e, &format!("view{shot}{}", half as u8));
            }
        }
        
    }
}
