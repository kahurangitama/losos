//! M3U / M3U8 parsing: entries resolved to absolute paths on the card.

pub fn is_playlist(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8"))
}

/// Resolve one line of a playlist that lives in directory `dir` ("" = root) into `out`. None for comments and URLs.
pub fn resolve<'o>(dir: &str, line: &[u8], out: &'o mut [u8; 512]) -> Option<&'o str> {
    let line = core::str::from_utf8(line).ok()?.trim_start_matches('\u{feff}').trim();
    if line.is_empty() || line.starts_with('#') || line.contains("://") {
        return None;
    }
    // "C:\Music\a.mp3" from a Windows player: drop the drive letter
    let line = match line.as_bytes() {
        [d, b':', ..] if d.is_ascii_alphabetic() => &line[2..],
        _ => line,
    };
    let absolute = line.starts_with(['/', '\\']);
    let mut n = 0usize;
    let base = if absolute { "" } else { dir };
    for part in base.split('/').chain(line.split(['/', '\\'])) {
        match part {
            "" | "." => {}
            ".." => n = out[..n].iter().rposition(|&c| c == b'/').unwrap_or(0),
            p => {
                let end = n + 1 + p.len();
                if end > out.len() {
                    return None;
                }
                out[n] = b'/';
                out[n + 1..end].copy_from_slice(p.as_bytes());
                n = end;
            }
        }
    }
    (n > 0).then(|| core::str::from_utf8(&out[..n]).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::resolve;

    fn r(dir: &str, line: &str) -> Option<std::string::String> {
        resolve(dir, line.as_bytes(), &mut [0; 512]).map(Into::into)
    }

    #[test]
    fn resolves() {
        assert_eq!(r("/Music", "a b.mp3").as_deref(), Some("/Music/a b.mp3"));
        assert_eq!(r("/Music/lists", "../Rock/x.m4a\r").as_deref(), Some("/Music/Rock/x.m4a"));
        assert_eq!(r("/Music", "/Other/Пісня.mp3").as_deref(), Some("/Other/Пісня.mp3"));
        assert_eq!(r("", "Albums\\one\\01.wav").as_deref(), Some("/Albums/one/01.wav"));
        assert_eq!(r("/m", "D:\\Songs\\a.mp3").as_deref(), Some("/Songs/a.mp3"));
        assert_eq!(r("/m", "../../../a.mp3").as_deref(), Some("/a.mp3"));
        assert_eq!(r("/m", "#EXTINF:12,Song"), None);
        assert_eq!(r("/m", "http://radio/stream"), None);
    }
}
