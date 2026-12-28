//! Extensions: packages on the card, among the apps, that add to what the system can do (`sc_abi::Kind`). Languages and dictionaries are only read; the
//! wallpaper engine is code, loaded into its own small piece of memory, where it stays while apps run.
use crate::{LoadError, Package, System};
use core::ptr::addr_of_mut;
use sc_abi::{find_resource, meta_size, Header, HeaderError, InputHeader, Kind, Meta, Version, WallpaperCall, wallpaper, DATA_RES, HEADER_SIZE, INPUT_HEADER, LANG_HEADER, META_MAX, STR_MAX};
use sc_hal::{Display, Error, Keypad, Platform, Storage};

pub const DIR: &str = sc_hal::card::APPS;
const EXTENSION: &str = ".cvr";
pub const MAX: usize = 16;
/// Longest file name.
const FILE: usize = 32;
const PATH: usize = DIR.len() + 1 + FILE;
/// Memory for an engine: code, data and BSS.
pub const ENGINE: usize = 32 * 1024;
/// Wallpapers an engine can have.
pub const STYLES: usize = 8;

/// Bytes on the card: a file, or the part of a package that matters.
#[derive(Clone, Copy)]
pub struct Place {
    path: [u8; PATH],
    len: u8,
    pub at: u32,
    pub size: u32,
}

impl Place {
    pub const NONE: Self = Place { path: [0; PATH], len: 0, at: 0, size: 0 };

    /// `None` if the path is too long.
    pub fn new(dir: &str, name: &str, at: u32, size: u32) -> Option<Self> {
        let mut p = Place { path: [0; PATH], len: 0, at, size };
        for part in [dir.trim_end_matches('/'), "/", name] {
            let from = p.len as usize;
            p.path.get_mut(from..from + part.len())?.copy_from_slice(part.as_bytes());
            p.len += part.len() as u8;
        }
        Some(p)
    }

    pub fn path(&self) -> &str {
        core::str::from_utf8(&self.path[..self.len as usize]).unwrap_or("")
    }

    /// Like `Storage::read`, of the bytes this is about.
    pub fn read<S: Storage>(&self, st: &mut S, off: u32, buf: &mut [u8]) -> Result<usize, Error> {
        let n = buf.len().min(self.size.saturating_sub(off) as usize);
        if n == 0 { Ok(0) } else { st.read(self.path(), self.at + off, &mut buf[..n]) }
    }

