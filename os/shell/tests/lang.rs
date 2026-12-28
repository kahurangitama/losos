//! Language packs: loading from the card, and that `lang/*.txt` cover the shell's texts. One test, because the chosen language is global.
use sc_hal::{Error, Storage};
use sc_shell::lang::{tr, Languages, ENGLISH};
use std::{fs, path::Path};

struct Card(Vec<(&'static str, Vec<u8>)>);

impl Storage for Card {
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        assert_eq!(dir, "/.losos/apps", "nothing is looked for anywhere else");
        self.0.iter().for_each(|(n, d)| f(n, d.len() as u32));
        Ok(())
    }
    fn read(&mut self, path: &str, offset: u32, buf: &mut [u8]) -> Result<usize, Error> {
        let (_, d) = self.0.iter().find(|(n, _)| path == format!("/.losos/apps/{n}")).ok_or(Error::NotFound)?;
        let d = &d[(offset as usize).min(d.len())..];
        let n = d.len().min(buf.len()).min(700);
        buf[..n].copy_from_slice(&d[..n]);
        Ok(n)
    }
}

/// The string literals right after `call` in `source`, up to the end of the statement's line.
fn literals<'a>(source: &'a str, call: &str, out: &mut Vec<&'a str>) {
    for line in source.lines().filter(|l| !l.trim_start().starts_with("//")) {
        for (at, _) in line.match_indices(call) {
            out.extend(line[at + call.len()..].split('"').skip(1).step_by(2).filter(|s| s.chars().filter(char::is_ascii_alphabetic).count() > 1));
        }
    }
}

#[test]
fn language_packs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let uk = fs::read_to_string(root.join("../../lang/uk.txt")).unwrap();
    let pack = mkapp::lang::build(&uk).unwrap();
    let mut broken = pack.clone();
    broken[8..10].copy_from_slice(b"xx");
    broken.truncate(3000);
    let version = |v| sc_abi::Version::parse(v).unwrap();
    let spec = |id: &str| mkapp::AppSpec { id: id.into(), name: id.into(), version: version("1.0.0"), min_os: version("0.9.3"), kind: sc_abi::Kind::Language, tells: true, ..Default::default() };
    let whole = mkapp::data_app(&spec("x.uk"), &pack).unwrap();
    // as if it had been damaged on the card: the length stays, another code and nonsense for texts
    let mut bad = mkapp::data_app(&spec("x.xx"), &pack).unwrap();
    let at = bad.len() - pack.len();
    bad[at..at + broken.len()].copy_from_slice(&broken);
    bad[at + 44..at + 3000].fill(0xff);
    let mut card = Card(vec![("UK.CVR", whole), ("COPY.CVR", mkapp::data_app(&spec("x.copy"), &pack).unwrap()), ("XX.CVR", bad), ("UK.LNG", pack), ("NOTES.TXT", vec![1; 100])]);
    let mut l = Languages::new();
    sc_kernel::ext::installed().scan(&mut card);
    l.scan(&mut card);
    assert_eq!((l.count(), l.name(0), l.name(1), l.code(1)), (3, "English", "Українська", *b"uk\0\0"));
    assert_eq!(tr("Menu"), "Menu");
    assert!(l.load(&mut card, *b"uk\0\0"));
    assert_eq!((tr("Menu"), tr("no such text")), ("Меню", "no such text"));
    // a damaged or missing pack leaves English
    assert!(!l.load(&mut card, l.code(2)) && tr("Menu") == "Menu");
    assert!(l.load(&mut card, *b"uk\0\0"));
    card.0.clear();
    sc_kernel::ext::installed().scan(&mut card);
    l.scan(&mut card);
    assert!(!l.load(&mut card, *b"uk\0\0") && tr("Menu") == "Menu" && l.load(&mut card, ENGLISH));

    // every pack has every text
    let mut texts = Vec::new();
    let sources: Vec<String> = fs::read_dir(root.join("src")).unwrap().map(|e| fs::read_to_string(e.unwrap().path()).unwrap_or_default()).collect();
    for s in &sources {
        for call in [" tr(", "title(root, ", "question(root, ", "keys(root, ", "keys_action(root, ", "keys_danger(root, ", ".toast(", ".say(", "(Icon::", " name: "] {
            literals(s.split("#[cfg(test)]\nmod").next().unwrap(), call, &mut texts);
        }
    }
    assert!(texts.len() > 200, "{}", texts.len());
    for e in fs::read_dir(root.join("../../lang")).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            continue; // lang/input: text entry modules
        }
        let text = fs::read_to_string(&p).unwrap();
        let have = mkapp::lang::parse(&text).unwrap().texts;
        let missing: Vec<_> = texts.iter().filter(|t| !have.iter().any(|h| h.0 == **t)).collect();
        println!("{}: {missing:?}", p.display());
        assert!(missing.is_empty(), "{} lacks {missing:?}", p.display());
    }
}
