//! Keys, menus, saves and frame pacing between the game and the OS.
use crate::sound::{Before, Effect, Mode, Tune};
use sc_sdk::{key, Event, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};
use tiny_kingdoms::{
    input::{Controller, Menu},
    render::{self, Motion, Scene, View, MAP_H},
    save::{self, SAVE_SIZE},
    text::Lang,
    ui::{self, PlatformCommand, Screen},
    Error, Game,
};

pub const W: usize = 240;
const H: usize = 320;
/// The map lies between the header and the command bar.
const MAP_Y: usize = 40;
const STRIP_ROWS: usize = 16;
pub const STRIP: usize = W * STRIP_ROWS;

const FOLDER: &str = "/saves";
/// Each save is written twice: a write cut short by a flat battery leaves the other copy.
const MANUAL: [&str; 2] = ["/saves/KINGDOMS.BAK", "/saves/KINGDOMS.SAV"];
const AUTO: [&str; 2] = ["/saves/KINGDOMS.AU2", "/saves/KINGDOMS.AUT"];
const SOUND: &str = "/saves/KINGDOMS.SND";
const AUTOSAVE_TURNS: u32 = 5;

const TWEEN_MS: u32 = 500;
/// Idle animation: clouds and swaying units.
const IDLE_FRAME_MS: u32 = 200;
/// Without a key for this long the picture stands still, to spare the battery.
const REST_AFTER_MS: u32 = 60_000;
/// The output has to be filled this often.
const SOUND_MS: u32 = 20;
/// The music fades before another takes its place.
const FADE_MS: u32 = 300;
const REPEAT_DELAY_MS: u32 = 400;
const REPEAT_MS: u32 = 110;

/// What the game needs from the system.
pub trait Os {
    fn event(&mut self, timeout_ms: u32) -> Option<Event>;
    fn millis(&self) -> u32;
    /// Full-width rows of RGB565 from row `y`.
    fn blit(&mut self, y: u16, rows: &[u16]);
    fn read(&mut self, path: &str, buf: &mut [u8]) -> Option<usize>;
    fn write(&mut self, path: &str, data: &[u8]) -> bool;
    fn make_dir(&mut self, path: &str);
    /// Code of the language to speak.
    fn language(&self) -> [u8; 4];
    /// False: there is no synthesizer, and nothing below does anything.
    fn has_sound(&self) -> bool;
    /// From its start, over and over; `None` stops it.
    fn music(&mut self, tune: Option<Tune>);
    fn fade_music(&mut self);
    fn effect(&mut self, effect: Effect);
    /// Keep the sound going; to be called often. True while there is something to hear.
    fn pump(&mut self) -> bool;
    /// Silence, until the next `pump`.
    fn quiet(&mut self);
}

fn explain(e: Error, g: &Game) -> &'static str {
    match e {
        Error::Locked if g.observer => "Observer mode: only watching",
        Error::Invalid => "Not possible here",
        Error::NotOwned => "That is not yours",
        Error::Occupied => "The place is taken",
        Error::Impassable => "Units cannot go there",
        Error::NoMoves => "No moves left this turn",
        Error::Peace => "You are not at war with them",
        Error::TooFar => "Too far away",
        Error::Limit => "The limit is reached",
        Error::Locked => "Not available yet",
        Error::Poor => "Not enough resources",
        Error::NoTarget => "Nothing to act on here",
        Error::Refused => "They refused",
    }
}

fn arrow(k: u16) -> Option<(i16, i16)> {
    Some(match k {
        key::UP => (0, -1),
        key::DOWN => (0, 1),
        key::LEFT => (-1, 0),
        key::RIGHT => (1, 0),
        _ => return None,
    })
}

pub struct App<'a, O: Os> {
    os: O,
    scene: &'a mut Scene,
    pixels: &'a mut [u16; STRIP],
    game: Game,
    ctl: Controller,
    screen: Screen,
    lang: Lang,
    /// In English, translated on the screen.
    status: &'static str,
    focus: usize,
    /// Units before the last action and when it happened, while they are on the way.
    motion: Option<(Motion, u32)>,
    held: Option<(u16, u32)>,
    last_key: u32,
    saved_turn: u32,
    /// When the picture was last drawn.
    painted: u32,
    sound: Mode,
    tune: Option<Tune>,
    /// The music fades since then.
    fading: Option<u32>,
}

