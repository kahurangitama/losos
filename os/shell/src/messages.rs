//! Short messages kept by the phone, received and sent.
//!
//! They are one block of records in memory. The card holds it in two files that are written in turn, each with a counter and a
//! checksum, so a write that is cut short leaves the previous one. The parts of a long message are separate records of one group.
use crate::clock::DateTime;
use sc_gsm::tpdu::{Concat, Deliver};
use sc_hal::{records::crc32, Error, Storage};

const FILES: [&str; 2] = ["/.losos/cellular/SMS1.BIN", "/.losos/cellular/SMS2.BIN"];
/// Where older systems kept them. `sc_hal::card::arrange` moves these files, unless there are new ones already.
const OLD_FILES: [&str; 2] = ["/SMS1.BIN", "/SMS2.BIN"];
const MAGIC: u32 = u32::from_le_bytes(*b"SMS1");
/// Magic, counter, length, CRC-32 of the counter, the length and the records.
const HEAD: usize = 16;
const CAP: usize = 24 * 1024;
/// Of all records together, so that a list of them fits on a page.
pub const MAX: usize = 46;
pub const WHO: usize = 24;
/// Longest text of one record: 160 characters of the GSM alphabet, of three bytes at most.
pub const TEXT: usize = 480;
/// Length (2), state, date and time (5), reference (2), part, parts, group (2), length of the name.
const FIXED: usize = 15;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum State {
    New,
    Read,
    /// On its way; after a restart nobody knows what became of it.
    Leaving,
    Sent,
    Unsure,
    Failed,
    /// Written, but not sent.
    Draft,
}

#[derive(Clone, Copy)]
pub struct Record<'a> {
    pub state: State,
    /// Year since 2000, month, day, hour, minute; month 0 = not known.
    pub time: [u8; 5],
    concat: Concat,
    group: u16,
    pub who: &'a str,
    pub text: &'a str,
}

impl Record<'_> {
    pub fn received(&self) -> bool {
        matches!(self.state, State::New | State::Read)
    }
    /// For later calls; valid until a message is deleted.
    pub fn id(&self) -> u16 {
        self.group
    }
    pub fn parts(&self) -> u8 {
        self.concat.parts
    }
}

pub struct Messages {
    data: [u8; CAP],
    len: usize,
    counter: u32,
    /// Differs from what the card has.
    changed: bool,
    /// The card has been read.
    loaded: bool,
    /// Differs from what the phone's own memory was given last.
    loose: bool,
    /// The phone's own memory holds some.
    kept: bool,
}

pub(crate) fn stamp(t: &DateTime) -> [u8; 5] {
    [(t.year - 2000) as u8, t.month, t.day, t.hour, t.minute]
}

/// The record at the start of `b`, and its length.
fn record(b: &[u8]) -> Option<(Record<'_>, usize)> {
    let len = u16::from_le_bytes([*b.first()?, *b.get(1)?]) as usize;
    let r = b.get(..len).filter(|r| r.len() >= FIXED)?;
    let state = [State::New, State::Read, State::Leaving, State::Sent, State::Unsure, State::Failed, State::Draft].into_iter().find(|s| *s as u8 == r[2])?;
    let who = r.get(FIXED..FIXED + r[14] as usize)?;
    let concat = Concat { reference: u16::from_le_bytes([r[8], r[9]]), part: r[10], parts: r[11] };
    let (who, text) = (core::str::from_utf8(who).ok()?, core::str::from_utf8(&r[FIXED + who.len()..]).ok()?);
    let time = [r[3], r[4], r[5], r[6], r[7]];
    Some((Record { state, time, concat, group: u16::from_le_bytes([r[12], r[13]]), who, text }, len))
}

fn records(b: &[u8]) -> impl Iterator<Item = Record<'_>> {
    let mut at = 0;
    core::iter::from_fn(move || {
        let (r, n) = record(b.get(at..)?)?;
        at += n;
        Some(r)
    })
}

