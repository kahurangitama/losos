#![no_std]

use sc_abi::{find_resource, meta_size, Header, Meta, Version, HEADER_SIZE, ICON_RES_BASE, ICON_SIDES, icon_bytes, META_MAX, STR_MAX};
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::{LoadError, System};

pub const APPS_DIR: &str = "/apps";
pub const APP_EXT: &str = ".cvr";
const NAME_LEN: usize = STR_MAX;
pub const MAX_APPS: usize = 32;
const MAX_FILE: usize = 32;
pub const PATH_CAP: usize = APPS_DIR.len() + 1 + MAX_FILE;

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
    /// Absolute file offsets of the icons, in `ICON_SIDES` order; all 0 = the app ships no icons.
    icon_off: [u32; ICON_SIDES.len()],
    id: [u8; NAME_LEN],
    id_len: u8,
    file: FileName,
    permissions: u32,
    version: Version,
}

impl AppInfo {
    const EMPTY: Self = Self { name: [0; NAME_LEN], icon_off: [0; ICON_SIDES.len()], id: [0; NAME_LEN], id_len: 0, file: FileName::EMPTY, permissions: 0, version: Version(0) };

    pub fn name(&self) -> &str {
        let end = self.name.iter().position(|&c| c == 0).unwrap_or(NAME_LEN);
        core::str::from_utf8(&self.name[..end]).unwrap_or("?")
    }

    /// `perm::*` bits the app asks for.
    pub fn permissions(&self) -> u32 {
        self.permissions
    }

    /// 0 if the package does not say.
    pub fn version(&self) -> Version {
        self.version
    }

    /// Path of the package.
    pub fn path<'a>(&self, out: &'a mut [u8; PATH_CAP]) -> &'a str {
        self.file.path(out)
    }

    /// Unique application id (reverse-DNS style).
    pub fn id(&self) -> &str {
        core::str::from_utf8(&self.id[..self.id_len as usize]).unwrap_or("?")
    }
}

/// Read and fully validate the header, metadata and icon of one package.
fn read_info<S: Storage>(st: &mut S, f: &FileName, file_size: u32) -> Option<AppInfo> {
    let mut pb = [0u8; PATH_CAP];
    let path = f.path(&mut pb);
    let mut hb = [0u8; HEADER_SIZE];
    if st.read(path, 0, &mut hb) != Ok(HEADER_SIZE) {
        return None;
    }
    let hdr = Header::parse(&hb, file_size).ok()?;
    let mut mb = [0u8; 2];
    if st.read(path, HEADER_SIZE as u32, &mut mb) != Ok(2) {
        return None;
    }
    let msize = meta_size(mb).ok()?;
    let mut meta = [0u8; META_MAX];
    let meta = &mut meta[..msize as usize];
    if st.read(path, HEADER_SIZE as u32, meta) != Ok(meta.len()) {
        return None;
    }
    let m = Meta::parse(meta).ok()?;
    let lay = hdr.layout(msize, |o, b| st.read(path, o, b) == Ok(b.len())).ok()?;
    let mut info = AppInfo::EMPTY;
    info.file = *f;
    info.name[..m.name.len()].copy_from_slice(m.name.as_bytes());
    info.id[..m.id.len()].copy_from_slice(m.id.as_bytes());
    info.id_len = m.id.len() as u8;
    info.permissions = m.permissions;
    info.version = m.version;
    if hdr.has_resources() {
        let section = lay.res_off;
        for (i, side) in ICON_SIDES.into_iter().enumerate() {
            let found = find_resource(hdr.content_end() - section, ICON_RES_BASE + i as u16, |o, b| st.read(path, section + o, b) == Ok(b.len())).ok()?;
            if let Some((off, size)) = found {
                if size as usize != icon_bytes(side) {
                    return None;
                }
                info.icon_off[i] = section + off;
            }
        }
        // An app ships every size or none: a half set would make tiles look different from layout to layout.
        if info.icon_off.iter().any(|&o| o == 0) {
            info.icon_off = [0; ICON_SIDES.len()];
        }
    }
    Some(info)
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanReport {
    pub registered: usize,
    /// `.cvr` files with unreadable/incompatible headers.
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
        let mut files = [(FileName::EMPTY, 0u32); MAX_APPS];
        let mut n = 0;
        let _ = st.list(APPS_DIR, &mut |name, size| {
            if !ends_with_ci(name, APP_EXT) {
                return;
            }
            match FileName::new(name) {
                Some(f) if n < MAX_APPS => {
                    files[n] = (f, size);
                    n += 1;
                }
                _ => rep.dropped += 1,
            }
        });

        // Pass 2: read and validate each package. Of files with the same id the newest version wins, then the first file.
        for (f, size) in &files[..n] {
            match read_info(st, f, *size) {
                Some(info) => match self.apps[..self.len].iter_mut().find(|a| a.id() == info.id()) {
                    Some(twin) => {
                        if info.version > twin.version {
                            *twin = info;
                        }
                        rep.rejected += 1;
                    }
                    None => {
                        self.apps[self.len] = info;
                        self.len += 1;
                        rep.registered += 1;
                    }
                },
                None => rep.rejected += 1,
            }
        }
        self.apps[..self.len].sort_unstable_by(|a, b| a.name().cmp(b.name()));
        rep
    }

    /// Read the icon of app `index` whose side is `side` (one of `ICON_SIDES`) into `buf`, which must be exactly
    /// `icon_bytes(side)` long. Returns false (buffer untouched) if the app ships no icons or the read fails.
    pub fn read_icon<S: Storage>(&self, st: &mut S, index: usize, side: usize, buf: &mut [u8]) -> bool {
        let Some(app) = self.apps().get(index) else { return false };
        let Some(i) = ICON_SIDES.iter().position(|&s| s == side) else { return false };
        if app.icon_off[i] == 0 || buf.len() != icon_bytes(side) {
            return false;
        }
        let mut pb = [0u8; PATH_CAP];
        st.read(app.file.path(&mut pb), app.icon_off[i], buf) == Ok(buf.len())
    }

    pub fn launch<D: Display, K: Keypad, S: Storage, P: Platform>(
        &self,
        sys: &mut System<D, K, S, P>,
        index: usize,
    ) -> Result<i32, LoadError> {
        self.launch_with(sys, index, "")
    }

    /// Launch with an intent URI delivered to the app's entry point.
    pub fn launch_with<D: Display, K: Keypad, S: Storage, P: Platform>(
        &self,
        sys: &mut System<D, K, S, P>,
        index: usize,
        uri: &str,
    ) -> Result<i32, LoadError> {
        let app = self.apps().get(index).ok_or(LoadError::Io)?;
        let mut pb = [0u8; PATH_CAP];
        sys.run_app(app.file.path(&mut pb), uri)
    }
}

fn ends_with_ci(s: &str, suffix: &str) -> bool {
    let (s, x) = (s.as_bytes(), suffix.as_bytes());
    s.len() >= x.len() && s[s.len() - x.len()..].eq_ignore_ascii_case(x)
}
