//! Text entry with the real layouts and small dictionaries.
use sc_abi::key::*;
use sc_hal::{Error, Storage};
use sc_kernel::{ext::installed, input::{Case, Input, Used}};
use std::sync::Mutex;

/// The list of extensions is global: hold this from looking for them until the text entry has seen them.
static LOOKING: Mutex<()> = Mutex::new(());

fn look(i: &mut Input, card: &mut Card) {
    let _one = LOOKING.lock().unwrap_or_else(|e| e.into_inner());
    installed().scan(card);
    i.scan(card);
}

/// A module as Caviar installs it.
fn package(id: &str, module: Vec<u8>) -> Vec<u8> {
    let version = |v| sc_abi::Version::parse(v).unwrap();
    let spec = mkapp::AppSpec { id: id.into(), name: id.into(), version: version("1.0.0"), min_os: version("0.9.3"), kind: sc_abi::Kind::Input, tells: true, ..Default::default() };
    mkapp::data_app(&spec, &module).unwrap()
}

struct Card(Vec<(&'static str, Vec<u8>)>);

impl Storage for Card {
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        assert_eq!(dir, "/.losos/apps", "nothing is looked for anywhere else");
        self.0.iter().for_each(|(n, d)| f(n, d.len() as u32));
        Ok(())
    }
    fn read(&mut self, path: &str, at: u32, buf: &mut [u8]) -> Result<usize, Error> {
        let d = &self.0.iter().find(|f| path.strip_prefix("/.losos/apps/") == Some(f.0)).ok_or(Error::NotFound)?.1;
        let d = &d[(at as usize).min(d.len())..];
        let n = d.len().min(buf.len()).min(700); // short reads are allowed
        buf[..n].copy_from_slice(&d[..n]);
        Ok(n)
    }
}

fn card() -> Card {
    let uk = include_str!("../../../lang/input/uk.txt");
    let en = include_str!("../../../lang/input/en.txt");
    // enough words in one slot to need several reads
    let mut words = String::from("привіт\nсвіт\nта\nти\nсім'я\nприклад\nприклади\n");
    for a in "абвгґ".chars() {
        for b in "абвгґ".chars() {
            for c in "абвгґ".chars() {
                for d in "абвгґ".chars() {
                    words.push_str(&format!("ааааа{a}{b}{c}{d}\n"));
                }
            }
        }
    }
    words.push_str("аааааг\n");
    Card(vec![
        ("UK.CVR", package("x.uk", mkapp::input::build(uk, &words).unwrap())),
        ("NOTE.TXT", vec![1; 9]),
        ("._uk.cvr", vec![1; 900]), // macOS leaves these
        ("BAD.CVR", vec![1; 900]),
        ("EN.CVR", package("x.en", mkapp::input::build(en, "good\nhome\ngone\nit's\nhello\nhelp\n").unwrap())),
    ])
}

struct Field {
    i: Input,
    card: Card,
    buf: Vec<u8>,
    len: usize,
    now: u32,
}

impl Field {
    fn new(cap: usize) -> Self {
        let (mut i, mut card) = (Input::new(), card());
        look(&mut i, &mut card);
        i.open(false);
        Field { i, card, buf: vec![0; cap], len: 0, now: 0 }
    }
    fn select(&mut self, name: &str, t9: bool) {
        let n = (0..self.i.count()).find(|&n| self.i.name(n) == Some((name, t9))).unwrap();
        assert!(self.i.select(&mut self.card, n));
    }
    fn key(&mut self, k: u16) -> Used {
        self.now += 200;
        self.i.key(&mut self.card, k, &mut self.buf, &mut self.len, self.now)
    }
    fn keys(&mut self, digits: &str) {
        for d in digits.bytes() {
            let k = match d {
                b'*' => STAR,
                b'#' => POUND,
                b'>' => RIGHT,
                b'<' => SOFT_R,
                _ => DIGIT0 + (d - b'0') as u16,
            };
            assert_eq!(self.key(k), Used::Yes, "{digits} at {}", d as char);
        }
    }
    fn text(&self) -> &str {
        std::str::from_utf8(&self.buf[..self.len]).unwrap()
    }
}

#[test]
fn layouts_come_from_the_card() {
    let f = Field::new(9);
    let names: Vec<_> = (0..f.i.count()).map(|n| f.i.name(n).unwrap()).collect();
    assert_eq!(names, [("English", false), ("English", true), ("Українська", false), ("Українська", true)]);
}

#[test]
fn several_presses() {
    let mut f = Field::new(60);
    f.keys("4433>222");
    assert_eq!(f.text(), "Hec");
    f.select("Українська", false);
    f.keys("2>2222>22222");
    assert_eq!(f.text(), "Hecагґ");
    f.now += 1000;
    f.keys("###2>#2");
    assert_eq!(f.text(), "Hecагґ2а", "digits, then the automatic case");
}

#[test]
fn t9_words() {
    let mut f = Field::new(60);
    f.select("English", true);
    f.keys("4663");
    assert_eq!((f.text(), f.i.choice(), f.i.composing()), ("Good", Some((0, 3)), 4));
    f.keys("*");
    assert_eq!(f.text(), "Home");
    f.keys("**");
    assert_eq!(f.text(), "Good");
    assert_eq!(f.key(DIGIT0 + 9), Used::NoWord);
    assert_eq!((f.text(), f.i.choice()), ("Good", Some((0, 3))));
    f.keys("0435");
    assert_eq!(f.text(), "Good hel", "the beginning of a longer word");
    f.keys("56<<560481711");
    assert_eq!(f.text(), "Good hello it's,");
}

#[test]
fn t9_ukrainian() {
    let mut f = Field::new(60);
    f.select("Українська", true);
    f.keys("564246");
    assert_eq!(f.text(), "Привіт");
    f.keys("0624600");
    assert_eq!(f.text(), "Привіт світ  ");
    f.keys("<62");
    assert_eq!(f.text(), "Привіт світ та");
    f.keys("##");
    assert_eq!((f.text(), f.i.case), ("Привіт світ ТА", Case::Upper));
    f.keys("<<<");
    assert_eq!(f.text(), "Привіт світ");
}

#[test]
fn a_long_slot_and_a_full_field() {
    let mut f = Field::new(12);
    f.select("Українська", true);
    f.keys("222222");
    assert_eq!((f.text(), f.i.choice()), ("Аааааг", Some((0, 5))), "the whole word is behind 625 longer ones");
    assert_eq!(f.key(DIGIT0 + 2), Used::NoWord, "no room");
    assert_eq!(f.text(), "Аааааг");
}

#[test]
fn the_choice_survives_a_missing_card() {
    let mut f = Field::new(9);
    f.select("Українська", true);
    let code = f.i.code();
    look(&mut f.i, &mut Card(vec![]));
    assert_eq!((f.i.name(f.i.method()), f.i.code()), (Some(("English", false)), code));
    look(&mut f.i, &mut f.card);
    assert_eq!(f.i.name(f.i.method()), Some(("Українська", true)));
}
