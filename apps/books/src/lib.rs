//! Books: a plain-text reader. Lists the `.txt` files in `/books` (or the card's root if there is no such folder) and
//! shows one page at a time. Text is ASCII: other characters are shown as `?` because the OS font has nothing for them.
#![cfg_attr(not(test), no_std)]

use sc_sdk::ui::{align, font, Ui};
use sc_sdk::*;

const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const SEL: u32 = 0x109590;
const SEL_BOTTOM: u32 = 0x0b6e70;

const LINE_CHARS: usize = 32;
const LINES: usize = 15;
const LINE_H: i32 = 15;
const TEXT_Y: i32 = 56;
/// Bytes read for one page: enough for a full page of the longest lines, plus slack for skipped characters.
const CHUNK: usize = 1024;
const MAX_PAGES: usize = 1024;

struct Page {
    lines: [[u8; LINE_CHARS]; LINES],
    lens: [u8; LINES],
    count: usize,
    /// bytes of the input this page used
    used: usize,
}

/// Break `text` into the lines of one page: at newlines, else at the last space that fits, else in the middle of a
/// word. Reading stops when the page is full or the text ends.
fn layout(text: &[u8]) -> Page {
    let mut p = Page { lines: [[0; LINE_CHARS]; LINES], lens: [0; LINES], count: 0, used: 0 };
    let mut i = 0;
    while p.count < LINES && i < text.len() {
        let mut line = [0u8; LINE_CHARS];
        let mut n = 0;
        // (position in `text`, length in `line`) after the last space on this line
        let mut space: Option<(usize, usize)> = None;
        let mut j = i;
        let mut ended = false;
        while j < text.len() {
            let c = text[j];
            if c == b'\n' {
                j += 1;
                ended = true;
                break;
            }
            let shown = match c {
                b'\r' => {
                    j += 1;
                    continue;
                }
                b'\t' => b' ',
                0x20..=0x7e => c,
                0x80..=0xbf => {
                    // continuation byte of a multi-byte character: already shown as one '?'
                    j += 1;
                    continue;
                }
                _ => b'?',
            };
            if n == LINE_CHARS {
                break;
            }
            if shown == b' ' {
                space = Some((j + 1, n));
            }
            line[n] = shown;
            n += 1;
            j += 1;
        }
        if !ended && j < text.len() && n == LINE_CHARS {
            // the line is full: wrap at the last space unless there was none
            if let Some((at, len)) = space {
                if len > 0 {
                    j = at;
                    n = len;
                }
            }
        }
        // a wrapped line does not end in blanks
        while n > 0 && line[n - 1] == b' ' {
            n -= 1;
        }
        p.lines[p.count] = line;
        p.lens[p.count] = n as u8;
        p.count += 1;
        i = j;
        // a soft wrap swallows the blanks that follow it
        if !ended {
            while i < text.len() && text[i] == b' ' {
                i += 1;
            }
        }
    }
    p.used = i;
    p
}

/// HTML to plain text: tags are dropped (block tags become line breaks, `script` and `style` vanish), blanks collapse and
/// the few common entities are decoded. `map[k]` is the input offset that produced `out[k]`. A tag cut off by the end of
/// the chunk is left for the next page: the returned `stop` is where the unfinished tag starts.
fn strip_html(inp: &[u8], out: &mut [u8; CHUNK], map: &mut [u16; CHUNK], more_follows: bool) -> (usize, usize) {
    let mut n = 0;
    let mut i = 0;
    fn put(out: &mut [u8; CHUNK], map: &mut [u16; CHUNK], n: &mut usize, c: u8, at: usize) {
        if *n < CHUNK {
            out[*n] = c;
            map[*n] = at as u16;
            *n += 1;
        }
    }
    let lower_starts = |t: &[u8], name: &[u8]| t.len() >= name.len() && t[..name.len()].eq_ignore_ascii_case(name);
    while i < inp.len() {
        let c = inp[i];
        match c {
            b'<' => {
                let Some(e) = inp[i..].iter().position(|&b| b == b'>') else {
                    if more_follows {
                        return (n, i);
                    }
                    break;
                };
                let tag = &inp[i + 1..i + e];
                let name = if tag.first() == Some(&b'/') { &tag[1..] } else { tag };
                let end = i + e + 1;
                if tag.first() != Some(&b'/') && (lower_starts(name, b"script") || lower_starts(name, b"style")) {
                    // skip to the closing tag
                    let close: &[u8] = if lower_starts(name, b"script") { b"</script" } else { b"</style" };
                    match (end..inp.len()).find(|&k| lower_starts(&inp[k..], close)) {
                        Some(k) => i = inp[k..].iter().position(|&b| b == b'>').map_or(inp.len(), |g| k + g + 1),
                        None => i = inp.len(),
                    }
                    continue;
                }
                let block = [&b"p"[..], b"br", b"div", b"h1", b"h2", b"h3", b"h4", b"li", b"tr", b"title", b"hr"]
                    .iter()
                    .any(|t| lower_starts(name, t) && !name.get(t.len()).is_some_and(|c| c.is_ascii_alphabetic()));
                if block && n > 0 && out[n - 1] != b'\n' {
                    put(out, map, &mut n, b'\n', i);
                }
                i = end;
            }
            b'&' => {
                let semi = inp[i..].iter().take(8).position(|&b| b == b';');
                let (ch, len) = match semi.map(|s| &inp[i + 1..i + s]) {
                    Some(b"amp") => (b'&', semi.unwrap() + 1),
                    Some(b"lt") => (b'<', semi.unwrap() + 1),
                    Some(b"gt") => (b'>', semi.unwrap() + 1),
                    Some(b"quot") => (b'"', semi.unwrap() + 1),
                    Some(b"apos") => (b'\'', semi.unwrap() + 1),
                    Some(b"nbsp") => (b' ', semi.unwrap() + 1),
                    Some(_) => (b'?', semi.unwrap() + 1),
                    None => (b'&', 1),
                };
                put(out, map, &mut n, ch, i);
                i += len;
            }
            b' ' | b'\t' | b'\r' | b'\n' => {
                if n > 0 && out[n - 1] != b' ' && out[n - 1] != b'\n' {
                    put(out, map, &mut n, b' ', i);
                }
                i += 1;
            }
            _ => {
                put(out, map, &mut n, c, i);
                i += 1;
            }
        }
    }
    (n, inp.len())
}

