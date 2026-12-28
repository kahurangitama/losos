//! Extensions as they lie on the card: found, refused, and read in place.
use mkapp::AppSpec;
use sc_abi::{key::DIGIT0, Kind, Version};
use sc_hal::{Error, Storage};
use sc_kernel::{ext::{installed, Place}, input::{Input, Used, T9}};
use std::collections::BTreeMap;

struct Card(BTreeMap<String, Vec<u8>>);
impl Storage for Card {
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        let of = |p: &String| p.strip_prefix(dir)?.strip_prefix('/').map(|n| n.to_string());
        self.0.iter().filter_map(|(p, d)| Some((of(p)?, d.len() as u32))).for_each(|(n, l)| f(&n, l));
        Ok(())
    }
    fn read(&mut self, path: &str, at: u32, buf: &mut [u8]) -> Result<usize, Error> {
        let d = self.0.get(path).ok_or(Error::NotFound)?;
        let d = &d[(at as usize).min(d.len())..];
        let n = d.len().min(buf.len()).min(700); // short reads are allowed
        buf[..n].copy_from_slice(&d[..n]);
        Ok(n)
    }
}

fn spec(id: &str, version: &str, kind: Kind) -> AppSpec {
    AppSpec { id: id.into(), name: id.into(), version: Version::parse(version).unwrap(), min_os: Version::parse("0.9.3").unwrap(), kind, tells: true, ..Default::default() }
}

#[test]
fn packages_are_found_and_read_where_they_lie() {
    let words = mkapp::input::build(include_str!("../../../lang/input/uk.txt"), "привіт\nсвіт\n").unwrap();
    let pack = |name: &str| mkapp::lang::build(&format!("@code uk\n@name {name}\nMenu = Меню\n")).unwrap();
    let lang = |v: &str, name: &str| mkapp::data_app(&spec("x.uk", v, Kind::Language), &pack(name)).unwrap();
    let mut cut = lang("9.0.0", "Cut");
    cut.pop();
    let files = [
        ("/.losos/apps/uk-new.cvr", lang("1.1.0", "New")),
        ("/.losos/apps/uk-old.CVR", lang("1.0.0", "Old")),
        ("/.losos/apps/cut.cvr", cut),
        ("/.losos/apps/._uk.cvr", lang("8.0.0", "Hidden")),
        ("/.losos/apps/t9.cvr", mkapp::data_app(&spec("x.t9", "1.0.0", Kind::Input), &words).unwrap()),
        ("/.losos/apps/app.cvr", mkapp::sim_app(&spec("x.app", "1.0.0", Kind::App), 0).unwrap()),
        ("/.losos/apps/paper.cvr", mkapp::sim_app(&spec("x.paper", "1.0.0", Kind::Wallpaper), 0).unwrap()),
        // code where data is wanted
        ("/.losos/apps/odd.cvr", mkapp::sim_app(&spec("x.odd", "1.0.0", Kind::Language), 0).unwrap()),
    ];
    let mut card = Card(files.into_iter().map(|(n, d)| (n.to_string(), d)).collect());
    // more apps than extensions there can be, before and between them
    for i in 0..40 {
        card.0.insert(format!("/.losos/apps/a{i}.cvr"), vec![0; 300]);
    }
    let all = installed();
    all.scan(&mut card);
    let mut ids: Vec<_> = all.iter().map(|e| (e.id().to_string(), e.version.to_string())).collect();
    ids.sort();
    assert_eq!(ids, [("x.paper", "1.0.0"), ("x.t9", "1.0.0"), ("x.uk", "1.1.0")].map(|(a, b)| (a.to_string(), b.to_string())));
    let uk = all.find("x.uk").unwrap();
    assert_eq!((uk.kind, uk.code, uk.place.path()), (Kind::Language, *b"uk\0\0", "/.losos/apps/uk-new.cvr"));
    let mut data = vec![0; uk.place.size as usize];
    uk.place.fill(&mut card, 0, &mut data).unwrap();
    assert_eq!(data, pack("New"));
    assert_eq!(uk.place.fill(&mut card, 1, &mut data), Err(Error::NotFound), "not a byte of what follows");

    // the dictionary works out of its package
    let mut input = Input::new();
    input.want([b'u', b'k', 0, T9]);
    input.scan(&mut card);
    assert_eq!((input.count(), input.name(input.method())), (3, Some(("Українська", true))));
    input.open(false);
    let (mut buf, mut len) = ([0; 40], 0);
    for d in [5, 6, 4, 2, 4, 6] {
        assert_eq!(input.key(&mut card, DIGIT0 + d, &mut buf, &mut len, 0), Used::Yes);
    }
    assert_eq!(std::str::from_utf8(&buf[..len]), Ok("Привіт"));

    card.0.clear();
    installed().scan(&mut card);
    assert_eq!(installed().iter().count(), 0);
    assert!(Place::new("/.losos/apps", &"n".repeat(60), 0, 1).is_none());
}
