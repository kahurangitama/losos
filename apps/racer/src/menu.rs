//! Screens around the races: title, race set-up, championship, garage, records, options, pause, results and the
//! championship standings. Each draws over a slowly turning view of the current track.
use crate::car::{PAINTS, PAINT_NAMES, SPECS};
use crate::game::{Game, Mode, Setup, MAX_CARS, NAMES, POINTS};
use crate::save::{unlock, Save};
use crate::shapes::q;
use crate::tracks::TRACKS;
use crate::world::{Time, Weather};
use sc_3d::*;
use sc_sdk::{key, rgb};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Setup,
    Cup,
    Garage,
    Records,
    Options,
    Race,
    Pause,
    Results,
    Standings,
}

/// What a key press asks the app to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    None,
    /// Start a race with `ui.setup`.
    Start,
    Resume,
    Restart,
    /// Leave the race to the menus (records of laps done are kept).
    Quit,
    /// Next championship round, or back to the title after the last.
    NextRound,
    Save,
}

pub const TIME_NAMES: [&str; 4] = ["DAY", "SUNSET", "NIGHT", "RANDOM"];
pub const WEATHER_NAMES: [&str; 5] = ["CLEAR", "RAIN", "FOG", "SNOW", "RANDOM"];
const LEVEL_NAMES: [&str; 3] = ["EASY", "NORMAL", "HARD"];
const VIEW_NAMES: [&str; 3] = ["CHASE", "HIGH", "BONNET"];
const QUALITY_NAMES: [&str; 3] = ["AUTO", "HIGH 240X320", "LOW 120X160"];
const TITLE_ROWS: [&str; 8] = ["QUICK RACE", "CHAMPIONSHIP", "TIME TRIAL", "ELIMINATION", "CHECKPOINT", "GARAGE", "RECORDS", "OPTIONS"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Track,
    Dir,
    Laps,
    Cars,
    Level,
    Time,
    Weather,
    Go,
    CupKind,
    CupGo,
    CupNew,
    Car,
    Paint,
    Quality,
    View,
    Fps,
    Sound,
    Textures,
    Resume,
    Restart,
    Camera,
    QuitRace,
    Again,
    Menu,
    Next,
}

/// One championship: 4 rounds with their own time of day and weather.
pub const CUP_ROUNDS: [[(Time, Weather); 4]; 2] = [
    [(Time::Day, Weather::Clear), (Time::Sunset, Weather::Clear), (Time::Night, Weather::Clear), (Time::Day, Weather::Snow)],
    [(Time::Day, Weather::Rain), (Time::Night, Weather::Clear), (Time::Sunset, Weather::Rain), (Time::Night, Weather::Snow)],
];

pub struct Ui {
    pub screen: Screen,
    sel: usize,
    pub setup: Setup,
    pub mode: Mode,
    /// Settings as picked (time 3 and weather 4 mean random).
    pub time_pick: u8,
    pub weather_pick: u8,
    pub cup_gold: bool,
    orbit: i32,
    /// Rebuild the background when the picks have been still for a moment.
    dirty_ms: i32,
    pub msg: Txt,
    pub msg_ms: i32,
    /// Lines of the results screen.
    pub lines: [Txt; 6],
    pub nlines: usize,
    pub lines_col: [u16; 6],
    /// Championship standings of the last round, by car index.
    pub standing: [u16; MAX_CARS],
}

fn wrap(v: i32, n: i32, d: i32) -> i32 {
    (v + d).rem_euclid(n)
}

impl Ui {
    pub fn init(&mut self, s: &Save) {
        self.screen = Screen::Title;
        self.sel = 0;
        self.mode = Mode::Race;
        self.time_pick = s.time % 4;
        self.weather_pick = s.weather % 5;
        self.setup = Setup {
            mode: Mode::Race,
            track: s.track as usize % 4,
            reverse: s.reverse != 0 && s.has(unlock::REVERSE << (s.track % 4)),
            laps: s.laps.clamp(1, 9) as i32,
            opponents: s.opponents.min(5) as usize,
            level: s.level % 3,
            car: s.car as usize % 3,
            paint: s.paint as usize % 8,
            time: Time::Day,
            weather: Weather::Clear,
            seed: 1,
        };
        self.apply_picks(0);
        self.cup_gold = false;
        self.msg_ms = 0;
        self.nlines = 0;
    }

    /// Time of day and weather for the race from the picks (random ones drawn from `seed`).
    pub fn apply_picks(&mut self, seed: u32) {
        let times = [Time::Day, Time::Sunset, Time::Night];
        let weathers = [Weather::Clear, Weather::Rain, Weather::Fog, Weather::Snow];
        self.setup.time = if self.time_pick < 3 { times[self.time_pick as usize] } else { times[(seed % 3) as usize] };
        self.setup.weather = if self.weather_pick < 4 {
            weathers[self.weather_pick as usize]
        } else {
            // clear most of the time
            [Weather::Clear, Weather::Clear, Weather::Rain, Weather::Fog, Weather::Snow][((seed >> 4) % 5) as usize]
        };
    }

