//! The interface language. English is built in (the texts in the source are the keys); every other language is a pack: an extension, or
//! a file in `/lang` on the card. Only the chosen pack is in memory, and a text it lacks stays English.
use core::ptr::{addr_of, addr_of_mut};
use sc_abi::{lang_header, Kind, LangPack, LANG_HEADER, LANG_MAX, LANG_NAME};
use sc_hal::Storage;
use sc_kernel::ext::{installed, Place};

const DIR: &str = "/lang";
/// Packs that are listed, besides English.
pub const MAX: usize = 8;
pub type Code = [u8; 4];
pub const ENGLISH: Code = *b"en\0\0";

#[repr(align(4))]
struct Buffer([u8; LANG_MAX]);

static mut DATA: Buffer = Buffer([0; LANG_MAX]);
static mut PACK: LangPack<'static> = LangPack::EMPTY;

/// `s` in the interface language.
pub fn tr<'a>(s: &'a str) -> &'a str {
    // SAFETY: the UI runs on one thread. Texts live until the next `load`, and labels copy what they are given.
    unsafe { *addr_of!(PACK) }.get(s).unwrap_or(s)
}

/// The one of the patterns that goes with the number `n`. `few` is for the languages that have such a form (2, 3, 4, 22...);
/// its key ends in `|few`, and a pack without it has two forms like English.
pub fn plural(n: usize, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    // SAFETY: as in `tr`
    let has_few = unsafe { *addr_of!(PACK) }.get(few).is_some();
    let teen = n % 100 / 10 == 1;
    match n % 10 {
        1 if n == 1 || has_few && !teen => one,
        2..=4 if has_few && !teen => few,
        _ => many,
    }
}

#[derive(Clone, Copy)]
struct Entry {
    code: Code,
    name: [u8; LANG_NAME],
    place: Place,
}

/// The languages found on the card.
pub struct Languages {
    list: [Entry; MAX],
    len: usize,
}

fn text(b: &[u8]) -> &str {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..n]).unwrap_or("")
}

impl Languages {
    pub const fn new() -> Self {
        Languages { list: [Entry { code: [0; 4], name: [0; LANG_NAME], place: Place::NONE }; MAX], len: 0 }
    }

    /// Number of languages to choose from; 0 is English.
    pub fn count(&self) -> usize {
        1 + self.len
    }

    /// The language's name in that language.
    pub fn name(&self, i: usize) -> &str {
        match i.checked_sub(1) {
            None => "English",
            Some(k) => self.list[..self.len].get(k).map_or("", |e| text(&e.name)),
        }
    }

    pub fn code(&self, i: usize) -> Code {
        i.checked_sub(1).and_then(|k| self.list[..self.len].get(k)).map_or(ENGLISH, |e| e.code)
    }

    /// The entry with this code; English if there is none.
    pub fn index(&self, code: Code) -> usize {
        self.list[..self.len].iter().position(|e| e.code == code).map_or(0, |k| k + 1)
    }

    pub fn scan<S: Storage>(&mut self, st: &mut S) {
        self.len = 0;
        let mut files = [None; MAX];
        let mut n = 0;
        // an extension comes before a file with the same code
        for e in installed().of(Kind::Language).take(MAX) {
            files[n] = Some(e.place);
            n += 1;
        }
        let _ = st.list(DIR, &mut |name, size| {
            let b = name.as_bytes();
            if n < MAX && b.len() > 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".lng") && size as usize <= LANG_MAX {
                files[n] = Place::new(DIR, name, 0, size);
                n += 1;
            }
        });
        for place in files.into_iter().flatten().filter(|p| p.size as usize <= LANG_MAX) {
            let mut head = [0u8; LANG_HEADER];
            if place.fill(st, 0, &mut head).is_err() {
                continue;
            }
            let Some((code, name)) = lang_header(&head) else { continue };
            if code == ENGLISH || self.index(code) != 0 {
                continue;
            }
            let e = &mut self.list[self.len];
            *e = Entry { code, name: [0; LANG_NAME], place };
            e.name[..name.len()].copy_from_slice(name.as_bytes());
            self.len += 1;
        }
    }

    /// Switch the interface to language `code`. False (and English) if its pack is missing or damaged.
    pub fn load<S: Storage>(&self, st: &mut S, code: Code) -> bool {
        // SAFETY: single-threaded; nothing keeps a translated text across a change of language.
        let data = unsafe {
            PACK = LangPack::EMPTY;
            &mut (*addr_of_mut!(DATA)).0
        };
        if code == ENGLISH {
            return true;
        }
        let Some(k) = self.index(code).checked_sub(1) else { return false };
        let place = self.list[k].place;
        let n = place.size as usize;
        if n > LANG_MAX || place.fill(st, 0, &mut data[..n]).is_err() {
            return false;
        }
        set(&data[..n])
    }
}

impl Default for Languages {
    fn default() -> Self {
        Self::new()
    }
}

/// Use the pack in `data`; an empty slice means English. False if it is damaged.
pub fn set(data: &'static [u8]) -> bool {
    let pack = LangPack::parse(data);
    // SAFETY: single-threaded UI.
    unsafe { PACK = pack.unwrap_or(LangPack::EMPTY) };
    pack.is_some()
}