impl<'a, O: Os> App<'a, O> {
    pub fn new(mut os: O, scene: &'a mut Scene, pixels: &'a mut [u16; STRIP]) -> Self {
        let restored = load(&mut os, AUTO);
        let now = os.millis();
        let fresh = restored.is_none();
        let game = restored.unwrap_or_else(|| Game::campaign(tiny_kingdoms::hash(now as u64 ^ 0x6b69_6e67), 0, 0));
        let mut ctl = Controller::new(&game);
        ctl.tile = 24;
        if fresh {
            ctl.menu = Menu::House;
        }
        let lang = Lang::from_code(os.language());
        let screen = Screen::speaking(lang, &game, &ctl, W, H, "");
        let saved_turn = game.turn as u32;
        let mut b = [0];
        let sound = os.read(SOUND, &mut b).map_or(Mode::All, |_| Mode::from_byte(b[0]));
        Self { os, scene, pixels, game, ctl, screen, lang, status: "", focus: 0, motion: None, held: None, last_key: now, saved_turn, painted: now, sound, tune: None, fading: None }
    }

    pub fn run(&mut self) {
        self.refresh();
        self.paint(true);
        loop {
            let now = self.os.millis();
            let animated = self.ctl.menu == Menu::Map && now.wrapping_sub(self.last_key) < REST_AFTER_MS;
            let sounds = self.play(now);
            let mut wait = if self.motion.is_some() {
                0
            } else if animated {
                IDLE_FRAME_MS
            } else {
                1000
            };
            if sounds {
                wait = wait.min(SOUND_MS);
            }
            if let Some((_, at)) = self.held {
                wait = wait.min((at.wrapping_sub(now) as i32).max(0) as u32);
            }
            let mut acted = false;
            let mut event = self.os.event(wait);
            while let Some(e) = event {
                match e.kind {
                    EV_QUIT => return self.leave(),
                    EV_KEY_DOWN if e.key == key::END => return self.leave(),
                    EV_KEY_DOWN => {
                        let now = self.os.millis();
                        self.last_key = now;
                        self.held = arrow(e.key).map(|_| (e.key, now.wrapping_add(REPEAT_DELAY_MS)));
                        self.press(e.key);
                        acted = true;
                    }
                    EV_KEY_UP if self.held.is_some_and(|(k, _)| k == e.key) => self.held = None,
                    _ => {}
                }
                event = self.os.event(0);
            }
            if let Some((k, at)) = self.held {
                let now = self.os.millis();
                if now.wrapping_sub(at) as i32 >= 0 {
                    self.held = Some((k, now.wrapping_add(REPEAT_MS)));
                    self.last_key = now;
                    self.press(k);
                    acted = true;
                }
            }
            if acted {
                self.refresh();
                self.paint(true);
            } else if self.motion.is_some() || animated && self.os.millis().wrapping_sub(self.painted) >= IDLE_FRAME_MS {
                self.paint(false);
            }
        }
    }

    /// Music and effects go on. False if there is nothing to wait for.
    fn play(&mut self, now: u32) -> bool {
        if !self.os.has_sound() || self.sound == Mode::Off {
            return false;
        }
        // like the picture, the music rests when nobody plays
        if now.wrapping_sub(self.last_key) >= REST_AFTER_MS {
            self.os.quiet();
            return false;
        }
        let want = (self.sound == Mode::All).then(|| Tune::of(&self.game));
        if want == self.tune {
            // back before it had faded: it starts anew
            if self.fading.take().is_some() {
                self.os.music(want);
            }
        } else if self.tune.is_none() || self.fading.is_some_and(|t| now.wrapping_sub(t) >= FADE_MS) {
            self.os.music(want);
            (self.tune, self.fading) = (want, None);
        } else if self.fading.is_none() {
            self.os.fade_music();
            self.fading = Some(now);
        }
        self.os.pump()
    }

    fn effect(&mut self, e: Effect) {
        if self.sound != Mode::Off && self.os.has_sound() {
            self.os.effect(e);
            self.os.pump();
        }
    }