impl Messages {
    pub const fn new() -> Self {
        Messages { data: [0; CAP], len: 0, counter: 0, changed: false, loaded: false, loose: false, kept: false }
    }

    fn all(&self) -> impl Iterator<Item = Record<'_>> {
        records(&self.data[..self.len])
    }

    /// Whether another record of any length fits.
    pub fn has_room(&self) -> bool {
        CAP - self.len >= FIXED + WHO + TEXT && self.all().count() < MAX
    }

    fn push(&mut self, state: State, time: [u8; 5], concat: Concat, group: u16, who: &str, text: &str) {
        let n = FIXED + who.len() + text.len();
        let r = &mut self.data[self.len..self.len + n];
        r[..2].copy_from_slice(&(n as u16).to_le_bytes());
        r[2] = state as u8;
        r[3..8].copy_from_slice(&time);
        r[8..10].copy_from_slice(&concat.reference.to_le_bytes());
        (r[10], r[11]) = (concat.part, concat.parts);
        r[12..14].copy_from_slice(&group.to_le_bytes());
        r[14] = who.len() as u8;
        r[FIXED..FIXED + who.len()].copy_from_slice(who.as_bytes());
        r[FIXED + who.len()..].copy_from_slice(text.as_bytes());
        self.len += n;
        (self.changed, self.loose) = (true, true);
    }

    fn new_group(&self) -> u16 {
        (0..).find(|g| self.all().all(|r| r.group != *g)).unwrap_or(0)
    }

    /// Keep a record. `None` = no room. A part joins the group that waits for it; one that is here already (the network
    /// repeats what it holds for lost) is not kept twice.
    pub(crate) fn add(&mut self, state: State, time: [u8; 5], concat: Concat, who: &str, text: &str) -> Option<u16> {
        let (who, text) = (cut(who, WHO), cut(text, TEXT));
        let received = matches!(state, State::New | State::Read);
        let same = |r: &Record| r.received() && r.who == who && (r.concat.reference, r.concat.parts) == (concat.reference, concat.parts);
        if received {
            if let Some(r) = self.all().find(|r| same(r) && r.concat.part == concat.part && r.time == time && r.text == text) {
                return Some(r.group);
            }
        }
        if !self.has_room() {
            return None;
        }
        let waits = |g: u16| self.all().all(|r| r.group != g || r.concat.part != concat.part);
        let group = match received && concat.parts > 1 {
            true => self.all().find(|r| same(r) && waits(r.group)).map(|r| r.group),
            false => None,
        };
        let group = group.unwrap_or_else(|| self.new_group());
        self.push(state, time, concat, group, who, text);
        Some(group)
    }

    /// Keep a message as it came from the network. `None` = no room. What cannot be read is kept with a note instead of a text.
    pub fn receive(&mut self, tpdu: &[u8]) -> Option<u16> {
        let mut who = Line::<WHO>::new();
        let mut text = Line::<TEXT>::new();
        let one = Concat { reference: 0, part: 1, parts: 1 };
        let Some(m) = Deliver::parse(tpdu) else {
            return self.add(State::New, [0; 5], one, "?", "?");
        };
        m.from.write(&mut |c| who.push(c));
        m.text(&mut |c| text.push(c));
        let t = m.time;
        let time = if (1..=12).contains(&t.month) { [t.year, t.month, t.day, t.hour, t.minute] } else { [0; 5] };
        self.add(State::New, time, m.concat.unwrap_or(one), who.as_str(), text.as_str())
    }

    /// Keep a message that is being sent.
    pub fn sending(&mut self, to: &str, text: &str, now: Option<DateTime>) -> Option<u16> {
        let time = now.map_or([0; 5], |t| stamp(&t));
        self.add(State::Leaving, time, Concat { reference: 0, part: 1, parts: 1 }, to, text)
    }

    /// Keep a text to go on with later.
    pub fn draft(&mut self, to: &str, text: &str, now: Option<DateTime>) -> Option<u16> {
        let time = now.map_or([0; 5], |t| stamp(&t));
        self.add(State::Draft, time, Concat { reference: 0, part: 1, parts: 1 }, to, text)
    }

    /// The first record of each message, the newest first. Returns how many.
    pub fn list(&self, out: &mut [u16]) -> usize {
        let mut n = 0;
        for r in self.all() {
            if n < out.len() && !out[..n].contains(&r.group) {
                out[n] = r.group;
                n += 1;
            }
        }
        out[..n].reverse();
        n
    }

    /// The first part of message `id` that is here.
    pub fn first(&self, id: u16) -> Option<Record<'_>> {
        self.all().filter(|r| r.group == id).min_by_key(|r| r.concat.part)
    }

    /// The whole text of message `id`, with a mark where a part is missing.
    pub fn text(&self, id: u16, out: &mut dyn FnMut(&str)) {
        for part in 1..=self.first(id).map_or(0, |r| r.concat.parts) {
            out(self.all().find(|r| r.group == id && r.concat.part == part).map_or(" [...] ", |r| r.text));
        }
    }

    pub fn is_new(&self, id: u16) -> bool {
        self.all().any(|r| r.group == id && r.state == State::New)
    }

    pub fn count_new(&self) -> usize {
        let mut ids = [0; MAX];
        let n = self.list(&mut ids);
        ids[..n].iter().filter(|id| self.is_new(**id)).count()
    }

    /// The newest message of each conversation, the newest first. Returns how many.
    pub fn talks(&self, out: &mut [u16]) -> usize {
        let n = self.list(out);
        let mut kept = 0;
        for i in 0..n {
            let who = self.first(out[i]).map_or("", |r| r.who);
            if !who.is_empty() && !out[..kept].iter().any(|id| self.first(*id).is_some_and(|r| same_number(r.who, who))) {
                out[kept] = out[i];
                kept += 1;
            }
        }
        kept
    }

    /// The messages from and to `who`, the oldest first, without drafts. Returns how many.
    pub fn talk(&self, who: &str, out: &mut [u16]) -> usize {
        let n = self.list(out);
        out[..n].reverse();
        self.keep_if(&mut out[..n], |r| r.state != State::Draft && same_number(r.who, who))
    }

    /// The messages `keep` wants, the newest first. Returns how many.
    pub fn only(&self, out: &mut [u16], keep: impl Fn(&Record) -> bool) -> usize {
        let n = self.list(out);
        self.keep_if(&mut out[..n], keep)
    }

    /// How many of the [`MAX`] places are taken.
    pub fn records(&self) -> usize {
        self.all().count()
    }

    /// The drafts, the newest first. Returns how many.
    pub fn drafts(&self, out: &mut [u16]) -> usize {
        self.only(out, |r| r.state == State::Draft)
    }

    fn keep_if(&self, ids: &mut [u16], keep: impl Fn(&Record) -> bool) -> usize {
        let mut kept = 0;
        for i in 0..ids.len() {
            if self.first(ids[i]).is_some_and(|r| keep(&r)) {
                ids[kept] = ids[i];
                kept += 1;
            }
        }
        kept
    }

    /// How many messages from `who` are not read yet.
    pub fn new_from(&self, who: &str) -> usize {
        let mut ids = [0; MAX];
        let n = self.talk(who, &mut ids);
        ids[..n].iter().filter(|id| self.is_new(**id)).count()
    }

    /// Delete all messages from and to `who`, drafts too.
    pub fn delete_talk(&mut self, who: &str) {
        let mut ids = [0; MAX];
        let n = self.only(&mut ids, |r| same_number(r.who, who));
        ids[..n].iter().for_each(|id| self.delete(*id));
    }

    pub fn set_state(&mut self, id: u16, state: State) {
        let mut at = 0;
        while let Some((r, n)) = record(&self.data[at..self.len]) {
            let (mine, old) = (r.group == id, r.state);
            if mine && old != state {
                self.data[at + 2] = state as u8;
                (self.changed, self.loose) = (true, true);
            }
            at += n;
        }
    }

    pub fn delete(&mut self, id: u16) {
        let mut at = 0;
        while let Some((r, n)) = record(&self.data[at..self.len]) {
            if r.group == id {
                self.data.copy_within(at + n..self.len, at);
                self.len -= n;
                (self.changed, self.loose) = (true, true);
            } else {
                at += n;
            }
        }
    }

    pub fn needs_saving(&self) -> bool {
        self.changed
    }

    /// Read what the card has and add what came before it could be read. `buf` holds a file ([`Messages::FILE`] bytes).
    pub fn load(&mut self, card: &mut dyn Storage, buf: &mut [u8]) {
        if self.loaded || card.card_missing() {
            return;
        }
        let mut best: Option<(u32, usize)> = None;
        for (i, path) in FILES.iter().enumerate() {
            if let Some((counter, _)) = read(card, path, buf) {
                if best.is_none_or(|b| counter > b.0) {
                    best = Some((counter, i));
                }
            }
        }
        self.loaded = true;
        if let Some((counter, i)) = best {
            self.take_in(card, buf, counter, i);
        }
        // an older system ran in between: what it received is added
        let mut old = false;
        for path in OLD_FILES {
            if let Some((_, len)) = read(card, path, buf) {
                self.merge(&buf[HEAD..HEAD + len]);
                old = true;
            }
        }
        if old && self.has_room() && (!self.changed || self.save(card).is_ok()) {
            for path in OLD_FILES {
                let _ = card.remove(path);
            }
        }
        self.none_leaves();
    }

    fn take_in(&mut self, card: &mut dyn Storage, buf: &mut [u8], counter: u32, i: usize) {
        let Some((_, len)) = read(card, FILES[i], buf) else { return };
        // the card's come first, being older
        let mine = self.len;
        self.data[..mine].iter_mut().zip(&mut buf[HEAD..HEAD + CAP]).for_each(|(a, b)| core::mem::swap(a, b));
        self.data[mine..len.max(mine)].copy_from_slice(&buf[HEAD + mine..HEAD + len.max(mine)]);
        (self.len, self.counter, self.changed) = (len, counter, false);
        self.merge(&buf[HEAD..HEAD + mine]);
    }

    /// Add records that may be here already.
    fn merge(&mut self, from: &[u8]) {
        for r in records(from) {
            let known = |o: Record| o.received() == r.received() && (o.time, o.who, o.text, o.concat.part) == (r.time, r.who, r.text, r.concat.part);
            if !self.all().any(known) {
                let _ = self.add(r.state, r.time, r.concat, r.who, r.text);
            }
        }
    }

    /// Take what the phone's own memory held while there was no card.
    pub fn restore(&mut self, held: &[u8]) {
        self.merge(held);
        self.none_leaves();
        (self.kept, self.loose) = (!held.is_empty(), false);
    }

    /// The newest records for the phone's own memory, `max` bytes at most, if it does not hold them yet.
    pub fn to_keep(&self, max: usize) -> Option<&[u8]> {
        let mut at = 0;
        while self.len - at > max {
            at += record(&self.data[at..self.len])?.1;
        }
        self.loose.then_some(&self.data[at..self.len])
    }

    pub fn kept(&mut self) {
        (self.kept, self.loose) = (true, false);
    }

    /// The card has everything, and the phone's own memory still holds a copy.
    pub fn is_kept_twice(&self) -> bool {
        self.kept && self.loaded && !self.changed
    }

    pub fn forgotten(&mut self) {
        self.kept = false;
    }

    /// A restart ended the sending.
    fn none_leaves(&mut self) {
        let mut at = 0;
        while let Some((r, n)) = record(&self.data[at..self.len]) {
            if r.state == State::Leaving {
                self.data[at + 2] = State::Unsure as u8;
            }
            at += n;
        }
    }

    pub const FILE: usize = HEAD + CAP;

    /// Write everything to the older of the two files.
    pub fn save(&mut self, card: &mut dyn Storage) -> Result<(), Error> {
        if !self.loaded {
            return Err(Error::NotFound);
        }
        let counter = self.counter.wrapping_add(1);
        let mut head = [0; HEAD];
        head[..4].copy_from_slice(&MAGIC.to_le_bytes());
        head[4..8].copy_from_slice(&counter.to_le_bytes());
        head[8..12].copy_from_slice(&(self.len as u32).to_le_bytes());
        let crc = crc32(crc32(0, &head[4..12]), &self.data[..self.len]);
        head[12..].copy_from_slice(&crc.to_le_bytes());
        card.write_file_parts(FILES[counter as usize % 2], &head, &self.data[..self.len])?;
        // whatever the phone's own memory holds is out of date
        (self.counter, self.changed, self.loose) = (counter, false, true);
        Ok(())
    }
}