    fn rows(&self, s: &Save, out: &mut [Row; 9]) -> usize {
        let list: &[Row] = match self.screen {
            Screen::Setup => match self.mode {
                Mode::TimeTrial => &[Row::Track, Row::Dir, Row::Time, Row::Weather, Row::Go],
                Mode::Checkpoint => &[Row::Track, Row::Dir, Row::Cars, Row::Time, Row::Weather, Row::Go],
                Mode::Elimination => &[Row::Track, Row::Dir, Row::Cars, Row::Level, Row::Time, Row::Weather, Row::Go],
                _ => &[Row::Track, Row::Dir, Row::Laps, Row::Cars, Row::Level, Row::Time, Row::Weather, Row::Go],
            },
            Screen::Cup => {
                if s.cup.active {
                    &[Row::CupGo, Row::CupNew]
                } else {
                    &[Row::CupKind, Row::CupGo]
                }
            }
            Screen::Garage => &[Row::Car, Row::Paint],
            Screen::Options => &[Row::Sound, Row::Quality, Row::Textures, Row::View, Row::Fps],
            Screen::Pause => &[Row::Resume, Row::Restart, Row::Camera, Row::QuitRace],
            Screen::Results => {
                if self.mode == Mode::Cup {
                    &[Row::Next]
                } else {
                    &[Row::Again, Row::Menu]
                }
            }
            Screen::Standings => &[Row::Next],
            _ => &[],
        };
        out[..list.len()].copy_from_slice(list);
        list.len()
    }

    fn row_text(&self, r: Row, s: &Save, g: &Game) -> (&'static str, Txt, bool) {
        let st = &self.setup;
        match r {
            Row::Track => ("TRACK", Txt::new().s(TRACKS[st.track].title), true),
            Row::Dir => {
                let open = s.has(unlock::REVERSE << st.track);
                ("DIRECTION", Txt::new().s(if st.reverse { "REVERSE" } else if open { "FORWARD" } else { "FORWARD (REV LOCKED)" }), true)
            }
            Row::Laps => ("LAPS", Txt::new().n(st.laps as u32), true),
            Row::Cars => ("RIVALS", Txt::new().n(st.opponents as u32), true),
            Row::Level => ("LEVEL", Txt::new().s(LEVEL_NAMES[st.level as usize % 3]), true),
            Row::Time => ("TIME", Txt::new().s(TIME_NAMES[self.time_pick as usize % 4]), true),
            Row::Weather => ("WEATHER", Txt::new().s(WEATHER_NAMES[self.weather_pick as usize % 5]), true),
            Row::Go => ("START RACE", Txt::new(), true),
            Row::CupKind => {
                let open = s.has(unlock::GOLD_CUP);
                ("CUP", Txt::new().s(if self.cup_gold { "GOLD (HARD, REVERSE)" } else if open { "BRONZE" } else { "BRONZE (GOLD LOCKED)" }), true)
            }
            Row::CupGo => ("START", if s.cup.active { Txt::new().s("ROUND ").n(s.cup.round as u32 + 1).s("/4") } else { Txt::new() }, true),
            Row::CupNew => ("NEW CHAMPIONSHIP", Txt::new(), true),
            Row::Car => {
                let open = car_open(s, st.car);
                ("CAR", Txt::new().s(SPECS[st.car].name).s(if open { "" } else { " LOCKED" }), open)
            }
            Row::Paint => ("PAINT", Txt::new().s(PAINT_NAMES[st.paint % 8]), true),
            Row::Quality => ("PICTURE", Txt::new().s(QUALITY_NAMES[s.quality as usize % 3]), true),
            Row::View => ("CAMERA", Txt::new().s(VIEW_NAMES[s.view as usize % 3]), true),
            Row::Fps => ("FRAME RATE", Txt::new().s(if s.fps != 0 { "SHOWN" } else { "HIDDEN" }), true),
            Row::Sound => ("SOUND", Txt::new().s(crate::sound::MODES[s.sound as usize % 3]), true),
            Row::Textures => ("TEXTURES", Txt::new().s(if s.textures != 0 { "ON" } else { "OFF (FASTER)" }), true),
            Row::Resume => ("RESUME", Txt::new(), true),
            Row::Restart => ("RESTART", Txt::new(), true),
            Row::Camera => ("CAMERA", Txt::new().s(VIEW_NAMES[g.cam_view as usize % 3]), true),
            Row::QuitRace => ("QUIT RACE", Txt::new(), true),
            Row::Again => ("RACE AGAIN", Txt::new(), true),
            Row::Menu => ("MENU", Txt::new(), true),
            Row::Next => ("CONTINUE", Txt::new(), true),
        }
    }