    fn change_sound(&mut self) {
        if !self.os.has_sound() {
            self.status = "Get the synthesizer in Caviar";
            return;
        }
        self.sound = self.sound.next();
        if self.sound == Mode::Off {
            self.os.music(None);
            self.os.quiet();
            (self.tune, self.fading) = (None, None);
        }
        self.effect(Effect::Select);
        self.os.make_dir(FOLDER);
        self.os.write(SOUND, &[self.sound as u8]);
    }

    fn leave(&mut self) {
        self.store(AUTO);
    }

    fn store(&mut self, copies: [&str; 2]) -> bool {
        let mut data = [0; SAVE_SIZE];
        let Ok(n) = save::encode(&self.game, &mut data) else { return false };
        self.os.make_dir(FOLDER);
        copies.into_iter().all(|path| self.os.write(path, &data[..n]))
    }

    fn press(&mut self, k: u16) {
        self.status = "";
        let menu = self.ctl.menu;
        if menu != Menu::Map {
            let paged = matches!(menu, Menu::Projects | Menu::ProjectPage(_) | Menu::Research | Menu::ResearchPage(_) | Menu::Guide { .. });
            match k {
                key::LEFT if paged => self.act('8'),
                key::RIGHT if paged => self.act('9'),
                key::OK | key::SOFT_L => {
                    if let Some(c) = self.screen.entry(self.focus) {
                        self.act(c);
                    }
                }
                key::SOFT_R => self.ctl.menu = menu.parent(),
                key::CALL => self.ctl.menu = Menu::Map,
                k if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) => self.act((b'0' + (k - key::DIGIT0) as u8) as char),
                k => {
                    if let Some((dx, dy)) = arrow(k) {
                        self.focus = self.screen.step(self.focus, dx, dy);
                    }
                }
            }
            // A page turned in place keeps the line, any other menu starts at the top.
            if self.ctl.menu != menu && !(paged && matches!(self.ctl.menu, Menu::ProjectPage(_) | Menu::ResearchPage(_) | Menu::Guide { .. })) {
                self.focus = 0;
            }
            return;
        }
        self.focus = 0;
        match k {
            key::UP => self.act('2'),
            key::DOWN => self.act('8'),
            key::LEFT => self.act('4'),
            key::RIGHT => self.act('6'),
            key::OK => self.act('5'),
            key::STAR => self.act('*'),
            key::POUND => self.act('#'),
            key::SOFT_L => self.act('m'),
            key::SOFT_R => self.act(if self.ctl.selected.is_some() { 's' } else { 'i' }),
            key::CALL => self.act('g'),
            k if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) => self.act((b'0' + (k - key::DIGIT0) as u8) as char),
            _ => {}
        }
    }

    /// One key of the game's own controller.
    fn act(&mut self, c: char) {
        match ui::platform_command(&self.ctl, c) {
            Some(PlatformCommand::Save) => {
                self.status = if self.store(MANUAL) { "Saved to the memory card" } else { "Not saved: check the memory card" };
                return;
            }
            Some(PlatformCommand::Load) => {
                match load(&mut self.os, MANUAL) {
                    Some(g) => {
                        self.game = g;
                        self.restart();
                        self.status = "Save restored";
                    }
                    None => self.status = "No save on the memory card",
                }
                return;
            }
            Some(PlatformCommand::Sound) => return self.change_sound(),
            None => {}
        }
        let on_map = self.ctl.menu == Menu::Map;
        let choosing = matches!(self.ctl.menu, Menu::Scenario(_));
        let (before, turn) = (Motion::capture(&self.game), self.game.turn as u32);
        let (heard, selected) = (Before::new(&self.game), self.ctl.selected);
        let result = if on_map && c == '0' {
            // the others think longer than the sound lasts
            let Self { game, os, .. } = self;
            game.end_turn_with(&mut || {
                os.pump();
            });
            self.ctl.selected = None;
            Ok(())
        } else {
            self.ctl.key(&mut self.game, c)
        };
        if choosing && self.ctl.menu == Menu::Map {
            self.effect(Effect::City);
            return self.restart();
        }
        let new = self.ctl.selected.is_some() && self.ctl.selected != selected;
        match heard.heard(&self.game) {
            Some(e) => self.effect(e),
            None if result.is_err() => {}
            None if new => self.effect(Effect::Select),
            None => {}
        }
        if before.differs(&self.game) {
            self.motion = Some((before, self.os.millis()));
        }
        match result {
            Ok(()) => {}
            // OK on an own city without a unit leads to what can be done there.
            Err(Error::NoTarget) if on_map && c == '5' && self.own_city() => self.ctl.menu = Menu::Inspect,
            Err(Error::NoTarget) if on_map && c == '#' => self.status = "All units have moved: 0 ends the turn",
            Err(e) => {
                self.status = explain(e, &self.game);
                self.effect(Effect::Refused);
            }
        }
        if self.game.turn as u32 != turn && self.game.turn as u32 >= self.saved_turn + AUTOSAVE_TURNS {
            self.saved_turn = self.game.turn as u32;
            if !self.store(AUTO) {
                self.status = "Autosave failed: no memory card?";
            }
        }
    }

    fn own_city(&self) -> bool {
        self.game.city_at(self.ctl.cursor).is_some_and(|i| self.game.cities[i].owner == 0)
    }

    /// After the whole game was replaced.
    fn restart(&mut self) {
        let tile = self.ctl.tile;
        self.ctl = Controller::new(&self.game);
        self.ctl.tile = tile;
        self.motion = None;
        self.saved_turn = self.game.turn as u32;
    }

    fn view(&self) -> View {
        let mut v = View::centered(self.ctl.cursor, self.ctl.tile, W, MAP_H, self.game.observer);
        v.selected = self.ctl.selected.and_then(|i| self.game.units.get(i)).filter(|u| u.owner == 0).map(|u| u.pos);
        v
    }

    fn refresh(&mut self) {
        self.ctl.sound = if self.os.has_sound() { self.sound as u8 } else { 3 };
        self.screen = Screen::speaking(self.lang, &self.game, &self.ctl, W, H, self.status);
        if self.ctl.menu != Menu::Map {
            self.focus = self.focus.min(self.screen.entries().saturating_sub(1));
            self.screen.focus(self.focus);
        }
        let view = self.view();
        let sounds = self.sounds();
        let Self { scene, game, os, .. } = self;
        scene.update_with(game, view, &mut || {
            if sounds {
                os.pump();
            }
        });
        self.scene.move_units(&self.game, None);
    }

    /// The sound is to be kept going, also in the middle of work.
    fn sounds(&self) -> bool {
        self.sound != Mode::Off && self.os.has_sound() && self.os.millis().wrapping_sub(self.last_key) < REST_AFTER_MS
    }

    /// `all`: also the header, the command bar and menus, which only keys change.
    fn paint(&mut self, all: bool) {
        let now = self.os.millis();
        self.painted = now;
        let sounds = self.sounds();
        if let Some((before, since)) = &self.motion {
            let t = now.wrapping_sub(*since);
            if t < TWEEN_MS {
                self.scene.move_units(&self.game, Some((before, (t * 256 / TWEEN_MS) as u16)));
            } else {
                self.motion = None;
                self.scene.move_units(&self.game, None);
            }
        }
        let map = MAP_Y..MAP_Y + MAP_H;
        let menu = self.ctl.menu != Menu::Map;
        let mut y = if all { 0 } else { map.start };
        let end = if all { H } else { map.end };
        while y < end {
            let on_map = map.contains(&y);
            // A strip is either on the map or off it.
            let stop = if on_map {
                map.end
            } else if y < map.start {
                map.start
            } else {
                H
            };
            let rows = STRIP_ROWS.min(stop - y);
            let out = &mut self.pixels[..rows * W];
            let screen = &self.screen;
            if on_map {
                self.scene.draw(y - map.start, now / 100, out, |row, pixels| {
                    if menu {
                        screen.scanline(row + map.start, pixels);
                    }
                });
            } else {
                let mut row = [0; W];
                for (i, out) in out.chunks_exact_mut(W).enumerate() {
                    screen.scanline(y + i, &mut row);
                    for (o, c) in out.iter_mut().zip(row) {
                        *o = render::pack(c);
                    }
                }
            }
            self.os.blit(y as u16, out);
            if sounds {
                self.os.pump();
            }
            y += rows;
        }
    }
}

fn load(os: &mut impl Os, copies: [&str; 2]) -> Option<Game> {
    let mut data = [0; SAVE_SIZE];
    // The copy written last comes first.
    copies.into_iter().rev().find_map(|path| {
        let n = os.read(path, &mut data)?;
        save::decode(&data[..n]).ok()
    })
}

#[cfg(test)]
mod tests;