const MAX_BOOKS: usize = 32;
const NAME: usize = 48;

struct Books {
    dir: &'static str,
    names: [[u8; NAME]; MAX_BOOKS],
    lens: [u8; MAX_BOOKS],
    sizes: [u32; MAX_BOOKS],
    count: usize,
}

impl Books {
    fn name(&self, i: usize) -> &str {
        core::str::from_utf8(&self.names[i][..self.lens[i] as usize]).unwrap_or("?")
    }

    fn scan(sys: &Sys, dir: &'static str) -> Books {
        let mut b = Books { dir, names: [[0; NAME]; MAX_BOOKS], lens: [0; MAX_BOOKS], sizes: [0; MAX_BOOKS], count: 0 };
        sys.dir_each(dir, |name, size, is_dir| {
            let n = name.len();
            let txt = (n > 4 && name[n - 4..].eq_ignore_ascii_case(b".txt")) || is_html(&name[..n]);
            if is_dir || !txt || name[0] == b'.' || n > NAME || b.count == MAX_BOOKS {
                return;
            }
            b.names[b.count][..n].copy_from_slice(name);
            b.lens[b.count] = n as u8;
            b.sizes[b.count] = size;
            b.count += 1;
        });
        b
    }

    fn path<'a>(&self, i: usize, buf: &'a mut [u8; 80]) -> &'a str {
        let mut n = 0;
        for part in [self.dir.as_bytes(), if self.dir.len() > 1 { b"/" } else { b"" }, self.name(i).as_bytes()] {
            let m = part.len().min(buf.len() - n);
            buf[n..n + m].copy_from_slice(&part[..m]);
            n += m;
        }
        core::str::from_utf8(&buf[..n]).unwrap_or("")
    }
}

fn is_html(name: &[u8]) -> bool {
    let n = name.len();
    (n > 4 && name[n - 4..].eq_ignore_ascii_case(b".htm")) || (n > 5 && name[n - 5..].eq_ignore_ascii_case(b".html"))
}

fn list(ui: Ui, books: &Books, sel: usize) {
    let page = ui.page("Books", "Open", "Back");
    if books.count == 0 {
        page.label(0, 120, 240, font::S14, SUB, align::CENTER, "No .txt or .html files found");
        page.label(20, 146, 200, font::S12, SUB, align::CENTER, "Put books in /books on the SD card");
        return;
    }
    let rows = 6;
    let first = sel.saturating_sub(rows - 1).min(books.count.saturating_sub(rows));
    for (k, i) in (first..books.count.min(first + rows)).enumerate() {
        let y = 56 + k as i32 * 38;
        let r = page.rect(6, y, 228, 36);
        if i == sel {
            r.fill(SEL, 8).gradient(SEL_BOTTOM).border(ACCENT, 1);
        }
        r.label(12, 10, 204, font::S14, TEXT, align::LEFT, books.name(i)).ellipsis(18);
    }
}

fn show(ui: Ui, page: &Page, title: &str, number: usize) {
    let root = ui.page(title, "List", "Back");
    for i in 0..page.count {
        let l = &page.lines[i][..page.lens[i] as usize];
        root.label(12, TEXT_Y + i as i32 * LINE_H, 216, font::S12, TEXT, align::LEFT, core::str::from_utf8(l).unwrap_or(""));
    }
    let mut b = [0u8; 10];
    root.label(0, 278, 240, font::S12, SUB, align::CENTER, fmt_u32(number as u32 + 1, &mut b));
}

