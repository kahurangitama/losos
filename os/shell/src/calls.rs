//! The last phone calls: a list in memory, kept in one file on the card. The screens are in `journal.rs`.
use crate::clock::DateTime;
use crate::contacts::Contacts;
use crate::draw::*;
use crate::lang::plural;
use crate::messages::same_number;
use crate::sms::name_of;
use core::fmt::Write;
use sc_hal::dsp::PhoneCall;
use sc_hal::{records::crc32, Error, Storage};

const PATH: &str = "/.losos/cellular/CALLS.BIN";
const MAGIC: [u8; 4] = *b"CAL2";
/// Without the totals and the lengths of the calls: entries of `OLD_ENTRY` bytes.
const OLD_MAGIC: [u8; 4] = *b"CAL1";
const OLD_ENTRY: usize = 28;
/// The marks of calls are the bits of a `u32`.
pub const MAX: usize = 30;
/// Kind, length of the number, the number, date and time (5), how long it was in seconds (2), 2 spare.
const ENTRY: usize = 32;
/// Magic, CRC-32 of the rest: the totals and the entries.
const HEAD: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Kind {
    Ours,
    Answered,
    Declined,
    Missed,
    /// Missed, and the user has not looked at it since.
    New,
}

impl Kind {
    pub(crate) fn missed(self) -> bool {
        matches!(self, Kind::Missed | Kind::New)
    }
}

/// A call of the list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Entry<'a> {
    pub kind: Kind,
    /// Empty if it was not told.
    pub number: &'a str,
    /// Year since 2000, month (0 = not known), day, hour, minute.
    pub time: [u8; 5],
    pub seconds: u16,
}

impl Entry<'_> {
    /// Calls that nobody took, one after the other, are one row of the list.
    pub(crate) fn repeats(&self, next: &Entry) -> bool {
        let lost = |e: &Entry| e.kind.missed() || e.kind == Kind::Ours && e.seconds == 0;
        lost(self)
            && lost(next)
            && self.kind.missed() == next.kind.missed()
            && !self.number.is_empty()
            && same_number(self.number, next.number)
            && self.time[..3] == next.time[..3]
    }
}

/// A change of the list. The bits of the masks are the places of the calls in it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edit {
    Seen(u32),
    Delete(u32),
    /// Begin the totals again.
    ResetTotals,
}

/// All calls since the totals were begun.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Totals {
    /// Year since 2000, month (0 = not known), day.
    pub since: [u8; 3],
    /// Outgoing, incoming, missed.
    pub calls: [u32; 3],
    /// Outgoing, incoming.
    pub seconds: [u32; 2],
}

impl Totals {
    const LEN: usize = 24;

    fn bytes(&self) -> [u8; Self::LEN] {
        let mut b = [0; Self::LEN];
        b[..3].copy_from_slice(&self.since);
        for (to, n) in b[4..].chunks_exact_mut(4).zip(self.calls.iter().chain(&self.seconds)) {
            to.copy_from_slice(&n.to_le_bytes());
        }
        b
    }

    fn read(b: &[u8]) -> Totals {
        let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        Totals { since: [b[0], b[1], b[2]], calls: [n(4), n(8), n(12)], seconds: [n(16), n(20)] }
    }
}

pub struct Calls {
    /// Newest first.
    data: [u8; MAX * ENTRY],
    count: usize,
    totals: Totals,
    loaded: bool,
    changed: bool,
}

impl Calls {
    pub const fn new() -> Self {
        let totals = Totals { since: [0; 3], calls: [0; 3], seconds: [0; 2] };
        Calls { data: [0; MAX * ENTRY], count: 0, totals, loaded: false, changed: false }
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn totals(&self) -> &Totals {
        &self.totals
    }

    pub fn get(&self, i: usize) -> Option<Entry<'_>> {
        let e = self.data[..self.count * ENTRY].chunks_exact(ENTRY).nth(i)?;
        let kind = match e[0] {
            0 => Kind::Ours,
            1 => Kind::Answered,
            2 => Kind::Declined,
            4 => Kind::New,
            _ => Kind::Missed,
        };
        let number = core::str::from_utf8(e.get(2..2 + e[1] as usize)?).ok()?;
        Some(Entry { kind, number, time: [e[23], e[24], e[25], e[26], e[27]], seconds: u16::from_le_bytes([e[28], e[29]]) })
    }

