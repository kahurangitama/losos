//! Arcade racer on the `sc-3d` engine: four places (a green valley, a red canyon, a neon city, an alpine pass), each
//! both ways round, three cars, the time of day and the weather, and five ways to race: a single race, a championship
//! of four rounds, a time trial against the ghost of your best lap, elimination and checkpoint.
//!
//! Keys in a race: Up (2) gas, Down (8) brake / reverse, Left/Right (4/6) steer, OK (5) nitro, # or 0 camera,
//! Soft-L or * pause, Soft-R frame rate, End leaves. In menus: Up/Down choose, Left/Right change, OK or Soft-L select,
//! Soft-R or * back.
#![cfg_attr(not(test), no_std)]

mod car;
mod fx;
mod game;
mod lights;
mod menu;
mod save;
mod shapes;
mod skin;
mod sound;
mod track;
mod tracks;
mod world;

use game::{Game, Input, Mode, MAX_CARS, POINTS};
use menu::{Act, Screen, Ui};
use save::{unlock, Save};
use sound::Sound;
use sc_3d::{engine_in, Engine, EngineSlot, Txt};
use sc_sdk::*;

struct App {
    engine: EngineSlot,
    game: Game,
    save: Save,
    ui: Ui,
    /// File buffer for the ghosts.
    buf: [u8; save::GHOST_BYTES],
    /// Frames counted over the last two seconds, the frame rate in tenths.
    frames: u32,
    frames_t: u32,
    fps10: u32,
    low_since: u32,
    /// The world in the pool was built for this (track, reverse, time, weather).
    built: (usize, bool, u8, u8),
    race_seen_over: bool,
}

static mut SLOT: core::mem::MaybeUninit<App> = core::mem::MaybeUninit::zeroed();

fn layout(g: &Game) -> usize {
    g.setup.track * 2 + g.setup.reverse as usize
}

impl App {
    fn load(&mut self, sys: &Sys) {
        let mut b = [0u8; Save::BYTES];
        self.save = match sys.read_file(save::SAVE_PATH, 0, &mut b) {
            Some(n) if n >= Save::BYTES => Save::decode(&b),
            _ => Save::default(),
        };
    }

    fn store(&mut self, sys: &Sys) {
        let mut b = [0u8; Save::BYTES];
        self.save.encode(&mut b);
        sys.write_file(save::SAVE_PATH, &b);
    }

    /// Build the world for the ui's setup unless it is already in the pool.
    fn build(&mut self, e: &mut Engine, sys: &Sys) {
        let s = self.ui.setup;
        let key = (s.track, s.reverse, s.time as u8, s.weather as u8);
        if key == self.built {
            self.game.setup = s;
            self.game.reset();
            return;
        }
        // say what is happening: building the land takes a moment
        e.set_size(false);
        let u = e.unit();
        e.rect(0, 0, e.w as i32, e.h as i32, rgb(8, 10, 20));
        let t = Txt::new().s("LOADING ").s(tracks::TRACKS[s.track].title);
        e.text((e.w as i32 - sc_3d::font::width(t.len(), u)) / 2, e.h as i32 / 2, t.as_str(), u, rgb(255, 220, 60));
        e.present(sys);
        sys.poll_event(0);
        self.game.start(e, s);
        self.built = key;
    }

    fn start_race(&mut self, e: &mut Engine, sys: &Sys) {
        let seed = sys.millis() | 1;
        if self.ui.mode != Mode::Cup {
            self.ui.apply_picks(seed);
            self.ui.setup.seed = seed;
        }
        self.ui.setup.mode = self.ui.mode;
        self.ui.setup.car = if menu::car_open(&self.save, self.save.car as usize) { self.save.car as usize } else { 0 };
        self.ui.setup.paint = self.save.paint as usize;
        let s = self.ui.setup;
        if s.mode != Mode::Cup {
            self.save.track = s.track as u8;
            self.save.reverse = s.reverse as u8;
            self.save.laps = s.laps as u8;
            self.save.opponents = s.opponents as u8;
            self.save.level = s.level;
            self.save.time = self.ui.time_pick;
            self.save.weather = self.ui.weather_pick;
        }
        self.build(e, sys);
        let g = &mut self.game;
        g.cam_view = self.save.view % 3;
        let lay = layout(g);
        g.record_ms = self.save.recs[lay].best_lap as i32;
        g.ghost.n = 0;
        if s.mode == Mode::TimeTrial {
            if let Some(n) = sys.read_file(save::ghost_path(lay), 0, &mut self.buf) {
                save::ghost_decode(&self.buf[..n], &mut self.game.ghost);
            }
        }
        self.race_seen_over = false;
        self.ui.nlines = 0;
        self.ui.go(Screen::Race, 0);
        self.frames = 0;
        self.frames_t = sys.millis();
        match self.save.quality {
            2 => e.set_size(true),
            _ => e.set_size(false),
        }
    }

