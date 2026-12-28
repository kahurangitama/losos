use super::*;
use crate::sound::{Before, Effect, Mode, Tune};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Default)]
struct World {
    now: u32,
    script: Vec<(u32, u16, u16)>,
    files: HashMap<String, Vec<u8>>,
    no_card: bool,
    ukrainian: bool,
    screen: Vec<u16>,
    synth: bool,
    /// What was played, and when the sound was last kept going.
    heard: Vec<String>,
    pumped: u32,
    longest: u32,
}
#[derive(Clone)]
struct Bench(Rc<RefCell<World>>);

impl Os for Bench {
    fn event(&mut self, timeout: u32) -> Option<Event> {
        let mut w = self.0.borrow_mut();
        let due = w.script.first().expect("the script ends with a quit").0;
        if due <= w.now + timeout {
            w.now = w.now.max(due);
            let (_, kind, key) = w.script.remove(0);
            return Some(Event { kind, key, arg: 0 });
        }
        w.now += timeout.max(1);
        None
    }
    fn millis(&self) -> u32 {
        self.0.borrow().now
    }
    fn blit(&mut self, y: u16, rows: &[u16]) {
        let mut w = self.0.borrow_mut();
        w.now += 2;
        let at = y as usize * W;
        w.screen[at..at + rows.len()].copy_from_slice(rows);
    }
    fn read(&mut self, path: &str, buf: &mut [u8]) -> Option<usize> {
        let w = self.0.borrow();
        let f = w.files.get(path)?;
        let n = f.len().min(buf.len());
        buf[..n].copy_from_slice(&f[..n]);
        Some(n)
    }
    fn write(&mut self, path: &str, data: &[u8]) -> bool {
        let mut w = self.0.borrow_mut();
        !w.no_card && w.files.insert(path.into(), data.to_vec()).is_none_or(|_| true)
    }
    fn make_dir(&mut self, _: &str) {}
    fn language(&self) -> [u8; 4] {
        if self.0.borrow().ukrainian { *b"uk\0\0" } else { *b"en\0\0" }
    }
    fn has_sound(&self) -> bool {
        self.0.borrow().synth
    }
    fn music(&mut self, tune: Option<Tune>) {
        self.0.borrow_mut().heard.push(format!("{tune:?}"));
    }
    fn fade_music(&mut self) {
        self.0.borrow_mut().heard.push("fade".into());
    }
    fn effect(&mut self, effect: Effect) {
        self.0.borrow_mut().heard.push(format!("{effect:?}"));
    }
    fn pump(&mut self) -> bool {
        let mut w = self.0.borrow_mut();
        if w.pumped != 0 {
            w.longest = w.longest.max(w.now - w.pumped);
        }
        w.pumped = w.now;
        true
    }
    fn quiet(&mut self) {
        let mut w = self.0.borrow_mut();
        if w.pumped != 0 {
            w.heard.push("quiet".into());
        }
        w.pumped = 0;
    }
}

fn bench() -> Bench {
    Bench(Rc::new(RefCell::new(World { screen: vec![0; W * H], now: 5, ..Default::default() })))
}
/// Presses `keys` one after another, then End; returns what is left.
fn play(b: &Bench, keys: &[u16], look: impl FnOnce(&App<Bench>)) {
    let mut t = b.0.borrow().now;
    let mut script = vec![];
    for &k in keys {
        t += 700;
        script.push((t, EV_KEY_DOWN, k));
        script.push((t + 60, EV_KEY_UP, k));
    }
    script.push((t + 700, EV_QUIT, 0));
    b.0.borrow_mut().script = script;
    let mut scene = Box::new(Scene::new());
    let mut pixels = Box::new([0; STRIP]);
    let mut app = App::new(b.clone(), &mut scene, &mut pixels);
    app.run();
    look(&app);
}
const D: u16 = key::DIGIT0;

#[test]
fn first_start_offers_a_campaign_and_the_next_one_continues_it() {
    let b = bench();
    let mut turn = 0;
    play(&b, &[key::DOWN, key::OK, key::OK, key::RIGHT, D, D], |a| {
        assert_eq!(a.ctl.menu, Menu::Map);
        assert_eq!(a.game.kingdoms[0].house, 1);
        turn = a.game.turn;
    });
    assert!(turn > 1);
    play(&b, &[], |a| {
        assert_eq!(a.ctl.menu, Menu::Map);
        assert_eq!((a.game.turn, a.game.kingdoms[0].house), (turn, 1));
    });
}

#[test]
fn saves_survive_a_broken_copy_and_a_missing_card_is_told() {
    let b = bench();
    // House 1, scenario 1, menu, save/load, save, back to the map, end turn, load.
    play(&b, &[D + 1, D + 1, key::SOFT_L, D + 9, D + 1], |a| assert_eq!(a.status, "Saved to the memory card"));
    b.0.borrow_mut().files.get_mut(MANUAL[1]).unwrap()[100] ^= 1;
    play(&b, &[D, key::SOFT_L, D + 9, D + 2], |a| {
        assert_eq!(a.status, "Save restored");
        assert_eq!((a.game.turn, a.ctl.menu), (1, Menu::Map));
    });
    b.0.borrow_mut().files.clear();
    b.0.borrow_mut().no_card = true;
    play(&b, &[D + 1, D + 1, key::SOFT_L, D + 9, D + 1], |a| assert!(a.status.starts_with("Not saved")));
    play(&b, &[D + 1, D + 1, D, D, D, D, D], |a| assert!(a.status.starts_with("Autosave failed")));
}