    pub fn say(&mut self, t: Txt) {
        self.msg = t;
        self.msg_ms = 2200;
    }

    /// A key went down on a menu screen.
    pub fn key(&mut self, k: u16, s: &mut Save, g: &mut Game) -> Act {
        let up = k == key::UP || k == key::DIGIT0 + 2;
        let down = k == key::DOWN || k == key::DIGIT0 + 8;
        let left = k == key::LEFT || k == key::DIGIT0 + 4;
        let right = k == key::RIGHT || k == key::DIGIT0 + 6;
        let ok = k == key::OK || k == key::DIGIT0 + 5 || k == key::SOFT_L;
        let back = k == key::SOFT_R || k == key::STAR;
        if self.screen == Screen::Title {
            let n = TITLE_ROWS.len() as i32;
            if up || down {
                self.sel = wrap(self.sel as i32, n, if up { -1 } else { 1 }) as usize;
            }
            if ok {
                return self.open_title(self.sel, s);
            }
            return Act::None;
        }
        if self.screen == Screen::Records {
            if ok || back {
                self.go(Screen::Title, 6);
            }
            return Act::None;
        }
        let mut rows = [Row::Go; 9];
        let n = self.rows(s, &mut rows);
        if n == 0 {
            return Act::None;
        }
        self.sel = self.sel.min(n - 1);
        if up || down {
            self.sel = wrap(self.sel as i32, n as i32, if up { -1 } else { 1 }) as usize;
            return Act::None;
        }
        let row = rows[self.sel];
        if back {
            return match self.screen {
                Screen::Pause => Act::Resume,
                Screen::Results | Screen::Standings => self.key(key::OK, s, g),
                Screen::Garage => {
                    self.go(Screen::Title, 5);
                    Act::Save
                }
                Screen::Options => {
                    self.go(Screen::Title, 7);
                    Act::Save
                }
                _ => {
                    let at = match self.mode {
                        Mode::Race => 0,
                        Mode::Cup => 1,
                        Mode::TimeTrial => 2,
                        Mode::Elimination => 3,
                        Mode::Checkpoint => 4,
                    };
                    self.go(Screen::Title, at);
                    Act::None
                }
            };
        }
        let d = if left { -1 } else if right { 1 } else { 0 };
        let st = &mut self.setup;
        if d != 0 {
            match row {
                Row::Track => {
                    st.track = wrap(st.track as i32, 4, d) as usize;
                    st.reverse = st.reverse && s.has(unlock::REVERSE << st.track);
                    self.dirty_ms = 350;
                }
                Row::Dir => {
                    if s.has(unlock::REVERSE << st.track) {
                        st.reverse = !st.reverse;
                        self.dirty_ms = 350;
                    } else {
                        self.say(Txt::new().s("FINISH IN THE TOP 3 HERE FIRST"));
                    }
                }
                Row::Laps => st.laps = wrap(st.laps - 1, 9, d) + 1,
                Row::Cars => {
                    let lo = if self.mode == Mode::Elimination { 2 } else { 0 };
                    st.opponents = (wrap(st.opponents as i32 - lo, 6 - lo, d) + lo) as usize;
                }
                Row::Level => st.level = wrap(st.level as i32, 3, d) as u8,
                Row::Time => {
                    self.time_pick = wrap(self.time_pick as i32, 4, d) as u8;
                    self.apply_picks(0);
                    self.dirty_ms = 350;
                }
                Row::Weather => {
                    self.weather_pick = wrap(self.weather_pick as i32, 5, d) as u8;
                    self.apply_picks(0);
                    self.dirty_ms = 350;
                }
                Row::CupKind => {
                    if s.has(unlock::GOLD_CUP) {
                        self.cup_gold = !self.cup_gold;
                    } else {
                        self.say(Txt::new().s("WIN THE BRONZE CUP FIRST"));
                    }
                }
                Row::Car => {
                    st.car = wrap(st.car as i32, 3, d) as usize;
                    if car_open(s, st.car) {
                        s.car = st.car as u8;
                    }
                    g.set_player_car(st.car, st.paint);
                }
                Row::Paint => {
                    st.paint = wrap(st.paint as i32, PAINTS.len() as i32, d) as usize;
                    s.paint = st.paint as u8;
                    g.set_player_car(st.car, st.paint);
                }
                Row::Quality => s.quality = wrap(s.quality as i32, 3, d) as u8,
                Row::View => s.view = wrap(s.view as i32, 3, d) as u8,
                Row::Fps => s.fps ^= 1,
                Row::Sound => s.sound = wrap(s.sound as i32, 3, d) as u8,
                Row::Textures => s.textures ^= 1,
                Row::Camera => {
                    g.cam_view = wrap(g.cam_view as i32, 3, d) as u8;
                    s.view = g.cam_view;
                }
                _ => {}
            }
            return Act::None;
        }
        if !ok {
            return Act::None;
        }
        match row {
            Row::Go => {
                self.setup.mode = self.mode;
                return Act::Start;
            }
            Row::CupGo => {
                if !s.cup.active {
                    s.cup = crate::save::Cup { active: true, gold: self.cup_gold, round: 0, seed: (g.race_ms as u16) ^ 0x5a5a | 1, points: [0; MAX_CARS] };
                }
                self.cup_setup(s);
                return Act::Start;
            }
            Row::CupNew => {
                s.cup.active = false;
                self.sel = 0;
                return Act::Save;
            }
            Row::Car => {
                if car_open(s, self.setup.car) {
                    self.go(Screen::Title, 5);
                    return Act::Save;
                }
                self.say(Txt::new().s(car_need(self.setup.car)));
            }
            Row::Paint | Row::Quality | Row::Textures | Row::View | Row::Fps | Row::Sound => {
                let at = if self.screen == Screen::Garage { 5 } else { 7 };
                self.go(Screen::Title, at);
                return Act::Save;
            }
            Row::Resume => return Act::Resume,
            Row::Restart => return Act::Restart,
            Row::QuitRace => return Act::Quit,
            Row::Camera => {
                g.cam_view = (g.cam_view + 1) % 3;
                s.view = g.cam_view;
            }
            Row::Again => return Act::Restart,
            Row::Menu => {
                self.go(Screen::Setup, 0);
                return Act::None;
            }
            Row::Next => return Act::NextRound,
            _ => {}
        }
        Act::None
    }

