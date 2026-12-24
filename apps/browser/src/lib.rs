#![cfg_attr(not(test), no_std)]

mod html;

use core::{ops::Range, str};
use sc_sdk::ui::{align, font, Ui};
use sc_sdk::{key, Sys, SysApi, EV_KEY_DOWN, EV_QUIT};

const ROOT: &str = "/www/";
const SOURCE: usize = 8192;
const MAX_ROWS: usize = 128;
const VISIBLE: usize = 14;
const COLUMNS: usize = 20;
const PATH: usize = 256;
const HISTORY: usize = 8;

#[derive(Clone, Copy)]
struct Location {
    bytes: [u8; PATH],
    len: usize,
    row: usize,
}

impl Location {
    const HOME: Self = {
        let mut bytes = [0; PATH];
        bytes[0] = b'/';
        bytes[1] = b'w';
        bytes[2] = b'w';
        bytes[3] = b'w';
        bytes[4] = b'/';
        Self {
            bytes,
            len: ROOT.len(),
            row: 0,
        }
    };

    fn path(&self) -> &str {
        str::from_utf8(&self.bytes[..self.len]).unwrap()
    }

    fn append(&mut self, suffix: &str) -> Option<()> {
        let end = self.len + suffix.len();
        self.bytes
            .get_mut(self.len..end)?
            .copy_from_slice(suffix.as_bytes());
        self.len = end;
        Some(())
    }

    fn directory(&self) -> bool {
        self.path().ends_with('/')
    }
}

fn is_html(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).map(|digit| digit as u8)
}

fn resolve(base: &Location, href: &str) -> Option<Location> {
    let mut entities = [0; PATH];
    let href = html::decode_href(href, &mut entities)?.trim();
    let href = href.split(['#', '?']).next()?;
    if href.is_empty() || href.starts_with("//") {
        return None;
    }
    let mut decoded = [0; PATH];
    let mut len = 0;
    let mut bytes = href.bytes();
    while let Some(byte) = bytes.next() {
        let byte = match byte {
            b'%' => hex(bytes.next()?)? * 16 + hex(bytes.next()?)?,
            _ => byte,
        };
        if byte.is_ascii_control() || matches!(byte, b':' | b'\\' | b'?' | b'#') {
            return None;
        }
        decoded[len] = byte;
        len += 1;
    }
    let path = str::from_utf8(&decoded[..len]).ok()?;
    if path.starts_with("//") {
        return None;
    }

    let mut target = if path.starts_with('/') {
        Location::HOME
    } else {
        let mut location = *base;
        location.len = base.path().rfind('/')? + 1;
        location.row = 0;
        location
    };
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if target.len == ROOT.len() {
                    return None;
                }
                target.len = target.path().trim_end_matches('/').rfind('/')? + 1;
            }
            part => {
                target.append(part)?;
                target.append("/")?;
            }
        }
    }
    if !path.ends_with('/') && !matches!(path.rsplit('/').next()?, "." | "..") {
        target.len -= 1;
        if !is_html(target.path()) {
            return None;
        }
    }
    Some(target)
}

#[derive(Clone, Copy)]
struct Row {
    text: [u8; COLUMNS * 3],
    len: usize,
    target: (u16, u16),
}

impl Row {
    const EMPTY: Self = Self {
        text: [0; COLUMNS * 3],
        len: 0,
        target: (0, 0),
    };

    fn link(&mut self, range: Range<usize>) {
        self.target = (range.start as u16, range.end as u16);
    }

    fn text(&self) -> &str {
        str::from_utf8(&self.text[..self.len]).unwrap()
    }

    fn target(&self) -> Option<Range<usize>> {
        (self.target.0 < self.target.1).then_some(self.target.0 as usize..self.target.1 as usize)
    }

    fn push(&mut self, ch: char) {
        ch.encode_utf8(&mut self.text[self.len..]);
        self.len += ch.len_utf8();
    }
}

struct Page {
    rows: [Row; MAX_ROWS],
    count: usize,
    status: &'static str,
}