    /// Frame rate; in a race on AUTO the picture drops to 120x160 when it is slow and comes back when it is fast.
    fn count_frame(&mut self, e: &mut Engine, now: u32, race: bool) {
        self.frames += 1;
        let span = now.wrapping_sub(self.frames_t);
        if span >= 2000 {
            self.fps10 = self.frames * 10_000 / span;
            self.frames = 0;
            self.frames_t = now;
            if race && self.save.quality == 0 {
                if !e.is_half() && self.fps10 < 200 {
                    e.set_size(true);
                    self.low_since = now;
                } else if e.is_half() && self.fps10 > 480 && now.wrapping_sub(self.low_since) > 8000 {
                    e.set_size(false);
                }
            }
        }
    }

    /// The race has ended or been left: records, medals, trophies, unlocks, the ghost, championship points.
    fn race_over(&mut self, sys: &Sys, finished: bool) {
        let g = &mut self.game;
        let s = &mut self.save;
        let ui = &mut self.ui;
        ui.nlines = 0;
        let lay = layout(g);
        let laps_done = g.nlaps as u32;
        s.distance = s.distance.saturating_add(laps_done * (g.w.track.length >> 16) as u32);
        let white = rgb(255, 255, 255);
        let gold = rgb(255, 214, 60);
        let green = rgb(120, 255, 140);
        let rec = &mut s.recs[lay];
        if g.best_lap_ms > 0 && (rec.best_lap == 0 || (g.best_lap_ms as u32) < rec.best_lap) {
            rec.best_lap = g.best_lap_ms as u32;
            ui.add_line(Txt::new().s("NEW LAP RECORD"), green);
        }
        let mode = g.setup.mode;
        let fwd = if g.setup.reverse { 0 } else { unlock::REVERSE << g.setup.track };
        let mut unlocked = 0u32;
        if finished {
            s.races += 1;
            match mode {
                Mode::Race | Mode::Cup => {
                    if rec.best_race == 0 || (g.race_ms as u32) < rec.best_race {
                        rec.best_race = g.race_ms as u32;
                    }
                    if g.place == 1 {
                        rec.wins += 1;
                        s.wins += 1;
                    }
                    if g.place <= 3 {
                        rec.podiums += 1;
                        s.podiums += 1;
                        unlocked |= unlock::RALLY | fwd;
                    }
                }
                Mode::TimeTrial => {
                    let mut medal = 0;
                    for m in 0..3 {
                        if g.best_lap_ms > 0 && g.best_lap_ms <= g.medal_ms(m) {
                            medal = 3 - m as u8;
                            break;
                        }
                    }
                    if medal > 0 {
                        let name = ["", "BRONZE", "SILVER", "GOLD"][medal as usize];
                        ui.add_line(Txt::new().s(name).s(" MEDAL"), gold);
                        unlocked |= unlock::RALLY | fwd;
                    }
                    if medal > rec.medal {
                        rec.medal = medal;
                    }
                }
                Mode::Elimination => {
                    if g.place == 1 {
                        rec.elim_wins += 1;
                        s.wins += 1;
                        unlocked |= unlock::RALLY | fwd;
                    }
                }
                Mode::Checkpoint => {
                    let laps = laps_done as u16;
                    if laps > rec.cp_laps {
                        rec.cp_laps = laps;
                        ui.add_line(Txt::new().s("MOST LAPS: ").n(laps as u32), green);
                    }
                }
            }
        }
        // the ghost of the best lap of this layout
        if g.ghost_new {
            let n = save::ghost_encode(&g.ghost, &mut self.buf);
            sys.write_file(save::ghost_path(lay), &self.buf[..n]);
            g.ghost_new = false;
        }
        // championship points
        if mode == Mode::Cup && finished {
            let res = g.results();
            for (k, &(i, _, _)) in res[..g.ncars.min(MAX_CARS)].iter().enumerate() {
                s.cup.points[i] = s.cup.points[i].saturating_add(POINTS[k] as u16);
            }
            ui.standing = s.cup.points;
            s.cup.round += 1;
            if s.cup.round >= 4 {
                s.cup.active = false;
                let best = (0..MAX_CARS).max_by_key(|&i| (s.cup.points[i], i == 0)).unwrap_or(0);
                if best == 0 {
                    if s.cup.gold {
                        unlocked |= unlock::GOLD_WON;
                        ui.add_line(Txt::new().s("GOLD CUP CHAMPION!"), gold);
                    } else {
                        unlocked |= unlock::BRONZE_WON | unlock::FORMULA | unlock::GOLD_CUP;
                        ui.add_line(Txt::new().s("BRONZE CUP CHAMPION!"), gold);
                    }
                } else {
                    ui.add_line(Txt::new().s("CHAMPION: ").s(game::NAMES[best]), white);
                }
            }
        }
        let new = unlocked & !s.unlocked;
        s.unlocked |= unlocked;
        if new & unlock::RALLY != 0 {
            ui.add_line(Txt::new().s("UNLOCKED: RALLY CAR"), gold);
        }
        if new & unlock::FORMULA != 0 {
            ui.add_line(Txt::new().s("UNLOCKED: FORMULA CAR"), gold);
        }
        if new & unlock::GOLD_CUP != 0 {
            ui.add_line(Txt::new().s("UNLOCKED: GOLD CUP"), gold);
        }
        for t in 0..4 {
            if new & (unlock::REVERSE << t) != 0 {
                ui.add_line(Txt::new().s("UNLOCKED: ").s(tracks::TRACKS[t].title).s(" REV"), gold);
            }
        }
        self.store(sys);
    }