    fn open_title(&mut self, row: usize, s: &Save) -> Act {
        match row {
            0..=4 => {
                self.mode = [Mode::Race, Mode::Cup, Mode::TimeTrial, Mode::Elimination, Mode::Checkpoint][row];
                if self.mode == Mode::Elimination {
                    self.setup.opponents = self.setup.opponents.max(2);
                }
                if self.mode == Mode::Cup {
                    self.cup_gold = self.cup_gold && s.has(unlock::GOLD_CUP);
                    self.go(Screen::Cup, 0);
                } else {
                    self.go(Screen::Setup, 0);
                }
            }
            5 => {
                if !car_open(s, self.setup.car) {
                    self.setup.car = s.car as usize % 3;
                }
                self.go(Screen::Garage, 0)
            }
            6 => self.go(Screen::Records, 0),
            _ => self.go(Screen::Options, 0),
        }
        Act::None
    }

    pub fn go(&mut self, to: Screen, sel: usize) {
        self.screen = to;
        self.sel = sel;
    }

    /// The setup of the next championship round.
    pub fn cup_setup(&mut self, s: &Save) {
        let c = s.cup;
        let r = c.round.min(3) as usize;
        let (time, weather) = CUP_ROUNDS[c.gold as usize][r];
        self.mode = Mode::Cup;
        self.setup = Setup {
            mode: Mode::Cup,
            track: r,
            reverse: c.gold,
            laps: 3,
            opponents: 5,
            level: if c.gold { 2 } else { 1 },
            car: s.car as usize % 3,
            paint: s.paint as usize % 8,
            time,
            weather,
            seed: c.seed as u32 * 2654435761 | 1,
        };
    }

    /// Advance time on the menus; true when the background should be rebuilt now.
    pub fn tick(&mut self, dt: i32) -> bool {
        self.orbit = (self.orbit + dt * 4096 / 40_000) & 4095;
        if self.msg_ms > 0 {
            self.msg_ms -= dt;
        }
        if self.dirty_ms > 0 {
            self.dirty_ms -= dt;
            return self.dirty_ms <= 0;
        }
        false
    }

