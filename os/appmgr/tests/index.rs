//! The menu as a file on the card: made once, kept up to date, never trusted when damaged.
use sc_appmgr::{APPS_DIR, AppManager, Kind, ScanReport, Tile, INDEX};
use sc_hal::{Error, Storage};
use std::collections::BTreeMap;

const SYSTEM: &[&str] = &["Phone", "Settings"];

#[derive(Default)]
struct Card {
    /// Contents and mark.
    files: BTreeMap<String, (Vec<u8>, u32)>,
    clock: u32,
    /// Packages opened, by reading their first byte.
    opened: usize,
    read_only: bool,
    broken: bool,
}

impl Card {
    fn put(&mut self, file: &str, data: Vec<u8>) {
        self.clock += 1;
        self.files.insert(format!("{APPS_DIR}/{file}"), (data, self.clock));
    }
    fn app(&mut self, file: &str, name: &str, version: u32) {
        self.put(file, package(name, version));
    }
}

fn package(name: &str, version: u32) -> Vec<u8> {
    let id = format!("com.test.{}", name.to_lowercase());
    mkapp::sim_app(&mkapp::AppSpec { id, name: name.into(), version: sc_abi::Version(version), ..Default::default() }, 0).unwrap()
}

impl Storage for Card {
    fn list(&mut self, _: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        self.list_marked("", &mut |n, s, _| f(n, s))
    }
    fn list_marked(&mut self, _: &str, f: &mut dyn FnMut(&str, u32, u32)) -> Result<(), Error> {
        if self.broken {
            return Err(Error::Io);
        }
        self.files.iter().filter_map(|(n, f)| Some((n.strip_prefix(APPS_DIR)?, f))).for_each(|(n, (d, mark))| f(&n[1..], d.len() as u32, *mark));
        Ok(())
    }
    fn read(&mut self, path: &str, at: u32, buf: &mut [u8]) -> Result<usize, Error> {
        if self.broken {
            return Err(Error::Io);
        }
        self.opened += (at == 0 && path != INDEX) as usize;
        let d = &self.files.get(path).ok_or(Error::NotFound)?.0;
        let d = &d[(at as usize).min(d.len())..];
        let n = d.len().min(buf.len());
        buf[..n].copy_from_slice(&d[..n]);
        Ok(n)
    }
    fn write_file_parts(&mut self, path: &str, head: &[u8], data: &[u8]) -> Result<(), Error> {
        if self.read_only {
            return Err(Error::Io);
        }
        self.files.insert(path.into(), ([head, data].concat(), 0));
        Ok(())
    }
    fn patch(&mut self, path: &str, at: u32, data: &[u8]) -> Result<(), Error> {
        self.files.get_mut(path).ok_or(Error::NotFound)?.0[at as usize..][..data.len()].copy_from_slice(data);
        Ok(())
    }
    fn remove(&mut self, path: &str) -> Result<(), Error> {
        self.files.remove(path).map(|_| ()).ok_or(Error::NotFound)
    }
}

fn manager(bundled: &[&[u8]]) -> AppManager {
    let bundled: Vec<&'static [u8]> = bundled.iter().map(|b| &*b.to_vec().leak()).collect();
    AppManager::new(SYSTEM, bundled.leak())
}

fn scan(m: &mut AppManager, c: &mut Card) -> ScanReport {
    c.opened = 0;
    m.scan(c, &mut vec![0; 1 << 18], &|_| 0)
}

fn names(m: &AppManager, c: &mut Card) -> Vec<String> {
    let mut v = vec![];
    m.each(c, &mut |i, t: &Tile| {
        assert_eq!(i, v.len());
        v.push(t.name().to_string());
        false
    });
    assert_eq!(v.len(), m.count());
    v
}

#[test]
fn only_new_and_changed_packages_are_read() {
    let mut c = Card::default();
    for n in ["Beta", "Alpha", "Gamma"] {
        c.app(&format!("{n}.cvr"), n, 1);
    }
    c.put("notes.txt", vec![1]);
    let mut m = manager(&[]);
    assert_eq!((scan(&mut m, &mut c).registered, c.opened), (3, 3));
    assert_eq!(names(&m, &mut c), ["Alpha", "Beta", "Gamma", "Phone", "Settings"]);
    // a new start of the phone
    let mut m = manager(&[]);
    assert_eq!((scan(&mut m, &mut c).registered, c.opened), (3, 0));
    // the same size, another file
    c.app("Beta.cvr", "Zeta", 1);
    c.app("Delta.cvr", "Delta", 1);
    c.files.remove(&format!("{APPS_DIR}/Alpha.cvr"));
    assert_eq!((scan(&mut m, &mut c).registered, c.opened), (3, 2));
    assert_eq!(names(&m, &mut c), ["Zeta", "Gamma", "Phone", "Settings", "Delta"], "places are kept, new ones follow");
}