impl Page {
    fn parse(&mut self, source: &str) {
        let mut row = Row::EMPTY;
        let mut link = (0, 0);
        let mut space = false;
        let mut columns = 0;
        html::read(source, |item| {
            let wrap = matches!(item, html::Item::Text(ch) if !ch.is_whitespace() && !ch.is_control())
                && (columns + usize::from(space) >= COLUMNS || row.len + 5 > row.text.len());
            if wrap
                || matches!(
                    item,
                    html::Item::Break | html::Item::Link(_) | html::Item::EndLink
                )
            {
                if row.len > 0 {
                    self.push(row);
                }
                row.len = 0;
                space = false;
                columns = 0;
            }
            match item {
                html::Item::Link(range) => {
                    row.link(range);
                    link = row.target;
                }
                html::Item::EndLink => link = (0, 0),
                html::Item::Text(ch) if ch.is_whitespace() => space = row.len > 0,
                html::Item::Text(ch) if !ch.is_control() => {
                    row.target = link;
                    if space {
                        row.push(' ');
                        columns += 1;
                        space = false;
                    }
                    row.push(ch);
                    columns += 1;
                }
                _ => {}
            }
        });
        if row.len > 0 {
            self.push(row);
        }
    }

    fn push(&mut self, row: Row) {
        if let Some(slot) = self.rows.get_mut(self.count) {
            *slot = row;
            self.count += 1;
        } else {
            self.status = "Page limit reached";
        }
    }

    fn load(&mut self, sys: &Sys, location: &Location, source: &mut [u8; SOURCE + 1]) {
        self.count = 0;
        self.status = "";
        if location.directory() {
            let mut used = 0;
            let dir = location.path().trim_end_matches('/');
            sys.dir_each(dir, |name, _, directory| {
                let Ok(name) = str::from_utf8(name) else {
                    return;
                };
                if (!directory && !is_html(name))
                    || name.is_empty()
                    || matches!(name, "." | "..")
                    || name.contains(['/', '\\'])
                    || location.len + name.len() + usize::from(directory) > PATH
                {
                    return;
                }
                let end = used + name.len() + usize::from(directory);
                if end > SOURCE || self.count == MAX_ROWS {
                    self.status = "Folder limit reached";
                    return;
                }
                source[used..used + name.len()].copy_from_slice(name.as_bytes());
                if directory {
                    source[end - 1] = b'/';
                }
                let mut row = Row::EMPTY;
                for ch in str::from_utf8(&source[used..end]).unwrap().chars().take(20) {
                    row.push(ch);
                }
                row.link(used..end);
                self.push(row);
                used = end;
            });
            if self.count == 0 {
                self.status = "Put HTML files in /www";
            }
        } else {
            let Some(len) = sys.read_file(location.path(), 0, source) else {
                self.status = "Cannot open page";
                return;
            };
            let data = &source[..len.min(SOURCE)];
            let text = match str::from_utf8(data) {
                Ok(text) => text,
                Err(error) if len > SOURCE && error.error_len().is_none() => {
                    str::from_utf8(&data[..error.valid_up_to()]).unwrap()
                }
                Err(_) => {
                    self.status = "Page must use UTF-8";
                    return;
                }
            };
            self.parse(text);
            if len > SOURCE {
                self.status = "Showing the first 8 KiB";
            } else if self.count == 0 {
                self.status = "No readable text";
            }
        }
    }