#[test]
fn the_guide_opens_before_the_first_game_and_goes_back() {
    let b = bench();
    play(&b, &[D + 5, key::OK, key::OK, key::LEFT], |a| assert_eq!(a.ctl.menu, Menu::Guide { page: 1, start: true }));
    let b = bench();
    play(&b, &[D + 5, key::OK, key::SOFT_R], |a| assert_eq!(a.ctl.menu, Menu::House));
    let b = bench();
    play(&b, &[D + 1, D + 1, key::SOFT_L, D + 9, D + 6, key::LEFT, key::SOFT_R], |a| assert_eq!(a.ctl.menu, Menu::System));
}

#[test]
fn everything_the_shell_tells_is_translated() {
    let mut g = Game::campaign(5, 0, 0);
    let all = [Error::Invalid, Error::NotOwned, Error::Occupied, Error::Impassable, Error::NoMoves, Error::Peace, Error::TooFar, Error::Limit,
        Error::Locked, Error::Poor, Error::NoTarget, Error::Refused];
    let mut told: Vec<&str> = all.map(|e| explain(e, &g)).to_vec();
    g.observer = true;
    told.push(explain(Error::Locked, &g));
    // the other lines are string literals given to `status`
    let source = include_str!("../shell.rs");
    told.extend(source.lines().filter(|l| l.contains("status = ")).flat_map(|l| l.split('"').skip(1).step_by(2)).filter(|t| !t.is_empty()));
    assert!(told.len() >= 19, "{told:?}");
    for t in told {
        assert_ne!(Lang::Ukrainian.tr(t), t);
    }
    let b = bench();
    b.0.borrow_mut().ukrainian = true;
    play(&b, &[D + 1, D + 1], |a| assert_eq!(a.lang, Lang::Ukrainian));
}

#[test]
fn arrows_repeat_while_held_and_stop_on_release() {
    let b = bench();
    play(&b, &[D + 1, D + 1], |_| {});
    let t = b.0.borrow().now;
    b.0.borrow_mut().script = vec![(t + 100, EV_KEY_DOWN, key::RIGHT), (t + 1100, EV_KEY_UP, key::RIGHT), (t + 3000, EV_QUIT, 0)];
    let (mut scene, mut pixels) = (Box::new(Scene::new()), Box::new([0; STRIP]));
    let mut app = App::new(b.clone(), &mut scene, &mut pixels);
    let from = app.ctl.cursor;
    app.run();
    assert!((4..=8).contains(&(app.ctl.cursor - from)), "{}", app.ctl.cursor - from);
}

#[test]
fn every_menu_is_usable_with_arrows() {
    let mut g = Game::campaign(5, 0, 0);
    let mut c = Controller::new(&g);
    for observer in [false, true] {
        g.observer = observer;
        for menu in [Menu::Main, Menu::Projects, Menu::ProjectPage(2), Menu::Research, Menu::Diplomacy, Menu::Relation(1), Menu::Trade,
            Menu::Goods(1), Menu::Contract(1), Menu::House, Menu::Scenario(0), Menu::System, Menu::Governance, Menu::Inspect]
        {
            c.menu = menu;
            let s = Screen::new(&g, &c, W, H, "");
            let mut seen = vec![false; s.entries()];
            let mut queue = vec![0];
            while let Some(i) = queue.pop() {
                if i < seen.len() && !std::mem::replace(&mut seen[i], true) {
                    queue.extend([(0, 1), (0, -1), (1, 0), (-1, 0)].map(|(x, y)| s.step(i, x, y)));
                }
            }
            assert!(seen.iter().all(|&s| s), "{menu:?}");
        }
    }
}