/// Read a book page by page. Returns false to leave the app.
fn read(sys: &Sys, ui: Ui, path: &str, title: &str, size: u32) -> bool {
    let mut starts = [0u32; MAX_PAGES];
    let mut at = 0usize; // page number
    let mut buf = [0u8; CHUNK];
    let html = is_html(path.as_bytes());
    let mut text = [0u8; CHUNK];
    let mut map = [0u16; CHUNK];
    loop {
        let n = sys.read_file(path, starts[at], &mut buf).unwrap_or(0);
        let (page, used) = if html {
            let (m, stop) = strip_html(&buf[..n], &mut text, &mut map, n == CHUNK);
            let page = layout(&text[..m]);
            let used = if page.used >= m { stop } else { map[page.used] as usize };
            (page, used)
        } else {
            let page = layout(&buf[..n]);
            let used = page.used;
            (page, used)
        };
        show(ui, &page, title, at);
        let next = starts[at] + used as u32;
        loop {
            let Some(ev) = sys.poll_event(u32::MAX) else { return false };
            if ev.kind == EV_QUIT {
                return false;
            }
            if ev.kind != EV_KEY_DOWN {
                continue;
            }
            match ev.key {
                key::DOWN | key::RIGHT | key::OK if next < size && at + 1 < MAX_PAGES => {
                    at += 1;
                    starts[at] = next;
                }
                key::UP | key::LEFT if at > 0 => at -= 1,
                key::SOFT_R | key::SOFT_L => return true,
                _ => continue,
            }
            break;
        }
    }
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let Some(ui) = sys.ui() else { return -1 };
    let mut books = Books::scan(&sys, "/books");
    if books.count == 0 {
        books = Books::scan(&sys, "/");
    }
    let mut sel = 0;
    list(ui, &books, sel);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_QUIT {
            break;
        }
        if ev.kind != EV_KEY_DOWN {
            continue;
        }
        match ev.key {
            key::UP if books.count > 0 => sel = (sel + books.count - 1) % books.count,
            key::DOWN if books.count > 0 => sel = (sel + 1) % books.count,
            key::SOFT_R => break,
            key::OK | key::SOFT_L | key::RIGHT if books.count > 0 => {
                let mut pb = [0u8; 80];
                let path = books.path(sel, &mut pb);
                if !read(&sys, ui, path, books.name(sel), books.sizes[sel]) {
                    break;
                }
            }
            _ => continue,
        }
        list(ui, &books, sel);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(p: &Page) -> Vec<String> {
        (0..p.count).map(|i| String::from_utf8_lossy(&p.lines[i][..p.lens[i] as usize]).into_owned()).collect()
    }

    #[test]
    fn wraps_at_spaces_and_newlines() {
        let t = b"The quick brown fox jumps over the lazy dog again and again\nNext paragraph";
        let p = layout(t);
        assert_eq!(lines(&p), ["The quick brown fox jumps over", "the lazy dog again and again", "Next paragraph"]);
        assert_eq!(p.used, t.len());
    }

    #[test]
    fn long_words_are_broken() {
        let p = layout(&[b'x'; 70]);
        assert_eq!(lines(&p).iter().map(|l| l.len()).collect::<Vec<_>>(), [32, 32, 6]);
    }

    #[test]
    fn page_stops_when_full_and_resumes_exactly() {
        let text: Vec<u8> = (0..60).flat_map(|i| format!("line {i}\n").into_bytes()).collect();
        let p = layout(&text);
        assert_eq!(p.count, LINES);
        assert_eq!(&text[p.used..p.used + 7], b"line 15");
    }

    #[test]
    fn html_becomes_text() {
        let src = b"<html><head><style>p{x:y}</style></head><body><h1>Title</h1>\n<p>Fish &amp; chips,\n   <b>fresh</b> today</p><script>var a=1<2;</script><p>End</p>";
        let (mut out, mut map) = ([0u8; CHUNK], [0u16; CHUNK]);
        let (n, stop) = strip_html(src, &mut out, &mut map, false);
        assert_eq!(&out[..n], b"Title\nFish & chips, fresh today\nEnd\n");
        assert_eq!(stop, src.len());
        // a tag cut off by the chunk end waits for the next page
        let (n, stop) = strip_html(b"abc <a hre", &mut out, &mut map, true);
        assert_eq!((&out[..n], stop), (&b"abc "[..], 4));
        assert_eq!(map[0], 0);
    }

    #[test]
    fn crlf_tabs_and_utf8() {
        let p = layout("a\tb\r\ncaf\u{e9}\r\n".as_bytes());
        assert_eq!(lines(&p), ["a b", "caf?"]);
    }
}
