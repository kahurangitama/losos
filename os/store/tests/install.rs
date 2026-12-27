//! Installations from a store made by `mkapp`, on a card and a network in memory.

use ed25519_dalek::SigningKey;
use mkapp::{store, AppSpec};
use sc_hal::{Error, Http, HttpProblem, Platform, Storage};
use sc_store::{clean, Job, List, Problem, Source, Step};
use std::collections::BTreeMap;

#[derive(Default)]
struct Card {
    files: BTreeMap<String, Vec<u8>>,
    free: Option<u32>,
}

impl Storage for Card {
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        for (p, d) in &self.files {
            if let Some(n) = p.strip_prefix(dir).and_then(|r| r.strip_prefix('/')) {
                f(n, d.len() as u32);
            }
        }
        Ok(())
    }
    fn read(&mut self, path: &str, at: u32, buf: &mut [u8]) -> Result<usize, Error> {
        let d = self.files.get(path).ok_or(Error::NotFound)?;
        let d = d.get(at as usize..).unwrap_or(&[]);
        let n = d.len().min(buf.len());
        buf[..n].copy_from_slice(&d[..n]);
        Ok(n)
    }
    fn space(&mut self, _: &str) -> Option<(u32, Option<u32>)> {
        Some((1 << 20, Some(self.free.unwrap_or(1 << 19))))
    }
    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.files.insert(path.into(), data.to_vec());
        Ok(())
    }
    fn append(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.files.get_mut(path).ok_or(Error::NotFound)?.extend_from_slice(data);
        Ok(())
    }
    fn relocate(&mut self, path: &str, to: &str) -> Result<(), Error> {
        let to = to.to_string();
        assert!(!self.files.contains_key(&to), "{to} is taken");
        let d = self.files.remove(path).ok_or(Error::NotFound)?;
        self.files.insert(to, d);
        Ok(())
    }
    fn remove(&mut self, path: &str) -> Result<(), Error> {
        self.files.remove(path).map(|_| ()).ok_or(Error::NotFound)
    }
    fn mkdir(&mut self, _: &str) -> Result<(), Error> {
        Ok(())
    }
}

#[derive(Default)]
struct Net {
    files: BTreeMap<String, Vec<u8>>,
    /// Bytes until the connection breaks.
    left: Option<usize>,
    asked: Vec<(String, u32)>,
    now: Option<Vec<u8>>,
    /// Why it breaks, if not for the network.
    why: Option<HttpProblem>,
}

impl Platform for Net {
    fn millis(&self) -> u32 {
        0
    }
    fn idle(&mut self, _: u32) {}
    fn log(&mut self, _: &str) {}
    fn http_get(&mut self, url: &str, from: u32) -> bool {
        self.asked.push((url.into(), from));
        self.now = self.files.get(url).map(|d| d[from as usize..].to_vec());
        true
    }
    fn http_poll(&mut self, buf: &mut [u8]) -> Http {
        let Some(d) = &mut self.now else { return Http::Failed(self.why.unwrap_or(HttpProblem::Network)) };
        if d.is_empty() {
            return Http::End;
        }
        let n = d.len().min(buf.len()).min(456).min(self.left.unwrap_or(usize::MAX));
        if n == 0 {
            self.now = None;
            return Http::Failed(self.why.unwrap_or(HttpProblem::Network));
        }
        buf[..n].copy_from_slice(&d[..n]);
        d.drain(..n);
        self.left = self.left.map(|l| l - n);
        Http::Data(n)
    }
    fn http_stop(&mut self) {
        self.now = None;
    }
}

const URL: &str = "http://store/";
const ID: &str = "com.x.calculator";

fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}

/// Phones of these tests know keys 1 and 2.
fn source() -> Source {
    Source { url: URL, keys: Box::leak(Box::new([key(1), key(2)].map(|k| k.verifying_key().to_bytes()))) }
}

