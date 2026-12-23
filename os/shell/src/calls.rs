//! The last phone calls: a list in memory, kept in one file on the card.
use crate::clock::DateTime;
use crate::draw::*;
use crate::sms::{name_of, when};
use crate::{Action, Host, Screen, Shell};
use sc_abi::key;
use sc_hal::dsp::PhoneCall;
use sc_hal::{records::crc32, Error, Storage};
use sc_nui::{Align, Font, Obj, Ui};

const PATH: &str = "/CALLS.BIN";
const MAGIC: [u8; 4] = *b"CAL1";
pub const MAX: usize = 30;
/// Kind, length of the number, the number, date and time (5).
const ENTRY: usize = 28;
/// Magic, CRC-32 of the entries, the entries.
const HEAD: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    Ours,
    Answered,
    Declined,
    Missed,
    /// Missed, and the user has not looked at the list since.
    New,
}

pub struct Calls {
    /// Newest first.
    data: [u8; MAX * ENTRY],
    count: usize,
    loaded: bool,
    changed: bool,
}

impl Calls {
    pub const fn new() -> Self {
        Calls { data: [0; MAX * ENTRY], count: 0, loaded: false, changed: false }
    }

    pub fn len(&self) -> usize {
        self.count
    }

    /// Kind, number (empty = not told), year since 2000, month (0 = not known), day, hour, minute.
    pub fn get(&self, i: usize) -> Option<(Kind, &str, [u8; 5])> {
        let e = self.data[..self.count * ENTRY].chunks_exact(ENTRY).nth(i)?;
        let kind = match e[0] {
            0 => Kind::Ours,
            1 => Kind::Answered,
            2 => Kind::Declined,
            4 => Kind::New,
            _ => Kind::Missed,
        };
        let number = core::str::from_utf8(e.get(2..2 + e[1] as usize)?).ok()?;
        Some((kind, number, [e[23], e[24], e[25], e[26], e[27]]))
    }

    pub fn add(&mut self, kind: Kind, call: &PhoneCall, now: Option<DateTime>) {
        self.data.copy_within(..(MAX - 1) * ENTRY, ENTRY);
        let e = &mut self.data[..ENTRY];
        (e[0], e[1]) = (kind as u8, call.len);
        e[2..23].copy_from_slice(&call.number);
        e[23..].copy_from_slice(&now.map_or([0; 5], |t| crate::messages::stamp(&t)));
        self.count = (self.count + 1).min(MAX);
        self.changed = true;
    }

    pub fn missed(&self) -> usize {
        self.data[..self.count * ENTRY].chunks_exact(ENTRY).filter(|e| e[0] == Kind::New as u8).count()
    }

    pub fn seen(&mut self) {
        for e in self.data[..self.count * ENTRY].chunks_exact_mut(ENTRY).filter(|e| e[0] == Kind::New as u8) {
            e[0] = Kind::Missed as u8;
            self.changed = true;
        }
    }

    pub fn needs_saving(&self) -> bool {
        self.changed && self.loaded
    }

    /// Add what the card has after the calls there have been since the start.
    pub fn load(&mut self, card: &mut dyn Storage) {
        if self.loaded || card.card_missing() {
            return;
        }
        self.loaded = true;
        let mut b = [0; HEAD + MAX * ENTRY];
        let mut n = 0;
        while let Ok(k @ 1..) = card.read(PATH, n as u32, &mut b[n..]) {
            n += k;
        }
        let old = &b[HEAD..n.max(HEAD)];
        if n < HEAD || b[..4] != MAGIC || b[4..8] != crc32(0, old).to_le_bytes() || old.chunks_exact(ENTRY).any(|e| e[1] > 21) {
            return;
        }
        let at = self.count * ENTRY;
        let n = (old.len() / ENTRY).min(MAX - self.count);
        self.data[at..at + n * ENTRY].copy_from_slice(&old[..n * ENTRY]);
        self.count += n;
    }

    pub fn save(&mut self, card: &mut dyn Storage) -> Result<(), Error> {
        let data = &self.data[..self.count * ENTRY];
        let mut head = [0; HEAD];
        head[..4].copy_from_slice(&MAGIC);
        head[4..].copy_from_slice(&crc32(0, data).to_le_bytes());
        // not tried again before the next change
        self.changed = false;
        card.write_file_parts(PATH, &head, data)
    }
}