    /// Fill all of `buf`.
    pub fn fill<S: Storage>(&self, st: &mut S, off: u32, buf: &mut [u8]) -> Result<(), Error> {
        let mut n = 0;
        while n < buf.len() {
            match self.read(st, off.wrapping_add(n as u32), &mut buf[n..])? {
                0 => return Err(Error::NotFound),
                k => n += k,
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Ext {
    id: [u8; STR_MAX],
    id_len: u8,
    pub version: Version,
    pub kind: Kind,
    /// Of a language or a dictionary: its code.
    pub code: [u8; 4],
    /// The data; the whole package of one with code.
    pub place: Place,
}

impl Ext {
    pub fn id(&self) -> &str {
        core::str::from_utf8(&self.id[..self.id_len as usize]).unwrap_or("")
    }
}

/// The installed extensions, one for each id.
pub struct Extensions {
    list: [Option<Ext>; MAX],
}

static mut INSTALLED: Extensions = Extensions { list: [None; MAX] };

/// Those found by the last [`Extensions::scan`].
pub fn installed() -> &'static mut Extensions {
    // SAFETY: single-threaded; every caller finishes with it before the next call.
    unsafe { &mut *addr_of_mut!(INSTALLED) }
}

/// Read what a package says of itself. `None` if it is not a whole extension.
fn look<S: Storage>(st: &mut S, file: Place) -> Option<Ext> {
    let mut hb = [0; HEADER_SIZE];
    file.fill(st, 0, &mut hb).ok()?;
    let hdr = Header::parse(&hb, file.size).ok()?;
    let mut mb = [0; META_MAX];
    file.fill(st, HEADER_SIZE as u32, &mut mb[..2]).ok()?;
    let n = meta_size([mb[0], mb[1]]).ok()? as usize;
    let mb = &mut mb[..n];
    file.fill(st, HEADER_SIZE as u32, mb).ok()?;
    let m = Meta::parse(mb).ok()?;
    if !m.kind.is_extension() || hdr.is_data() == m.kind.is_code() {
        return None;
    }
    let lay = hdr.layout(m.size as u32, |o, b| file.fill(st, o, b).is_ok()).ok()?;
    let mut e = Ext { id: [0; STR_MAX], id_len: m.id.len() as u8, version: m.version, kind: m.kind, code: [0; 4], place: file };
    e.id[..m.id.len()].copy_from_slice(m.id.as_bytes());
    if hdr.is_data() {
        let (at, size) = find_resource(hdr.content_end() - lay.res_off, DATA_RES, |o, b| file.fill(st, lay.res_off + o, b).is_ok()).ok()??;
        (e.place.at, e.place.size) = (lay.res_off + at, size);
        e.code = match m.kind {
            Kind::Language => {
                let mut h = [0; LANG_HEADER];
                e.place.fill(st, 0, &mut h).ok()?;
                sc_abi::lang_header(&h)?.0
            }
            _ => {
                let mut h = [0; INPUT_HEADER];
                e.place.fill(st, 0, &mut h).ok()?;
                InputHeader::parse(h)?.code()
            }
        };
    }
    Some(e)
}

impl Extensions {
    /// Look into every package on the card. Of two extensions with one id the newer one counts.
    pub fn scan<S: Storage>(&mut self, st: &mut S) {
        self.clear();
        let mut done = 0;
        loop {
            let mut files = [Place::NONE; MAX];
            let (mut n, mut seen) = (0, 0);
            let _ = st.list(DIR, &mut |name, size| {
                let b = name.as_bytes();
                let ours = b.len() > EXTENSION.len() && b[b.len() - EXTENSION.len()..].eq_ignore_ascii_case(EXTENSION.as_bytes()) && !name.starts_with('.');
                if let Some(p) = Place::new(DIR, name, 0, size).filter(|_| ours) {
                    if seen >= done && n < MAX {
                        files[n] = p;
                        n += 1;
                    }
                    seen += 1;
                }
            });
            files[..n].iter().for_each(|f| self.add(st, *f));
            done += n;
            if n < MAX {
                return;
            }
        }
    }

    pub fn clear(&mut self) {
        self.list = [None; MAX];
    }

    /// Take this package, if it is an extension and none newer is known.
    pub fn add<S: Storage>(&mut self, st: &mut S, file: Place) {
        let Some(e) = look(st, file) else { return };
        match self.list.iter_mut().flatten().find(|o| o.id() == e.id()) {
            Some(old) if old.version >= e.version => {}
            Some(old) => *old = e,
            None => {
                if let Some(free) = self.list.iter_mut().find(|o| o.is_none()) {
                    *free = Some(e);
                }
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Ext> {
        self.list.iter().flatten()
    }

    pub fn find(&self, id: &str) -> Option<&Ext> {
        self.iter().find(|e| e.id() == id)
    }

    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &Ext> {
        self.iter().filter(move |e| e.kind == kind)
    }
}

/// The code of the wallpaper engine in use.
#[repr(align(32))]
struct Memory([u8; ENGINE]);
static mut MEMORY: Memory = Memory([0; ENGINE]);

/// The wallpaper engine that is loaded.
pub struct Engine {
    header: Option<Header>,
    names: [[u8; 24]; STYLES],
    count: usize,
}

impl Engine {
    pub(crate) const NONE: Self = Engine { header: None, names: [[0; 24]; STYLES], count: 0 };

    /// The names of its wallpapers, in English.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.names[..self.count].iter().map(|n| core::str::from_utf8(&n[..n.iter().position(|&c| c == 0).unwrap_or(n.len())]).unwrap_or(""))
    }

    pub fn count(&self) -> usize {
        self.count
    }
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// Load the first wallpaper engine among the extensions, or forget the one there was. Overwrites the arena: no app may be running.
    pub fn load_engine(&mut self) {
        self.engine = Engine::NONE;
        let Some(place) = installed().of(Kind::Wallpaper).next().map(|e| e.place) else { return };
        let Ok(header) = self.load_extension(Package::File(place.path())) else { return };
        self.engine.header = Some(header);
        for i in 0..STYLES {
            let mut call = WallpaperCall { op: wallpaper::NAME, index: i as u32, name: [0; 24], colors: [0; 5], seed: 0, phase: 0, width: 0, height: 0, frame: core::ptr::null_mut(), work: core::ptr::null_mut(), work_len: 0 };
            if !self.call_engine(&mut call) || core::str::from_utf8(&call.name).is_err() || call.name[0] == 0 {
                break;
            }
            self.engine.names[i] = call.name;
            self.engine.count = i + 1;
        }
    }

    fn load_extension(&mut self, app: Package) -> Result<Header, LoadError> {
        let (hdr, _, lay) = self.look_into(app)?;
        let mem = hdr.mem_size().filter(|&m| m as usize <= ENGINE && !hdr.is_data()).ok_or(LoadError::TooBig)? as usize;
        self.synth = None; // a tone of the phone would be overwritten
        // unpacked in the arena, where there is room for both, and put together in its own place
        self.unpack(app, &lay)?;
        // SAFETY: single-threaded, and the engine that was here is not running.
        let memory = unsafe { &mut (*addr_of_mut!(MEMORY)).0 };
        let image = lay.image_size as usize;
        // SAFETY: the arena is exclusively ours, and `unpack` made sure that the image is in it.
        memory[..image].copy_from_slice(unsafe { core::slice::from_raw_parts(self.arena.as_ptr() as *const u8, image) });
        memory[image..].fill(0);
        let base = memory.as_mut_ptr();
        if hdr.reloc_count > 0 {
            self.relocate(app, &hdr, &lay, base)?;
        }
        self.platform.sync_code(base, mem);
        Ok(hdr)
    }

    /// Ask the engine. False if there is none or it cannot.
    pub fn call_engine(&mut self, call: &mut WallpaperCall) -> bool {
        let Some(hdr) = &self.engine.header else { return false };
        // SAFETY: the engine was loaded, relocated and synced as `hdr` says, and stays where it is.
        unsafe { P::call_ext((*addr_of_mut!(MEMORY)).0.as_mut_ptr(), hdr, call as *mut WallpaperCall as *mut core::ffi::c_void) == 1 }
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// What can be checked in a package before it touches memory: its header, the start of its metadata and its layout.
    pub(crate) fn look_into(&mut self, app: Package) -> Result<(Header, [u8; META_MAX], sc_abi::Layout), LoadError> {
        let mut hb = [0u8; HEADER_SIZE];
        self.read_exact(app, 0, &mut hb)?;
        let total = u32::from_le_bytes([hb[8], hb[9], hb[10], hb[11]]);
        // `total_size` must equal the real file length: the byte before the end exists, the one after does not.
        let mut probe = [0u8; 1];
        if total == 0 || app.read(&mut self.storage, total - 1, &mut probe) != Ok(1) || app.read(&mut self.storage, total, &mut probe) != Ok(0) {
            return Err(LoadError::Header(HeaderError::BadLayout));
        }
        let hdr = Header::parse(&hb, total).map_err(LoadError::Header)?;
        let mut mb = [0u8; 2];
        self.read_exact(app, HEADER_SIZE as u32, &mut mb)?;
        let msize = meta_size(mb).map_err(LoadError::Header)?;
        let mut meta = [0u8; META_MAX];
        self.read_exact(app, HEADER_SIZE as u32, &mut meta[..msize as usize])?;
        let lay = hdr.layout(msize, |o, b| app.fill(&mut self.storage, o, b)).map_err(LoadError::Header)?;
        Ok((hdr, meta, lay))
    }
}
