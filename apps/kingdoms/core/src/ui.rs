//! Allocation-free RGB666 user interface. A retained command list is built once
//! after input, then drawn over each map scanline. All actions use Controller keys.
use crate::{
    input::{Controller, Menu},
    render::{self, rgb},
    *,
};
use core::fmt::{self, Write};
#[path = "ui_font.rs"]
mod font;
const ATLAS: &[u8] = include_bytes!("../assets/ui-font.a4");
const MAX: usize = 100;
const INK: u32 = rgb(243, 242, 225);
const MUTED: u32 = rgb(158, 188, 182);
const GOLD: u32 = rgb(255, 207, 117);
const GREEN: u32 = rgb(146, 226, 174);
const RED: u32 = rgb(255, 157, 143);
const DARK: u32 = rgb(16, 35, 45);
const PANEL: u32 = rgb(33, 56, 66);
const LINE: u32 = rgb(64, 95, 99);
const _: () = assert!(ATLAS.len() == 95 * (7 * 14 + 8 * 17 + 10 * 22));
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformCommand {
    Save,
    Load,
}
/// Platform storage is deliberately outside the game engine.
pub fn platform_command(c: &Controller, key: char) -> Option<PlatformCommand> {
    if c.menu != Menu::System {
        return None;
    }
    match key {
        '1' => Some(PlatformCommand::Save),
        '2' => Some(PlatformCommand::Load),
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
        for c in s.bytes() {
            if self.len as usize == self.b.len() {
                break;
            }
            self.b[self.len as usize] = if (32..127).contains(&c) { c } else { b'?' };
            self.len += 1
        }
        Ok(())
    }
}
#[derive(Clone, Copy)]
enum Op {
    Empty,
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
    pub const FONT_BYTES: usize = ATLAS.len();
    pub fn new(g: &Game, c: &Controller, w: usize, h: usize, status: &str) -> Self {
        let mut s = Self {
            ops: [Op::Empty; MAX],
            len: 0,
            hits: [Hit::default(); 16],
            hit_len: 0,
            width: w.min(320) as i16,
            height: h.min(320) as i16,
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
    /// Frames the entry the keypad is on.
    pub fn focus(&mut self, i: usize) {
        let Some(Hit { r, .. }) = self.hits[..self.hit_len].get(i).copied() else {
            return;
        };
        for bar in [
            Rect::new(r.x + 2, r.y, r.w - 4, 2),
            Rect::new(r.x + 2, r.y + r.h - 2, r.w - 4, 2),
            Rect::new(r.x, r.y + 2, 2, r.h - 4),
            Rect::new(r.x + r.w - 2, r.y + 2, 2, r.h - 4),
        ] {
            self.flat(bar, GOLD, 0);
        }
    }
    /// Labels of the two soft keys, at the edges they are under.
    fn soft_keys(&mut self, left: &str, right: &str) {
        let y = self.height - 24;
        self.text(8, y, self.width / 2, 1, INK, format_args!("{}", left));
        let x = self.width - 8 - font::width(1, right);
        self.text(x, y, self.width, 1, INK, format_args!("{}", right));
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
    fn button(&mut self, r: Rect, key: u8, label: &str, enabled: bool, accent: bool) {
        self.fill(
            r,
            if accent { rgb(108, 83, 42) } else { PANEL },
            if accent { rgb(82, 63, 36) } else { DARK },
            6,
            64,
        );
        self.flat(
            Rect::new(r.x + 5, r.y + 5, 17, r.h - 10),
            if enabled { LINE } else { rgb(48, 57, 61) },
            4,
        );
        self.text(
            r.x + 9,
            r.y + 4,
            r.x + 21,
            1,
            if enabled { GOLD } else { MUTED },
            format_args!("{}", key as char),
        );
        self.text(
            r.x + 27,
            r.y + 5,
            r.x + r.w - 3,
            0,
            if enabled { INK } else { MUTED },
            format_args!("{}", label),
        );
        if enabled {
            self.hit_key(r, key)
        }
    }
    fn hud(&mut self, g: &Game, c: &Controller, status: &str) {
        let w = self.width;
        let h = self.height;
        let k = g.kingdoms[0];
        // Compact native header, resource strip and command bar.
        self.fill(Rect::new(0, 0, w, 40), rgb(22, 46, 57), DARK, 0, 64);
        self.flat(Rect::new(0, 39, w, 1), LINE, 0);
        self.text(7, 0, w - 84, 1, GOLD, format_args!("Tiny Kingdoms"));
        self.text(
            w - 81,
            1,
            w - 4,
            0,
            INK,
            format_args!("{} {}", if g.observer { "OBS" } else { "TURN" }, g.turn),
        );
        let col = w / 4;
        for (i, (name, v, color)) in [
            ("G", k.gold, GOLD),
            ("W", k.wood, GREEN),
            ("O", k.ore, rgb(192, 211, 221)),
            ("S", k.science, rgb(132, 221, 232)),
        ]
        .into_iter()
        .enumerate()
        {
            let x = i as i16 * col + 4;
            self.flat(Rect::new(x, 19, col - 8, 16), PANEL, 4);
            self.flat(Rect::new(x + 4, 23, 6, 6), color, 3);
            self.text(
                x + 14,
                20,
                x + col - 9,
                0,
                color,
                format_args!("{} {}", if w < 280 && v >= 10000 { "" } else { name }, v),
            );
        }
        self.fill(Rect::new(0, h - 45, w, 45), DARK, rgb(20, 42, 52), 0, 64);
        self.flat(Rect::new(0, h - 45, w, 1), LINE, 0);
        let p = c.cursor as usize;
        let known = p < CELLS && (g.observer || g.map[p].seen & 1 != 0);
        let visible = p < CELLS && (g.observer || g.visible(0, c.cursor));
        let ci = if visible { g.city_at(c.cursor) } else { None };
        let ui = if visible { g.unit_at(c.cursor) } else { None };
        let x = 6;
        let y = h - 43;
        if let Some((winner, kind)) = g.winner() {
            self.text(
                x,
                y,
                w - 4,
                0,
                GOLD,
                format_args!(
                    "Victory: {} / {}",
                    g.faction_name(winner),
                    VICTORIES[kind as usize]
                ),
            );
        } else if c.menu == Menu::Map && !idle(status) {
            self.text(x, y, w - 4, 0, tone(status), format_args!("{}", status));
        } else if let Some(i) = ci {
            let v = g.cities[i];
            self.text(
                x,
                y,
                w - 4,
                0,
                INK,
                format_args!(
                    "{} city  Pop {}  {} {}/{}",
                    g.faction_name(v.owner),
                    v.pop,
                    PROJECTS[v.project as usize],
                    v.progress,
                    COST[v.project as usize]
                ),
            );
        } else if let Some(i) = ui {
            let u = g.units[i];
            self.text(
                x,
                y,
                w - 4,
                0,
                INK,
                format_args!(
                    "{} {}  HP {}/{}  AP {}",
                    g.faction_name(u.owner),
                    KINDS[u.kind as usize],
                    u.hp,
                    HP[u.kind as usize],
                    u.moves
                ),
            );
        } else if known {
            self.text(
                x,
                y,
                w - 4,
                0,
                INK,
                format_args!(
                    "{}  /  {}{}",
                    TERRAIN[g.map[p].terrain as usize],
                    RESOURCES[g.map[p].resource as usize],
                    if c.selected.is_some() {
                        "  |  Unit selected"
                    } else {
                        ""
                    }
                ),
            );
        } else {
            self.text(x, y, w - 4, 0, MUTED, format_args!("Unexplored territory"))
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
            let r = Rect::new(i as i16 * bw + 3, h - 25, bw - 6, 22);
            self.fill(
                r,
                if end { rgb(125, 94, 47) } else { PANEL },
                if end { rgb(86, 65, 37) } else { DARK },
                5,
                64,
            );
            self.text(
                r.x + (r.w - font::width(0, label)) / 2,
                r.y + 3,
                r.x + r.w,
                0,
                if end { GOLD } else { INK },
                format_args!("{}", label),
            );
            self.hit_key(r, key)
        }
    }
    fn title(&mut self, r: Rect, title: &str, section: &str) {
        self.text(
            r.x + 12,
            r.y + 6,
            r.x + r.w - 10,
            2,
            GOLD,
            format_args!("{}", title),
        );
        self.text(
            r.x + 12,
            r.y + 29,
            r.x + r.w - 10,
            0,
            MUTED,
            format_args!("{}", section),
        );
    }
    fn line(&mut self, r: Rect, key: u8, title: &str, detail: fmt::Arguments<'_>, enabled: bool) {
        self.fill(r, PANEL, DARK, 5, 64);
        self.flat(
            Rect::new(r.x + 5, r.y + 4, 18, r.h - 8),
            if enabled { LINE } else { rgb(46, 59, 65) },
            3,
        );
        self.text(
            r.x + 9,
            r.y + 2,
            r.x + 22,
            1,
            if enabled { GOLD } else { MUTED },
            format_args!("{}", key as char),
        );
        self.text(
            r.x + 28,
            r.y + 3,
            r.x + r.w - 69,
            0,
            if enabled { INK } else { MUTED },
            format_args!("{}", title),
        );
        self.text(
            r.x + r.w - 70,
            r.y + 3,
            r.x + r.w - 4,
            0,
            if enabled { GOLD } else { MUTED },
            detail,
        );
        if enabled {
            self.hit_key(r, key)
        }
    }
    fn dialog(&mut self, g: &Game, c: &Controller, status: &str) {
        let w = self.width;
        let h = self.height;
        let k = g.kingdoms[0];
        self.fill(Rect::new(0, 0, w, h), rgb(9, 23, 30), rgb(9, 23, 30), 0, 31);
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
            Menu::House => 216,
            Menu::Contract(_) => 178,
            Menu::Chronicle => 216,
            Menu::Overview => 190,
            Menu::System => 228,
            Menu::Inspect => 216,
            _ => 178,
        }
        .min(h - 12);
        let r = Rect::new((w - dw) / 2, (h - dh) / 2, dw, dh);
        self.fill(
            Rect::new(r.x - 3, r.y + 3, r.w + 6, r.h + 3),
            rgb(3, 15, 20),
            rgb(3, 15, 20),
            12,
            40,
        );
        self.flat(r, LINE, 10);
        self.fill(
            Rect::new(r.x + 1, r.y + 1, r.w - 2, r.h - 2),
            rgb(31, 58, 68),
            rgb(12, 31, 41),
            9,
            64,
        );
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
                            format_args!("{} prod", COST[i]),
                            allowed,
                        )
                    } else {
                        self.line(
                            rect,
                            b'1' + j as u8,
                            PROJECTS[i],
                            format_args!("Locked"),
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
                        self.line(
                            rect,
                            b'1' + j as u8,
                            TECHS[i],
                            format_args!("{} sci", TCOST[i]),
                            allowed,
                        )
                    } else {
                        self.line(
                            rect,
                            b'1' + j as u8,
                            TECHS[i],
                            format_args!("{}", detail),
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
                        format_args!(
                            "{}",
                            if !g.alive(i as u8) {
                                "Fallen"
                            } else {
                                RELATIONS[relation as usize]
                            }
                        ),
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
                    format_args!(
                        "Opinion {:+} | Betrayals {}",
                        g.opinion(o as u8, 0),
                        g.politics.betrayals[o][0]
                    ),
                );
                for i in 0..3 {
                    self.line(
                        Rect::new(x, y + i as i16 * 30, width, 27),
                        b'1' + i as u8,
                        RELATIONS[i],
                        format_args!(
                            "{}",
                            if g.relations[0][o] == i as u8 {
                                "Current"
                            } else {
                                "Offer"
                            }
                        ),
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
                    self.line(
                        Rect::new(x, y + i as i16 * 18, width, 18),
                        b'1' + i as u8,
                        label,
                        format_args!("{}g / {}", price, stock),
                        enabled,
                    );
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
                        format_args!(
                            "{}",
                            if i == 2 && active == 0 {
                                "No contract"
                            } else if i != 2 && active == i as u8 + 1 {
                                "Active"
                            } else {
                                ""
                            }
                        ),
                        !g.observer && (if i == 2 { active != 0 } else { k.tech & 8 != 0 }),
                    )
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
                        format_args!("{}", HOUSE_TRAITS[i]),
                    );
                }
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
                        format_args!("Highest score at turn 120"),
                    );
                    self.text(
                        x + 3,
                        y + 24,
                        x + width - 2,
                        0,
                        INK,
                        format_args!("Cities, units, tech, gold, trade"),
                    );
                    self.text(
                        x + 3,
                        y + 48,
                        x + width - 2,
                        0,
                        MUTED,
                        format_args!("Current score: {}", g.score(0)),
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
                            format_args!("{}", label),
                        )
                    }
                    self.text(
                        x + 3,
                        y + 131,
                        x + width - 2,
                        0,
                        GOLD,
                        format_args!("Score {} | Trade {}", g.score(0), k.traded),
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
                    self.flat(Rect::new(x, yy, width, 22), PANEL, 5);
                    self.text(x + 5, yy + 3, x + 48, 0, GOLD, format_args!("T{}", e.turn));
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
                        INK,
                        format_args!("{}: {}", g.faction_name(e.a), event),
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
                        format_args!("No events yet"),
                    );
                }
            }
            Menu::Overview => {
                self.title(r, "Four kingdoms", "World standings");
                for i in 0..4 {
                    let yy = y + i as i16 * 28;
                    self.flat(Rect::new(x, yy, width, 25), PANEL, 5);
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
                        INK,
                        format_args!("{}", g.faction_name(i as u8)),
                    );
                    self.text(
                        x + width - 76,
                        yy + 3,
                        x + width - 3,
                        0,
                        MUTED,
                        format_args!("{} pts", g.score(i as u8)),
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
                ]
                .iter()
                .enumerate()
                {
                    self.button(
                        Rect::new(x, y + i as i16 * 30, width, 26),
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
                    if cd > 0 {
                        format_args!("{}", "Cooling down")
                    } else {
                        format_args!("30 gold")
                    },
                    !g.observer && g.power_available(0),
                );
                self.text(
                    x + 4,
                    y + 30,
                    x + width - 3,
                    0,
                    MUTED,
                    format_args!(
                        "{} / cooldown {} turns",
                        match k.house {
                            0 => "Build / repair",
                            1 => "Food / stability",
                            2 => "Science / trust",
                            _ => "Refresh troops",
                        },
                        cd
                    ),
                );
                self.line(
                    Rect::new(x, y + 50, width, 27),
                    b'2',
                    "City festival",
                    format_args!("20 gold"),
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
                        format_args!(
                            "Stability {}% | revolt {}t",
                            g.politics.stability[i], g.politics.revolt[i]
                        ),
                    );
                } else {
                    self.text(
                        x + 4,
                        y + 80,
                        x + width - 3,
                        0,
                        MUTED,
                        format_args!("Select own city for festival"),
                    );
                }
                self.line(
                    Rect::new(x, y + 97, width, 27),
                    b'3',
                    "Disaster relief",
                    format_args!("20 gold"),
                    !g.observer && k.gold >= 20 && hazard.left > 0,
                );
                self.text(
                    x + 4,
                    y + 126,
                    x + width - 3,
                    0,
                    if hazard.left > 0 { RED } else { MUTED },
                    format_args!("{} | {} turns", HAZARDS[hazard.kind as usize], hazard.left),
                );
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
                    self.flat(Rect::new(x, yy, width, 36), PANEL, 5);
                    self.text(
                        x + 5,
                        yy + 2,
                        x + width - 3,
                        0,
                        GOLD,
                        format_args!("{} years ago: {}", e.years_ago, HISTORIES[e.kind as usize]),
                    );
                    self.text(
                        x + 5,
                        yy + 18,
                        x + width - 3,
                        0,
                        INK,
                        format_args!("{} / {}", g.faction_name(e.a), g.faction_name(e.b)),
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
                    format_args!(
                        "{},{}  /  {}",
                        tx,
                        ty,
                        if known {
                            TERRAIN[g.map[p].terrain as usize]
                        } else {
                            "Unexplored"
                        }
                    ),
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
                        format_args!("{} city", g.faction_name(v.owner)),
                    );
                    self.text(
                        x + 5,
                        y + 37,
                        x + width - 3,
                        0,
                        INK,
                        format_args!(
                            "Pop {}  Food +{}  Prod +{}  Def {}",
                            v.pop, food, prod, v.hp
                        ),
                    );
                    self.text(
                        x + 5,
                        y + 55,
                        x + width - 3,
                        0,
                        INK,
                        format_args!(
                            "{}  {}/{}",
                            PROJECTS[v.project as usize], v.progress, COST[v.project as usize]
                        ),
                    );
                    self.flat(Rect::new(x + 5, y + 72, width - 10, 5), LINE, 2);
                    let progress = (width as u32 - 10)
                        * v.progress.min(COST[v.project as usize]) as u32
                        / COST[v.project as usize] as u32;
                    self.flat(Rect::new(x + 5, y + 72, progress as i16, 5), GOLD, 2);
                    self.text(
                        x + 5,
                        y + 82,
                        x + width - 3,
                        0,
                        if g.politics.revolt[i] > 0 { RED } else { GREEN },
                        format_args!(
                            "Stability {}% | revolt {}t",
                            g.politics.stability[i], g.politics.revolt[i]
                        ),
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
                        format_args!("{} {}", g.faction_name(u.owner), KINDS[u.kind as usize]),
                    );
                    self.text(
                        x + 5,
                        y + 43,
                        x + width - 3,
                        0,
                        INK,
                        format_args!(
                            "Health {} / {}   Moves {}",
                            u.hp, HP[u.kind as usize], u.moves
                        ),
                    );
                    let map = g.supply_map(u.owner);
                    self.text(
                        x + 5,
                        y + 82,
                        x + width - 3,
                        0,
                        if g.supplied(u, &map) { GREEN } else { RED },
                        format_args!(
                            "Supply: {}",
                            if g.supplied(u, &map) {
                                "Connected"
                            } else {
                                "Out of range"
                            }
                        ),
                    );
                    self.flat(Rect::new(x + 5, y + 66, width - 10, 6), LINE, 2);
                    self.flat(
                        Rect::new(
                            x + 5,
                            y + 66,
                            ((width - 10) as i32 * u.hp as i32 / HP[u.kind as usize] as i32) as i16,
                            6,
                        ),
                        GREEN,
                        2,
                    );
                } else {
                    self.text(
                        x + 5,
                        y + 25,
                        x + width - 3,
                        0,
                        INK,
                        format_args!(
                            "Deposit: {}",
                            if known {
                                RESOURCES[g.map[p].resource as usize]
                            } else {
                                "Unknown"
                            }
                        ),
                    );
                }
            }
            Menu::Map => {}
        }
        if self.hit_len > 0 {
            self.soft_keys("Select", "");
        }
        if !idle(status) {
            let line = Rect::new(r.x + 2, r.y + r.h - 19, r.w - 4, 17);
            self.flat(line, DARK, 5);
            self.text(
                x,
                line.y + 1,
                x + width,
                0,
                tone(status),
                format_args!("{}", status),
            );
        }
    }
    /// Blend this UI over a caller-provided RGB666 map row.
    pub fn scanline(&self, y: usize, row: &mut [u32]) {
        let y = y as i16;
        for op in &self.ops[..self.len] {
            match op {
                Op::Empty => {}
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
                    let (w, h, stride, off, adv) = &font::FONTS[font as usize];
                    let ly = y - yy;
                    if ly < 0 || ly >= *h as i16 {
                        continue;
                    }
                    let mut dx = x;
                    for &b in &label.b[..label.len as usize] {
                        let j = (b - 32) as usize;
                        let base = off + j * stride * h + ly as usize * stride;
                        for gx in 0..*w {
                            let sx = dx + gx as i16;
                            if sx < 0 || sx >= clip || sx >= row.len() as i16 {
                                continue;
                            }
                            let a = (ATLAS[base + gx / 2] >> (4 * (gx % 2))) & 15;
                            if a != 0 {
                                let p = &mut row[sx as usize];
                                *p = mix(*p, c, (a as u32 * 64 + 7) / 15)
                            }
                        }
                        dx += adv[j] as i16;
                        if dx >= clip {
                            break;
                        }
                    }
                }
            }
        }
    }
}