impl Shell {
    pub(crate) fn calls_screen<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Calls");
        let Some(all) = host.calls() else { return };
        self.count = all.len();
        self.sel = self.sel.min(self.count.saturating_sub(1));
        let l = self.make_list(root, 54, 234, 46);
        for i in 0..self.count {
            let Some((kind, number, time)) = all.get(i) else { continue };
            let r = l.rect(2, i as i32 * 46 + 1, 219, 43);
            self.rows[i] = Some(r);
            let missed = matches!(kind, Kind::Missed | Kind::New);
            let who = name_of(host.contacts(), number).unwrap_or(if number.is_empty() { tr("Unknown number") } else { number });
            r.label(12, 4, 200, Font::S14, if missed { accent2() } else { ink() }, Align::Left, who).ellipsis(17);
            r.label(12, 24, 110, Font::S12, ink2(), Align::Left, tr(match kind {
                Kind::Ours => "Outgoing",
                Kind::Answered => "Incoming",
                Kind::Declined => "Declined",
                Kind::Missed | Kind::New => "Missed",
            }));
            r.label(124, 24, 88, Font::S12, ink2(), Align::Right, when(time).as_str());
        }
        if self.count == 0 {
            root.label(0, 160, 240, Font::S14, ink2(), Align::Center, tr("No calls"));
        }
        softkeys(root, if self.count == 0 { "" } else { "Select" }, "Back");
    }

    /// Open the list; the caller hands the action on, so that the missed calls count as seen.
    pub(crate) fn open_calls<H: Host>(&mut self, ui: &mut Ui, host: &H) -> Action {
        self.show(ui, host, Screen::Calls, 0);
        Action::CallsSeen
    }

    pub(crate) fn calls_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        match k {
            key::UP => self.step(host, -1),
            key::DOWN => self.step(host, 1),
            key::SOFT_R if self.dial_from_home => self.show(ui, host, Screen::Home, 0),
            key::SOFT_R => self.show(ui, host, Screen::Dial, 0),
            key::OK | key::SOFT_L | key::CALL => match host.calls().and_then(|a| a.get(self.sel)) {
                Some((_, "", _)) => self.toast(ui, "Unknown number"),
                // the number only: another press calls it
                Some((_, number, _)) => {
                    self.number_len = number.len().min(self.number.len());
                    self.number[..self.number_len].copy_from_slice(&number.as_bytes()[..self.number_len]);
                    self.show(ui, host, Screen::Dial, 0)
                }
                None => {}
            },
            _ => {}
        }
        Action::None
    }
}

pub(crate) fn missed_calls(all: &Calls) -> Option<Text> {
    let n = all.missed();
    let mut t = Text::new();
    t.say("Missed calls: {}", &[&n]);
    (n > 0).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate std;
    use std::vec::Vec;

    #[derive(Default)]
    struct Card(Vec<u8>);
    impl Storage for Card {
        fn list(&mut self, _: &str, _: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
            Ok(())
        }
        fn read(&mut self, _: &str, at: u32, buf: &mut [u8]) -> Result<usize, Error> {
            let left = self.0.get(at as usize..).unwrap_or(&[]);
            let n = left.len().min(buf.len());
            buf[..n].copy_from_slice(&left[..n]);
            Ok(n)
        }
        fn write_file_parts(&mut self, _: &str, head: &[u8], data: &[u8]) -> Result<(), Error> {
            self.0 = [head, data].concat();
            Ok(())
        }
    }

    fn call(number: &str) -> PhoneCall {
        let mut c = PhoneCall { len: number.len() as u8, ..Default::default() };
        c.number[..number.len()].copy_from_slice(number.as_bytes());
        c
    }

    #[test]
    fn keeps_the_newest_and_finds_them_on_the_card() {
        let mut card = Card::default();
        let mut a = Calls::new();
        a.add(Kind::New, &call("1"), None);
        assert!(!a.needs_saving());
        a.load(&mut card);
        assert!(a.needs_saving());
        a.save(&mut card).unwrap();
        let mut b = Calls::new();
        b.add(Kind::Ours, &call("+380"), None);
        b.load(&mut card);
        assert_eq!((b.len(), b.missed()), (2, 1));
        assert_eq!((b.get(0).unwrap().1, b.get(1).unwrap().1), ("+380", "1"));
        b.seen();
        assert_eq!((b.missed(), b.get(1).unwrap().0), (0, Kind::Missed));
        for _ in 0..MAX {
            b.add(Kind::Answered, &call(""), None);
        }
        assert!(b.len() == MAX && b.get(MAX - 1).unwrap().0 == Kind::Answered && b.get(MAX).is_none());
        b.save(&mut card).unwrap();
        card.0[20] ^= 1;
        let mut c = Calls::new();
        c.load(&mut card);
        assert_eq!(c.len(), 0);
    }
}
