//! Scores as text -> MIDI files. Included by the `build.rs` of apps that have music:
//! `#[path = "../../tools/score.rs"] mod score;`
//!
//! ```text
//! # a comment
//! tempo 84                 beats (quarters) a minute
//! flute 73 90 pan 40       a part: any name, its General MIDI program 0..=127 or `drums`, volume 0..=127, place left to right
//!   a4:6 d5:2 [d4 f4]:8 |  notes (c# or bb; chords in brackets) and their length in sixteenths, which holds until the next one
//!   r:8 v70 e5:4 .:4 |    `r` rest, `v` strength from here on, `.` the note before lasts longer
//!   ( c4:2 e4 g4 e4 )x4   repeat; drums are named by their number: `36:4 38`
//! ```
//! `|` checks that the bars so far are whole: 16 sixteenths each.
use std::iter::Peekable;

const PER_SIXTEENTH: u32 = 24;

fn number(mut v: u32) -> Vec<u8> {
    let mut b = vec![(v & 127) as u8];
    while v > 127 {
        v >>= 7;
        b.insert(0, v as u8 & 127 | 128);
    }
    b
}

fn key(name: &str, drums: bool) -> Option<u8> {
    if drums {
        return name.parse().ok().filter(|k| (35..=81).contains(k));
    }
    let mut c = name.chars();
    let step = [('c', 0), ('d', 2), ('e', 4), ('f', 5), ('g', 7), ('a', 9), ('b', 11)].iter().find(|s| Some(s.0) == name.chars().next())?.1;
    c.next();
    let rest = c.as_str();
    let (shift, octave) = match rest.chars().next()? {
        '#' => (1, &rest[1..]),
        'b' => (-1, &rest[1..]),
        _ => (0, rest),
    };
    u8::try_from(octave.parse::<i32>().ok()? * 12 + 12 + step + shift).ok().filter(|k| *k < 128)
}

/// `(start, length, keys, strength)` in sixteenths.
type Notes = Vec<(u32, u32, Vec<u8>, u8)>;

struct Part {
    drums: bool,
    now: u32,
    length: u32,
    strength: u8,
    notes: Notes,
}

impl Part {
    fn read<'a>(&mut self, words: &mut Peekable<impl Iterator<Item = &'a str> + Clone>, inside: bool) -> Result<(), String> {
        while let Some(w) = words.next() {
            match w {
                "(" => {
                    let again = words.clone();
                    self.read(words, true)?;
                    let times = words.peek().and_then(|w| w.strip_prefix(")x")).and_then(|n| n.parse::<u32>().ok()).ok_or("a ( without )x2")?;
                    for _ in 1..times {
                        self.read(&mut again.clone(), true)?;
                    }
                    words.next();
                }
                "|" if self.now % 16 != 0 => return Err(format!("the bar at {} has {} sixteenths", self.now / 16 + 1, self.now % 16)),
                "|" => {}
                _ if w.starts_with('v') => self.strength = w[1..].parse().ok().filter(|v| (1..128).contains(v)).ok_or(format!("strength {w}"))?,
                _ => {
                    let mut chord = w.to_string();
                    while chord.starts_with('[') && !chord.contains(']') {
                        chord = format!("{chord} {}", words.next().ok_or("a [ without ]")?);
                    }
                    let (what, length) = chord.split_once(':').map_or((chord.as_str(), None), |(a, b)| (a, Some(b)));
                    if let Some(l) = length {
                        self.length = l.parse().ok().filter(|l| *l > 0).ok_or(format!("length in {chord}"))?;
                    }
                    match what {
                        "r" => {}
                        "." => self.notes.last_mut().ok_or("nothing to make longer")?.1 += self.length,
                        _ => {
                            let keys = what.trim_matches(['[', ']']).split_whitespace().map(|k| key(k, self.drums).ok_or(format!("note {k}")));
                            self.notes.push((self.now, self.length, keys.collect::<Result<_, _>>()?, self.strength));
                        }
                    }
                    self.now += self.length;
                }
            }
            if inside && words.peek().is_some_and(|w| w.starts_with(")x")) {
                return Ok(());
            }
        }
        if inside { Err("a ( without )".into()) } else { Ok(()) }
    }
}

/// The MIDI file of a score.
pub fn midi(text: &str) -> Result<Vec<u8>, String> {
    let mut tempo = 120;
    let mut parts: Vec<(&str, String)> = vec![];
    for line in text.lines().map(|l| l.split(" #").next().unwrap_or("")).filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        match (line.strip_prefix("tempo "), parts.last_mut()) {
            (Some(t), _) => tempo = t.trim().parse::<u32>().ok().filter(|t| (20..=300).contains(t)).ok_or("tempo")?,
            (_, Some(p)) if line.starts_with(' ') => p.1 += &format!(" {line}"),
            _ => parts.push((line, String::new())),
        }
    }
    let mut tracks = vec![];
    let (mut channel, mut end) = (0u8, 0);
    for (head, body) in &parts {
        let h: Vec<_> = head.split_whitespace().collect();
        let at = |e: String| format!("{}: {e}", h[0]);
        let drums = h.get(1) == Some(&"drums");
        let value = |i: usize| h.get(i).and_then(|v| v.parse::<u8>().ok()).filter(|v| *v < 128);
        let mut p = Part { drums, now: 0, length: 4, strength: 90, notes: vec![] };
        p.read(&mut body.split_whitespace().peekable(), false).map_err(at)?;
        end = end.max(p.now);
        let ch = if drums { 9 } else { channel };
        if !drums {
            channel += if channel == 8 { 2 } else { 1 };
        }
        if channel > 16 {
            return Err("more than 15 parts".into());
        }
        // (tick, off before on, bytes)
        let volume = value(2).ok_or_else(|| at("no volume".into()))?;
        let mut events = vec![(0, 0, vec![0xB0 | ch, 7, volume])];
        if !drums {
            events.push((0, 0, vec![0xC0 | ch, value(1).ok_or_else(|| at("no program".into()))?]));
        }
        if h.get(3) == Some(&"pan") {
            events.push((0, 0, vec![0xB0 | ch, 10, value(4).ok_or_else(|| at("pan".into()))?]));
        }
        for (start, length, keys, strength) in p.notes {
            for k in keys {
                events.push((start * PER_SIXTEENTH, 2, vec![0x90 | ch, k, strength]));
                // a little shorter than written, or the same note twice would be one
                events.push(((start + length) * PER_SIXTEENTH - 2, 1, vec![0x80 | ch, k, 0]));
            }
        }
        events.sort_by_key(|e| (e.0, e.1));
        tracks.push(events);
    }
    let us = (60_000_000 / tempo).to_be_bytes();
    tracks.insert(0, vec![(0, 0, vec![0xFF, 0x51, 3, us[1], us[2], us[3]])]);
    let mut out = b"MThd\0\0\0\x06\0\x01".to_vec();
    out.extend((tracks.len() as u16).to_be_bytes());
    out.extend((PER_SIXTEENTH as u16 * 4).to_be_bytes());
    for t in tracks {
        let (mut bytes, mut now) = (vec![], 0);
        for (tick, _, b) in t {
            bytes.extend(number(tick - now));
            bytes.extend(b);
            now = tick;
        }
        // all parts end with the piece, so that it can be repeated
        bytes.extend(number(end * PER_SIXTEENTH - now));
        bytes.extend([0xFF, 0x2F, 0]);
        out.extend(b"MTrk");
        out.extend((bytes.len() as u32).to_be_bytes());
        out.extend(bytes);
    }
    Ok(out)
}
