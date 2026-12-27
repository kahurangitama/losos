//! Allocation-free RGB666 user interface. A retained command list is built once
//! after input, then drawn over each map scanline. All actions use Controller keys.
use crate::{
    input::{Controller, Menu},
    render::{self, rgb},
    text::Lang,
    *,
};
use core::fmt::{self, Write};
#[path = "ui_font.rs"]
mod font;
#[path = "ui_font_uk.rs"]
mod font_uk;
#[path = "ui_art.rs"]
mod art;
const ART: &[u8] = include_bytes!("../assets/ui-art.a4");
const ATLAS: &[u8] = include_bytes!("../assets/ui-font.a4");
const ATLAS_UK: &[u8] = include_bytes!("../assets/ui-font-uk.a4");
/// Labels keep a byte per letter: ASCII, then those of `font_uk::LETTERS` from here.
const UK_FROM: u8 = 128;
fn letter(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8,
        _ => font_uk::LETTERS.iter().position(|&l| l == c).map_or(b'?', |i| UK_FROM + i as u8),
    }
}
/// Width of the cell, its height, bytes per row, the cell itself and how far the next letter is.
fn cell(font: usize, b: u8) -> (usize, usize, usize, &'static [u8], i16) {
    if b >= UK_FROM {
        let (w, h, stride, off, adv) = &font_uk::FONTS[font];
        let j = (b - UK_FROM) as usize;
        return (*w, *h, *stride, &ATLAS_UK[off + j * stride * h..], adv[j] as i16);
    }
    let (w, h, stride, off, adv) = &font::FONTS[font];
    let j = (b - 32) as usize;
    (*w, *h, *stride, &ATLAS[off + j * stride * h..], adv[j] as i16)
}
fn width(font: usize, text: &str) -> i16 {
    text.chars().map(|c| cell(font, letter(c)).4).sum()
}
const MAX: usize = 190;
// Boards in iron, parchment, red cloth.
const INK: u32 = rgb(250, 236, 204);
const MUTED: u32 = rgb(196, 168, 126);
const GOLD: u32 = rgb(255, 219, 104);
const GREEN: u32 = rgb(172, 220, 92);
const RED: u32 = rgb(255, 138, 104);
const NIGHT: u32 = rgb(18, 11, 8);
/// Writing on parchment.
const SEPIA: u32 = rgb(52, 28, 14);
const WINE: u32 = rgb(140, 24, 20);
const _: () = assert!(ATLAS.len() == 95 * (7 * 14 + 8 * 17 + 10 * 22));
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformCommand {
    Save,
    Load,
    Sound,
}
/// Platform storage is deliberately outside the game engine.
pub fn platform_command(c: &Controller, key: char) -> Option<PlatformCommand> {
    if c.menu != Menu::System {
        return None;
    }
    match key {
        '1' => Some(PlatformCommand::Save),
        '2' => Some(PlatformCommand::Load),
        '7' => Some(PlatformCommand::Sound),
        _ => None,
    }
}
#[derive(Clone, Copy, Default)]
struct Rect {
    x: i16,
    y: i16,
    w: i16,
    h: i16,
}
impl Rect {
    fn new(x: i16, y: i16, w: i16, h: i16) -> Self {
        Self { x, y, w, h }
    }
    fn has(self, x: i16, y: i16) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}