    fn draw(&self, ui: Ui, location: &Location, home: bool) {
        let page = ui.page(
            "Browser",
            if !home {
                "Home"
            } else if self.count > 0 {
                "Open"
            } else {
                ""
            },
            if home { "Exit" } else { "Back" },
        );
        let path = location.path();
        let title = if path == ROOT {
            ROOT
        } else {
            path.trim_end_matches('/').rsplit('/').next().unwrap()
        };
        page.label(10, 50, 220, font::S12, 0x93a4b5, align::LEFT, title)
            .ellipsis(26);

        let start = location.row / VISIBLE * VISIBLE;
        for (i, row) in self.rows[start..self.count.min(start + VISIBLE)]
            .iter()
            .enumerate()
        {
            let selected = start + i == location.row;
            let y = 70 + i as i32 * 14;
            if selected {
                page.rect(5, y, 230, 14).fill(0x214652, 3);
            }
            let color = if row.target().is_some() {
                0x62e0cf
            } else {
                0xf1f5f9
            };
            page.label(10, y, 220, font::S12, color, align::LEFT, row.text());
        }
        page.label(8, 271, 224, font::S12, 0x93a4b5, align::LEFT, self.status);
    }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else {
        return -1;
    };
    let Some(ui) = sys.ui() else { return -1 };
    let mut page = Page {
        rows: [Row::EMPTY; MAX_ROWS],
        count: 0,
        status: "",
    };
    let mut source = [0; SOURCE + 1];
    let mut location = Location::HOME;
    let mut history = [Location::HOME; HISTORY];
    let mut depth = 0;
    page.load(&sys, &location, &mut source);
    loop {
        location.row = location.row.min(page.count.saturating_sub(1));
        let home = depth == 0 && location.path() == ROOT;
        page.draw(ui, &location, home);
        let Some(event) = sys.poll_event(u32::MAX) else {
            break;
        };
        if event.kind == EV_QUIT {
            break;
        }
        if event.kind != EV_KEY_DOWN {
            continue;
        }
        let next = match event.key {
            key::UP => {
                location.row = location.row.saturating_sub(1);
                None
            }
            key::DOWN => {
                location.row += 1;
                None
            }
            key::LEFT => {
                location.row = location.row.saturating_sub(VISIBLE);
                None
            }
            key::RIGHT => {
                location.row += VISIBLE;
                None
            }
            key::SOFT_R if depth > 0 => {
                depth -= 1;
                Some(history[depth])
            }
            key::SOFT_R => break,
            key::SOFT_L if !home => {
                depth = 0;
                Some(Location::HOME)
            }
            key::OK | key::SOFT_L if page.count > 0 => {
                let Some(range) = page.rows[location.row].target() else {
                    continue;
                };
                let link = str::from_utf8(&source[range]).unwrap();
                let target = if location.directory() {
                    let mut target = location;
                    target.row = 0;
                    target.append(link).map(|_| target)
                } else {
                    resolve(&location, link)
                };
                let Some(target) = target else {
                    page.status = "Local HTML links only";
                    continue;
                };
                if depth == HISTORY {
                    history.copy_within(1.., 0);
                    depth -= 1;
                }
                history[depth] = location;
                depth += 1;
                Some(target)
            }
            _ => None,
        };
        if let Some(next) = next {
            location = next;
            page.load(&sys, &location, &mut source);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_links_stay_in_site_root() {
        let base = resolve(&Location::HOME, "help/start.html").unwrap();
        assert_eq!(
            resolve(&base, "../Tom%20%26%20Jerry.htm").unwrap().path(),
            "/www/Tom & Jerry.htm"
        );
        assert_eq!(
            resolve(&base, "/a&amp;b.html#top").unwrap().path(),
            "/www/a&b.html"
        );
        for remote in [
            "https://example.org",
            "//host/page.htm",
            "../../top.htm",
            "/%2e%2e/top.htm",
            "x%5c..%5ctop.htm",
            "image.png",
        ] {
            assert!(resolve(&base, remote).is_none(), "{remote}");
        }
    }

    #[test]
    fn renders_visible_html_and_preserves_link_targets() {
        let source = "<!-- omit --><title>Hidden</title><p>Чай &amp; кава</p><script>if (a < b) x = '</scripture>';</SCRIPT><a title='a > b' HREF='next.html'>Next</a><style>hide</style><p>Done";
        let mut page = Page {
            rows: [Row::EMPTY; MAX_ROWS],
            count: 0,
            status: "",
        };
        page.parse(source);
        assert_eq!(
            page.rows[..page.count]
                .iter()
                .map(Row::text)
                .collect::<Vec<_>>(),
            ["Чай & кава", "Next", "Done"]
        );
        assert_eq!(&source[page.rows[1].target().unwrap()], "next.html");
        assert!(page.rows[0].target().is_none());
        assert!(page.rows[2].target().is_none());
    }
}