    pub fn iter(&self) -> impl Iterator<Item = Entry<'_>> {
        (0..self.count).filter_map(|i| self.get(i))
    }

    pub fn add(&mut self, kind: Kind, call: &PhoneCall, now: Option<DateTime>) {
        let time = now.map_or([0; 5], |t| crate::messages::stamp(&t));
        let seconds = if kind.missed() || kind == Kind::Declined { 0 } else { call.seconds as u32 };
        if !kind.missed() && call.len > 0 {
            // a call with someone who was missed answers their calls
            let with = (0..self.count).filter(|&i| self.get(i).is_some_and(|e| same_number(e.number, call.number()))).fold(0, |m, i| m | 1 << i);
            self.edit(Edit::Seen(with), now);
        }
        self.data.copy_within(..(MAX - 1) * ENTRY, ENTRY);
        let e = &mut self.data[..ENTRY];
        (e[0], e[1]) = (kind as u8, call.len);
        e[2..23].copy_from_slice(&call.number);
        e[23..28].copy_from_slice(&time);
        e[28..30].copy_from_slice(&(seconds.min(0xffff) as u16).to_le_bytes());
        self.count = (self.count + 1).min(MAX);
        let t = &mut self.totals;
        if t.since[1] == 0 {
            t.since.copy_from_slice(&time[..3]);
        }
        let which = if kind.missed() { 2 } else { (kind != Kind::Ours) as usize };
        t.calls[which] += 1;
        if which < 2 {
            t.seconds[which] = t.seconds[which].saturating_add(seconds);
        }
        self.changed = true;
    }

    pub fn missed(&self) -> usize {
        self.iter().filter(|e| e.kind == Kind::New).count()
    }

    pub fn edit(&mut self, what: Edit, now: Option<DateTime>) {
        match what {
            Edit::Seen(which) => {
                for (_, e) in self.data[..self.count * ENTRY].chunks_exact_mut(ENTRY).enumerate().filter(|(i, e)| which >> i & 1 != 0 && e[0] == Kind::New as u8) {
                    e[0] = Kind::Missed as u8;
                    self.changed = true;
                }
            }
            Edit::Delete(which) => {
                let mut kept = 0;
                for i in (0..self.count).filter(|i| which >> i & 1 == 0) {
                    self.data.copy_within(i * ENTRY..(i + 1) * ENTRY, kept * ENTRY);
                    kept += 1;
                }
                self.changed |= kept != self.count;
                self.count = kept;
            }
            Edit::ResetTotals => {
                self.totals = Totals::default();
                if let Some(t) = now {
                    self.totals.since.copy_from_slice(&crate::messages::stamp(&t)[..3]);
                }
                self.changed = true;
            }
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
        let mut b = [0; HEAD + Totals::LEN + MAX * ENTRY];
        let mut n = 0;
        while let Ok(k @ 1..) = card.read(PATH, n as u32, &mut b[n..]) {
            n += k;
        }
        let rest = &b[HEAD..n.max(HEAD)];
        if n < HEAD || b[4..8] != crc32(0, rest).to_le_bytes() {
            return;
        }
        let (old, size) = match b[..4] {
            _ if b[..4] == OLD_MAGIC => (rest, OLD_ENTRY),
            _ if b[..4] == MAGIC && rest.len() >= Totals::LEN => (&rest[Totals::LEN..], ENTRY),
            _ => return,
        };
        if old.chunks_exact(size).any(|e| e[1] > 21) {
            return;
        }
        if size == ENTRY {
            let (was, t) = (Totals::read(rest), &mut self.totals);
            if was.since[1] != 0 {
                t.since = was.since;
            }
            for (n, w) in t.calls.iter_mut().zip(was.calls).chain(t.seconds.iter_mut().zip(was.seconds)) {
                *n = n.saturating_add(w);
            }
        }
        for e in old.chunks_exact(size).take(MAX - self.count) {
            let to = &mut self.data[self.count * ENTRY..][..ENTRY];
            to.fill(0);
            to[..size].copy_from_slice(e);
            self.count += 1;
        }
    }

    pub fn save(&mut self, card: &mut dyn Storage) -> Result<(), Error> {
        let data = &self.data[..self.count * ENTRY];
        let mut head = [0; HEAD + Totals::LEN];
        head[..4].copy_from_slice(&MAGIC);
        head[HEAD..].copy_from_slice(&self.totals.bytes());
        let sum = crc32(crc32(0, &head[HEAD..]), data);
        head[4..HEAD].copy_from_slice(&sum.to_le_bytes());
        // not tried again before the next change
        self.changed = false;
        card.write_file_parts(PATH, &head, data)
    }
}

