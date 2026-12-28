//! Where things lie on the card. What belongs to the system is in one hidden folder; the rest of the card is the user's.
use crate::{Error, Storage};

pub const SYSTEM: &str = "/.losos";
/// Apps and extensions: `.cvr`.
pub const APPS: &str = "/.losos/apps";
/// Messages and the list of calls.
pub const CELLULAR: &str = "/.losos/cellular";
/// The files of the apps, a folder for each.
pub const DATA: &str = "/.losos/data";
/// Nothing is lost with it.
pub const CACHE: &str = "/.losos/cache";
/// The lists and pictures of Caviar.
pub const STORE: &str = "/.losos/cache/store";
/// Unfinished downloads.
pub const PARTS: &str = "/.losos/cache/parts";
pub const SCREENSHOTS: &str = "/Screenshots";
/// Files that came over Bluetooth.
pub const RECEIVED: &str = "/Received";

/// The folder of an app in `DATA`, and the file it had in the root of the card.
const APP_FILES: [(&str, &str); 8] = [("browser", "BROWSER.DAT"), ("camera", "CAMERA.CFG"), ("recorder", "RECORDER.CFG"), ("radio", "RADIO.CFG"), ("gallery", "GALLERY.DAT"), ("mail", "MAIL.ACC"), ("mail", "MAIL.LST"), ("mail", "MAIL.DRF")];
const SAVES: &str = "saves";
/// Longest path [`app_path`] makes.
pub const APP_PATH: usize = 96;

struct Text<'a>(&'a mut [u8], usize);

impl<'a> Text<'a> {
    fn of(buf: &'a mut [u8], parts: &[&str]) -> Option<&'a str> {
        let mut t = Text(buf, 0);
        for p in parts {
            t.0.get_mut(t.1..t.1 + p.len())?.copy_from_slice(p.as_bytes());
            t.1 += p.len();
        }
        core::str::from_utf8(&t.0[..t.1]).ok()
    }
}

fn starts(s: &str, with: &str) -> bool {
    s.as_bytes().get(..with.len()).is_some_and(|h| h.eq_ignore_ascii_case(with.as_bytes()))
}

/// The game a file in the old `/saves` belongs to.
fn game(name: &str) -> &'static str {
    if starts(name, "KINGDOMS.") { "kingdoms" } else { "gb" }
}

/// The path an app means. Apps name their files as they did when these lay in the root and in `/saves`. `None` for what is the
/// system's own: messages are not for apps.
pub fn app_path<'a>(path: &'a str, buf: &'a mut [u8; APP_PATH]) -> Option<&'a str> {
    let p = path.trim_start_matches('/');
    let (first, rest) = p.split_once('/').unwrap_or((p, ""));
    if first.eq_ignore_ascii_case(&SYSTEM[1..]) || starts(first, "LOSOS~") {
        return None;
    }
    if rest.is_empty() {
        if let Some((app, file)) = APP_FILES.iter().find(|(_, f)| f.eq_ignore_ascii_case(first)) {
            return Text::of(buf, &[DATA, "/", app, "/", file]);
        }
    }
    if first.eq_ignore_ascii_case(SAVES) {
        let rest = rest.trim_matches('/');
        return Text::of(buf, &[DATA, "/", game(rest), if rest.is_empty() { "" } else { "/" }, rest]);
    }
    Some(path)
}

/// The name of the folder in which the app with this id keeps its files. `None`: it has none.
pub fn data_folder(id: &str) -> Option<&str> {
    let app = id.strip_prefix("com.sc6531e.")?;
    data_folders().any(|f| f == app).then_some(app)
}

fn data_folders() -> impl Iterator<Item = &'static str> {
    APP_FILES.iter().map(|a| a.0).chain(["gb", "kingdoms"])
}

/// Delete the files of an app: its settings and saved games. False if some could not be deleted.
pub fn remove_data<S: Storage + ?Sized>(st: &mut S, id: &str) -> bool {
    let Some(app) = data_folder(id) else { return true };
    // a listing cannot remove files: one per round
    loop {
        let (mut name, mut len) = ([0u8; LONGEST_NAME], 0);
        let mut a = [0; APP_PATH];
        let Some(dir) = Text::of(&mut a, &[DATA, "/", app]) else { return false };
        let _ = st.list_long(dir, &mut |n, _, is_dir| {
            if len == 0 && !is_dir && n.len() <= name.len() {
                name[..n.len()].copy_from_slice(n.as_bytes());
                len = n.len();
            }
        });
        if len == 0 {
            return true;
        }
        let mut b = [0; APP_PATH + LONGEST_NAME];
        let path = core::str::from_utf8(&name[..len]).ok().and_then(|n| Text::of(&mut b, &[dir, "/", n]));
        if !path.is_some_and(|p| st.remove(p).is_ok()) {
            return false;
        }
    }
}

