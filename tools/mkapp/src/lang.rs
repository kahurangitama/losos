//! Interface languages: `lang/*.txt` → the packs described in `sc_abi::lang`.
use sc_abi::{lang_hash, LangPack, LANG_ENTRY, LANG_HEADER, LANG_MAGIC, LANG_MAX, LANG_NAME, LANG_VERSION};
use std::collections::BTreeMap;

/// The language's code, its own name and its `(English, translation)` pairs.
pub struct Source<'a> {
    pub code: &'a str,
    pub name: &'a str,
    pub texts: Vec<(&'a str, &'a str)>,
}

/// Read the text form: `@code uk`, `@name Українська`, `English = translation`, `#` comments. A text's own spaces at the start or
/// end are kept, so exactly one space belongs on each side of the `=`.
pub fn parse(text: &str) -> Result<Source<'_>, String> {
    let mut s = Source { code: "", name: "", texts: vec![] };
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(v) = line.strip_prefix("@code ") {
            s.code = v.trim();
        } else if let Some(v) = line.strip_prefix("@name ") {
            s.name = v.trim();
        } else {
            let pair = line.split_once(" = ").filter(|(a, b)| !a.is_empty() && !b.is_empty());
            s.texts.push(pair.ok_or_else(|| format!("line {}: expected `English = translation`", i + 1))?);
        }
    }
    Ok(s)
}

pub fn build(text: &str) -> Result<Vec<u8>, String> {
    let s = parse(text)?;
    if s.code.is_empty() || s.code.len() > 4 || s.name.is_empty() || s.name.len() > LANG_NAME {
        return Err("needs `@code` (at most 4 bytes) and `@name` (at most 32 bytes)".into());
    }
    let mut sorted = BTreeMap::new();
    for &(en, tr) in &s.texts {
        if en.matches("{}").count() != tr.matches("{}").count() {
            return Err(format!("`{en}`: the translation needs the same number of {{}}"));
        }
        if let Some((other, _)) = sorted.insert(lang_hash(en), (en, tr)) {
            return Err(if other == en { format!("`{en}` is there twice") } else { format!("`{en}` and `{other}` have the same hash; reword one") });
        }
    }
    if let Some(c) = s.texts.iter().flat_map(|t| t.1.chars()).chain(s.name.chars()).find(|&c| !sc_nui::font_has(c)) {
        return Err(format!("the font has no `{c}` (U+{:04X})", c as u32));
    }
    let mut out = LANG_MAGIC.to_vec();
    out.extend(LANG_VERSION.to_le_bytes());
    out.extend((sorted.len() as u16).to_le_bytes());
    out.extend(s.code.as_bytes());
    out.resize(12, 0);
    out.extend(s.name.as_bytes());
    out.resize(LANG_HEADER, 0);
    let total = LANG_HEADER + sorted.len() * LANG_ENTRY + sorted.values().map(|t| t.1.len()).sum::<usize>();
    if total > LANG_MAX {
        return Err(format!("{total} bytes, the OS loads at most {LANG_MAX}"));
    }
    let mut offset = 0u16;
    for (hash, (_, tr)) in &sorted {
        out.extend(hash.to_le_bytes());
        out.extend(offset.to_le_bytes());
        out.extend((tr.len() as u16).to_le_bytes());
        offset += tr.len() as u16;
    }
    for (_, tr) in sorted.values() {
        out.extend(tr.as_bytes());
    }
    LangPack::parse(&out).ok_or("the pack does not read back")?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_translates() {
        let b = build("@code uk\n@name Українська\n# note\nMenu = Меню\n  charging =   заряджається\n{} of {} = {} з {}\n").unwrap();
        assert_eq!(sc_abi::lang_header(&b), Some((*b"uk\0\0", "Українська")));
        let p = LangPack::parse(&b).unwrap();
        assert_eq!((p.len(), p.get("Menu"), p.get("Back")), (3, Some("Меню"), None));
        assert_eq!(p.get("  charging"), Some("  заряджається"));
        for cut in [10, LANG_HEADER + 5, b.len() - 1] {
            assert!(LangPack::parse(&b[..cut]).is_none());
        }
    }

    #[test]
    fn mistakes_are_refused() {
        let head = "@code xx\n@name X\n";
        for bad in ["Menu", "Menu = A\nMenu = B", "{} s = s", "Menu = मेनू"] {
            assert!(build(&format!("{head}{bad}\n")).is_err(), "{bad}");
        }
        assert!(build("Menu = A\n").is_err());
    }
}