    /// The menu screen over the view of the track.
    pub fn draw(&mut self, e: &mut Engine, g: &mut Game, s: &Save) {
        let racing = matches!(self.screen, Screen::Pause | Screen::Results | Screen::Standings);
        if racing {
            if self.screen == Screen::Pause {
                let cam = g.camera(e);
                g.render_scene(e, &cam, g.cam_view != 2);
            } else {
                g.render(e);
            }
        } else {
            let (p, hd) = g.player_at();
            let garage = self.screen == Screen::Garage;
            let (dist, up, a) = if garage { (q(6.5), q(1.7), self.orbit * 2) } else { (q(14.0), q(5.5), self.orbit) };
            let ang = hd + a;
            let (sn, cs) = (e.trig.sin(ang) as i64, e.trig.cos(ang) as i64);
            let pos = [p[0] - ((sn * dist as i64) >> 14) as i32, p[1] + up, p[2] - ((cs * dist as i64) >> 14) as i32];
            let cam = Camera { pos, yaw: ang, pitch: if garage { -190 } else { -230 } };
            g.render_scene(e, &cam, true);
        }
        let u = e.unit();
        let (w, h) = (e.w as i32, e.h as i32);
        let white = rgb(255, 255, 255);
        let yellow = rgb(255, 220, 60);
        let grey = rgb(150, 150, 160);
        match self.screen {
            Screen::Title => {
                title(e, u, w);
                let top = 46 * u;
                e.veil(12 * u, top - 4 * u, w - 24 * u, (TITLE_ROWS.len() as i32) * 12 * u + 6 * u, rgb(8, 10, 20), 1);
                for (i, r) in TITLE_ROWS.iter().enumerate() {
                    let y = top + i as i32 * 12 * u;
                    let sel = i == self.sel;
                    let c = if sel { yellow } else { white };
                    let x = (w - font::width(r.len(), 2 * u)) / 2;
                    e.text(x, y, r, 2 * u, c);
                    if sel {
                        e.text(x - 9 * u, y, ">", 2 * u, yellow);
                    }
                }
                footer(e, u, w, h, "SELECT", "");
            }
            Screen::Records => self.draw_records(e, s, u, w, h),
            Screen::Results => self.draw_results(e, g, s, u, w, h),
            Screen::Standings => self.draw_standings(e, s, u, w, h),
            _ => {
                let head = match self.screen {
                    Screen::Setup => ["QUICK RACE", "CHAMPIONSHIP", "TIME TRIAL", "ELIMINATION", "CHECKPOINT"][match self.mode {
                        Mode::Race => 0,
                        Mode::Cup => 1,
                        Mode::TimeTrial => 2,
                        Mode::Elimination => 3,
                        Mode::Checkpoint => 4,
                    }],
                    Screen::Cup => "CHAMPIONSHIP",
                    Screen::Garage => "GARAGE",
                    Screen::Options => "OPTIONS",
                    Screen::Pause => "PAUSED",
                    _ => "",
                };
                e.text((w - font::width(head.len(), 2 * u)) / 2, 8 * u, head, 2 * u, yellow);
                let mut rows = [Row::Go; 9];
                let n = self.rows(s, &mut rows);
                let top = if self.screen == Screen::Garage { h - 46 * u } else { 30 * u };
                e.veil(6 * u, top - 4 * u, w - 12 * u, n as i32 * 13 * u + 6 * u, rgb(8, 10, 20), 1);
                for (i, &r) in rows[..n].iter().enumerate() {
                    let (label, val, open) = self.row_text(r, s, g);
                    let y = top + i as i32 * 13 * u;
                    let sel = i == self.sel;
                    let c = if !open { grey } else if sel { yellow } else { white };
                    e.text(10 * u, y, label, u, c);
                    if val.len() > 0 {
                        let vx = w - 10 * u - font::width(val.len(), u);
                        e.text(vx, y + 6 * u, val.as_str(), u, c);
                        if sel {
                            e.text(vx - 6 * u, y + 6 * u, "<", u, yellow);
                            e.text(w - 8 * u, y + 6 * u, ">", u, yellow);
                        }
                    } else if sel {
                        e.text(10 * u + font::width(label.len(), u) + 3 * u, y, "<", u, yellow);
                    }
                }
                self.draw_extra(e, g, s, u, w, h, top + n as i32 * 13 * u + 6 * u);
                let (l, r) = match self.screen {
                    Screen::Pause => ("SELECT", "RESUME"),
                    _ => ("SELECT", "BACK"),
                };
                footer(e, u, w, h, l, r);
            }
        }
        if self.msg_ms > 0 {
            let y = h / 2 + 40 * u;
            e.veil(0, y - 3 * u, w, 11 * u, rgb(60, 10, 10), 1);
            e.text((w - font::width(self.msg.len(), u)) / 2, y, self.msg.as_str(), u, white);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_extra(&self, e: &mut Engine, g: &Game, s: &Save, u: i32, w: i32, h: i32, y: i32) {
        let grey = rgb(170, 170, 180);
        let yellow = rgb(255, 220, 60);
        match self.screen {
            Screen::Setup => {
                let layout = self.setup.track * 2 + self.setup.reverse as usize;
                let r = &s.recs[layout];
                let mut yy = y + 2 * u;
                if r.best_lap > 0 {
                    let t = Txt::new().s("RECORD LAP ").time_ms(r.best_lap);
                    e.text(10 * u, yy, t.as_str(), u, grey);
                    yy += 8 * u;
                }
                if self.mode == Mode::TimeTrial {
                    let names = ["GOLD", "SILVER", "BRONZE"];
                    for (k, nm) in names.iter().enumerate() {
                        let t = Txt::new().s(nm).s(" ").time_ms(g.medal_ms(k) as u32);
                        let col = [rgb(255, 210, 60), rgb(210, 214, 226), rgb(210, 140, 80)][k];
                        e.text(10 * u, yy, t.as_str(), u, col);
                        yy += 8 * u;
                    }
                    let m = ["NO MEDAL YET", "BRONZE WON", "SILVER WON", "GOLD WON"][r.medal.min(3) as usize];
                    e.text(10 * u, yy, m, u, yellow);
                } else if self.mode == Mode::Checkpoint && r.cp_laps > 0 {
                    let t = Txt::new().s("MOST LAPS ").n(r.cp_laps as u32);
                    e.text(10 * u, yy, t.as_str(), u, grey);
                }
            }
            Screen::Cup => {
                let mut yy = y + 2 * u;
                let gold = if s.cup.active { s.cup.gold } else { self.cup_gold };
                for r in 0..4 {
                    let (t, wth) = CUP_ROUNDS[gold as usize][r];
                    let line = Txt::new().n(r as u32 + 1).s(". ").s(TRACKS[r].title).s(" ").s(TIME_NAMES[t as usize]);
                    let line = if wth != Weather::Clear { line.s(" ").s(WEATHER_NAMES[wth as usize]) } else { line };
                    let done = s.cup.active && (r as u8) < s.cup.round;
                    e.text(10 * u, yy, line.as_str(), u, if done { rgb(110, 200, 110) } else { grey });
                    yy += 8 * u;
                }
                if s.cup.active {
                    let pts = Txt::new().s("YOUR POINTS ").n(s.cup.points[0] as u32);
                    e.text(10 * u, yy + 2 * u, pts.as_str(), u, yellow);
                }
                let cups = Txt::new().s("TROPHIES ").s(if s.has(unlock::BRONZE_WON) { "BRONZE " } else { "" }).s(if s.has(unlock::GOLD_WON) { "GOLD" } else { "" });
                e.text(10 * u, h - 20 * u, cups.as_str(), u, yellow);
            }
            Screen::Garage => {
                let spec = &SPECS[self.setup.car];
                let labels = ["SPEED", "ACCEL", "GRIP", "OFF ROAD"];
                let mut yy = 30 * u;
                for (k, l) in labels.iter().enumerate() {
                    e.text(10 * u, yy, l, u, grey);
                    for b in 0..5 {
                        let c = if (b as u8) < spec.bars[k] { rgb(255, 200, 60) } else { rgb(50, 50, 60) };
                        e.rect(48 * u + b * 7 * u, yy, 6 * u, 5 * u, c);
                    }
                    yy += 8 * u;
                }
                if !car_open(s, self.setup.car) {
                    let need = car_need(self.setup.car);
                    e.text((w - font::width(need.len(), u)) / 2, yy + 3 * u, need, u, rgb(255, 120, 90));
                }
            }
            _ => {}
        }
    }

    fn draw_records(&self, e: &mut Engine, s: &Save, u: i32, w: i32, h: i32) {
        let yellow = rgb(255, 220, 60);
        let white = rgb(255, 255, 255);
        let grey = rgb(170, 170, 180);
        e.veil(0, 0, w, h, rgb(6, 8, 16), 1);
        e.text((w - font::width(7, 2 * u)) / 2, 8 * u, "RECORDS", 2 * u, yellow);
        let mut y = 28 * u;
        for t in 0..4 {
            e.text(6 * u, y, TRACKS[t].title, u, white);
            y += 7 * u;
            for rev in 0..2 {
                let r = &s.recs[t * 2 + rev];
                let medal = ["-", "B", "S", "G"][r.medal.min(3) as usize];
                let lap = if r.best_lap > 0 { Txt::new().time_ms(r.best_lap) } else { Txt::new().s("-:--.-") };
                let line = Txt::new().s(if rev == 1 { " REV " } else { " FWD " }).s(lap.as_str()).s(" ").s(medal).s(" W").n(r.wins as u32);
                let open = rev == 0 || s.has(unlock::REVERSE << t);
                e.text(6 * u, y, if open { line.as_str() } else { " REV LOCKED" }, u, grey);
                y += 7 * u;
            }
            y += 3 * u;
        }
        let km = s.distance / 250; // 4 km/h per unit/s: a unit is about 1/250 km
        let tot = Txt::new().s("RACES ").n(s.races).s(" WINS ").n(s.wins).s(" PODIUMS ").n(s.podiums);
        e.text(6 * u, y, tot.as_str(), u, white);
        let d = Txt::new().s("DRIVEN ").n(km).s(" KM");
        e.text(6 * u, y + 8 * u, d.as_str(), u, white);
        let cups = Txt::new().s("CUPS ").s(if s.has(unlock::BRONZE_WON) { "BRONZE " } else { "" }).s(if s.has(unlock::GOLD_WON) { "GOLD" } else { "" });
        e.text(6 * u, y + 16 * u, cups.as_str(), u, yellow);
        footer(e, u, w, h, "", "BACK");
    }

    fn draw_results(&mut self, e: &mut Engine, g: &Game, s: &Save, u: i32, w: i32, h: i32) {
        let yellow = rgb(255, 220, 60);
        let white = rgb(255, 255, 255);
        e.veil(4 * u, 4 * u, w - 8 * u, h - 8 * u, rgb(6, 8, 16), 1);
        let head = match g.setup.mode {
            Mode::TimeTrial => "TIME TRIAL",
            Mode::Checkpoint => "TIME UP",
            _ if g.place == 1 => "YOU WIN!",
            _ => "FINISH",
        };
        e.text((w - font::width(head.len(), 2 * u)) / 2, 10 * u, head, 2 * u, yellow);
        let mut y = 30 * u;
        if g.setup.mode == Mode::TimeTrial || g.setup.mode == Mode::Checkpoint {
            for k in 0..g.nlaps.min(9) {
                let best = g.laps[k] == g.best_lap_ms;
                let t = Txt::new().s("LAP ").n(k as u32 + 1).s("  ").time_ms(g.laps[k] as u32);
                e.text(14 * u, y, t.as_str(), u, if best { yellow } else { white });
                y += 8 * u;
            }
            if g.setup.mode == Mode::Checkpoint {
                let t = Txt::new().s("CHECKPOINTS ").n(g.cps as u32);
                e.text(14 * u, y, t.as_str(), u, white);
                y += 8 * u;
            }
        } else {
            let res = g.results();
            for (k, &(i, done, ms)) in res[..g.ncars].iter().enumerate() {
                let p = g.car_paint(i);
                e.rect(10 * u, y, 4 * u, 5 * u, rgb(p[0], p[1], p[2]));
                let name = Txt::new().n(k as u32 + 1).s(". ").s(NAMES[i]);
                let col = if i == 0 { yellow } else { white };
                e.text(17 * u, y, name.as_str(), u, col);
                let t = if g.is_out(i) {
                    Txt::new().s("OUT")
                } else if done {
                    Txt::new().time_ms(ms as u32)
                } else {
                    Txt::new().s("RACING")
                };
                e.text(w - 12 * u - font::width(t.len(), u), y, t.as_str(), u, col);
                y += 8 * u;
            }
        }
        y += 4 * u;
        if g.best_lap_ms > 0 {
            let t = Txt::new().s("BEST LAP ").time_ms(g.best_lap_ms as u32);
            e.text(14 * u, y, t.as_str(), u, white);
            y += 9 * u;
        }
        for k in 0..self.nlines {
            let l = &self.lines[k];
            e.text((w - font::width(l.len(), u)) / 2, y, l.as_str(), u, self.lines_col[k]);
            y += 8 * u;
        }
        let mut rows = [Row::Go; 9];
        let n = self.rows(s, &mut rows);
        let by = h - 16 * u - n as i32 * 9 * u;
        for (i, &r) in rows[..n].iter().enumerate() {
            let (label, _, _) = self.row_text(r, s, g);
            let c = if i == self.sel { yellow } else { white };
            let x = (w - font::width(label.len(), u * 2)) / 2;
            e.text(x, by + i as i32 * 12 * u, label, 2 * u, c);
        }
        footer(e, u, w, h, "SELECT", "");
    }

    fn draw_standings(&self, e: &mut Engine, s: &Save, u: i32, w: i32, h: i32) {
        let yellow = rgb(255, 220, 60);
        let white = rgb(255, 255, 255);
        e.veil(4 * u, 4 * u, w - 8 * u, h - 8 * u, rgb(6, 8, 16), 1);
        let done = !s.cup.active;
        let head = if done { "FINAL STANDINGS" } else { "STANDINGS" };
        e.text((w - font::width(head.len(), 2 * u)) / 2, 12 * u, head, 2 * u, yellow);
        let mut order = [0usize, 1, 2, 3, 4, 5];
        order.sort_unstable_by(|&a, &b| self.standing[b].cmp(&self.standing[a]).then(a.cmp(&b)));
        let mut y = 32 * u;
        for (k, &i) in order.iter().enumerate() {
            let t = Txt::new().n(k as u32 + 1).s(". ").s(NAMES[i]);
            let p = Txt::new().n(self.standing[i] as u32).s(" PTS");
            let c = if i == 0 { yellow } else { white };
            e.text(16 * u, y, t.as_str(), u, c);
            e.text(w - 16 * u - font::width(p.len(), u), y, p.as_str(), u, c);
            y += 9 * u;
        }
        let pts = Txt::new().s("POINTS: ").n(POINTS[0] as u32).s(" ").n(POINTS[1] as u32).s(" ").n(POINTS[2] as u32).s(" ").n(POINTS[3] as u32).s(" ").n(POINTS[4] as u32).s(" ").n(POINTS[5] as u32);
        e.text((w - font::width(pts.len(), u)) / 2, y + 4 * u, pts.as_str(), u, rgb(150, 150, 160));
        for k in 0..self.nlines {
            let l = &self.lines[k];
            e.text((w - font::width(l.len(), u)) / 2, y + 16 * u + k as i32 * 8 * u, l.as_str(), u, self.lines_col[k]);
        }
        e.text((w - font::width(8, 2 * u)) / 2, h - 30 * u, "CONTINUE", 2 * u, yellow);
        footer(e, u, w, h, "SELECT", "");
    }

    pub fn add_line(&mut self, t: Txt, col: u16) {
        if self.nlines < self.lines.len() {
            self.lines[self.nlines] = t;
            self.lines_col[self.nlines] = col;
            self.nlines += 1;
        }
    }
}

pub fn car_open(s: &Save, kind: usize) -> bool {
    match kind {
        1 => s.has(unlock::RALLY),
        2 => s.has(unlock::FORMULA),
        _ => true,
    }
}

fn car_need(kind: usize) -> &'static str {
    match kind {
        1 => "FINISH ON A PODIUM OR WIN A MEDAL",
        2 => "WIN THE BRONZE CUP",
        _ => "",
    }
}

fn title(e: &mut Engine, u: i32, w: i32) {
    let big = 5 * u;
    let x = (w - font::width(5, big)) / 2;
    e.text(x + u, 13 * u, "RACER", big, rgb(150, 20, 20));
    e.text(x, 12 * u, "RACER", big, rgb(255, 210, 60));
    e.rect(x, 12 * u + 28 * u, font::width(5, big), u, rgb(255, 120, 40));
}

fn footer(e: &mut Engine, u: i32, w: i32, h: i32, l: &str, r: &str) {
    e.veil(0, h - 9 * u, w, 9 * u, rgb(0, 0, 0), 1);
    e.text(3 * u, h - 7 * u, l, u, rgb(220, 220, 230));
    e.text(w - 3 * u - font::width(r.len(), u), h - 7 * u, r, u, rgb(220, 220, 230));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::tests::{rig, zeroed};

    fn ppm(e: &Engine, path: &str) {
        let mut out = format!("P6\n{} {}\n255\n", e.w, e.h).into_bytes();
        for &p in &e.fb[..e.w * e.h] {
            out.extend([((p >> 11) << 3) as u8, (((p >> 5) & 63) << 2) as u8, ((p & 31) << 3) as u8]);
        }
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn every_screen_draws_and_the_keys_move_through_them() {
        let (mut e, mut g) = rig(Setup::default());
        let mut s = Save::default();
        let mut ui: Box<Ui> = zeroed();
        ui.init(&s);
        let shots = std::env::var("MENU_SHOTS").ok();
        for (k, scr) in [Screen::Title, Screen::Setup, Screen::Cup, Screen::Garage, Screen::Records, Screen::Options].into_iter().enumerate() {
            ui.go(scr, 0);
            ui.tick(500);
            ui.draw(&mut e, &mut g, &s);
            if let Some(p) = &shots {
                ppm(&e, &format!("{p}{k}.ppm"));
            }
        }
        // title -> quick race -> start
        ui.go(Screen::Title, 0);
        assert_eq!(ui.key(key::OK, &mut s, &mut g), Act::None);
        assert_eq!(ui.screen, Screen::Setup);
        for _ in 0..7 {
            ui.key(key::DOWN, &mut s, &mut g);
        }
        assert_eq!(ui.key(key::OK, &mut s, &mut g), Act::Start);
        // a locked car cannot be taken, the reverse direction neither
        ui.go(Screen::Garage, 0);
        ui.key(key::RIGHT, &mut s, &mut g);
        assert_eq!(s.car, 0);
        s.unlocked |= unlock::RALLY;
        ui.key(key::RIGHT, &mut s, &mut g);
        ui.key(key::LEFT, &mut s, &mut g);
        assert_eq!(s.car, 1);
        ui.go(Screen::Setup, 1);
        ui.key(key::RIGHT, &mut s, &mut g);
        assert!(!ui.setup.reverse);
        // the results and the pause draw over the race
        g.race_ms = 61_000;
        ui.add_line(Txt::new().s("NEW LAP RECORD"), 0xffff);
        for (k, scr) in [Screen::Results, Screen::Pause].into_iter().enumerate() {
            ui.go(scr, 0);
            ui.draw(&mut e, &mut g, &s);
            if let Some(p) = &shots {
                ppm(&e, &format!("{p}{}.ppm", 6 + k));
            }
        }
    }
}