#[derive(Clone, Copy)]
struct Label {
    len: u8,
    b: [u8; 40],
}
impl Label {
    fn new(a: fmt::Arguments<'_>) -> Self {
        let mut v = Self { len: 0, b: [0; 40] };
        let _ = v.write_fmt(a);
        v
    }
}
impl Write for Label {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            if self.len as usize == self.b.len() {
                break;
            }
            self.b[self.len as usize] = letter(c);
            self.len += 1
        }
        Ok(())
    }
}
/// Surfaces of the interface.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    /// A window: dark boards in a riveted iron frame.
    Panel,
    /// The strips above and below the map: boards with iron on the side of the map.
    Header,
    Footer,
    /// What can be chosen, and what the keypad is on.
    Board,
    Cloth,
    /// The key of an entry, and of the one the keypad is on.
    Iron,
    IronLit,
    /// What cannot be chosen, and small windows.
    Slot,
    /// To be read.
    Parchment,
}
/// A riveted band 7 wide: `e` across it, `t` along it.
fn iron(e: i16, t: i16) -> u32 {
    let (a, b) = (t % 16 - 8, e - 3);
    if a.abs() <= 1 && b.abs() <= 1 {
        return match a + b {
            ..=-1 => rgb(186, 186, 198),
            0 => rgb(132, 132, 146),
            _ => rgb(34, 33, 40),
        };
    }
    match e {
        0 | 6 => rgb(22, 20, 24),
        1 => rgb(116, 115, 128),
        5 => rgb(56, 54, 63),
        _ => rgb(82, 80, 91),
    }
}
/// Boards of 16 rows, lying.
fn wood(x: i16, y: i16, light: u32, dark: u32) -> u32 {
    let (x, y) = (x as usize + y as usize / 16 * 23, y as usize);
    if y % 16 == 15 {
        return mix(dark, NIGHT, 32);
    }
    mix(dark, light, shade(art::GRAIN, x % art::GRAIN.0, y % art::GRAIN.1) as u32 * 4)
}
/// The first line of `text` that fits into `room` pixels, and the rest.
fn wrap(text: &str, room: i16) -> (&str, &str) {
    let mut cut = 0;
    for (i, _) in text.match_indices(' ').chain([(text.len(), "")]) {
        if cut > 0 && width(0, &text[..i]) > room {
            break;
        }
        cut = i;
    }
    (&text[..cut], text[cut..].trim_start())
}
impl Look {
    /// How much of the corners is cut off.
    fn cut(self) -> i16 {
        match self {
            Look::Header | Look::Footer | Look::Parchment => 0,
            _ => 2,
        }
    }
    /// The colour at `x`, `y` of a surface of `w` by `h`; None outside the cut corners.
    fn at(self, x: i16, y: i16, w: i16, h: i16) -> Option<u32> {
        let (mx, my) = (x.min(w - 1 - x), y.min(h - 1 - y));
        let edge = mx.min(my).min(mx + my - self.cut());
        if edge < 0 {
            return None;
        }
        let down = (y as u32 * 64 / h as u32).min(64);
        let lit = x < 2 || y < 2;
        const GLOW: u32 = rgb(255, 184, 48);
        Some(match self {
            Look::Header if y >= h - 7 => iron(y + 7 - h, mx),
            Look::Footer if y < 7 => iron(y, mx),
            Look::Header | Look::Footer => wood(x, y, rgb(104, 66, 38), rgb(66, 40, 24)),
            Look::Panel => {
                // the corners are held by plates, a little wider than the bands
                let corner = mx < 15 && my < 15;
                match edge {
                    0..=6 if corner && edge != 0 => match (mx, my) {
                        (3..=5, 3..=5) => iron(mx + my - 5, 8),
                        _ if edge == 1 => rgb(132, 131, 145),
                        _ if edge == 6 || mx == 14 || my == 14 => rgb(28, 26, 31),
                        _ => rgb(92, 90, 102),
                    },
                    0..=6 => iron(edge, if mx < my { my } else { mx }),
                    7 => rgb(24, 13, 8),
                    _ => {
                        // darker at the frame
                        let deep = (26 - edge).max(0) as u32 * 2;
                        mix(wood(x, y, rgb(84, 53, 32), rgb(58, 35, 21)), rgb(26, 14, 9), deep)
                    }
                }
            }
            Look::Board => match edge {
                0 => rgb(22, 18, 20),
                1 => if lit { rgb(126, 124, 138) } else { rgb(70, 68, 78) },
                2 => rgb(44, 24, 13),
                _ => wood(x, y, mix(rgb(166, 108, 58), rgb(138, 86, 44), down), mix(rgb(116, 71, 37), rgb(92, 55, 29), down)),
            },
            Look::Cloth => match edge {
                0 => GLOW,
                1 => rgb(78, 74, 84),
                2 => rgb(84, 12, 14),
                _ => mix(rgb(190, 46, 44), rgb(142, 26, 28), down),
            },
            Look::Iron | Look::IronLit => match edge {
                0 => if self == Look::Iron { rgb(22, 18, 20) } else { GLOW },
                1 => if lit { rgb(140, 139, 153) } else { rgb(58, 56, 65) },
                _ => mix(rgb(88, 86, 98), rgb(60, 58, 67), down),
            },
            Look::Slot => match edge {
                0 => rgb(20, 12, 8),
                1 => if lit { rgb(36, 22, 15) } else { rgb(104, 70, 44) },
                _ => rgb(46, 29, 19),
            },
            Look::Parchment => {
                let nail = (mx - 3, my - 3);
                match (edge, nail) {
                    (_, (0, 0)) => rgb(150, 150, 162),
                    (_, (0..=1, 0..=1)) => rgb(46, 42, 48),
                    (0, _) => if (x * 7 + y * 5) % 11 < 3 { rgb(150, 112, 64) } else { rgb(196, 160, 104) },
                    (1, _) => rgb(228, 200, 148),
                    _ => mix(rgb(250, 230, 192), rgb(236, 210, 164), shade(art::GRAIN, y as usize % 64, x as usize % 32) as u32 * 3),
                }
            }
        })
    }
}
/// 0..=15 of an ornament.
fn shade((w, _, at): (usize, usize, usize), x: usize, y: usize) -> u8 {
    ART[at + y * w.div_ceil(2) + x / 2] >> (4 * (x % 2)) & 15
}
/// Signs of what a kingdom has: outline, body and marks with their colours.
type Sign = [((usize, usize, usize), u32); 3];
const EDGE: u32 = rgb(40, 18, 10);
const GOLD_SIGN: Sign = [(art::GOLD_EDGE, EDGE), (art::GOLD_BODY, rgb(255, 200, 62)), (art::GOLD_MARK, rgb(166, 96, 14))];
const WOOD_SIGN: Sign = [(art::WOOD_EDGE, EDGE), (art::WOOD_BODY, rgb(158, 92, 42)), (art::WOOD_MARK, rgb(232, 178, 106))];
const ORE_SIGN: Sign = [(art::ORE_EDGE, EDGE), (art::ORE_BODY, rgb(112, 130, 146)), (art::ORE_MARK, rgb(206, 224, 234))];
const SCIENCE_SIGN: Sign = [(art::SCIENCE_EDGE, EDGE), (art::SCIENCE_BODY, rgb(120, 196, 220)), (art::SCIENCE_MARK, rgb(24, 78, 110))];
const GRAIN_SIGN: Sign = [(art::GRAIN_EDGE, EDGE), (art::GRAIN_BODY, rgb(240, 196, 70)), (art::GRAIN_MARK, rgb(166, 112, 20))];
/// The sign of one of `RESOURCES`.
fn deposit(kind: u8) -> Option<Sign> {
    [None, Some(GRAIN_SIGN), Some(WOOD_SIGN), Some(ORE_SIGN)][kind as usize]
}
#[derive(Clone, Copy)]
enum Op {
    Empty,
    Surface {
        r: Rect,
        look: Look,
    },
    /// `turn`: bit 0 mirrored left to right, bit 1 upside down.
    Art {
        x: i16,
        y: i16,
        art: (usize, usize, usize),
        turn: u8,
        c: u32,
    },
    Fill {
        r: Rect,
        top: u32,
        bottom: u32,
        round: u8,
        alpha: u8,
    },
    Text {
        x: i16,
        y: i16,
        clip: i16,
        c: u32,
        font: u8,
        label: Label,
    },
}
#[derive(Clone, Copy, Default)]
struct Hit {
    r: Rect,
    key: u8,
}
pub struct Screen {
    ops: [Op; MAX],
    len: usize,
    hits: [Hit; 16],
    hit_len: usize,
    width: i16,
    height: i16,
    lang: Lang,
}
#[inline(always)]
fn mix(a: u32, b: u32, k: u32) -> u32 {
    render::blend(a, b, k as i32)
}
/// Nothing to tell: the status line is free for other text.
fn idle(status: &str) -> bool {
    matches!(status, "" | "Ready" | "Your kingdom awaits.")
}
fn tone(status: &str) -> u32 {
    if status.starts_with("Saved") || status.starts_with("Save restored") {
        GREEN
    } else {
        RED
    }
}
impl Screen {
    pub const FONT_BYTES: usize = ATLAS.len() + ATLAS_UK.len();
    pub fn new(g: &Game, c: &Controller, w: usize, h: usize, status: &str) -> Self {
        Self::speaking(Lang::English, g, c, w, h, status)
    }
    /// `status` is given in English.
    pub fn speaking(lang: Lang, g: &Game, c: &Controller, w: usize, h: usize, status: &str) -> Self {
        let mut s = Self {
            ops: [Op::Empty; MAX],
            len: 0,
            hits: [Hit::default(); 16],
            hit_len: 0,
            width: w.min(320) as i16,
            height: h.min(320) as i16,
            lang,
        };
        s.hud(g, c, status);
        if c.menu != Menu::Map {
            s.hit_len = 0;
            s.dialog(g, c, status);
        }
        s
    }
    fn op(&mut self, op: Op) {
        if self.len < MAX {
            self.ops[self.len] = op;
            self.len += 1
        }
    }
    fn fill(&mut self, r: Rect, top: u32, bottom: u32, round: u8, alpha: u8) {
        self.op(Op::Fill {
            r,
            top,
            bottom,
            round,
            alpha,
        })
    }
    fn flat(&mut self, r: Rect, color: u32, round: u8) {
        self.fill(r, color, color, round, 64)
    }
    fn text(&mut self, x: i16, y: i16, clip: i16, font: u8, color: u32, a: fmt::Arguments<'_>) {
        self.op(Op::Text {
            x,
            y,
            clip,
            c: color,
            font,
            label: Label::new(a),
        })
    }
    /// Text with a dark edge, for what stands on boards.
    fn carved(&mut self, x: i16, y: i16, clip: i16, font: u8, color: u32, a: fmt::Arguments<'_>) {
        for (dx, dy) in [(1, 1), (-1, 0), (0, -1)] {
            self.text(x + dx, y + dy, clip + 1, font, NIGHT, a);
        }
        self.text(x, y, clip, font, color, a);
    }
    fn surface(&mut self, r: Rect, look: Look) {
        self.op(Op::Surface { r, look })
    }
    fn art(&mut self, x: i16, y: i16, art: (usize, usize, usize), turn: u8, c: u32) {
        self.op(Op::Art { x, y, art, turn, c })
    }
    fn sign(&mut self, x: i16, y: i16, sign: Sign) {
        for (art, c) in sign {
            self.art(x, y, art, 0, c)
        }
    }
    /// A glossy bar, `full` pixels of it.
    fn bar(&mut self, r: Rect, full: i16, c: u32) {
        self.flat(r, NIGHT, 4);
        self.flat(Rect::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2), rgb(74, 50, 34), 3);
        let on = Rect::new(r.x + 1, r.y + 1, full.min(r.w - 2), r.h - 2);
        self.fill(on, c, mix(c, NIGHT, 20), 3, 64);
        self.fill(Rect::new(on.x + 2, on.y + 1, on.w - 4, 1), INK, INK, 0, 40);
    }
    /// At the right of a row: the sign and how much of it.
    fn price(&mut self, r: Rect, sign: Sign, enabled: bool, a: fmt::Arguments<'_>) {
        self.sign(r.x + r.w - 70, r.y + (r.h - 13) / 2, sign);
        self.text(r.x + r.w - 54, r.y + (r.h - 14) / 2, r.x + r.w - 3, 0, if enabled { GOLD } else { MUTED }, a);
    }
    fn hit_key(&mut self, r: Rect, key: u8) {
        if self.hit_len < self.hits.len() {
            self.hits[self.hit_len] = Hit { r, key };
            self.hit_len += 1
        }
    }
    /// Entries that can be chosen now, in the order they are listed.
    pub fn entries(&self) -> usize {
        self.hit_len
    }
    pub fn entry(&self, i: usize) -> Option<char> {
        self.hits[..self.hit_len].get(i).map(|h| h.key as char)
    }
    /// The entry an arrow key leads to from entry `i`; up and down wrap around.
    pub fn step(&self, i: usize, dx: i16, dy: i16) -> usize {
        let hits = &self.hits[..self.hit_len];
        let Some(from) = hits.get(i) else { return 0 };
        let centre = |h: &Hit| (h.r.x + h.r.w / 2, h.r.y + h.r.h / 2);
        let (x, y) = centre(from);
        let mut best = (i16::MAX, i);
        let mut wrap = (0, i);
        for (j, h) in hits.iter().enumerate() {
            let (a, b) = centre(h);
            let along = (a - x) * dx + (b - y) * dy;
            let aside = ((a - x) * dy).abs() + ((b - y) * dx).abs();
            if along > 0 {
                best = best.min((along + 3 * aside, j));
            } else if dy != 0 && along < 0 {
                wrap = wrap.min((along + 3 * aside, j));
            }
        }
        if best.0 < i16::MAX {
            best.1
        } else {
            wrap.1
        }
    }
    /// Shows the entry the keypad is on.
    pub fn focus(&mut self, i: usize) {
        let Some(Hit { r, .. }) = self.hits[..self.hit_len].get(i).copied() else {
            return;
        };
        for op in &mut self.ops[..self.len] {
            let Op::Surface { r: at, look } = op else { continue };
            if r.has(at.x, at.y) && r.has(at.x + at.w - 1, at.y + at.h - 1) {
                *look = match look {
                    Look::Board => Look::Cloth,
                    Look::Iron => Look::IronLit,
                    _ => continue,
                };
            }
        }
    }
    /// Labels of the two soft keys, at the edges they are under.
    fn soft_keys(&mut self, left: &str, right: &str) {
        let (left, right) = (self.lang.tr(left), self.lang.tr(right));
        let y = self.height - 24;
        self.carved(8, y, self.width / 2, 1, INK, format_args!("{}", left));
        let x = self.width - 8 - width(1, right);
        self.carved(x, y, self.width, 1, INK, format_args!("{}", right));
    }
    /// Map taps outside HUD/dialog return None; caller must ignore them while a modal is open.
    pub fn hit(&self, x: usize, y: usize) -> Option<char> {
        if x >= self.width as usize || y >= self.height as usize {
            return None;
        }
        self.hits[..self.hit_len]
            .iter()
            .rev()
            .find(|v| v.r.has(x as i16, y as i16))
            .map(|v| v.key as char)
    }
    pub fn blocks_map(&self, x: usize, y: usize) -> bool {
        x >= self.width as usize || y < 40 || y >= self.height.saturating_sub(45) as usize
    }
    /// The key and the board after it. Returns the colour to write on the board with.
    fn plate(&mut self, r: Rect, key: u8, enabled: bool, accent: bool) -> u32 {
        self.surface(Rect::new(r.x + 20, r.y, r.w - 20, r.h), if enabled { Look::Board } else { Look::Slot });
        self.surface(Rect::new(r.x, r.y, 22, r.h), if enabled { Look::Iron } else { Look::Slot });
        let mut b = [0; 4];
        let sign = (key as char).encode_utf8(&mut b);
        let x = r.x + 11 - width(1, sign) / 2;
        self.text(x, r.y + (r.h - 17) / 2, r.x + 21, 1, if enabled { GOLD } else { MUTED }, format_args!("{}", sign));
        match (enabled, accent) {
            (true, true) => GOLD,
            (true, false) => INK,
            _ => MUTED,
        }
    }
    fn button(&mut self, r: Rect, key: u8, label: &str, enabled: bool, accent: bool) {
        let label = self.lang.tr(label);
        let c = self.plate(r, key, enabled, accent);
        self.text(r.x + 27, r.y + (r.h - 14) / 2, r.x + r.w - 2, 0, c, format_args!("{}", label));
        if enabled {
            self.hit_key(r, key)
        }
    }
    fn hud(&mut self, g: &Game, c: &Controller, status: &str) {
        let l = self.lang;
        let w = self.width;
        let h = self.height;
        let k = g.kingdoms[0];
        // Compact native header, resource strip and command bar.
        self.surface(Rect::new(0, 0, w, 40), Look::Header);
        self.carved(7, -1, w - 84, 1, GOLD, format_args!("{}", l.tr("Tiny Kingdoms")));
        self.text(
            w - 81,
            1,
            w - 4,
            0,
            INK,
            format_args!("{} {}", l.tr(if g.observer { "OBS" } else { "TURN" }), g.turn),
        );
        let col = w / 4;
        for (i, (sign, v)) in [(GOLD_SIGN, k.gold), (WOOD_SIGN, k.wood), (ORE_SIGN, k.ore), (SCIENCE_SIGN, k.science)].into_iter().enumerate() {
            let x = i as i16 * col + 3;
            self.surface(Rect::new(x, 16, col - 6, 17), Look::Slot);
            self.sign(x + 4, 18, sign);
            self.text(x + 20, 18, x + col - 7, 0, INK, format_args!("{}", v));
        }
        self.surface(Rect::new(0, h - 45, w, 45), Look::Footer);
        let p = c.cursor as usize;
        let known = p < CELLS && (g.observer || g.map[p].seen & 1 != 0);
        let visible = p < CELLS && (g.observer || g.visible(0, c.cursor));
        let ci = if visible { g.city_at(c.cursor) } else { None };
        let ui = if visible { g.unit_at(c.cursor) } else { None };
        let x = 6;
        let y = h - 39;
        if let Some((winner, kind)) = g.winner() {
            self.text(
                x,
                y,
                w - 4,
                0,
                GOLD,
                format_args!("{}", l.say("Victory: {} / {}", &[&l.tr(g.faction_name(winner)), &l.tr(VICTORIES[kind as usize])])),
            );
        } else if c.menu == Menu::Map && !idle(status) {
            self.text(x, y, w - 4, 0, tone(status), format_args!("{}", l.tr(status)));
        } else if let Some(i) = ci {
            let v = g.cities[i];
            self.text(
                x,
                y,
                w - 4,
                0,
                INK,
                format_args!("{}", l.say("{} city  Pop {}  {} {}/{}", &[&l.tr(g.faction_name(v.owner)), &v.pop, &l.tr(PROJECTS[v.project as usize]), &v.progress, &COST[v.project as usize]])),
            );
        } else if let Some(i) = ui {
            let u = g.units[i];
            self.text(
                x,
                y,
                w - 4,
                0,
                INK,
                format_args!("{}", l.say("{} {}  HP {}/{}  AP {}", &[&l.tr(g.faction_name(u.owner)), &l.tr(KINDS[u.kind as usize]), &u.hp, &HP[u.kind as usize], &u.moves])),
            );
        } else if known {
            if let Some(sign) = deposit(g.map[p].resource) {
                self.sign(w - 19, y, sign);
            }
            self.text(
                x,
                y,
                w - 4,
                0,
                INK,
                format_args!("{}", l.say("{}  /  {}{}", &[&l.tr(TERRAIN[g.map[p].terrain as usize]), &l.tr(RESOURCES[g.map[p].resource as usize]), &l.tr(if c.selected.is_some() {
                        "  |  Unit selected"
                    } else {
                        ""
                    })])),
            );
        } else {
            self.text(x, y, w - 4, 0, MUTED, format_args!("{}", l.tr("Unexplored territory")))
        }
        self.hit_key(Rect::new(0, h - 45, w, 20), b'i');
        if c.menu != Menu::Map {
            return; // the dialog puts its own soft keys here
        }
        let bw = w / 4;
        for (i, (key, label)) in [
            (b'm', "Menu"),
            (b'#', "# Unit"),
            (b'0', "0 End"),
            (
                b'i',
                if c.selected.is_some() {
                    "Cancel"
                } else {
                    "Info"
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let end = key == b'0';
            let r = Rect::new(i as i16 * bw + 2, h - 23, bw - 4, 22);
            self.surface(r, if end { Look::Cloth } else { Look::Board });
            let label = l.tr(label);
            self.text(r.x + (r.w - width(0, label)) / 2, r.y + 4, r.x + r.w, 0, INK, format_args!("{}", label));
            self.hit_key(r, key)
        }
    }
    fn title(&mut self, r: Rect, title: &str, section: &str) {
        let (title, section) = (self.lang.tr(title), self.lang.tr(section));
        let tw = width(2, title);
        let plate = Rect::new(r.x + (r.w - tw) / 2 - 16, r.y - 10, tw + 32, 29);
        self.surface(plate, Look::Board);
        for (x, y) in [(4, 4), (plate.w - 6, 4), (4, plate.h - 6), (plate.w - 6, plate.h - 6)] {
            self.flat(Rect::new(plate.x + x, plate.y + y, 2, 2), rgb(206, 205, 216), 0);
        }
        self.carved(plate.x + 16, plate.y + 3, plate.x + plate.w, 2, GOLD, format_args!("{}", title));
        self.text(r.x + (r.w - width(0, section)) / 2, r.y + 27, r.x + r.w - 6, 0, MUTED, format_args!("{}", section));
    }
    fn line(&mut self, r: Rect, key: u8, title: &str, detail: fmt::Arguments<'_>, enabled: bool) {
        let title = self.lang.tr(title);
        let c = self.plate(r, key, enabled, false);
        let y = r.y + (r.h - 14) / 2;
        self.text(r.x + 27, y, r.x + r.w - 69, 0, c, format_args!("{}", title));
        self.text(r.x + r.w - 70, y, r.x + r.w - 4, 0, if enabled { GOLD } else { MUTED }, detail);
        if enabled {
            self.hit_key(r, key)
        }
    }
    fn dialog(&mut self, g: &Game, c: &Controller, status: &str) {
        let l = self.lang;
        let w = self.width;
        let h = self.height;
        let k = g.kingdoms[0];
        self.fill(Rect::new(0, 0, w, h), rgb(14, 6, 4), rgb(14, 6, 4), 0, 36);
        // Before the panel, which covers this line on a low screen.
        self.soft_keys("", "Back");
        let dw = (w - 16).min(286);
        let dh = match c.menu {
            Menu::Main => 198,
            Menu::Projects
            | Menu::Research
            | Menu::ProjectPage(_)
            | Menu::ResearchPage(_)
            | Menu::Goods(_)
            | Menu::Scenario(_)
            | Menu::Goals
            | Menu::Governance
            | Menu::History => 228,
            Menu::House => 232,
            Menu::Guide { .. } => 264,
            Menu::Contract(_) => 178,
            Menu::Chronicle => 216,
            Menu::Overview => 190,
            Menu::System => 254,
            Menu::Inspect => 216,
            _ => 178,
        }
        .min(h - 12);
        let r = Rect::new((w - dw) / 2, (h - dh) / 2, dw, dh);
        self.fill(
            Rect::new(r.x - 3, r.y + 3, r.w + 6, r.h + 3),
            rgb(8, 3, 2),
            rgb(8, 3, 2),
            12,
            40,
        );
        self.surface(r, Look::Panel);
        // the arms of the kingdom over the title
        self.sign(r.x + r.w / 2 - 8, r.y - 27, [(art::CREST_EDGE, rgb(70, 68, 78)), (art::CREST_BODY, render::PALETTE[k.house as usize]), (art::CREST_MARK, GOLD)]);
        let x = r.x + 8;
        let width = r.w - 16;
        let y = r.y + 47;
        match c.menu {
            Menu::Main => {
                self.title(
                    r,
                    "Command table",
                    if g.observer {
                        "Observer mode"
                    } else {
                        "Rule your kingdom"
                    },
                );
                let entries = [
                    "Build",
                    "Research",
                    "Diplomacy",
                    "Trade",
                    "Found city",
                    "Observer",
                    "Chronicle",
                    "Kingdoms",
                    "Save/load",
                    "Inspect",
                ];
                let cw = (width - 4) / 2;
                for (i, label) in entries.iter().enumerate() {
                    let b = Rect::new(
                        x + (i % 2) as i16 * (cw + 4),
                        y + (i / 2) as i16 * 27,
                        cw,
                        25,
                    );
                    self.button(
                        b,
                        if i == 9 { b'0' } else { b'1' + i as u8 },
                        label,
                        !g.observer || i >= 5,
                        i == 3,
                    );
                }
            }
            Menu::Projects | Menu::ProjectPage(_) => {
                let page = if let Menu::ProjectPage(p) = c.menu {
                    p
                } else {
                    0
                };
                let city = g.city_at(c.cursor).filter(|&i| g.cities[i].owner == 0);
                self.title(
                    r,
                    "Construction",
                    [
                        "Basic projects  1/3",
                        "Specialists  2/3",
                        "Infrastructure  3/3",
                    ][page as usize],
                );
                for j in 0..6 {
                    let i = page as usize * 6 + j;
                    if i >= PROJECTS.len() {
                        break;
                    }
                    let allowed = city
                        .map_or(false, |n| g.project_available(0, g.cities[n], i as u8))
                        && !g.observer;
                    let rect = Rect::new(x, y + j as i16 * 22, width, 21);
                    if k.tech & PROJECT_REQ[i] == PROJECT_REQ[i] {
                        self.line(
                            rect,
                            b'1' + j as u8,
                            PROJECTS[i],
                            format_args!("{}", l.say("{} prod", &[&COST[i]])),
                            allowed,
                        )
                    } else {
                        self.line(
                            rect,
                            b'1' + j as u8,
                            PROJECTS[i],
                            format_args!("{}", l.tr("Locked")),
                            false,
                        )
                    }
                }
                self.button(
                    Rect::new(x, y + 134, width / 2 - 2, 20),
                    b'8',
                    "Previous",
                    true,
                    false,
                );
                self.button(
                    Rect::new(x + width / 2 + 2, y + 134, width / 2 - 2, 20),
                    b'9',
                    "Next",
                    true,
                    true,
                );
            }
            Menu::Research | Menu::ResearchPage(_) => {
                let page = if let Menu::ResearchPage(p) = c.menu {
                    p
                } else {
                    0
                };
                self.title(
                    r,
                    "Research",
                    ["Foundations  1/3", "Specialization  2/3", "Golden age  3/3"][page as usize],
                );
                for j in 0..6 {
                    let i = page as usize * 6 + j;
                    let allowed = g.research_available(0, i as u8) && !g.observer;
                    let detail = if k.tech & (1 << i) != 0 {
                        "Done"
                    } else if k.research == i as u8 {
                        "Active"
                    } else if !allowed {
                        "Locked"
                    } else {
                        ""
                    };
                    let rect = Rect::new(x, y + j as i16 * 22, width, 21);
                    if detail.is_empty() {
                        self.line(rect, b'1' + j as u8, TECHS[i], format_args!(""), allowed);
                        self.price(rect, SCIENCE_SIGN, allowed, format_args!("{}", TCOST[i]));
                    } else {
                        self.line(
                            rect,
                            b'1' + j as u8,
                            TECHS[i],
                            format_args!("{}", l.tr(detail)),
                            allowed,
                        )
                    }
                }
                self.button(
                    Rect::new(x, y + 134, width / 2 - 2, 20),
                    b'8',
                    "Previous",
                    true,
                    false,
                );
                self.button(
                    Rect::new(x + width / 2 + 2, y + 134, width / 2 - 2, 20),
                    b'9',
                    "Next",
                    true,
                    true,
                );
            }
            Menu::Diplomacy | Menu::Trade => {
                let trading = c.menu == Menu::Trade;
                self.title(
                    r,
                    if trading { "Trade routes" } else { "Diplomacy" },
                    if trading {
                        "Choose a trading partner"
                    } else {
                        "Choose a rival kingdom"
                    },
                );
                for i in 1..4 {
                    let relation = g.relations[0][i];
                    let active = g.alive(i as u8) && !g.observer && (!trading || relation != 1);
                    self.line(
                        Rect::new(x, y + (i - 1) as i16 * 30, width, 27),
                        b'0' + i as u8,
                        g.faction_name(i as u8),
                        format_args!("{}", l.tr(if !g.alive(i as u8) {
                                "Fallen"
                            } else {
                                RELATIONS[relation as usize]
                            })),
                        active,
                    );
                }
            }
            Menu::Relation(o) => {
                let o = o as usize;
                self.title(r, g.faction_name(o as u8), "Negotiate current relations");
                self.text(
                    x + 3,
                    y + 88,
                    x + width - 3,
                    0,
                    if g.opinion(o as u8, 0) < 0 {
                        RED
                    } else {
                        GREEN
                    },
                    format_args!("{}", l.say("Opinion {} | Betrayals {}", &[&format_args!("{:+}", g.opinion(o as u8, 0)), &g.politics.betrayals[o][0]])),
                );
                for i in 0..3 {
                    self.line(
                        Rect::new(x, y + i as i16 * 30, width, 27),
                        b'1' + i as u8,
                        RELATIONS[i],
                        format_args!("{}", l.tr(if g.relations[0][o] == i as u8 {
                                "Current"
                            } else {
                                "Offer"
                            })),
                        !g.observer && g.alive(o as u8),
                    );
                }
            }
            Menu::Goods(o) => {
                let connected = g.commercial_distance(0, o).is_some();
                self.title(
                    r,
                    g.faction_name(o),
                    if connected {
                        "Market: lot 5 or 10, gold shown"
                    } else {
                        "Trade corridor blocked"
                    },
                );
                for (i, label) in [
                    "Buy 5 timber",
                    "Buy 5 ore",
                    "Sell 5 timber",
                    "Sell 5 ore",
                    "Buy 10 timber",
                    "Buy 10 ore",
                    "Sell 10 timber",
                    "Sell 10 ore",
                ]
                .iter()
                .enumerate()
                {
                    let kind = (i % 2) as u8;
                    let n = if i < 4 { 5 } else { 10 };
                    let buy = matches!(i, 0 | 1 | 4 | 5);
                    let (b, s) = if buy { (0, o) } else { (o, 0) };
                    let price = g.quote(b, s, kind, n).unwrap_or(0);
                    let buyer = g.kingdoms[b as usize];
                    let seller = g.kingdoms[s as usize];
                    let stock = if kind == 0 { seller.wood } else { seller.ore };
                    let enabled = price > 0
                        && g.market_used[0][o as usize] + n / 5 <= 4
                        && connected
                        && stock >= n as u16
                        && buyer.gold >= price
                        && !g.observer;
                    let row = Rect::new(x, y + i as i16 * 18, width, 18);
                    self.line(row, b'1' + i as u8, label, format_args!(""), enabled);
                    self.sign(row.x + row.w - 88, row.y + 2, if kind == 0 { WOOD_SIGN } else { ORE_SIGN });
                    self.price(row, GOLD_SIGN, enabled, format_args!("{} / {}", price, stock));
                }
                self.button(
                    Rect::new(x, y + 145, width, 21),
                    b'9',
                    "Standing contracts",
                    true,
                    true,
                );
            }
            Menu::Contract(o) => {
                self.title(r, "Trade contracts", "Automatic 5-unit lot every 5 turns");
                let active = g.contracts[0][o as usize];
                for (i, label) in ["Import timber", "Import ore", "Cancel contract"]
                    .iter()
                    .enumerate()
                {
                    self.line(
                        Rect::new(x, y + i as i16 * 30, width, 27),
                        b'1' + i as u8,
                        label,
                        format_args!("{}", l.tr(if i == 2 && active == 0 {
                                "No contract"
                            } else if i != 2 && active == i as u8 + 1 {
                                "Active"
                            } else {
                                ""
                            })),
                        !g.observer && (if i == 2 { active != 0 } else { k.tech & 8 != 0 }),
                    );
                    if i < 2 {
                        self.sign(x + width - 88, y + i as i16 * 30 + 7, if i == 0 { WOOD_SIGN } else { ORE_SIGN });
                    }
                }
            }
            Menu::House => {
                self.title(r, "New campaign", "Choose your faction (restarts world)");
                for i in 0..4 {
                    self.line(
                        Rect::new(x, y + i as i16 * 37, width, 24),
                        b'1' + i as u8,
                        NAMES[i],
                        format_args!(""),
                        true,
                    );
                    self.text(
                        x + 28,
                        y + i as i16 * 37 + 22,
                        x + width - 3,
                        0,
                        MUTED,
                        format_args!("{}", l.tr(HOUSE_TRAITS[i])),
                    );
                }
                self.button(Rect::new(x, y + 149, width, 24), b'5', "How to play", true, true);
            }
            Menu::Scenario(house) => {
                self.title(r, NAMES[house as usize], "Choose your victory scenario");
                for i in 0..6 {
                    self.line(
                        Rect::new(x, y + i as i16 * 24, width, 22),
                        b'1' + i as u8,
                        SCENARIOS[i],
                        format_args!(""),
                        true,
                    )
                }
            }
            Menu::Goals => {
                self.title(r, "Victory goals", SCENARIOS[g.scenario as usize]);
                if g.scenario == 5 {
                    self.text(
                        x + 3,
                        y,
                        x + width - 2,
                        1,
                        GOLD,
                        format_args!("{}", l.tr("Highest score at turn 120")),
                    );
                    self.text(
                        x + 3,
                        y + 24,
                        x + width - 2,
                        0,
                        INK,
                        format_args!("{}", l.tr("Cities, units, tech, gold, trade")),
                    );
                    self.text(
                        x + 3,
                        y + 48,
                        x + width - 2,
                        0,
                        MUTED,
                        format_args!("{}", l.say("Current score: {}", &[&g.score(0)])),
                    );
                } else {
                    for (i, label) in [
                        "Domination: last kingdom",
                        "Prosperity: 5 cities, 700 gold",
                        "Market: 80 traded + Currency",
                        "Knowledge: all tech + 2 academies",
                        "Concord: 3 allies, 3 cities, 100 trade",
                        "Concord also needs Statecraft",
                    ]
                    .iter()
                    .enumerate()
                    {
                        self.text(
                            x + 3,
                            y + i as i16 * 21,
                            x + width - 2,
                            0,
                            if i % 2 == 0 { INK } else { MUTED },
                            format_args!("{}", l.tr(label)),
                        )
                    }
                    self.text(
                        x + 3,
                        y + 131,
                        x + width - 2,
                        0,
                        GOLD,
                        format_args!("{}", l.say("Score {} | Trade {}", &[&g.score(0), &k.traded])),
                    );
                }
            }
            Menu::Chronicle => {
                self.title(r, "Chronicle", "Recent kingdom events");
                let mut n = 0;
                for j in 0..g.event_count as usize {
                    let e = g.events[(g.event_head as usize + EVENTS - 1 - j) % EVENTS];
                    if !g.observer && e.a != 0 && (e.b != 0 || !matches!(e.code, 3 | 4 | 5 | 15)) {
                        continue;
                    }
                    if n >= 6 {
                        break;
                    }
                    let yy = y + n * 24;
                    self.surface(Rect::new(x, yy, width, 22), Look::Parchment);
                    self.text(x + 9, yy + 4, x + 50, 0, WINE, format_args!("{}", l.say("T{}", &[&e.turn])));
                    let event = match e.code {
                        1 => "Founded city",
                        2 => "Completed project",
                        3 => "Won battle",
                        4 => "Captured city",
                        5 => "Treaty",
                        6 => "Researched",
                        7..=14 => EVENT_NAMES[(e.code - 7) as usize],
                        15 => "Trade shipment",
                        16..=22 => POLITICAL_EVENTS[(e.code - 16) as usize],
                        _ => "Event",
                    };
                    self.text(
                        x + 51,
                        yy + 3,
                        x + width - 3,
                        0,
                        SEPIA,
                        format_args!("{}", l.say("{}: {}", &[&l.tr(g.faction_name(e.a)), &l.tr(event)])),
                    );
                    n += 1;
                }
                if n == 0 {
                    self.text(
                        x + 5,
                        y + 5,
                        x + width - 4,
                        0,
                        MUTED,
                        format_args!("{}", l.tr("No events yet")),
                    );
                }
            }
            Menu::Overview => {
                self.title(r, "Four kingdoms", "World standings");
                for i in 0..4 {
                    let yy = y + i as i16 * 28;
                    self.surface(Rect::new(x, yy, width, 25), Look::Parchment);
                    self.flat(
                        Rect::new(x + 6, yy + 7, 10, 10),
                        render::PALETTE[g.kingdoms[i].house as usize],
                        5,
                    );
                    self.text(
                        x + 22,
                        yy + 3,
                        x + width - 70,
                        0,
                        SEPIA,
                        format_args!("{}", l.tr(g.faction_name(i as u8))),
                    );
                    self.text(
                        x + width - 76,
                        yy + 3,
                        x + width - 3,
                        0,
                        SEPIA,
                        format_args!("{}", l.say("{} pts", &[&g.score(i as u8)])),
                    );
                }
            }
            Menu::System => {
                self.title(r, "Campaign", "Save, load or start a new world");
                for (i, label) in [
                    "Save campaign",
                    "Load campaign",
                    "New campaign",
                    "Victory goals",
                    "Governance",
                    "How to play",
                    ["Sound: all", "Sound: effects", "Sound: off", "Sound: no synthesizer"][c.sound.min(3) as usize],
                ]
                .iter()
                .enumerate()
                {
                    self.button(
                        Rect::new(x, y + i as i16 * 26, width, 24),
                        b'1' + i as u8,
                        label,
                        true,
                        i == 2,
                    )
                }
            }
            Menu::Governance => {
                self.title(r, "Royal council", "Decrees, stability and relief");
                let ci = g.city_at(c.cursor).filter(|&i| g.cities[i].owner == 0);
                let hazard = g.politics.hazards[0];
                let cd = g.politics.cooldown[0];
                self.line(
                    Rect::new(x, y, width, 27),
                    b'1',
                    POWERS[k.house as usize],
                    format_args!("{}", l.tr(if cd > 0 { "Cooling down" } else { "" })),
                    !g.observer && g.power_available(0),
                );
                self.text(
                    x + 4,
                    y + 30,
                    x + width - 3,
                    0,
                    MUTED,
                    format_args!("{}", l.say("{} / cooldown {} turns", &[&l.tr(match k.house {
                            0 => "Build / repair",
                            1 => "Food / stability",
                            2 => "Science / trust",
                            _ => "Refresh troops",
                        }), &cd])),
                );
                self.line(
                    Rect::new(x, y + 50, width, 27),
                    b'2',
                    "City festival",
                    format_args!(""),
                    !g.observer
                        && k.gold >= 20
                        && ci.map_or(false, |i| {
                            g.politics.stability[i] < 85 || g.politics.revolt[i] > 0
                        }),
                );
                if let Some(i) = ci {
                    self.text(
                        x + 4,
                        y + 80,
                        x + width - 3,
                        0,
                        if g.politics.revolt[i] > 0 { RED } else { GREEN },
                        format_args!("{}", l.say("Stability {}% | revolt {}t", &[&g.politics.stability[i], &g.politics.revolt[i]])),
                    );
                } else {
                    self.text(
                        x + 4,
                        y + 80,
                        x + width - 3,
                        0,
                        MUTED,
                        format_args!("{}", l.tr("Select own city for festival")),
                    );
                }
                self.line(
                    Rect::new(x, y + 97, width, 27),
                    b'3',
                    "Disaster relief",
                    format_args!(""),
                    !g.observer && k.gold >= 20 && hazard.left > 0,
                );
                self.text(
                    x + 4,
                    y + 126,
                    x + width - 3,
                    0,
                    if hazard.left > 0 { RED } else { MUTED },
                    format_args!("{}", l.say("{} | {} turns", &[&l.tr(HAZARDS[hazard.kind as usize]), &hazard.left])),
                );
                let paid = [(y, 30, cd == 0, g.power_available(0)), (y + 50, 20, true, k.gold >= 20), (y + 97, 20, true, k.gold >= 20 && hazard.left > 0)];
                for (i, (y, gold, shown, open)) in paid.into_iter().enumerate() {
                    if shown {
                        // the row itself tells whether it can be chosen
                        let on = open && self.hits[..self.hit_len].iter().any(|h| h.key == b'1' + i as u8);
                        self.price(Rect::new(x, y, width, 27), GOLD_SIGN, on, format_args!("{}", gold));
                    }
                }
                self.button(
                    Rect::new(x, y + 140, width, 22),
                    b'4',
                    "World history",
                    true,
                    true,
                );
            }
            Menu::History => {
                self.title(r, "World history", "Four ages before your reign");
                for (i, e) in g.history().iter().enumerate() {
                    let yy = y + i as i16 * 38;
                    self.surface(Rect::new(x, yy, width, 36), Look::Parchment);
                    self.text(
                        x + 5,
                        yy + 2,
                        x + width - 3,
                        0,
                        WINE,
                        format_args!("{}", l.say("{} years ago: {}", &[&e.years_ago, &l.tr(HISTORIES[e.kind as usize])])),
                    );
                    self.text(
                        x + 5,
                        yy + 18,
                        x + width - 3,
                        0,
                        SEPIA,
                        format_args!("{}", l.say("{} / {}", &[&l.tr(g.faction_name(e.a)), &l.tr(g.faction_name(e.b))])),
                    );
                }
            }
            Menu::Inspect => {
                let p = c.cursor as usize;
                let known = p < CELLS && (g.observer || g.map[p].seen & 1 != 0);
                let visible = p < CELLS && (g.observer || g.visible(0, c.cursor));
                let city = if visible { g.city_at(c.cursor) } else { None };
                let unit = if visible { g.unit_at(c.cursor) } else { None };
                let (tx, ty) = xy(c.cursor);
                self.title(r, "Local inspector", "Selected location");
                self.text(
                    x + 5,
                    y,
                    x + width - 3,
                    0,
                    MUTED,
                    format_args!("{}", l.say("{},{}  /  {}", &[&tx, &ty, &l.tr(if known {
                            TERRAIN[g.map[p].terrain as usize]
                        } else {
                            "Unexplored"
                        })])),
                );
                if let Some(i) = city {
                    let v = g.cities[i];
                    let (food, prod, _, _, _) = g.yields(v);
                    self.text(
                        x + 5,
                        y + 18,
                        x + width - 3,
                        1,
                        GOLD,
                        format_args!("{}", l.say("{} city", &[&l.tr(g.faction_name(v.owner))])),
                    );
                    self.text(
                        x + 5,
                        y + 37,
                        x + width - 3,
                        0,
                        INK,
                        format_args!("{}", l.say("Pop {}  Food +{}  Prod +{}  Def {}", &[&v.pop, &food, &prod, &v.hp])),
                    );
                    self.text(
                        x + 5,
                        y + 55,
                        x + width - 3,
                        0,
                        INK,
                        format_args!("{}", l.say("{}  {}/{}", &[&l.tr(PROJECTS[v.project as usize]), &v.progress, &COST[v.project as usize]])),
                    );
                                        let progress = (width as u32 - 10)
                        * v.progress.min(COST[v.project as usize]) as u32
                        / COST[v.project as usize] as u32;
                    self.bar(Rect::new(x + 5, y + 71, width - 10, 8), progress as i16, rgb(250, 190, 40));
                    self.text(
                        x + 5,
                        y + 82,
                        x + width - 3,
                        0,
                        if g.politics.revolt[i] > 0 { RED } else { GREEN },
                        format_args!("{}", l.say("Stability {}% | revolt {}t", &[&g.politics.stability[i], &g.politics.revolt[i]])),
                    );
                    self.button(
                        Rect::new(x, y + 105, width, 26),
                        b'1',
                        "Construction",
                        v.owner == 0 && !g.observer,
                        true,
                    );
                } else if let Some(i) = unit {
                    let u = g.units[i];
                    self.text(
                        x + 5,
                        y + 20,
                        x + width - 3,
                        1,
                        GOLD,
                        format_args!("{}", l.say("{} {}", &[&l.tr(g.faction_name(u.owner)), &l.tr(KINDS[u.kind as usize])])),
                    );
                    self.text(
                        x + 5,
                        y + 43,
                        x + width - 3,
                        0,
                        INK,
                        format_args!("{}", l.say("Health {} / {}   Moves {}", &[&u.hp, &HP[u.kind as usize], &u.moves])),
                    );
                    let map = g.supply_map(u.owner);
                    self.text(
                        x + 5,
                        y + 82,
                        x + width - 3,
                        0,
                        if g.supplied(u, &map) { GREEN } else { RED },
                        format_args!("{}", l.say("Supply: {}", &[&l.tr(if g.supplied(u, &map) {
                                "Connected"
                            } else {
                                "Out of range"
                            })])),
                    );
                    self.bar(Rect::new(x + 5, y + 65, width - 10, 8), ((width - 10) as i32 * u.hp as i32 / HP[u.kind as usize] as i32) as i16, rgb(122, 186, 50));
                } else {
                    if let Some(sign) = deposit(g.map[p].resource).filter(|_| known) {
                        self.sign(x + 5, y + 25, sign);
                    }
                    self.text(
                        x + 23,
                        y + 25,
                        x + width - 3,
                        0,
                        INK,
                        format_args!("{}", l.say("Deposit: {}", &[&l.tr(if known {
                                RESOURCES[g.map[p].resource as usize]
                            } else {
                                "Unknown"
                            })])),
                    );
                }
            }
            Menu::Guide { page, .. } => {
                let (heading, text) = guide::page(l, page as usize);
                self.title(r, "How to play", "");
                self.text(r.x + 76, r.y + 25, r.x + r.w - 8, 0, MUTED, format_args!("{}", l.say("Page {} of {}", &[&(page + 1), &guide::PAGES])));
                let sheet = Rect::new(x, y - 5, width, 190);
                self.surface(sheet, Look::Parchment);
                self.text(x + 10, sheet.y + 5, x + width - 8, 1, WINE, format_args!("{}", heading));
                let mut at = sheet.y + 23;
                for p in text {
                    let mut rest = *p;
                    while !rest.is_empty() {
                        let (line, next) = wrap(rest, width - 18);
                        self.text(x + 10, at, x + width - 6, 0, SEPIA, format_args!("{}", line));
                        at += 14;
                        rest = next;
                    }
                    at += 3;
                }
                // Next is listed first: OK turns the page
                self.button(Rect::new(x + width / 2 + 2, r.y + r.h - 31, width / 2 - 2, 22), b'9', "Next", true, true);
                self.button(Rect::new(x, r.y + r.h - 31, width / 2 - 2, 22), b'8', "Previous", true, false);
            }
            Menu::Map => {}
        }
        if self.hit_len > 0 {
            self.soft_keys("Select", "");
        }
        if !idle(status) {
            let line = Rect::new(r.x + 2, r.y + r.h - 19, r.w - 4, 17);
            self.surface(line, Look::Slot);
            self.text(
                x,
                line.y + 1,
                x + width,
                0,
                tone(status),
                format_args!("{}", l.tr(status)),
            );
        }
    }
    /// Blend this UI over a caller-provided RGB666 map row.
    pub fn scanline(&self, y: usize, row: &mut [u32]) {
        let y = y as i16;
        for op in &self.ops[..self.len] {
            match op {
                Op::Empty => {}
                Op::Surface { r, look } => {
                    let r = *r;
                    if y < r.y || y >= r.y + r.h {
                        continue;
                    }
                    for x in r.x.max(0)..(r.x + r.w).min(row.len() as i16) {
                        if let Some(c) = look.at(x - r.x, y - r.y, r.w, r.h) {
                            row[x as usize] = c;
                        }
                    }
                }
                Op::Art { x, y: top, art, turn, c } => {
                    let (w, h) = (art.0 as i16, art.1 as i16);
                    let ly = y - top;
                    if ly < 0 || ly >= h {
                        continue;
                    }
                    let ly = if turn & 2 != 0 { h - 1 - ly } else { ly };
                    for lx in 0..w {
                        let Some(p) = usize::try_from(x + lx).ok().and_then(|x| row.get_mut(x)) else { continue };
                        let a = shade(*art, (if turn & 1 != 0 { w - 1 - lx } else { lx }) as usize, ly as usize);
                        *p = mix(*p, *c, (a as u32 * 64 + 7) / 15);
                    }
                }
                Op::Fill {
                    r,
                    top,
                    bottom,
                    round,
                    alpha,
                } => {
                    let (r, round, alpha) = (*r, *round, *alpha);
                    if y < r.y || y >= r.y + r.h || r.h <= 0 || r.w <= 0 {
                        continue;
                    }
                    let ly = y - r.y;
                    let radius = (round as i16).min(r.w / 2).min(r.h / 2);
                    let d = (radius - ly - 1).max(radius - (r.h - ly)).max(0) as i32;
                    let mut inset = 0;
                    if d > 0 {
                        while (radius as i32 - inset).pow(2) + d * d > radius as i32 * radius as i32
                        {
                            inset += 1
                        }
                    }
                    let c = mix(*top, *bottom, ((ly as u32) * 64 / (r.h as u32)).min(64));
                    let from = (r.x + inset as i16).max(0) as usize;
                    let to = (r.x + r.w - inset as i16).clamp(0, row.len() as i16) as usize;
                    let span = row.get_mut(from..to).unwrap_or_default();
                    if alpha >= 64 {
                        span.fill(c)
                    } else {
                        for p in span {
                            *p = mix(*p, c, alpha as u32)
                        }
                    }
                }
                Op::Text {
                    x,
                    y: yy,
                    clip,
                    c,
                    font,
                    label,
                } => {
                    let (x, yy, clip, c, font) = (*x, *yy, *clip, *c, *font);
                    let ly = y - yy;
                    if ly < 0 || ly >= font::FONTS[font as usize].1 as i16 {
                        continue;
                    }
                    let mut dx = x;
                    for &b in &label.b[..label.len as usize] {
                        let (w, _, stride, bits, adv) = cell(font as usize, b);
                        let base = ly as usize * stride;
                        for gx in 0..w {
                            let sx = dx + gx as i16;
                            if sx < 0 || sx >= clip || sx >= row.len() as i16 {
                                continue;
                            }
                            let a = (bits[base + gx / 2] >> (4 * (gx % 2))) & 15;
                            if a != 0 {
                                let p = &mut row[sx as usize];
                                *p = mix(*p, c, (a as u32 * 64 + 7) / 15)
                            }
                        }
                        dx += adv;
                        if dx >= clip {
                            break;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{format, string::String, vec, vec::Vec};

    /// What is wrong with the Ukrainian texts of a screen: left in English, without a letter, or longer than the place.
    fn faults(s: &Screen, at: &str, out: &mut std::collections::BTreeSet<String>) {
        for op in &s.ops[..s.len] {
            let Op::Text { x, clip, font, label, .. } = op else { continue };
            let b = &label.b[..label.len as usize];
            let text: String = b.iter().map(|&b| if b >= UK_FROM { font_uk::LETTERS[(b - UK_FROM) as usize] } else { b as char }).collect();
            let end = x + b.iter().map(|&b| cell(*font as usize, b).4).sum::<i16>();
            if end > *clip || b.len() == label.b.len() {
                out.insert(format!("{at}: \"{text}\" is {} px too long", end - clip));
            }
            // OK is written on the key
            if text.replace("OK", "").chars().any(|c| c.is_ascii_alphabetic() || c == '?') {
                out.insert(format!("{at}: \"{text}\" is not translated"));
            }
        }
    }

    #[test]
    fn the_guide_fits_its_sheet() {
        let g = Game::campaign(5, 0, 0);
        let mut c = Controller::new(&g);
        for lang in [Lang::English, Lang::Ukrainian] {
            for page in 0..guide::PAGES as u8 {
                c.menu = Menu::Guide { page, start: true };
                let s = Screen::speaking(lang, &g, &c, 240, 320, "");
                let mut last = 0;
                for op in &s.ops[..s.len] {
                    let Op::Text { x, y, clip, c: SEPIA, label, .. } = op else { continue };
                    let b = &label.b[..label.len as usize];
                    assert!(b.len() < 40 && !b.contains(&b'?') && x + b.iter().map(|&b| cell(0, b).4).sum::<i16>() <= *clip, "{lang:?} {page}");
                    last = last.max(y + 14);
                }
                let end = s.ops[..s.len].iter().find_map(|op| match op { Op::Surface { r, look: Look::Parchment } => Some(r.y + r.h), _ => None }).unwrap();
                assert!(last > 0 && last <= end - 3, "{lang:?} page {page}: the text ends at {last}, the sheet at {end}");
            }
        }
    }

    #[test]
    fn every_ukrainian_screen_is_translated_and_fits() {
        let mut out = Default::default();
        for house in 0..4u8 {
            for scenario in 0..6u8 {
                let mut g = Game::campaign(5 + house as u64, house, scenario);
                let mut c = Controller::new(&g);
                let own = g.cities.iter().position(|v| v.pop > 0 && v.owner == 0);
                for step in 0..18u8 {
                    g.observer = step % 5 == 4;
                    g.turn = 119;
                    let n = step as usize;
                    g.politics.hazards[0].kind = step % 5;
                    g.politics.hazards[0].left = step % 5;
                    g.politics.cooldown[0] = step % 2 * 12;
                    g.kingdoms[0].tech = if n % 2 == 0 { FULL_TECH } else { 0 };
                    g.kingdoms[0].research = step;
                    g.contracts[0][1] = step % 3;
                    for o in 1..4 {
                        g.relations[0][o] = step % 3;
                    }
                    for v in g.kingdoms.iter_mut() {
                        (v.gold, v.wood, v.ore, v.science) = (999, 999, 999, 999);
                    }
                    for (i, u) in g.units.iter_mut().enumerate().filter(|(_, u)| u.hp > 0) {
                        u.kind = (i as u8 + step) % 8;
                        u.hp = HP[u.kind as usize];
                    }
                    if let Some(i) = own {
                        g.cities[i].project = step % PROJECTS.len() as u8;
                        g.cities[i].pop = 12;
                        g.politics.revolt[i] = step % 4;
                    }
                    g.event_count = 6;
                    g.event_head = 6;
                    for (i, e) in g.events[..6].iter_mut().enumerate() {
                        (e.a, e.b, e.code, e.turn) = (0, 0, (i as u8 + step) % 24, 120);
                    }
                    let mut places = vec![c.cursor];
                    places.extend(own.map(|i| g.cities[i].pos));
                    places.extend(g.units.iter().filter(|u| u.hp > 0).map(|u| u.pos));
                    places.extend((0..CELLS as u16).step_by(37));
                    for menu in [Menu::Map, Menu::Main, Menu::Projects, Menu::ProjectPage(1), Menu::ProjectPage(2), Menu::Research, Menu::ResearchPage(1),
                        Menu::ResearchPage(2), Menu::Diplomacy, Menu::Trade, Menu::Relation(1), Menu::Goods(1), Menu::Contract(1), Menu::House,
                        Menu::Scenario(house), Menu::Goals, Menu::Chronicle, Menu::Overview, Menu::System, Menu::Governance, Menu::History, Menu::Inspect, Menu::Guide { page: step % 9, start: false }]
                    {
                        c.menu = menu;
                        let few = if matches!(menu, Menu::Map | Menu::Inspect) { places.len() } else { 2 };
                        for &p in &places[..few] {
                            c.cursor = p;
                            c.selected = (n % 2 == 1).then_some(0);
                            faults(&Screen::speaking(Lang::Ukrainian, &g, &c, 240, 320, ""), &format!("{menu:?}"), &mut out);
                        }
                    }
                    c.cursor = places[0];
                }
            }
        }
        // the line for what the shell tells is as wide as a menu inside
        let told = text::UK.iter().skip_while(|(en, _)| *en != "Observer mode: only watching");
        for (_, uk) in told.filter(|(_, uk)| width(0, uk) > 208) {
            out.insert(format!("status \"{uk}\" is too long"));
        }
        assert!(out.is_empty(), "\n{}", out.into_iter().collect::<Vec<_>>().join("\n"));
    }
}