/// A file name in UTF-8.
const LONGEST_NAME: usize = 256;

/// Make the folders of the system, if they are not there.
pub fn folders<S: Storage + ?Sized>(st: &mut S) {
    // the last one made, also on a card that a system before 0.9.7 has arranged
    const LAST: &str = "/.losos/data/mail";
    if st.list(LAST, &mut |_, _| {}).is_ok() {
        return;
    }
    for f in [SYSTEM, APPS, CELLULAR, DATA] {
        let _ = st.mkdir(f);
    }
    for app in data_folders().filter(|a| !LAST.ends_with(a)) {
        let _ = Text::of(&mut [0; APP_PATH], &[DATA, "/", app]).map(|p| st.mkdir(p));
    }
    for f in [CACHE, STORE, PARTS, LAST] {
        let _ = st.mkdir(f);
    }
}

/// `BT0001.JPG`, `SHOT0001.BMP`: `head`, four digits and an extension.
fn numbered(name: &str, head: &str) -> bool {
    starts(name, head) && matches!(name.as_bytes()[head.len()..], [a, b, c, d, b'.', ..] if [a, b, c, d].iter().all(u8::is_ascii_digit))
}

fn ends(name: &str, with: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case(with))
}

/// What becomes of a file of the older order.
enum Fate {
    /// Not ours.
    Stay,
    /// Into this folder. If the name is taken there, the other file ...
    Move { to: &'static str, app: &'static str, taken: Taken },
    Delete,
}

#[derive(Clone, Copy, PartialEq)]
enum Taken {
    /// ... goes.
    Replace,
    /// ... stays as "old ...".
    Keep,
    /// ... stays, and so does this one: the messages are put together by who reads them.
    Leave,
}

fn fate(dir: &str, name: &str) -> Fate {
    let to = |to, taken| Fate::Move { to, app: "", taken };
    match dir {
        // what macOS leaves beside every file
        "apps" | "ext" | SAVES | "STORE" if name.starts_with("._") || name == ".DS_Store" => Fate::Delete,
        "" if ["SMS1.BIN", "SMS2.BIN"].iter().any(|n| n.eq_ignore_ascii_case(name)) => to(CELLULAR, Taken::Leave),
        "" if name.eq_ignore_ascii_case("CALLS.BIN") => to(CELLULAR, Taken::Keep),
        "" if numbered(name, "SHOT") && ends(name, "BMP") => to(SCREENSHOTS, Taken::Leave),
        "" if numbered(name, "BT") => to(RECEIVED, Taken::Leave),
        "" => APP_FILES.iter().find(|(_, f)| f.eq_ignore_ascii_case(name)).map_or(Fate::Stay, |a| Fate::Move { to: DATA, app: a.0, taken: Taken::Keep }),
        "apps" | "ext" if ends(name, "cvr") => to(APPS, Taken::Replace),
        "apps" | "ext" if ends(name, "PRT") => to(PARTS, Taken::Replace),
        "apps" if name.eq_ignore_ascii_case("MENU.IDX") => to(CACHE, Taken::Leave),
        // the shell takes it over into the phone's memory
        SAVES if name.eq_ignore_ascii_case("PERMS.DAT") => Fate::Stay,
        SAVES => Fate::Move { to: DATA, app: game(name), taken: Taken::Keep },
        // the store before 0.9.3 had other files
        "STORE" if ["UK.TXT", "EN.TXT", "ICONS.BIN", "NEW.PRT"].iter().any(|n| n.eq_ignore_ascii_case(name)) => Fate::Delete,
        "STORE" => to(STORE, Taken::Replace),
        _ => Fate::Stay,
    }
}