fn spec(version: &str) -> AppSpec {
    let about = r#"{"en": "Counts.", "uk": "Рахує."}"#;
    let mut s = AppSpec::from_json(&format!(r#"{{"id": "{ID}", "name": "Calculator", "version": "{version}", "about": {about}}}"#), std::path::Path::new(".")).unwrap();
    // several pieces long
    s.resources = vec![(0x100, sc_abi::RES_BINARY, (0..20_000u32).map(|i| (i * i >> 3) as u8).collect())];
    s
}

/// The network with a store of one app, and its list.
fn shop(version: &str, signer: u8) -> (Net, Vec<u8>) {
    let s = spec(version);
    let files = store::build(&[mkapp::sim_app(&s, 0).unwrap()], &[s], &key(signer)).unwrap();
    let list = files.iter().find(|f| f.0 == "uk.txt").unwrap().1.clone();
    (Net { files: files.into_iter().map(|(n, d)| (format!("{URL}{n}"), d)).collect(), ..Net::default() }, list)
}

fn package(net: &mut Net) -> &mut Vec<u8> {
    net.files.iter_mut().find(|f| f.0.ends_with(".cvr")).unwrap().1
}

fn install(card: &mut Card, net: &mut Net, list: &[u8], old: Option<&str>) -> Step {
    let mut job = Job::new(&List::parse(list).unwrap().get(0).unwrap(), old, source());
    for _ in 0..1000 {
        let s = job.step(card, net);
        if matches!(s, Step::Done | Step::Failed(_)) {
            assert_eq!(job.step(card, net), s, "stays over");
            return s;
        }
    }
    panic!("never ends");
}

fn names(card: &Card) -> Vec<&str> {
    card.files.keys().map(|k| k.as_str()).collect()
}

#[test]
fn installs_with_either_key() {
    for signer in [1, 2] {
        let (mut net, list) = shop("1.0.0", signer);
        let mut card = Card::default();
        assert_eq!(install(&mut card, &mut net, &list, None), Step::Done);
        assert_eq!(names(&card), ["/.losos/apps/calculat.cvr"]);
        assert_eq!(&card.files["/.losos/apps/calculat.cvr"], package(&mut net));
    }
}

#[test]
fn tells_why_there_is_nothing() {
    for (why, told) in [
        (HttpProblem::Date, Problem::Date),
        (HttpProblem::Untrusted, Problem::Untrusted),
        (HttpProblem::Answer(404), Problem::Network),
    ] {
        let (mut net, list) = shop("1.0.0", 1);
        (net.left, net.why) = (Some(0), Some(why));
        let mut card = Card::default();
        assert_eq!(install(&mut card, &mut net, &list, None), Step::Failed(told));
        assert!(card.files.is_empty());
    }
}

#[test]
fn goes_on_after_a_break() {
    let (mut net, list) = shop("1.0.0", 1);
    let mut card = Card::default();
    net.left = Some(9000);
    assert_eq!(install(&mut card, &mut net, &list, None), Step::Failed(Problem::Network));
    assert_eq!(card.files.values().next().unwrap().len(), 9000);
    net.left = None;
    assert_eq!(install(&mut card, &mut net, &list, None), Step::Done);
    assert_eq!(net.asked[1].1, 9000);
    assert_eq!(&card.files["/.losos/apps/calculat.cvr"], package(&mut net));
}

#[test]
fn stopping_keeps_what_was_fetched() {
    let (mut net, list) = shop("1.0.0", 1);
    let mut card = Card::default();
    let mut job = Job::new(&List::parse(&list).unwrap().get(0).unwrap(), None, source());
    for _ in 0..4 {
        job.step(&mut card, &mut net);
    }
    job.stop(&mut card, &mut net);
    assert!(net.now.is_none());
    assert_eq!(card.files.values().next().unwrap().len(), 3 * 456);
}

#[test]
fn an_update_replaces_the_old_file() {
    let (mut net, list) = shop("1.1.0", 1);
    for old in ["/.losos/apps/calculat.cvr", "/.losos/apps/my calculator.cvr"] {
        let mut card = Card::default();
        card.files.insert(old.into(), vec![1]);
        assert_eq!(install(&mut card, &mut net, &list, Some(old)), Step::Done);
        assert_eq!(names(&card), ["/.losos/apps/calculat.cvr"]);
    }
}

#[test]
fn a_failed_update_leaves_the_old_file() {
    let (mut net, list) = shop("1.1.0", 1);
    package(&mut net)[5000] ^= 1;
    let mut card = Card::default();
    card.files.insert("/.losos/apps/calculat.cvr".into(), vec![1]);
    assert_eq!(install(&mut card, &mut net, &list, Some("/.losos/apps/calculat.cvr")), Step::Failed(Problem::Damaged));
    assert_eq!(names(&card), ["/.losos/apps/calculat.cvr"]);
    assert_eq!(card.files["/.losos/apps/calculat.cvr"], [1]);
}

#[test]
fn another_app_keeps_its_file() {
    let (mut net, list) = shop("1.0.0", 1);
    let mut card = Card::default();
    card.files.insert("/.losos/apps/calculat.cvr".into(), vec![1]);
    assert_eq!(install(&mut card, &mut net, &list, None), Step::Done);
    assert_eq!(card.files.len(), 2);
    assert_eq!(card.files["/.losos/apps/calculat.cvr"], [1]);
    assert!(card.files.keys().all(|k| k.ends_with(".cvr")));
}

#[test]
fn refuses_what_the_list_did_not_promise() {
    let refused = |net: &mut Net, list: &[u8]| {
        let mut card = Card::default();
        assert_eq!(install(&mut card, net, list, None), Step::Failed(Problem::Damaged));
        assert!(card.files.is_empty(), "nothing is left");
    };
    // a key nobody knows
    let (mut net, list) = shop("1.0.0", 3);
    refused(&mut net, &list);
    // an old, properly signed version under the new name
    let (mut net, list) = shop("1.1.0", 1);
    let (mut old, _) = shop("1.0.0", 1);
    *package(&mut net) = package(&mut old).clone();
    refused(&mut net, &list);
    // other permissions than shown to the user
    let text = String::from_utf8(shop("1.0.0", 1).1).unwrap();
    let (mut net, _) = shop("1.0.0", 1);
    let more = text.replacen("\t0\t0\t0\t", "\t2\t0\t0\t", 1);
    assert_ne!(more, text);
    refused(&mut net, more.as_bytes());
    // no signature at all
    let bare = mkapp::sim_app(&spec("1.0.0"), 0).unwrap();
    let size = package(&mut net).len();
    let list = text.replace(&format!("\t{size}\t"), &format!("\t{}\t", bare.len()));
    *package(&mut net) = bare;
    refused(&mut net, list.as_bytes());
    // longer than promised
    let (mut net, list) = shop("1.0.0", 1);
    package(&mut net).push(0);
    refused(&mut net, &list);
}

#[test]
fn every_changed_byte_is_noticed() {
    let (mut net, list) = shop("1.0.0", 1);
    let n = package(&mut net).len();
    for at in (0..n).step_by(997).chain(n - 64..n) {
        package(&mut net)[at] ^= 4;
        assert_eq!(install(&mut Card::default(), &mut net, &list, None), Step::Failed(Problem::Damaged), "byte {at}");
        package(&mut net)[at] ^= 4;
    }
}

#[test]
fn asks_for_room_first() {
    let (mut net, list) = shop("1.0.0", 1);
    let mut card = Card { free: Some(40), ..Card::default() };
    assert_eq!(install(&mut card, &mut net, &list, None), Step::Failed(Problem::NoRoom));
    assert!(net.asked.is_empty());
}

#[test]
fn clean_removes_only_forgotten_downloads() {
    let (mut net, list) = shop("1.0.0", 1);
    let mut card = Card::default();
    net.left = Some(5000);
    install(&mut card, &mut net, &list, None);
    let kept = names(&card)[0].to_string();
    for n in ["/.losos/cache/parts/01234567.PRT", "/.losos/cache/parts/89ABCDEF.PRT", "/.losos/apps/a.cvr", "/.losos/cache/parts/notes.prt"] {
        card.files.insert(n.into(), vec![1]);
    }
    clean(&mut card, &List::parse(&list).unwrap());
    let mut want = vec![kept.as_str(), "/.losos/apps/a.cvr", "/.losos/cache/parts/notes.prt"];
    want.sort();
    assert_eq!(names(&card), want);
}