/// `SHOTS=folder cargo test -p app-kingdoms shots` writes pictures to look at, with `SHOTS_LANG=uk` in Ukrainian.
#[test]
fn shots() {
    let Ok(folder) = std::env::var("SHOTS") else { return };
    let start = [D + 1, D + 1];
    let cases: [(&str, &[u16]); 20] = [
        ("house", &[]),
        ("map", &[D + 1, D + 1]),
        ("turns", &[D, D, D, key::POUND, key::RIGHT, key::OK]),
        ("menu", &[key::SOFT_L, key::DOWN, key::RIGHT]),
        ("build", &[key::OK, key::OK, key::OK]),
        ("research", &[key::SOFT_L, D + 2]),
        ("council", &[key::CALL]),
        ("system", &[key::SOFT_L, D + 9, D + 1]),
        ("goods", &[key::SOFT_L, D + 4, D + 1, key::DOWN]),
        ("chronicle", &[D, D, D, D, key::SOFT_L, D + 7]),
        ("overview", &[key::SOFT_L, D + 8]),
        ("history", &[key::CALL, D + 4]),
        ("city", &[key::SOFT_L, D]),
        ("goals", &[key::SOFT_L, D + 9, D + 4]),
        ("guide1", &[key::SOFT_L, D + 9, D + 6]),
        ("guide2", &[key::SOFT_L, D + 9, D + 6, key::OK]),
        ("guide4", &[key::SOFT_L, D + 9, D + 6, key::RIGHT, key::RIGHT, key::RIGHT]),
        ("guide7", &[key::SOFT_L, D + 9, D + 6, key::LEFT, key::LEFT, key::LEFT]),
        ("guide9", &[key::SOFT_L, D + 9, D + 6, key::LEFT]),
        ("zoom", &[key::STAR, key::STAR, key::POUND]),
    ];
    for (i, (name, keys)) in cases.into_iter().enumerate() {
        let b = bench();
        b.0.borrow_mut().ukrainian = std::env::var("SHOTS_LANG").is_ok_and(|l| l == "uk");
        if i > 1 {
            play(&b, &start, |_| {});
        }
        play(&b, keys, |a| {
            let mut ppm = format!("P6\n{W} {H}\n255\n").into_bytes();
            for c in &a.os.0.borrow().screen {
                ppm.extend([(c >> 11) << 3, (c >> 5 & 63) << 2, (c & 31) << 3].map(|v| v as u8));
            }
            std::fs::write(format!("{folder}/{name}.ppm"), ppm).unwrap();
        });
    }
}

fn with_synth() -> Bench {
    let b = bench();
    b.0.borrow_mut().synth = true;
    b
}

#[test]
fn music_follows_the_game_and_the_menu_switches_it_off() {
    let b = with_synth();
    play(&b, &[D + 1, D + 1, key::RIGHT], |a| assert_eq!((a.tune, a.ctl.sound), (Some(Tune::Peace), 0)));
    assert_eq!(b.0.borrow_mut().heard.drain(..).collect::<Vec<_>>(), ["Some(Peace)", "City"]);
    // war with the first neighbour
    play(&b, &[key::SOFT_L, D + 3, D + 1, D + 2, key::RIGHT], |a| assert_eq!(a.tune, Some(Tune::War)));
    assert_eq!(b.0.borrow_mut().heard.drain(..).collect::<Vec<_>>(), ["Some(Peace)", "WarDeclared", "fade", "Some(War)"]);
    assert!(b.0.borrow().longest <= 60, "{} ms without a pump", b.0.borrow().longest);
    // only effects, then nothing; it is remembered
    play(&b, &[key::SOFT_L, D + 9, D + 7, D + 7], |a| assert_eq!(a.sound, Mode::Off));
    assert_eq!(b.0.borrow_mut().heard.drain(..).collect::<Vec<_>>(), ["Some(War)", "Select", "fade", "None", "None", "quiet"]);
    play(&b, &[D, key::POUND], |a| assert_eq!((a.sound, a.ctl.sound), (Mode::Off, 2)));
    assert!(b.0.borrow().heard.is_empty());
}

#[test]
fn the_music_rests_with_the_picture() {
    let b = with_synth();
    play(&b, &[D + 1, D + 1], |_| {});
    let t = b.0.borrow().now;
    b.0.borrow_mut().heard.clear();
    b.0.borrow_mut().script = vec![(t + 90_000, EV_KEY_DOWN, key::RIGHT), (t + 90_100, EV_KEY_UP, key::RIGHT), (t + 91_000, EV_QUIT, 0)];
    let (mut scene, mut pixels) = (Box::new(Scene::new()), Box::new([0; STRIP]));
    App::new(b.clone(), &mut scene, &mut pixels).run();
    assert_eq!(b.0.borrow().heard, ["Some(Peace)", "quiet"]);
    assert!(b.0.borrow().pumped > t + 90_000, "a key brings it back");
}

#[test]
fn without_a_synthesizer_the_menu_says_where_it_is() {
    let b = bench();
    play(&b, &[D + 1, D + 1, D, key::SOFT_L, D + 9, D + 7], |a| {
        assert_eq!((a.ctl.sound, a.status), (3, "Get the synthesizer in Caviar"));
    });
    assert!(b.0.borrow().heard.is_empty());
}

#[test]
fn a_long_game_has_every_kind_of_sound() {
    use std::collections::BTreeSet;
    let mut heard = BTreeSet::new();
    for seed in 0..24 {
        let mut g = Game::campaign(seed, (seed % 4) as u8, (seed % 6) as u8);
        g.observer = true; // the computer plays for us
        for _ in 0..150 {
            let b = Before::new(&g);
            g.end_turn();
            heard.extend(b.heard(&g).map(|e| format!("{e:?}")));
        }
    }
    for e in ["Turn", "Built", "Research", "Treaty", "Trouble", "Victory", "Loss", "City", "WarDeclared", "Defeat", "Triumph"] {
        assert!(heard.contains(e), "{e} not in {heard:?}");
    }
}