    /// Leave the app: keep what the race has earned so far, or just the settings.
    fn leave(&mut self, sys: &Sys) {
        if matches!(self.ui.screen, Screen::Race | Screen::Pause) && !self.race_seen_over {
            self.race_over(sys, false);
        } else {
            self.store(sys);
        }
    }
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::<'static>::from_raw(api) }) else { return -1 };
    // SAFETY: single thread, the only reference; an all-zero App is valid (integers, arrays and enums whose first
    // variant is 0).
    let app = unsafe { &mut *(&raw mut SLOT).cast::<App>() };
    let e = unsafe { engine_in(&raw mut app.engine) };
    e.init();
    app.game.w.trig.init();
    app.load(&sys);
    app.ui.init(&app.save);
    app.built = (usize::MAX, false, 0, 0);
    app.build(e, &sys);
    app.game.set_player_car(app.ui.setup.car, app.ui.setup.paint);
    let mut snd = Sound::open(sys, app.save.sound);
    snd.menu();

    let mut held = 0u32;
    let mut last = sys.millis();
    loop {
        while let Some(ev) = sys.poll_event(0) {
            match ev.kind {
                EV_QUIT => {
                    app.leave(&sys);
                    return 0;
                }
                EV_KEY_DOWN => {
                    if ev.key < 32 {
                        held |= 1 << ev.key;
                    }
                    if ev.key == key::END {
                        app.leave(&sys);
                        return 0;
                    }
                    if app.ui.screen == Screen::Race {
                        match ev.key {
                            key::SOFT_L | key::STAR => {
                                app.ui.go(Screen::Pause, 0);
                                snd.hush();
                            }
                            key::POUND | key::DIGIT0 => {
                                app.game.cam_view = (app.game.cam_view + 1) % 3;
                                app.save.view = app.game.cam_view;
                            }
                            key::SOFT_R => app.save.fps ^= 1,
                            _ => {}
                        }
                        continue;
                    }
                    let was = app.ui.screen;
                    let sound_was = app.save.sound;
                    let act = app.ui.key(ev.key, &mut app.save, &mut app.game);
                    if app.save.sound != sound_was {
                        snd.set_mode(sys, app.save.sound);
                    }
                    let k = ev.key;
                    if k == key::OK || k == key::SOFT_L || k == key::DIGIT0 + 5 {
                        snd.select();
                    } else if matches!(k, key::UP | key::DOWN | key::LEFT | key::RIGHT) || [2, 4, 6, 8].iter().any(|&d| k == key::DIGIT0 + d) {
                        snd.click();
                    }
                    match act {
                        Act::Start => {
                            app.start_race(e, &sys);
                            snd.race();
                        }
                        Act::Resume => {
                            app.ui.go(Screen::Race, 0);
                            snd.race();
                            held = 0;
                        }
                        Act::Restart => {
                            if was == Screen::Pause {
                                app.race_over(&sys, false);
                            }
                            app.start_race(e, &sys);
                            snd.hush();
                            snd.race();
                        }
                        Act::Quit => {
                            app.race_over(&sys, false);
                            app.ui.go(if app.ui.mode == Mode::Cup { Screen::Cup } else { Screen::Setup }, 0);
                            app.game.reset();
                            snd.menu();
                        }
                        Act::NextRound => {
                            if was == Screen::Results && app.ui.mode == Mode::Cup {
                                app.ui.go(Screen::Standings, 0);
                            } else if app.save.cup.active {
                                app.ui.cup_setup(&app.save);
                                app.start_race(e, &sys);
                                snd.race();
                            } else {
                                app.ui.nlines = 0;
                                app.ui.go(Screen::Cup, 0);
                                app.game.reset();
                                snd.menu();
                            }
                        }
                        Act::Save => app.store(&sys),
                        Act::None => {}
                    }
                    if was == Screen::Results && app.ui.screen == Screen::Setup {
                        snd.menu();
                    }
                    if app.ui.screen == Screen::Garage || was == Screen::Garage {
                        app.game.set_player_car(app.ui.setup.car, app.ui.setup.paint);
                    }
                }
                EV_KEY_UP if ev.key < 32 => held &= !(1 << ev.key),
                _ => {}
            }
        }
        let now = sys.millis();
        let dt = (now.wrapping_sub(last) as i32).clamp(1, 50);
        last = now;
        let race = app.ui.screen == Screen::Race;
        app.game.w.textured = app.save.textures != 0;
        match app.ui.screen {
            Screen::Race => {
                app.game.update(Input::from_keys(held), dt);
                snd.frame(&app.game.sfx, dt);
                if app.game.finished() && !app.race_seen_over {
                    app.race_seen_over = true;
                    app.race_over(&sys, true);
                }
                if app.game.finished() && app.game.over_ms() > 2500 {
                    app.ui.go(Screen::Results, 0);
                    snd.hush();
                }
                app.game.render(e);
            }
            Screen::Results | Screen::Standings => {
                app.game.update(Input::default(), dt);
                app.ui.tick(dt);
                app.ui.draw(e, &mut app.game, &app.save);
            }
            Screen::Pause => {
                app.ui.tick(dt);
                app.ui.draw(e, &mut app.game, &app.save);
            }
            _ => {
                // menus: the sharp picture, a still field of view, the background rebuilt once the picks settle
                if e.is_half() {
                    e.set_size(false);
                }
                e.fov = 100;
                if app.ui.tick(dt) {
                    app.build(e, &sys);
                    app.game.set_player_car(app.ui.setup.car, app.ui.setup.paint);
                }
                app.ui.draw(e, &mut app.game, &app.save);
            }
        }
        if app.save.fps != 0 {
            let u = e.unit();
            let t = Txt::new().tenths(app.fps10).s(" FPS");
            e.text(2 * u, 23 * u, t.as_str(), u, 0xFFFF);
        }
        snd.pump();
        e.present(&sys);
        snd.pump();
        app.count_frame(e, now, race);
    }
}
