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
            let txt = n > 4 && name[n - 4..].eq_ignore_ascii_case(b".txt");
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

fn list(ui: Ui, books: &Books, sel: usize) {
    let page = ui.page("Books", "Open", "Back");
    if books.count == 0 {
        page.label(0, 120, 240, font::S14, SUB, align::CENTER, "No .txt files found");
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
    loop {
        let n = sys.read_file(path, starts[at], &mut buf).unwrap_or(0);
        let page = layout(&buf[..n]);
        show(ui, &page, title, at);
        let next = starts[at] + page.used as u32;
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
    fn crlf_tabs_and_utf8() {
        let p = layout("a\tb\r\ncaf\u{e9}\r\n".as_bytes());
        assert_eq!(lines(&p), ["a b", "caf?"]);
    }
}