#[test]
fn three_pages_in_memory_and_the_rest_on_the_card() {
    let mut c = Card::default();
    for i in 0..200 {
        c.app(&format!("a{i}.cvr"), &format!("App{i:03}"), 1);
    }
    let mut m = manager(&[]);
    assert_eq!(scan(&mut m, &mut c), ScanReport { registered: 200, rejected: 0, dropped: 0 });
    assert_eq!(m.count(), 202);
    assert_eq!(m.get(&mut c, 150).unwrap().name(), "App150");
    assert!(m.get(&mut c, 202).is_none());
    assert_eq!(m.find(&mut c, "com.test.app199").unwrap().0, 199);
    // the page of tile 0, the next one, and round the corner the last one
    while m.preload(&mut c, 0) {}
    c.broken = true;
    for (i, there) in [(0, true), (23, true), (24, false), (191, false), (192, true), (201, true)] {
        assert_eq!(m.get(&mut c, i).is_some(), there, "{i}");
    }
    c.broken = false;
    while m.preload(&mut c, 100) {}
    c.broken = true;
    for (i, there) in [(0, false), (84, true), (119, true), (120, false)] {
        assert_eq!(m.get(&mut c, i).is_some(), there, "{i}");
    }
}

#[test]
fn moved_tiles_stay_where_they_are() {
    let mut c = Card::default();
    for i in 0..60 {
        c.app(&format!("a{i}.cvr"), &format!("App{i:02}"), 1);
    }
    let mut m = manager(&[]);
    scan(&mut m, &mut c);
    assert!(m.swap(&mut c, 11, 12) && m.swap(&mut c, 0, 50));
    let after = names(&m, &mut c);
    assert_eq!([&after[11], &after[12], &after[0], &after[50]], ["App12", "App11", "App50", "App00"]);
    let mut m = manager(&[]);
    scan(&mut m, &mut c);
    assert_eq!((names(&m, &mut c), c.opened), (after, 0));
    m.forget(&mut c);
    scan(&mut m, &mut c);
    assert_eq!(names(&m, &mut c)[11], "App11");
}

#[test]
fn a_damaged_index_is_made_again() {
    let mut c = Card::default();
    for i in 0..30 {
        c.app(&format!("a{i}.cvr"), &format!("App{i:02}"), 1);
    }
    let mut m = manager(&[]);
    scan(&mut m, &mut c);
    let good = names(&m, &mut c);
    let index = c.files[INDEX].0.clone();
    for at in [0, 9, 20, 32, 32 + 160 * 7 + 5, index.len() - 1] {
        c.files.get_mut(INDEX).unwrap().0[at] ^= 0x10;
        scan(&mut m, &mut c);
        let mut now = names(&m, &mut c);
        now.sort();
        assert_eq!(now, { let mut g = good.clone(); g.sort(); g }, "{at}");
        assert!(c.opened <= 1 || at < 4, "{at}: {}", c.opened);
        c.files.insert(INDEX.into(), (index.clone(), 0));
    }
    // a swap that was broken off: one tile twice, another nowhere
    let one: Vec<u8> = index[32..192].to_vec();
    c.patch(INDEX, 32 + 160 * 3, &one).unwrap();
    scan(&mut m, &mut c);
    let now = names(&m, &mut c);
    assert_eq!((now.len(), now.iter().filter(|n| **n == "App00").count(), now.iter().filter(|n| **n == "App03").count()), (32, 1, 1));
    // cut short
    c.files.get_mut(INDEX).unwrap().0.truncate(1000);
    scan(&mut m, &mut c);
    assert_eq!(names(&m, &mut c).len(), 32);
}

#[test]
fn works_without_an_index() {
    let mut c = Card { read_only: true, ..Default::default() };
    for i in 0..50 {
        c.app(&format!("a{i}.cvr"), &format!("App{i:02}"), 1);
    }
    let mut m = manager(&[]);
    assert_eq!(scan(&mut m, &mut c), ScanReport { registered: 34, rejected: 0, dropped: 16 });
    assert!(m.swap(&mut c, 0, 35) && !m.preload(&mut c, 0));
    let now = names(&m, &mut c);
    assert_eq!([&now[0], &now[34], &now[35]], ["Settings", "Phone", "App00"]);
    // no card at all
    let mut m = manager(&[&package("Files", 1)]);
    c.broken = true;
    assert_eq!(scan(&mut m, &mut c).registered, 1);
    assert_eq!(names(&m, &mut c), ["Files", "Phone", "Settings"]);
}

