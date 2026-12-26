use super::*;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Default)]
struct World {
    now: u32,
    script: Vec<(u32, u16, u16)>,
    files: HashMap<String, Vec<u8>>,
    no_card: bool,
    screen: Vec<u16>,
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

/// `SHOTS=folder cargo test -p app-kingdoms shots` writes pictures to look at.
#[test]
fn shots() {
    let Ok(folder) = std::env::var("SHOTS") else { return };
    let start = [D + 1, D + 1];
    let cases: [(&str, &[u16]); 10] = [
        ("house", &[]),
        ("map", &[D + 1, D + 1]),
        ("turns", &[D, D, D, key::POUND, key::RIGHT, key::OK]),
        ("menu", &[key::SOFT_L, key::DOWN, key::RIGHT]),
        ("build", &[key::OK, key::OK, key::OK]),
        ("research", &[key::SOFT_L, D + 2]),
        ("council", &[key::CALL]),
        ("system", &[key::SOFT_L, D + 9, D + 1]),
        ("goods", &[key::SOFT_L, D + 4, D + 1, key::DOWN]),
        ("zoom", &[key::STAR, key::STAR, key::POUND]),
    ];
    for (i, (name, keys)) in cases.into_iter().enumerate() {
        let b = bench();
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
