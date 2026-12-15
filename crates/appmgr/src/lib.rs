#![no_std]

use sc_abi::{AppHeader, HEADER_SIZE, ICON_BYTES, NAME_LEN};
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::{LoadError, System};

pub const APPS_DIR: &str = "/apps";
pub const MAX_APPS: usize = 32;
const MAX_FILE: usize = 32;
const PATH_CAP: usize = APPS_DIR.len() + 1 + MAX_FILE;

/// File name (without directory), fixed capacity, no allocation.
#[derive(Clone, Copy)]
struct FileName {
    buf: [u8; MAX_FILE],
    len: u8,
}

impl FileName {
    const EMPTY: Self = Self { buf: [0; MAX_FILE], len: 0 };

    fn new(s: &str) -> Option<Self> {
        if s.len() > MAX_FILE {
            return None;
        }
        let mut f = Self::EMPTY;
        f.buf[..s.len()].copy_from_slice(s.as_bytes());
        f.len = s.len() as u8;
        Some(f)
    }

    fn bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }

    /// Writes "/apps/<file>" into `out`, returns it as &str.
    fn path<'a>(&self, out: &'a mut [u8; PATH_CAP]) -> &'a str {
        let d = APPS_DIR.as_bytes();
        out[..d.len()].copy_from_slice(d);
        out[d.len()] = b'/';
        let n = d.len() + 1 + self.len as usize;
        out[d.len() + 1..n].copy_from_slice(self.bytes());
        // Names come from `&str` so they are valid UTF-8.
        core::str::from_utf8(&out[..n]).unwrap_or(APPS_DIR)
    }
}

#[derive(Clone, Copy)]
pub struct AppInfo {
    pub name: [u8; NAME_LEN],
    pub icon: [u8; ICON_BYTES],
    file: FileName,
}

impl AppInfo {
    const EMPTY: Self = Self { name: [0; NAME_LEN], icon: [0; ICON_BYTES], file: FileName::EMPTY };

    pub fn name(&self) -> &str {
        let end = self.name.iter().position(|&c| c == 0).unwrap_or(NAME_LEN);
        core::str::from_utf8(&self.name[..end]).unwrap_or("?")
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanReport {
    pub registered: usize,
    /// `.app` files with unreadable/incompatible headers.
    pub rejected: usize,
    /// Files beyond `MAX_APPS`, or with names too long.
    pub dropped: usize,
}

pub struct AppManager {
    apps: [AppInfo; MAX_APPS],
    len: usize,
}

impl AppManager {
    pub const fn new() -> Self {
        Self { apps: [AppInfo::EMPTY; MAX_APPS], len: 0 }
    }

    pub fn apps(&self) -> &[AppInfo] {
        &self.apps[..self.len]
    }

    /// (Re)scan `/apps`; the registry is replaced. Menu order is alphabetical by app name.
    pub fn scan<S: Storage>(&mut self, st: &mut S) -> ScanReport {
        let mut rep = ScanReport::default();
        self.len = 0;

        // Pass 1: collect candidate names (the listing callback can't re-enter storage).
        let mut files = [FileName::EMPTY; MAX_APPS];
        let mut n = 0;
        let _ = st.list(APPS_DIR, &mut |name, _size| {
            if !ends_with_ci(name, ".app") {
                return;
            }
            match FileName::new(name) {
                Some(f) if n < MAX_APPS => {
                    files[n] = f;
                    n += 1;
                }
                _ => rep.dropped += 1,
            }
        });

        // Pass 2: read and validate each header.
        for f in &files[..n] {
            let mut hb = [0u8; HEADER_SIZE];
            let mut pb = [0u8; PATH_CAP];
            let hdr = match st.read(f.path(&mut pb), 0, &mut hb) {
                Ok(k) if k == HEADER_SIZE => AppHeader::parse(&hb).ok(),
                _ => None,
            };
            match hdr {
                Some(h) => {
                    self.apps[self.len] = AppInfo { name: h.name, icon: h.icon, file: *f };
                    self.len += 1;
                    rep.registered += 1;
                }
                None => rep.rejected += 1,
            }
        }
        self.apps[..self.len].sort_unstable_by(|a, b| a.name().cmp(b.name()));
        rep
    }

    pub fn launch<D: Display, K: Keypad, S: Storage, P: Platform>(
        &self,
        sys: &mut System<D, K, S, P>,
        index: usize,
    ) -> Result<i32, LoadError> {
        let app = self.apps().get(index).ok_or(LoadError::Io)?;
        let mut pb = [0u8; PATH_CAP];
        sys.run_app(app.file.path(&mut pb))
    }
}

fn ends_with_ci(s: &str, suffix: &str) -> bool {
    let (s, x) = (s.as_bytes(), suffix.as_bytes());
    s.len() >= x.len() && s[s.len() - x.len()..].eq_ignore_ascii_case(x)
}