/// Read a file into `buf`: its counter and the length of its records, if it is complete.
fn read(card: &mut dyn Storage, path: &str, buf: &mut [u8]) -> Option<(u32, usize)> {
    let buf = &mut buf[..HEAD + CAP];
    let mut n = 0;
    while n < buf.len() {
        match card.read(path, n as u32, &mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(_) => return None,
        }
    }
    let word = |i: usize| u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]);
    let len = word(8) as usize;
    if n < HEAD || word(0) != MAGIC || len > n - HEAD {
        return None;
    }
    (crc32(crc32(0, &buf[4..12]), &buf[HEAD..HEAD + len]) == word(12)).then_some((word(4), len))
}

/// Whether two numbers are of one person: the country code may be left out.
pub fn same_number(a: &str, b: &str) -> bool {
    let end = |s: &'_ str| -> Option<[u8; 9]> { s.as_bytes().last_chunk::<9>().copied().filter(|d| d.iter().all(u8::is_ascii_digit)) };
    a == b || end(a).is_some_and(|d| end(b) == Some(d))
}

pub(crate) fn cut(s: &str, max: usize) -> &str {
    let mut n = s.len().min(max);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    &s[..n]
}

/// Text of at most `N` bytes; what does not fit is dropped.
pub struct Line<const N: usize> {
    pub buf: [u8; N],
    pub len: usize,
}

