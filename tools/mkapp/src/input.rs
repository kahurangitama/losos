//! Text entry modules: `lang/input/*.txt` and a list of words → the files described in `sc_abi::input`.
use sc_abi::{InputHeader, INPUT_HEADER, INPUT_WORD};
use std::collections::{BTreeMap, HashSet};

/// Keys the index looks at. Deeper means smaller slots to read on the phone, and a bigger index.
const DEPTH: usize = 5;
/// Beginnings of longer words offered while fewer than `DEPTH` keys are down.
const PARTIAL: usize = 3;

/// `text`: `@code uk`, `@name Українська`, `@key 2 абвгґ2` for each of the ten keys. `words`: one a line, the commonest first;
/// empty for a module without T9. Words with letters that are on no key are left out.
pub fn build(text: &str, words: &str) -> Result<Vec<u8>, String> {
    let (mut code, mut name, mut keys) = ("", "", [""; 10]);
    for (i, line) in text.lines().enumerate() {
        if let Some(v) = line.strip_prefix("@code ") {
            code = v.trim();
        } else if let Some(v) = line.strip_prefix("@name ") {
            name = v.trim();
        } else if let Some((d, v)) = line.strip_prefix("@key ").and_then(|v| Some((v.get(..1)?.parse::<usize>().ok()?, v.get(2..)?))) {
            keys[d] = v;
        } else if !line.trim().is_empty() && !line.starts_with('#') {
            return Err(format!("line {}: expected @code, @name or @key", i + 1));
        }
    }
    if let Some(c) = keys.iter().flat_map(|k| k.chars()).chain(name.chars()).find(|&c| c != ' ' && !sc_nui::font_has(c)) {
        return Err(format!("the font has no `{c}` (U+{:04X})", c as u32));
    }
    let letters: Vec<(char, u8)> =
        keys.iter().enumerate().skip(1).flat_map(|(d, k)| k.chars().filter(|c| c.is_alphabetic() || *c == '\'').map(move |c| (c, d as u8))).collect();
    let place: BTreeMap<char, u8> = letters.iter().enumerate().map(|(i, l)| (l.0, i as u8)).collect();
    if place.len() != letters.len() {
        return Err("a letter is on two keys".into());
    }

    let mut slots: BTreeMap<usize, Vec<Vec<u8>>> = BTreeMap::new();
    let slot = |w: &[u8]| (0..DEPTH).fold(0, |s, i| s * 10 + w.get(i).map_or(0, |&l| letters[l as usize].1 as usize));
    let mut seen = HashSet::new();
    let list: Vec<Vec<u8>> = words
        .lines()
        .filter_map(|w| w.trim().chars().map(|c| place.get(&c).copied()).collect::<Option<Vec<u8>>>())
        .filter(|w| (1..=INPUT_WORD).contains(&w.len()) && seen.insert(w.clone()))
        .collect();
    for w in &list {
        slots.entry(slot(w)).or_default().push(w.clone());
    }
    let mut partial: BTreeMap<usize, usize> = BTreeMap::new();
    for w in &list {
        for n in 1..w.len().min(DEPTH) {
            let (s, start) = (slot(&w[..n]), &w[..n]);
            let have = partial.entry(s).or_default();
            if *have < PARTIAL && !slots.get(&s).is_some_and(|l| l.iter().any(|x| x == start)) {
                slots.entry(s).or_default().push(start.to_vec());
                *have += 1;
            }
        }
    }

    let (mut index, mut data) = (Vec::new(), Vec::new());
    if !list.is_empty() {
        for s in 0..10usize.pow(DEPTH as u32) {
            index.extend((data.len() as u32).to_le_bytes());
            for w in slots.get(&s).into_iter().flatten() {
                data.push(w.len() as u8);
                data.extend(w);
            }
        }
        index.extend((data.len() as u32).to_le_bytes());
    }
    let words_at = INPUT_HEADER + index.len();
    let head = InputHeader::build(DEPTH as u16, code, name, &keys, &letters, INPUT_HEADER as u32, words_at as u32, list.len() as u32)
        .ok_or("needs @code (at most 4 bytes), @name (32) and ten @key lines (24 bytes each)")?;
    let mut out = head.raw().to_vec();
    out.extend(index);
    out.extend(data);
    Ok(out)
}

/// Size of the largest slot, in bytes: the most the phone reads for one key press.
pub fn largest_slot(file: &[u8]) -> u32 {
    let Some(h) = file.first_chunk().and_then(|h| InputHeader::parse(*h)) else { return 0 };
    let index = &file[INPUT_HEADER..h.words_at() as usize];
    let at = |i: usize| u32::from_le_bytes(index[4 * i..4 * i + 4].try_into().unwrap());
    (1..index.len() / 4).map(|i| at(i) - at(i - 1)).max().unwrap_or(0)
}
