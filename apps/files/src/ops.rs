//! What is done to files and folders, with everything in them. Nothing here draws.
use sc_sdk::Sys;

pub const NAME: usize = 255;
pub const PATH_MAX: usize = 512;
/// Folders inside folders.
const DEEPEST: usize = 16;
const CHUNK: usize = 32 * 1024;

pub struct Path {
    pub buf: [u8; PATH_MAX],
    pub len: usize,
}

impl Path {
    pub const ROOT: Self = {
        let mut buf = [0; PATH_MAX];
        buf[0] = b'/';
        Path { buf, len: 1 }
    };

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("/")
    }
    pub fn copy(&self) -> Self {
        Path { buf: self.buf, len: self.len }
    }
    pub fn push(&mut self, name: &str) -> bool {
        let sep = (self.len > 1) as usize;
        let end = self.len + sep + name.len();
        if end > PATH_MAX {
            return false;
        }
        if sep == 1 {
            self.buf[self.len] = b'/';
        }
        self.buf[self.len + sep..end].copy_from_slice(name.as_bytes());
        self.len = end;
        true
    }
    /// Drop the last component and return where it was in `buf`.
    pub fn pop(&mut self) -> Option<(usize, usize)> {
        if self.len <= 1 {
            return None;
        }
        let end = self.len;
        let slash = self.buf[..end].iter().rposition(|&c| c == b'/').unwrap_or(0);
        self.len = slash.max(1);
        Some((slash + 1, end))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// Something there has that name.
    Taken,
    /// The card is full, gone or read-only.
    Card,
    /// A folder into itself, or too deep.
    Inside,
    Cancelled,
}

/// `inner` is `outer` or lies in it. The card does not tell large letters from small ones.
fn within(inner: &str, outer: &str) -> bool {
    let (i, o) = (inner.as_bytes(), outer.as_bytes());
    i.len() >= o.len() && i[..o.len()].eq_ignore_ascii_case(o) && (i.len() == o.len() || i[o.len()] == b'/')
}

pub fn exists(sys: &Sys, dir: &str, name: &str) -> bool {
    let mut found = false;
    sys.dir_each(dir, |n, _, _| found |= core::str::from_utf8(n).is_ok_and(|n| same(n, name)));
    found
}

fn same(a: &str, b: &str) -> bool {
    a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

/// "photo.jpg" is taken: "photo (2).jpg" and so on.
fn free_name<'a>(sys: &Sys, dir: &str, name: &str, is_dir: bool, buf: &'a mut [u8; NAME]) -> Option<&'a str> {
    let (stem, ext) = if is_dir { (name, "") } else { split(name) };
    for n in 1..100u8 {
        let digits = [b' ', b'(', b'0' + n / 10, b'0' + n % 10, b')'];
        let mut len = 0;
        let mut put = |b: &[u8]| {
            let fits = len + b.len() <= NAME;
            if fits {
                buf[len..len + b.len()].copy_from_slice(b);
                len += b.len();
            }
            fits
        };
        let ok = put(stem.as_bytes()) && (n == 1 || if n < 10 { put(b" (") && put(&digits[3..]) } else { put(&digits) }) && put(ext.as_bytes());
        if !ok {
            return None;
        }
        if !exists(sys, dir, core::str::from_utf8(&buf[..len]).ok()?) {
            return core::str::from_utf8(&buf[..len]).ok();
        }
    }
    None
}

/// The name and its extension, which has the dot. A name that begins with a dot has none.
pub fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

/// Move `name` from one folder to another.
pub fn move_to(sys: &Sys, from: &Path, name: &str, to: &Path) -> Result<(), Fault> {
    let (mut a, mut b) = (from.copy(), to.copy());
    if !a.push(name) || !b.push(name) || within(to.as_str(), a.as_str()) {
        return Err(Fault::Inside);
    }
    if exists(sys, to.as_str(), name) {
        return Err(Fault::Taken);
    }
    if sys.move_file(a.as_str(), b.as_str()) { Ok(()) } else { Err(Fault::Card) }
}

static mut BUF: [u8; CHUNK] = [0; CHUNK];