#[test]
fn a_card_that_fails_to_answer_does_not_cost_the_order() {
    let mut c = Card::default();
    for n in ["A", "B", "C"] {
        c.app(&format!("{n}.cvr"), n, 1);
    }
    let mut m = manager(&[]);
    scan(&mut m, &mut c);
    m.swap(&mut c, 0, 2);
    c.broken = true;
    scan(&mut m, &mut c);
    assert_eq!(names(&m, &mut c), SYSTEM);
    c.broken = false;
    scan(&mut m, &mut c);
    assert_eq!(names(&m, &mut c), ["C", "B", "A", "Phone", "Settings"]);
}

#[test]
fn the_newest_of_a_bundled_app_and_its_copy_is_shown() {
    let mut c = Card::default();
    let mut m = manager(&[&package("Files", 5)]);
    let mut look = |c: &mut Card, m: &mut AppManager| {
        scan(m, c);
        let (i, t) = m.find(c, "com.test.files").unwrap();
        assert_eq!(m.count(), 4);
        (i, t.kind(), t.version().0)
    };
    c.app("b.cvr", "Beta", 1);
    assert_eq!(look(&mut c, &mut m), (1, Kind::Bundled, 5));
    m.swap(&mut c, 0, 1);
    for (version, want) in [(4, Kind::Bundled), (5, Kind::Bundled), (6, Kind::Card)] {
        c.app("FILES.CVR", "Files", version);
        assert_eq!(look(&mut c, &mut m), (0, want, version.max(5)));
    }
    // the store wrote a second file and removes the first one later
    c.app("NEW.CVR", "Files", 7);
    assert_eq!(look(&mut c, &mut m), (0, Kind::Card, 7));
    c.files.remove(&format!("{APPS_DIR}/FILES.CVR"));
    assert_eq!(look(&mut c, &mut m), (0, Kind::Card, 7));
    c.files.remove(&format!("{APPS_DIR}/NEW.CVR"));
    assert_eq!(look(&mut c, &mut m), (0, Kind::Bundled, 5));
    // a newer firmware
    c.app("NEW.CVR", "Files", 7);
    look(&mut c, &mut m);
    let mut m = manager(&[&package("Files", 8)]);
    assert_eq!(look(&mut c, &mut m), (0, Kind::Bundled, 8));
}

#[test]
fn an_extension_among_the_apps_is_no_tile() {
    let mut card = Card::default();
    card.app("a.cvr", "Alpha", 1);
    let spec = mkapp::AppSpec { id: "com.test.paper".into(), name: "Paper".into(), kind: sc_abi::Kind::Wallpaper, tells: true, min_os: sc_abi::Version::parse("0.9.3").unwrap(), ..Default::default() };
    card.put("p.cvr", mkapp::sim_app(&spec, 0).unwrap());
    let mut m = AppManager::new(SYSTEM, &[]);
    let r = m.scan(&mut card, &mut vec![0; 256 * 1024], &|_| 0);
    assert_eq!((r.registered, r.rejected, m.count()), (1, 0, SYSTEM.len() + 1));
    // and is still known when nothing had to be read again
    let known = |m: &AppManager, c: &mut Card| {
        let mut v = vec![];
        assert!(m.extensions(c, &mut |n, _| v.push(n.to_string())));
        v
    };
    assert_eq!(known(&m, &mut card), ["p.cvr"]);
    m.swap(&mut card, 0, 1);
    card.app("b.cvr", "Beta", 1);
    m.scan(&mut card, &mut vec![0; 256 * 1024], &|_| 0);
    let mut m = AppManager::new(SYSTEM, &[]);
    card.opened = 0;
    let r = m.scan(&mut card, &mut vec![0; 256 * 1024], &|_| 0);
    assert_eq!((r.registered, m.count(), card.opened), (2, SYSTEM.len() + 2, 0));
    assert_eq!((m.get(&mut card, 0).unwrap().name(), m.get(&mut card, 3).unwrap().name(), m.get(&mut card, 4).is_none()), ("Phone", "Beta", true));
    assert_eq!(known(&m, &mut card), ["p.cvr"]);
    card.files.remove(&format!("{APPS_DIR}/p.cvr"));
    m.scan(&mut card, &mut vec![0; 256 * 1024], &|_| 0);
    assert!(known(&m, &mut card).is_empty());
}