/// Put the files of older systems into the folders of this one, and make those. Files only change folders, their data is not
/// touched; what cannot be moved stays where it is, and the next start tries again. `tick` is called now and then.
pub fn arrange<S: Storage + ?Sized>(st: &mut S, tick: &mut dyn FnMut()) {
    if st.card_missing() {
        return;
    }
    folders(st);
    // the root is read once at every start, the old folders only while they are there
    let mut there = [false; 4];
    const DIRS: [&str; 4] = ["apps", "ext", SAVES, "STORE"];
    let mut files = false;
    let _ = st.list_long("/", &mut |name, _, is_dir| {
        if is_dir {
            DIRS.iter().zip(&mut there).filter(|(d, _)| d.eq_ignore_ascii_case(name)).for_each(|(_, t)| *t = true);
        } else {
            files |= !matches!(fate("", name), Fate::Stay);
        }
    });
    if files {
        empty(st, "", tick);
    }
    for (dir, _) in DIRS.iter().zip(there).filter(|(_, t)| *t) {
        empty(st, dir, tick);
        // only if nothing is left in it
        let _ = Text::of(&mut [0; 16], &["/", dir]).map(|p| st.remove(p));
    }
}

const LONGEST: usize = 96;

/// Move what belongs elsewhere out of an old folder.
fn empty<S: Storage + ?Sized>(st: &mut S, dir: &str, tick: &mut dyn FnMut()) {
    let mut stuck = 0;
    // a listing cannot move files: one per round, after those that could not be moved
    for _ in 0..1000 {
        tick();
        let (mut name, mut len, mut seen) = ([0u8; LONGEST], 0, 0);
        let path = &mut [0; 16];
        let Some(from) = Text::of(path, &["/", dir]) else { return };
        let _ = st.list_long(from, &mut |n, _, is_dir| {
            if len > 0 || is_dir || n.len() > LONGEST || matches!(fate(dir, n), Fate::Stay) {
                return;
            }
            if seen == stuck {
                name[..n.len()].copy_from_slice(n.as_bytes());
                len = n.len();
            }
            seen += 1;
        });
        let Some(name) = core::str::from_utf8(&name[..len]).ok().filter(|n| !n.is_empty()) else { return };
        if settle(st, dir, name).is_err() {
            stuck += 1;
        }
    }
}

fn settle<S: Storage + ?Sized>(st: &mut S, dir: &str, name: &str) -> Result<(), Error> {
    const ROOM: usize = LONGEST + 40;
    let (mut a, mut b, mut c) = ([0; ROOM], [0; ROOM], [0; ROOM]);
    let from = Text::of(&mut a, &["/", dir, if dir.is_empty() { "" } else { "/" }, name]).ok_or(Error::TooLarge)?;
    let (to, app, taken) = match fate(dir, name) {
        Fate::Stay => return Err(Error::Unsupported),
        Fate::Delete => return st.remove(from),
        Fate::Move { to, app, taken } => (to, app, taken),
    };
    if to == SCREENSHOTS || to == RECEIVED {
        let _ = st.mkdir(to);
    }
    let target = Text::of(&mut b, &[to, if app.is_empty() { "" } else { "/" }, app, "/", name]).ok_or(Error::TooLarge)?;
    let first = st.relocate(from, target);
    if first.is_ok() || st.read(target, 0, &mut [0]).is_err() {
        return first;
    }
    match taken {
        Taken::Leave => return first,
        Taken::Replace => st.remove(target)?,
        Taken::Keep => st.relocate(target, Text::of(&mut c, &[to, if app.is_empty() { "" } else { "/" }, app, "/old ", name]).ok_or(Error::TooLarge)?)?,
    }
    st.relocate(from, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_reach_their_files_and_not_the_systems() {
        for (path, want) in [
            ("/CAMERA.CFG", Some("/.losos/data/camera/CAMERA.CFG")),
            ("/BROWSER.DAT", Some("/.losos/data/browser/BROWSER.DAT")),
            ("/MAIL.LST", Some("/.losos/data/mail/MAIL.LST")),
            ("/gallery.dat", Some("/.losos/data/gallery/GALLERY.DAT")),
            ("/saves", Some("/.losos/data/gb")),
            ("/saves/", Some("/.losos/data/gb")),
            ("/saves/POKEM1A2.ST4", Some("/.losos/data/gb/POKEM1A2.ST4")),
            ("/saves/KINGDOMS.AU2", Some("/.losos/data/kingdoms/KINGDOMS.AU2")),
            ("/DCIM/IMG_0001.JPG", Some("/DCIM/IMG_0001.JPG")),
            ("/music/saves/a.mp3", Some("/music/saves/a.mp3")),
            ("/", Some("/")),
            ("/.losos", None),
            ("//.LOSOS/cellular/SMS1.BIN", None),
            ("/LOSOS~1/cellular/SMS1.BIN", None),
        ] {
            assert_eq!(app_path(path, &mut [0; APP_PATH]), want, "{path}");
        }
    }
}