/// Copy `name` from one folder to another, or beside itself under another name. `go(bytes)` hears of every part and says whether
/// to go on. What was copied of a file when it ended early is deleted.
pub fn copy_to(sys: &Sys, from: &Path, name: &str, is_dir: bool, to: &Path, go: &mut dyn FnMut(u32) -> bool) -> Result<(), Fault> {
    let (mut a, mut b) = (from.copy(), to.copy());
    if !a.push(name) || (is_dir && within(to.as_str(), a.as_str())) {
        return Err(Fault::Inside);
    }
    let mut buf = [0; NAME];
    let new = free_name(sys, to.as_str(), name, is_dir, &mut buf).ok_or(Fault::Taken)?;
    if is_dir { copy_folder(sys, &mut a, &mut b, new, 0, go) } else { copy_file(sys, a.as_str(), &mut b, new, go) }
}

fn copy_file(sys: &Sys, from: &str, dir: &mut Path, name: &str, go: &mut dyn FnMut(u32) -> bool) -> Result<(), Fault> {
    // the card makes only short names; the file gets its own when it is whole
    const PART: &str = "COPYING.TMP";
    let parent = dir.len;
    if !dir.push(PART) {
        return Err(Fault::Inside);
    }
    // SAFETY: single-threaded, and no copy runs inside another.
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(BUF) };
    let mut at = 0u32;
    let done = loop {
        let Some(n) = sys.read_file(from, at, buf) else { break Err(Fault::Card) };
        let ok = if at == 0 { sys.write_file(dir.as_str(), &buf[..n]) } else { n == 0 || sys.append_file(dir.as_str(), &buf[..n]) };
        if !ok {
            break Err(Fault::Card);
        }
        if n == 0 {
            break Ok(());
        }
        at += n as u32;
        if !go(n as u32) {
            break Err(Fault::Cancelled);
        }
    };
    let done = done.and_then(|_| if sys.rename_file(dir.as_str(), name) { Ok(()) } else { Err(Fault::Card) });
    if done.is_err() {
        sys.remove_file(dir.as_str());
    }
    dir.len = parent;
    done
}

fn copy_folder(sys: &Sys, from: &mut Path, to: &mut Path, name: &str, depth: usize, go: &mut dyn FnMut(u32) -> bool) -> Result<(), Fault> {
    let (a, b) = (from.len, to.len);
    if depth == DEEPEST || !to.push(name) {
        return Err(Fault::Inside);
    }
    if !sys.make_dir(to.as_str()) {
        to.len = b;
        return Err(Fault::Card);
    }
    let mut done = Ok(());
    let mut i = 0;
    let mut buf = [0; NAME];
    while let Some((n, _, is_dir)) = sys.dir_list_long(from.as_str(), i, &mut buf) {
        i += 1;
        let Ok(name) = core::str::from_utf8(&buf[..n.min(NAME)]) else { continue };
        done = if !from.push(name) {
            Err(Fault::Inside)
        } else if is_dir {
            copy_folder(sys, from, to, name, depth + 1, go)
        } else {
            copy_file(sys, from.as_str(), to, name, go)
        };
        from.len = a;
        if done.is_err() {
            break;
        }
    }
    to.len = b;
    done
}

/// Delete the file or folder `path` with all that is in it. `go` is asked before each one.
pub fn delete(sys: &Sys, path: &mut Path, is_dir: bool, depth: usize, go: &mut dyn FnMut() -> bool) -> Result<(), Fault> {
    if !go() {
        return Err(Fault::Cancelled);
    }
    if is_dir {
        if depth == DEEPEST {
            return Err(Fault::Inside);
        }
        let len = path.len;
        let mut buf = [0; NAME];
        // always the first one: those before it are gone
        while let Some((n, _, sub)) = sys.dir_list_long(path.as_str(), 0, &mut buf) {
            let name = core::str::from_utf8(&buf[..n.min(NAME)]).map_err(|_| Fault::Card)?;
            if !path.push(name) {
                return Err(Fault::Inside);
            }
            let done = delete(sys, path, sub, depth + 1, go);
            path.len = len;
            done?;
        }
    }
    if sys.remove_file(path.as_str()) { Ok(()) } else { Err(Fault::Card) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_places() {
        assert_eq!(split("a.b.jpg"), ("a.b", ".jpg"));
        assert_eq!(split("Нотатки"), ("Нотатки", ""));
        assert_eq!(split(".hidden"), (".hidden", ""));
        assert!(within("/a/b", "/A") && within("/a", "/a"));
        assert!(!within("/ab", "/a") && !within("/", "/a"));
        assert!(same("Фото.JPG", "фото.jpg"));
        let mut p = Path::ROOT;
        assert!(p.push("Фото") && p.push("a"));
        assert_eq!(p.as_str(), "/Фото/a");
        assert!(p.pop().is_some() && p.pop().is_some() && p.pop().is_none());
        assert_eq!(p.as_str(), "/");
    }
}