impl<const N: usize> Line<N> {
    pub const fn new() -> Self {
        Line { buf: [0; N], len: 0 }
    }
    pub fn push(&mut self, c: char) {
        let n = c.len_utf8();
        if self.len + n <= N {
            c.encode_utf8(&mut self.buf[self.len..]);
            self.len += n;
        }
    }
    pub fn set(&mut self, s: &str) {
        self.len = 0;
        s.chars().for_each(|c| self.push(c));
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{collections::HashMap, string::String, vec, vec::Vec};

    #[derive(Default)]
    struct Card(HashMap<String, Vec<u8>>, bool);
    impl Storage for Card {
        fn list(&mut self, _: &str, _: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
            Ok(())
        }
        fn read(&mut self, path: &str, offset: u32, buf: &mut [u8]) -> Result<usize, Error> {
            let f = &self.0.get(path).ok_or(Error::NotFound)?[offset as usize..];
            let n = f.len().min(buf.len());
            buf[..n].copy_from_slice(&f[..n]);
            Ok(n)
        }
        fn remove(&mut self, path: &str) -> Result<(), Error> {
            self.0.remove(path).map(|_| ()).ok_or(Error::NotFound)
        }
        fn write_file_parts(&mut self, path: &str, head: &[u8], data: &[u8]) -> Result<(), Error> {
            let mut f = head.to_vec();
            f.extend(data);
            if self.1 {
                f.truncate(f.len() / 2);
            }
            self.0.insert(path.into(), f);
            if self.1 { Err(Error::Io) } else { Ok(()) }
        }
    }

    fn whole(m: &Messages, id: u16) -> String {
        let mut s = String::new();
        m.text(id, &mut |t| s.push_str(t));
        s
    }
    fn ids(m: &Messages) -> Vec<u16> {
        let mut v = [0; MAX];
        let n = m.list(&mut v);
        v[..n].to_vec()
    }
    const T: [u8; 5] = [26, 12, 22, 20, 1];
    fn part(part: u8) -> Concat {
        Concat { reference: 7, part, parts: 3 }
    }

    #[test]
    fn joins_parts_in_any_order() {
        let mut m = Messages::new();
        let a = m.add(State::New, T, part(2), "lifecell", "two ").unwrap();
        let other = m.add(State::New, T, Concat { reference: 0, part: 1, parts: 1 }, "+380", "x").unwrap();
        assert_eq!(m.add(State::New, T, part(1), "lifecell", "one "), Some(a));
        assert_eq!(whole(&m, a), "one two  [...] ");
        // repeated by the network
        assert_eq!(m.add(State::New, T, part(1), "lifecell", "one "), Some(a));
        assert_eq!(m.add(State::New, T, part(3), "lifecell", "three"), Some(a));
        assert_eq!(whole(&m, a), "one two three");
        assert_eq!((ids(&m), m.count_new()), (vec![other, a], 2));
        // the same reference again, much later
        let b = m.add(State::New, [27, 1, 1, 1, 1], part(1), "lifecell", "new").unwrap();
        assert_ne!(b, a);
        m.set_state(a, State::Read);
        assert_eq!(m.count_new(), 2);
        m.delete(a);
        assert_eq!((ids(&m), whole(&m, other)), (vec![b, other], "x".into()));
    }

    #[test]
    fn sorts_into_conversations() {
        let mut m = Messages::new();
        let one = Concat { reference: 0, part: 1, parts: 1 };
        let a = m.add(State::Read, T, one, "+380671112233", "a").unwrap();
        let b = m.add(State::New, T, one, "lifecell", "b").unwrap();
        let c = m.sending("0671112233", "c", None).unwrap();
        let d = m.draft("lifecell", "d", None).unwrap();
        let e = m.draft("", "e", None).unwrap();
        let mut v = [0; MAX];
        let n = m.talks(&mut v);
        assert_eq!(v[..n], [d, c]);
        let n = m.talk("+380671112233", &mut v);
        assert_eq!(v[..n], [a, c]);
        let n = m.drafts(&mut v);
        assert_eq!(v[..n], [e, d]);
        assert_eq!((m.new_from("lifecell"), m.new_from("0671112233")), (1, 0));
        m.delete_talk("lifecell");
        assert_eq!(ids(&m), vec![e, c, a]);
        assert!(m.first(b).is_none());
    }

    #[test]
    fn what_an_older_system_received_meanwhile_is_added() {
        let (mut card, mut buf) = (Card::default(), vec![0; Messages::FILE]);
        let one = Concat { reference: 0, part: 1, parts: 1 };
        let mut m = Messages::new();
        m.load(&mut card, &mut buf);
        m.add(State::Read, T, one, "lifecell", "first").unwrap();
        m.save(&mut card).unwrap();
        // the older one began with an empty list, in its own place
        let mut old = Messages::new();
        old.load(&mut Card::default(), &mut buf);
        old.add(State::New, [27, 1, 1, 1, 1], one, "+380", "second").unwrap();
        let mut apart = Card::default();
        old.save(&mut apart).unwrap();
        let (_, file) = apart.0.into_iter().next().unwrap();
        card.0.insert(OLD_FILES[0].into(), file);
        for _ in 0..2 {
            let mut n = Messages::new();
            n.load(&mut card, &mut buf);
            assert_eq!(ids(&n).iter().map(|&i| whole(&n, i)).collect::<Vec<_>>(), ["second", "first"]);
            assert!(!card.0.contains_key(OLD_FILES[0]), "it is needed only once");
        }
    }

    #[test]
    fn survives_a_cut_write_and_a_late_card() {
        let (mut card, mut buf) = (Card::default(), vec![0; Messages::FILE]);
        let mut m = Messages::new();
        assert!(m.save(&mut card).is_err());
        m.load(&mut card, &mut buf);
        m.sending("123", "INTERNET", None).unwrap();
        m.save(&mut card).unwrap();
        m.add(State::New, T, part(1), "lifecell", "one").unwrap();
        card.1 = true;
        assert!(m.save(&mut card).is_err() && m.needs_saving());
        card.1 = false;
        let mut n = Messages::new();
        // came before the card was read, longer than what the card has
        let long: String = "ї".repeat(200);
        n.add(State::New, T, part(1), "+380", &long).unwrap();
        n.load(&mut card, &mut buf);
        let v = ids(&n);
        assert_eq!((v.len(), n.first(v[1]).unwrap().state, n.needs_saving()), (2, State::Unsure, true));
        assert_eq!((n.first(v[1]).unwrap().text, n.first(v[0]).unwrap().text), ("INTERNET", &long[..]));
        n.save(&mut card).unwrap();
        let mut k = Messages::new();
        k.load(&mut card, &mut buf);
        assert_eq!(ids(&k), v);
    }

    #[test]
    fn the_phone_keeps_them_until_there_is_a_card() {
        let (mut card, mut buf) = (Card::default(), vec![0; Messages::FILE]);
        let one = Concat { reference: 0, part: 1, parts: 1 };
        let mut m = Messages::new();
        m.restore(&[]);
        assert!(m.to_keep(1000).is_none() && !m.is_kept_twice());
        m.add(State::New, T, one, "+380", "first").unwrap();
        m.sending("123", "hello", None).unwrap();
        let held = m.to_keep(1000).unwrap().to_vec();
        m.kept();
        assert!(m.to_keep(1000).is_none() && m.needs_saving());
        // only whole records, the newest ones
        m.add(State::New, T, one, "+380", "second").unwrap();
        let newest: Vec<_> = records(m.to_keep(held.len() + 1).unwrap()).map(|r| String::from(r.text)).collect();
        assert_eq!(newest, ["hello", "second"]);

        let mut n = Messages::new();
        n.restore(&held);
        assert_eq!((ids(&n).len(), n.count_new(), n.first(ids(&n)[0]).unwrap().state), (2, 1, State::Unsure));
        assert!(n.needs_saving() && !n.is_kept_twice());
        n.load(&mut card, &mut buf);
        n.save(&mut card).unwrap();
        assert!(n.is_kept_twice());
        // the power went before the phone's copy was removed
        let mut k = Messages::new();
        k.restore(&held);
        k.load(&mut card, &mut buf);
        assert!(ids(&k).len() == 2 && !k.needs_saving() && k.is_kept_twice());
        k.forgotten();
        assert!(!k.is_kept_twice());
    }

    #[test]
    fn refuses_when_full() {
        let mut m = Messages::new();
        let one = Concat { reference: 0, part: 1, parts: 1 };
        let mut n = 0;
        while m.has_room() {
            m.add(State::New, [26, 1, 1, 0, n], one, "a", &"x".repeat(TEXT)).unwrap();
            n += 1;
        }
        assert!(n as usize >= 40 && m.add(State::New, T, one, "b", "y").is_none());
        assert!(m.receive(&[0; 3]).is_none());
        m.delete(0);
        assert!(m.receive(&[0; 3]).is_some());
    }
}