pub(crate) fn missed_calls(all: &Calls) -> Option<Text> {
    let n = all.missed();
    let mut t = Text::new();
    t.say("Missed calls: {}", &[&n]);
    (n > 0).then_some(t)
}

/// What the card on Home says of the missed calls: how many, who called and when the last one was.
pub(crate) fn missed_card(all: &Calls, contacts: &Contacts, now: Option<DateTime>, name: &mut Text, sub: &mut Text) {
    let n = all.missed();
    name.say(plural(n, "{} missed call", "{} missed calls|few", "{} missed calls"), &[&n]);
    let missed = || all.iter().filter(|c| c.kind == Kind::New);
    let who = |number| name_of(contacts, number).unwrap_or(number);
    let Some(Entry { number: last, time: [yy, mm, dd, hour, minute], .. }) = missed().next() else { return };
    let last = if last.is_empty() { tr("Unknown number") } else { who(last) };
    let _ = sub.write_str(last);
    if let Some(other) = missed().find(|c| !c.number.is_empty() && who(c.number) != last) {
        let _ = write!(sub, ", {}", who(other.number));
    }
    if mm == 0 {
        return; // the clock was not set
    }
    let _ = match now {
        Some(t) if (yy as u16, mm, dd) != (t.year % 100, t.month, t.day) => write!(sub, " · {dd:02}.{mm:02}"),
        _ => write!(sub, " · {hour:02}:{minute:02}"),
    };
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
        assert_eq!((b.get(0).unwrap().number, b.get(1).unwrap().number), ("+380", "1"));
        b.edit(Edit::Seen(1), None);
        assert_eq!(b.missed(), 1);
        b.edit(Edit::Seen(u32::MAX), None);
        assert_eq!((b.missed(), b.get(1).unwrap().kind), (0, Kind::Missed));
        for _ in 0..MAX {
            b.add(Kind::Answered, &call(""), None);
        }
        assert!(b.len() == MAX && b.get(MAX - 1).unwrap().kind == Kind::Answered && b.get(MAX).is_none());
        b.save(&mut card).unwrap();
        card.0[40] ^= 1;
        let mut c = Calls::new();
        c.load(&mut card);
        assert_eq!(c.len(), 0);
    }

    #[test]
    fn counts_the_length_and_deletes() {
        let mut card = Card::default();
        let day = DateTime { year: 2026, month: 12, day: 22, hour: 20, minute: 36, ..crate::clock::DEFAULT };
        let mut a = Calls::new();
        a.load(&mut card);
        for (kind, seconds) in [(Kind::Ours, 0), (Kind::Ours, 100), (Kind::Answered, 60), (Kind::New, 5), (Kind::New, 0)] {
            a.add(kind, &PhoneCall { seconds, ..call("0501112233") }, Some(day));
        }
        a.save(&mut card).unwrap();
        let mut b = Calls::new();
        b.load(&mut card);
        assert_eq!(*b.totals(), Totals { since: [26, 12, 22], calls: [2, 1, 2], seconds: [100, 60] });
        assert_eq!((b.get(3).unwrap().seconds, b.get(0).unwrap().seconds), (100, 0));
        let e = |i| b.get(i).unwrap();
        assert!(e(0).repeats(&e(1)) && !e(1).repeats(&e(2)) && !e(3).repeats(&e(4)));
        b.edit(Edit::Delete(0b10101), None);
        assert_eq!((b.len(), b.get(0).unwrap().kind, b.get(1).unwrap().seconds), (2, Kind::New, 100));
        b.edit(Edit::ResetTotals, Some(day));
        assert_eq!(b.totals().calls, [0; 3]);
    }

    #[test]
    fn reads_the_file_of_older_firmware() {
        let mut entry = [0u8; 2 * OLD_ENTRY];
        (entry[0], entry[1], entry[2]) = (Kind::New as u8, 1, b'7');
        (entry[OLD_ENTRY], entry[OLD_ENTRY + 1], entry[OLD_ENTRY + 2]) = (Kind::Ours as u8, 1, b'8');
        let mut card = Card([&OLD_MAGIC[..], &crc32(0, &entry).to_le_bytes(), &entry].concat());
        let mut a = Calls::new();
        a.load(&mut card);
        assert_eq!((a.len(), a.get(0).unwrap().number, a.get(1).unwrap().number), (2, "7", "8"));
    }
}
