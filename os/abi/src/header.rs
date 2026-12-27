//! Caviar package format (`/apps/*.cvr`), all little-endian. See `docs/CAVIAR.md`.
//!
//! ```text
//! [0, 32)                 Header
//! [32, 32+M)              Metadata (M = metadata_size)
//! [.., +12+8*H)           Packing: stored size, CRC-32, H and the H holes (always on a device)
//! [E, E+C+D)              Executable: code then initialized data, linked at address 0 (PIE), without its holes, LZMA
//! [R, R+4*reloc_count)    Relocation table: u32 offsets (into the executable) of words to which the
//!                         loader adds the load base
//! [S, end)                Resources (iff FLAG_RESOURCES)
//! [total_size-64, ..)     Ed25519 signature of everything before it (iff FLAG_SIGNED), see `sc-store`
//! ```
//! A package with `FLAG_DATA` has no executable, packing section or relocations: its resources are all there is.
//! BSS is not stored; the loader zero-fills `bss_size` bytes after the data.

pub const HEADER_SIZE: usize = 32;
pub const FORMAT_VERSION: u8 = 1;
const MAGIC: [u8; 4] = *b"CAVR";

/// Header flag: a resource section follows the relocation table.
pub const FLAG_RESOURCES: u8 = 1;
/// Header flag: long runs of zeros in the executable are left out and listed in a table.
pub const FLAG_HOLES: u8 = 2;
/// Header flag: the executable (without its holes) is packed with the chip's variant of LZMA (`sc-lzma`). Set in
/// every package for the device; others are refused.
pub const FLAG_LZMA: u8 = 4;
/// Header flag: the last `SIGN_SIZE` bytes of the file are a signature. Only the store checks it.
pub const FLAG_SIGNED: u8 = 8;
pub const SIGN_SIZE: usize = 64;
/// Simulator-only flag (never valid on a device build of the loader's callers that run ARM images):
/// no executable, `entry_offset` indexes a host-native app table.
pub const FLAG_SIM_NATIVE: u8 = 0x80;
/// Header flag: no code, only resources (OS 0.9.3): a language, a dictionary.
pub const FLAG_DATA: u8 = 0x10;
const KNOWN_FLAGS: u8 = FLAG_RESOURCES | FLAG_HOLES | FLAG_LZMA | FLAG_SIGNED | FLAG_DATA | FLAG_SIM_NATIVE;

/// Fixed part of the packing section: stored size, CRC-32 of the executable without its holes, number of holes.
pub const PACK_FIXED: usize = 12;
pub const MAX_HOLES: usize = 32;

/// Metadata flag: a `u32` permission mask follows the scheme list.
pub const META_FLAG_PERMS: u8 = 1;
/// Metadata flag: the last 8 bytes are the app's version and the oldest OS version it runs on.
pub const META_FLAG_VERSION: u8 = 2;
/// `Meta::flags`: the languages the app speaks are listed (OS 0.9.2; an older one refuses the package).
pub const META_FLAG_LANGS: u8 = 4;
pub const MAX_LANGS: usize = 16;
/// `Meta::flags`: kind, category and displays are given (OS 0.9.3; an older one refuses the package).
pub const META_FLAG_ABOUT: u8 = 8;
pub const MAX_SCREENS: usize = 8;

/// What a package is: an app, started from the menu, or an extension, which adds to what the system itself can do. The numbers
/// are part of the format: new ones are appended, and an OS refuses a kind it does not know.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    #[default]
    App = 0,
    /// A language of the interface: resource 1 is a language pack (`lang.rs`).
    Language = 1,
    /// Text entry with a dictionary: resource 1 is a module (`input.rs`).
    Input = 2,
    /// Computed wallpapers: code, called with a `WallpaperCall` (`ext.rs`).
    Wallpaper = 3,
    /// Music from notes: code, called with a `SynthCall` (`ext.rs`); resource 1 holds its samples. OS 0.9.6.
    Synth = 4,
}

impl Kind {
    const ALL: [(Kind, &'static str); 5] = [(Kind::App, "app"), (Kind::Language, "language"), (Kind::Input, "input"), (Kind::Wallpaper, "wallpaper"), (Kind::Synth, "synth")];
    pub fn from_u8(n: u8) -> Option<Self> {
        Self::ALL.get(n as usize).map(|k| k.0)
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|k| k.1 == s).map(|k| k.0)
    }
    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }
    pub fn is_extension(self) -> bool {
        self != Kind::App
    }
    /// An extension with code; the others are only read.
    pub fn is_code(self) -> bool {
        matches!(self, Kind::App | Kind::Wallpaper | Kind::Synth)
    }
}

/// Where the store shows an app. An OS shows those it does not know under `Other`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Category {
    #[default]
    Other = 0,
    Games = 1,
    Media = 2,
    Office = 3,
    Tools = 4,
    Internet = 5,
}

impl Category {
    pub const ALL: [(Category, &'static str); 6] =
        [(Category::Other, "other"), (Category::Games, "games"), (Category::Media, "media"), (Category::Office, "office"), (Category::Tools, "tools"), (Category::Internet, "internet")];
    pub fn from_u8(n: u8) -> Self {
        Self::ALL.get(n as usize).map_or(Category::Other, |c| c.0)
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|c| c.1 == s).map(|c| c.0)
    }
    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }
}

/// Resource of a language or text entry package that holds its data.
pub const DATA_RES: u16 = 1;

/// `major.minor.patch`, 8 + 8 + 16 bits, so that numbers compare like versions. 0 = not stated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32);

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        let mut parts = s.split('.');
        let mut next = |max: u32| {
            let p = parts.next()?;
            let digits = !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit());
            p.parse::<u32>().ok().filter(|&n| digits && n <= max)
        };
        let v = next(255)? << 24 | next(255)? << 16 | next(65535)?;
        parts.next().is_none().then_some(Self(v))
    }
}

impl core::fmt::Display for Version {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}.{}.{}", self.0 >> 24, self.0 >> 16 & 255, self.0 & 0xffff)
    }
}

/// Permissions an app can ask for in its metadata. Calls that can hurt the user or other software are only answered when the
/// app asked for the permission *and* the OS granted it (the shell asks the user the first time the app starts).
/// New permissions are appended; a package that asks for one this OS does not know is refused.
pub mod perm {
    /// Write straight into the display's frame buffer (`SysApi::display_direct`): no clipping, no copy, a bug can garble the
    /// screen (never memory outside the frame).
    pub const DISPLAY_DIRECT: u32 = 1 << 0;
    /// Use the camera (`SysApi::camera_open` / `camera_frame`).
    pub const CAMERA: u32 = 1 << 1;
    /// Send files to the paired device (`SysApi::bt_send`).
    pub const BLUETOOTH: u32 = 1 << 2;
    /// Record sound (`SysApi::mic_open`).
    pub const MICROPHONE: u32 = 1 << 3;
    /// Fetch pages from the internet (`SysApi::net_get`).
    pub const INTERNET: u32 = 1 << 4;

    /// `(manifest name, what the user is told)`, indexed by bit number.
    pub const TABLE: [(&str, &str); 5] = [
        ("display.direct", "Draw straight to the screen"),
        ("camera", "Use the camera"),
        ("bluetooth", "Send files by Bluetooth"),
        ("microphone", "Use the microphone"),
        ("internet", "Use the internet"),
    ];
    /// Every bit this OS knows.
    pub const KNOWN: u32 = (1 << TABLE.len()) - 1;

    /// The bit of a manifest name such as `"display.direct"`.
    pub fn from_name(name: &str) -> Option<u32> {
        TABLE.iter().position(|(n, _)| *n == name).map(|i| 1 << i)
    }

    /// The manifest name of a single permission bit.
    pub fn name(bit: u32) -> Option<&'static str> {
        (bit.is_power_of_two() && bit & KNOWN != 0).then(|| TABLE[bit.trailing_zeros() as usize].0)
    }

    /// The plain-language description of a single permission bit.
    pub fn describe(bit: u32) -> Option<&'static str> {
        (bit.is_power_of_two() && bit & KNOWN != 0).then(|| TABLE[bit.trailing_zeros() as usize].1)
    }
}

pub const META_FIXED: usize = 7;
pub const META_MAX: usize = 512;
pub const STR_MAX: usize = 47;
pub const MAX_SCHEMES: usize = 8;
pub const SCHEME_MAX: usize = 16;

/// Icon sides an app ships, smallest first. Every icon is square, row-major, RGB565 little-endian followed by an 8-bit
/// alpha plane (LVGL's `RGB565A8`). The icon has its own shape: pixels with alpha 0 are not drawn and the edge is
/// anti-aliased. The shell never clips or scales an icon, it picks the one that matches the tile.
pub const ICON_SIDES: [usize; 2] = [24, 48];
/// Resource id of the icon with side `ICON_SIDES[i]` is `ICON_RES_BASE + i` (type `RES_BITMAP`). The ids from here up are reserved.
pub const ICON_RES_BASE: u16 = 0xFFF0;
/// Size in bytes of an icon of the given side: `side * side` RGB565 pixels, then `side * side` alpha bytes.
pub const fn icon_bytes(side: usize) -> usize {
    side * side * 3
}
/// Resource id of the icon of `side`, if that is one of `ICON_SIDES`.
pub fn icon_res_id(side: usize) -> Option<u16> {
    ICON_SIDES.iter().position(|&s| s == side).map(|i| ICON_RES_BASE + i as u16)
}

pub const RES_BITMAP: u8 = 1;
pub const RES_AUDIO: u8 = 2;
pub const RES_FONT: u8 = 3;
pub const RES_BINARY: u8 = 4;
pub const RES_TEXT: u8 = 5;
pub const RES_DIR_HEADER: usize = 4;
pub const RES_ENTRY_SIZE: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderError {
    TooShort,
    BadMagic,
    BadVersion,
    BadFlags,
    /// Sizes inconsistent / overflow / sections do not fit `total_size`.
    BadLayout,
    BadMeta,
    BadResources,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub flags: u8,
    pub total_size: u32,
    /// Relative to the executable; bit 0 set => Thumb. In `FLAG_SIM_NATIVE` apps: table index.
    pub entry_offset: u32,
    pub code_size: u32,
    pub data_size: u32,
    pub bss_size: u32,
    pub reloc_count: u32,
}

/// CRC-32 (IEEE), continued from `crc`; start with 0.
pub fn crc32(mut crc: u32, data: &[u8]) -> u32 {
    const NIBBLE: [u32; 16] = {
        let mut t = [0; 16];
        let mut i = 0;
        while i < 16 {
            let (mut c, mut k) = (i as u32, 0);
            while k < 4 {
                c = c >> 1 ^ (0xedb8_8320 & (c & 1).wrapping_neg());
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    crc = !crc;
    for &b in data {
        crc ^= b as u32;
        crc = crc >> 4 ^ NIBBLE[crc as usize & 15];
        crc = crc >> 4 ^ NIBBLE[crc as usize & 15];
    }
    !crc
}

/// A run of zeros that is not in the file. Both fields are multiples of 4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hole {
    /// Where it is in the executable in memory.
    pub at: u32,
    pub len: u32,
}

/// Absolute file offsets of every section, produced by [`Header::layout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub exec_off: u32,
    /// Bytes of the executable in the file.
    pub stored: u32,
    /// Bytes of the executable without its holes, unpacked.
    pub body: u32,
    /// Of the body.
    pub crc: u32,
    holes: [Hole; MAX_HOLES],
    hole_count: usize,
    /// `code_size + data_size`.
    pub image_size: u32,
    pub reloc_off: u32,
    /// Start of the resource section (== `total_size` if there is none).
    pub res_off: u32,
}

impl Layout {
    pub fn holes(&self) -> &[Hole] {
        &self.holes[..self.hole_count]
    }

    /// The body is at the start of `image`: move its parts to their places and clear the holes.
    pub fn spread(&self, image: &mut [u8]) {
        let (mut end, mut from) = (self.image_size as usize, self.body as usize);
        for h in self.holes().iter().rev() {
            let (at, after) = (h.at as usize, (h.at + h.len) as usize);
            from -= end - after;
            image.copy_within(from..from + end - after, after);
            image[at..after].fill(0);
            end = at;
        }
    }
}

impl Header {
    /// Parse and validate the fixed header. `file_size` is the real length of the file.
    pub fn parse(b: &[u8], file_size: u32) -> Result<Self, HeaderError> {
        if b.len() < HEADER_SIZE {
            return Err(HeaderError::TooShort);
        }
        if b[0..4] != MAGIC {
            return Err(HeaderError::BadMagic);
        }
        if b[4] != FORMAT_VERSION {
            return Err(HeaderError::BadVersion);
        }
        let flags = b[5];
        if flags & !KNOWN_FLAGS != 0 {
            return Err(HeaderError::BadFlags);
        }
        let packing = flags & (FLAG_HOLES | FLAG_LZMA);
        if if flags & (FLAG_SIM_NATIVE | FLAG_DATA) != 0 { packing != 0 || flags & (FLAG_SIM_NATIVE | FLAG_DATA) == FLAG_SIM_NATIVE | FLAG_DATA } else { packing & FLAG_LZMA == 0 } {
            return Err(HeaderError::BadFlags);
        }
        if u16le(b, 6) as usize != HEADER_SIZE {
            return Err(HeaderError::BadLayout);
        }
        let h = Header {
            flags,
            total_size: u32le(b, 8),
            entry_offset: u32le(b, 12),
            code_size: u32le(b, 16),
            data_size: u32le(b, 20),
            bss_size: u32le(b, 24),
            reloc_count: u32le(b, 28),
        };
        let least = HEADER_SIZE + META_FIXED + if flags & FLAG_SIGNED != 0 { SIGN_SIZE } else { 0 };
        if h.total_size != file_size || (h.total_size as usize) < least {
            return Err(HeaderError::BadLayout);
        }
        if h.code_size % 4 != 0 || h.data_size % 4 != 0 {
            return Err(HeaderError::BadLayout);
        }
        let sizes = [h.entry_offset, h.code_size, h.data_size, h.bss_size, h.reloc_count];
        if h.is_data() && (sizes != [0; 5] || !h.has_resources()) {
            return Err(HeaderError::BadLayout);
        }
        if h.has_code() && (h.code_size == 0 || (h.entry_offset & !1) >= h.code_size) {
            return Err(HeaderError::BadLayout);
        }
        Ok(h)
    }

    pub fn is_sim(&self) -> bool {
        self.flags & FLAG_SIM_NATIVE != 0
    }

    /// Only resources.
    pub fn is_data(&self) -> bool {
        self.flags & FLAG_DATA != 0
    }

    /// An executable for the phone is inside.
    pub fn has_code(&self) -> bool {
        !self.is_sim() && !self.is_data()
    }

    pub fn has_resources(&self) -> bool {
        self.flags & FLAG_RESOURCES != 0
    }

    /// Where the signature starts, or the end of an unsigned file.
    pub fn content_end(&self) -> u32 {
        // `parse` checked that a signed file is longer than its signature
        self.total_size - if self.flags & FLAG_SIGNED != 0 { SIGN_SIZE as u32 } else { 0 }
    }

    /// Resolve section offsets once the metadata size is known; everything checked for overflow.
    /// `read(offset, buf)` fills `buf` from the file, false = it cannot; it is not called for a package without code for the phone.
    pub fn layout(&self, metadata_size: u32, mut read: impl FnMut(u32, &mut [u8]) -> bool) -> Result<Layout, HeaderError> {
        let bad = HeaderError::BadLayout;
        let mut exec_off = (HEADER_SIZE as u32).checked_add(metadata_size).ok_or(bad)?;
        let image_size = self.code_size.checked_add(self.data_size).ok_or(bad)?;
        let (mut stored, mut body, mut crc) = (image_size, image_size, 0);
        let (mut holes, mut hole_count) = ([Hole::default(); MAX_HOLES], 0);
        if self.has_code() {
            let mut fixed = [0; PACK_FIXED];
            if !read(exec_off, &mut fixed) {
                return Err(bad);
            }
            stored = u32le(&fixed, 0);
            crc = u32le(&fixed, 4);
            hole_count = u32le(&fixed, 8) as usize;
            if hole_count > MAX_HOLES || (hole_count > 0) != (self.flags & FLAG_HOLES != 0) {
                return Err(bad);
            }
            let mut table = [0; MAX_HOLES * 8];
            let table = &mut table[..hole_count * 8];
            if !read(exec_off + PACK_FIXED as u32, table) {
                return Err(bad);
            }
            let mut end = 0;
            for (h, t) in holes.iter_mut().zip(table.chunks_exact(8)) {
                *h = Hole { at: u32le(t, 0), len: u32le(t, 4) };
                let after = h.at.checked_add(h.len).ok_or(bad)?;
                if h.at % 4 != 0 || h.len % 4 != 0 || h.len == 0 || h.at < end || after > image_size {
                    return Err(bad);
                }
                end = after;
                body -= h.len;
            }
            exec_off += (PACK_FIXED + table.len()) as u32;
        }
        let reloc_off = exec_off.checked_add(stored).ok_or(bad)?;
        let res_off = self.reloc_count.checked_mul(4).and_then(|r| reloc_off.checked_add(r)).ok_or(bad)?;
        let end = self.content_end();
        if res_off > end {
            return Err(bad);
        }
        // The resources flag must agree with the layout: no hidden trailing bytes.
        let has_bytes = res_off < end;
        if self.has_resources() != has_bytes || (has_bytes && (end - res_off) < RES_DIR_HEADER as u32) {
            return Err(bad);
        }
        Ok(Layout { exec_off, stored, body, crc, holes, hole_count, image_size, reloc_off, res_off })
    }

    /// Bytes of RAM needed for the executable + BSS (BSS rounded up to a word).
    pub fn mem_size(&self) -> Option<u32> {
        let image = self.code_size.checked_add(self.data_size)?;
        image.checked_add(self.bss_size.checked_add(3)? & !3)
    }

    pub fn write(&self, out: &mut [u8; HEADER_SIZE]) {
        out.fill(0);
        out[0..4].copy_from_slice(&MAGIC);
        out[4] = FORMAT_VERSION;
        out[5] = self.flags;
        out[6..8].copy_from_slice(&(HEADER_SIZE as u16).to_le_bytes());
        out[8..12].copy_from_slice(&self.total_size.to_le_bytes());
        out[12..16].copy_from_slice(&self.entry_offset.to_le_bytes());
        out[16..20].copy_from_slice(&self.code_size.to_le_bytes());
        out[20..24].copy_from_slice(&self.data_size.to_le_bytes());
        out[24..28].copy_from_slice(&self.bss_size.to_le_bytes());
        out[28..32].copy_from_slice(&self.reloc_count.to_le_bytes());
    }
}

/// Parsed metadata, borrowing the raw bytes.
///
/// ```text
/// u16 metadata_size (incl. these 7 bytes, <= 512) | u8 id_len | u8 name_len | u8 vendor_len
/// | u8 scheme_count | u8 flags | id | name | vendor | scheme_count * { u8 len; bytes }
/// | [n * { u16 width | u16 height } | u8 kind | u8 category | u8 n] | [n * lang | u8 n]
/// | [u32 permissions] | [u32 version | u32 min_os]
/// ```
/// `flags` bit 0 says the permission mask is present, bit 1 the versions, bit 2 the languages, bit 3 kind, category and the
/// displays it is made for (none = it does not tell, at most 8); all other bits must be 0.
/// `lang` is a code like in a language pack: 2 to 4 of `a-z`, zero padded to 4 bytes. `n` is 1..=16, no code comes twice.
#[derive(Clone, Copy, Debug)]
pub struct Meta<'a> {
    pub size: u16,
    pub id: &'a str,
    pub name: &'a str,
    pub vendor: &'a str,
    pub scheme_count: u8,
    /// `perm::*` bits the app asks for (0 if the package has no permission field).
    pub permissions: u32,
    pub version: Version,
    pub min_os: Version,
    pub kind: Kind,
    pub category: Category,
    schemes: &'a [u8],
    langs: &'a [u8],
    screens: &'a [u8],
}

fn id_char_ok(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-')
}
fn lang_ok(c: &[u8]) -> bool {
    let n = c.iter().position(|&b| b == 0).unwrap_or(c.len());
    n >= 2 && c[..n].iter().all(u8::is_ascii_lowercase) && c[n..].iter().all(|&b| b == 0)
}
fn scheme_char_ok(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'+' | b'.' | b'-')
}

/// Total metadata size announced by its first two bytes.
pub fn meta_size(first2: [u8; 2]) -> Result<u32, HeaderError> {
    let n = u16::from_le_bytes(first2) as usize;
    if !(META_FIXED..=META_MAX).contains(&n) {
        return Err(HeaderError::BadMeta);
    }
    Ok(n as u32)
}

impl<'a> Meta<'a> {
    /// `b` must be exactly the metadata section.
    pub fn parse(b: &'a [u8]) -> Result<Self, HeaderError> {
        let bad = HeaderError::BadMeta;
        if b.len() < META_FIXED || meta_size([b[0], b[1]])? as usize != b.len() || b[6] & !(META_FLAG_PERMS | META_FLAG_VERSION | META_FLAG_LANGS | META_FLAG_ABOUT) != 0 {
            return Err(bad);
        }
        let (il, nl, vl, sc) = (b[2] as usize, b[3] as usize, b[4] as usize, b[5]);
        if il == 0 || il > STR_MAX || nl == 0 || nl > STR_MAX || vl > STR_MAX || sc as usize > MAX_SCHEMES {
            return Err(bad);
        }
        let end_strs = META_FIXED + il + nl + vl;
        if end_strs > b.len() {
            return Err(bad);
        }
        let id_b = &b[META_FIXED..META_FIXED + il];
        if !id_b.iter().all(|&c| id_char_ok(c)) {
            return Err(bad);
        }
        let s = |r: &'a [u8]| core::str::from_utf8(r).map_err(|_| bad);
        let name = s(&b[META_FIXED + il..META_FIXED + il + nl])?;
        let vendor = s(&b[META_FIXED + il + nl..end_strs])?;
        if name.chars().any(|c| c.is_control()) || vendor.chars().any(|c| c.is_control()) {
            return Err(bad);
        }
        let mut tail = &b[end_strs..];
        // the optional numbers, from the end of the section
        let mut number = |flag: u8| -> Result<u32, HeaderError> {
            if b[6] & flag == 0 {
                return Ok(0);
            }
            let (rest, n) = tail.split_last_chunk::<4>().ok_or(bad)?;
            tail = rest;
            Ok(u32::from_le_bytes(*n))
        };
        let min_os = Version(number(META_FLAG_VERSION)?);
        let version = Version(number(META_FLAG_VERSION)?);
        let permissions = number(META_FLAG_PERMS)?;
        let (rest, langs) = if b[6] & META_FLAG_LANGS != 0 {
            let (&n, rest) = tail.split_last().ok_or(bad)?;
            let n = n as usize;
            if n == 0 || n > MAX_LANGS || n * 4 > rest.len() {
                return Err(bad);
            }
            rest.split_at(rest.len() - n * 4)
        } else {
            (tail, &tail[..0])
        };
        if langs.chunks_exact(4).enumerate().any(|(i, c)| !lang_ok(c) || langs.chunks_exact(4).take(i).any(|o| o == c)) {
            return Err(bad);
        }
        let (mut kind, mut category, mut schemes, mut screens) = (Kind::App, Category::Other, rest, &rest[..0]);
        if b[6] & META_FLAG_ABOUT != 0 {
            let (rest, &[k, c, n]) = rest.split_last_chunk::<3>().ok_or(bad)?;
            let n = n as usize;
            if n > MAX_SCREENS || n * 4 > rest.len() {
                return Err(bad);
            }
            (schemes, screens) = rest.split_at(rest.len() - n * 4);
            // a kind this OS does not know would only lie around
            (kind, category) = (Kind::from_u8(k).ok_or(bad)?, Category::from_u8(c));
            if screens.chunks_exact(2).any(|v| v == [0, 0]) {
                return Err(bad);
            }
        }
        // a package that wants something this OS does not have is refused rather than run without it
        if permissions & !perm::KNOWN != 0 {
            return Err(bad);
        }
        let meta = Meta { size: b.len() as u16, id: s(id_b)?, name, vendor, scheme_count: sc, permissions, version, min_os, kind, category, schemes, langs, screens };
        // Walk the scheme list: it must fill the rest of the section exactly.
        let mut n = 0usize;
        let mut rest = meta.schemes;
        while let Some((&l, tail)) = rest.split_first() {
            let l = l as usize;
            if l == 0 || l > SCHEME_MAX || l > tail.len() || !tail[..l].iter().all(|&c| scheme_char_ok(c)) {
                return Err(bad);
            }
            rest = &tail[l..];
            n += 1;
        }
        if n != sc as usize {
            return Err(bad);
        }
        Ok(meta)
    }

    /// The languages the app speaks, its main one first; empty if the package does not tell.
    pub fn languages(&self) -> impl ExactSizeIterator<Item = [u8; 4]> + 'a {
        self.langs.chunks_exact(4).map(|c| [c[0], c[1], c[2], c[3]])
    }

    /// Width and height of the displays it is made for; empty if the package does not tell.
    pub fn screens(&self) -> impl ExactSizeIterator<Item = (u16, u16)> + 'a {
        self.screens.chunks_exact(4).map(|c| (u16le(c, 0), u16le(c, 2)))
    }

    /// The language the app should use on a phone set to `phone`: that one if the app speaks it or does not tell, else its main one.
    pub fn language_for(&self, phone: [u8; 4]) -> [u8; 4] {
        if self.languages().any(|l| l == phone) { phone } else { self.languages().next().unwrap_or(phone) }
    }

    /// Handled intent schemes (lowercase ASCII).
    pub fn schemes(&self) -> Schemes<'a> {
        Schemes(self.schemes)
    }

    /// Serialize into `out` (cleared first). Fails if anything exceeds the format limits.
    #[cfg(any(feature = "std", test))]
    pub fn build(id: &str, name: &str, vendor: &str, schemes: &[&str]) -> Result<std::vec::Vec<u8>, HeaderError> {
        Self::build_with(id, name, vendor, schemes, 0, Default::default(), &[])
    }

    #[cfg(any(feature = "std", test))]
    pub fn build_with(id: &str, name: &str, vendor: &str, schemes: &[&str], permissions: u32, versions: (Version, Version), langs: &[&str]) -> Result<std::vec::Vec<u8>, HeaderError> {
        Self::build_about(id, name, vendor, schemes, permissions, versions, langs, None)
    }

    /// Like [`Meta::build`], asking for the `perm::*` bits in `permissions` (no permission field when 0);
    /// `versions` are the app's own and the oldest OS (no field when both are 0), `langs` the languages, main one first;
    /// `about` kind, category and displays (no field when `None`).
    #[cfg(any(feature = "std", test))]
    #[allow(clippy::too_many_arguments)]
    pub fn build_about(id: &str, name: &str, vendor: &str, schemes: &[&str], permissions: u32, versions: (Version, Version), langs: &[&str], about: Option<(Kind, Category, &[(u16, u16)])>) -> Result<std::vec::Vec<u8>, HeaderError> {
        let mut v = std::vec![0u8; 2];
        let flags = if permissions != 0 { META_FLAG_PERMS } else { 0 } | if versions != Default::default() { META_FLAG_VERSION } else { 0 } | if langs.is_empty() { 0 } else { META_FLAG_LANGS } | if about.is_some() { META_FLAG_ABOUT } else { 0 };
        v.extend_from_slice(&[id.len() as u8, name.len() as u8, vendor.len() as u8, schemes.len() as u8, flags]);
        v.extend_from_slice(id.as_bytes());
        v.extend_from_slice(name.as_bytes());
        v.extend_from_slice(vendor.as_bytes());
        for s in schemes {
            v.push(s.len() as u8);
            v.extend_from_slice(s.as_bytes());
        }
        if let Some((kind, category, screens)) = about {
            screens.iter().for_each(|(w, h)| v.extend([w.to_le_bytes(), h.to_le_bytes()].concat()));
            v.extend([kind as u8, category as u8, screens.len() as u8]);
        }
        for l in langs {
            let mut code = [0; 4];
            code.get_mut(..l.len()).ok_or(HeaderError::BadMeta)?.copy_from_slice(l.as_bytes());
            v.extend_from_slice(&code);
        }
        if !langs.is_empty() {
            v.push(langs.len() as u8);
        }
        if permissions != 0 {
            v.extend_from_slice(&permissions.to_le_bytes());
        }
        if flags & META_FLAG_VERSION != 0 {
            v.extend_from_slice(&versions.0 .0.to_le_bytes());
            v.extend_from_slice(&versions.1 .0.to_le_bytes());
        }
        if v.len() > META_MAX {
            return Err(HeaderError::BadMeta);
        }
        let n = (v.len() as u16).to_le_bytes();
        v[0..2].copy_from_slice(&n);
        // Lengths were truncated into u8 above: the round trip catches over-long strings.
        if id.len() > STR_MAX || name.len() > STR_MAX || vendor.len() > STR_MAX {
            return Err(HeaderError::BadMeta);
        }
        Meta::parse(&v)?;
        Ok(v)
    }
}

pub struct Schemes<'a>(&'a [u8]);

impl<'a> Iterator for Schemes<'a> {
    type Item = &'a str;
    fn next(&mut self) -> Option<&'a str> {
        let (&l, tail) = self.0.split_first()?;
        let (s, rest) = tail.split_at(l as usize);
        self.0 = rest;
        core::str::from_utf8(s).ok()
    }
}

// ---------------------------------------------------------------------------------------------
// Resources

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResEntry {
    pub id: u16,
    pub kind: u8,
    pub offset: u32,
    pub size: u32,
}

impl ResEntry {
    /// Parse one 12-byte directory entry; `section_len` is the size of the resource section.
    pub fn parse(b: &[u8; RES_ENTRY_SIZE], section_len: u32) -> Result<Self, HeaderError> {
        let e = ResEntry { id: u16le(b, 0), kind: b[2], offset: u32le(b, 4), size: u32le(b, 8) };
        let end = e.offset.checked_add(e.size).ok_or(HeaderError::BadResources)?;
        if b[3] != 0 || !(RES_BITMAP..=RES_TEXT).contains(&e.kind) || end > section_len {
            return Err(HeaderError::BadResources);
        }
        Ok(e)
    }
}

/// Find resource `id` in the section of length `section_len`. `read(off, buf)` reads section bytes
/// (returns false on I/O error). Directory entries are sorted by id (checked while searching).
/// Returns (offset, size) relative to the section start.
pub fn find_resource(section_len: u32, id: u16, mut read: impl FnMut(u32, &mut [u8]) -> bool) -> Result<Option<(u32, u32)>, HeaderError> {
    let mut dh = [0u8; RES_DIR_HEADER];
    if section_len < RES_DIR_HEADER as u32 || !read(0, &mut dh) {
        return Err(HeaderError::BadResources);
    }
    let (count, esize) = (u16le(&dh, 0) as u32, u16le(&dh, 2) as usize);
    let dir_end = count.checked_mul(RES_ENTRY_SIZE as u32).and_then(|x| x.checked_add(RES_DIR_HEADER as u32));
    if esize != RES_ENTRY_SIZE || dir_end.map_or(true, |e| e > section_len) {
        return Err(HeaderError::BadResources);
    }
    let (mut lo, mut hi) = (0u32, count);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let mut eb = [0u8; RES_ENTRY_SIZE];
        if !read(RES_DIR_HEADER as u32 + mid * RES_ENTRY_SIZE as u32, &mut eb) {
            return Err(HeaderError::BadResources);
        }
        let e = ResEntry::parse(&eb, section_len)?;
        if e.offset < dir_end.unwrap() {
            return Err(HeaderError::BadResources);
        }
        match e.id.cmp(&id) {
            core::cmp::Ordering::Equal => return Ok(Some((e.offset, e.size))),
            core::cmp::Ordering::Less => lo = mid + 1,
            core::cmp::Ordering::Greater => hi = mid,
        }
    }
    Ok(None)
}

/// Build a resource section from `(id, kind, data)`; ids must be unique.
#[cfg(any(feature = "std", test))]
pub fn build_resources(items: &[(u16, u8, &[u8])]) -> Result<std::vec::Vec<u8>, HeaderError> {
    let mut items: std::vec::Vec<_> = items.to_vec();
    items.sort_by_key(|i| i.0);
    if items.windows(2).any(|w| w[0].0 == w[1].0) || items.len() > u16::MAX as usize {
        return Err(HeaderError::BadResources);
    }
    let mut out = std::vec::Vec::new();
    out.extend_from_slice(&(items.len() as u16).to_le_bytes());
    out.extend_from_slice(&(RES_ENTRY_SIZE as u16).to_le_bytes());
    let mut off = (RES_DIR_HEADER + items.len() * RES_ENTRY_SIZE) as u32;
    for (id, kind, data) in &items {
        out.extend_from_slice(&id.to_le_bytes());
        out.push(*kind);
        out.push(0);
        out.extend_from_slice(&off.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        off += data.len() as u32;
    }
    for (_, _, data) in &items {
        out.extend_from_slice(data);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hdr() -> Header {
        Header { flags: FLAG_LZMA, total_size: 0, entry_offset: 1, code_size: 16, data_size: 8, bss_size: 5, reloc_count: 2 }
    }

    /// The packing section of `package`: 24 bytes, no holes.
    fn plain(_: u32, b: &mut [u8]) -> bool {
        if b.len() == PACK_FIXED {
            b.copy_from_slice(&[24, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0]);
        }
        true
    }

    #[test]
    fn crc_is_the_usual_one() {
        assert_eq!(crc32(0, b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(crc32(0, b"1234"), b"56789"), 0xcbf4_3926);
    }

    /// Layout of an executable of 64 bytes with this packing section.
    fn packed(flags: u8, stored: u32, holes: &[(u32, u32)]) -> Result<Layout, HeaderError> {
        let mut s: std::vec::Vec<u8> = [stored, 7, holes.len() as u32].iter().flat_map(|v| v.to_le_bytes()).collect();
        s.extend(holes.iter().flat_map(|h| [h.0, h.1]).flat_map(|v| v.to_le_bytes()));
        let total = 32 + 40 + s.len() as u32 + stored.min(1000) + 8;
        let h = Header { flags, total_size: total, code_size: 40, data_size: 24, ..hdr() };
        h.layout(40, |at, b| s.get(at as usize - 72..at as usize - 72 + b.len()).map(|x| b.copy_from_slice(x)).is_some())
    }

    const BOTH: u8 = FLAG_LZMA | FLAG_HOLES;

    #[test]
    fn holes_are_checked_and_filled() {
        let l = packed(BOTH, 40, &[(0, 4), (12, 16), (60, 4)]).unwrap();
        assert_eq!((l.exec_off, l.stored, l.body, l.reloc_off, l.res_off, l.crc), (108, 40, 40, 148, 156, 7));
        let mut image = [0xEE; 70];
        (0..40).for_each(|i| image[i] = i as u8 + 1);
        l.spread(&mut image);
        let mut want = std::vec![0; 4];
        want.extend(1..=8);
        want.extend([0; 16]);
        want.extend(9..=40);
        want.extend([0; 4]);
        want.extend([0xEE; 6]);
        assert_eq!(image[..], want[..]);

        assert!(packed(FLAG_LZMA, 63, &[]).is_ok() && packed(BOTH, 30, &[(8, 8)]).is_ok());
        for (flags, stored, holes) in [
            (BOTH, 64, &[][..]),                 // the flag without holes
            (FLAG_LZMA, 30, &[(8, 8)]),                // holes without the flag
            (FLAG_LZMA, u32::MAX, &[]),
            (BOTH, 56, &[(6, 8)]),               // not on words
            (BOTH, 58, &[(8, 6)]),
            (BOTH, 64, &[(8, 0)]),
            (BOTH, 56, &[(60, 8)]),              // past the end
            (BOTH, 60, &[(u32::MAX - 3, 4)]),
            (BOTH, 48, &[(16, 8), (8, 8)]),      // out of order, overlapping
            (BOTH, 48, &[(8, 8), (12, 8)]),
            (BOTH, 0, &[(0, 4); MAX_HOLES + 1]),
        ] {
            assert!(packed(flags, stored, holes).is_err(), "{flags} {stored} {holes:?}");
        }
    }

    /// A complete valid package: header + meta + 24 exec + 2 relocs (+ optional resources).
    fn package(res: Option<&[u8]>) -> std::vec::Vec<u8> {
        let meta = Meta::build("com.x.app", "App", "X", &["sms", "tel"]).unwrap();
        let mut h = hdr();
        h.flags = FLAG_LZMA | if res.is_some() { FLAG_RESOURCES } else { 0 };
        let res = res.unwrap_or(&[]);
        h.total_size = (HEADER_SIZE + meta.len() + PACK_FIXED + 24 + 8 + res.len()) as u32;
        let mut hb = [0u8; HEADER_SIZE];
        h.write(&mut hb);
        let mut p = hb.to_vec();
        p.extend_from_slice(&meta);
        let mut packing = [0; PACK_FIXED];
        plain(0, &mut packing);
        p.extend_from_slice(&packing);
        p.extend_from_slice(&[0xEE; 24]);
        p.extend_from_slice(&[0, 0, 0, 0, 4, 0, 0, 0]);
        p.extend_from_slice(res);
        p
    }

    #[test]
    fn permissions_round_trip_and_unknown_ones_are_refused() {
        let m = Meta::build_with("com.x.app", "App", "X", &["sms"], perm::DISPLAY_DIRECT, Default::default(), &[]).unwrap();
        let p = Meta::parse(&m).unwrap();
        assert_eq!((p.permissions, p.schemes().collect::<std::vec::Vec<_>>()), (perm::DISPLAY_DIRECT, std::vec!["sms"]));
        // none asked: no field, mask 0, and the old layout still parses
        let none = Meta::build("com.x.app", "App", "X", &["sms"]).unwrap();
        assert_eq!((none[6], Meta::parse(&none).unwrap().permissions), (0, 0));
        assert_eq!(m.len(), none.len() + 4);
        // a bit this OS does not know
        let mut bad = m.clone();
        let n = bad.len();
        bad[n - 4..].copy_from_slice(&(perm::KNOWN + 1).next_power_of_two().to_le_bytes());
        assert_eq!(Meta::parse(&bad).err(), Some(HeaderError::BadMeta));
        // flag set but the field cut off, or a stray byte after the schemes without the flag
        let mut cut = none.clone();
        cut[6] = META_FLAG_PERMS;
        assert_eq!(Meta::parse(&cut).err(), Some(HeaderError::BadMeta));
        let mut other = none.clone();
        other[6] = 2;
        assert_eq!(Meta::parse(&other).err(), Some(HeaderError::BadMeta));
        // names
        assert_eq!(perm::from_name("display.direct"), Some(perm::DISPLAY_DIRECT));
        assert_eq!(perm::from_name("nope"), None);
        assert_eq!(perm::name(perm::DISPLAY_DIRECT), Some("display.direct"));
        assert!(perm::describe(perm::DISPLAY_DIRECT).is_some() && perm::describe(3).is_none());
    }

    #[test]
    fn versions_compare_and_round_trip() {
        let v = |s| Version::parse(s);
        assert!(v("1.10.0") > v("1.9.65535") && v("2.0.0") > v("1.255.0"));
        assert_eq!(std::format!("{}", v("1.2.3").unwrap()), "1.2.3");
        for bad in ["", "1", "1.2", "1.2.3.4", "1..3", "+1.2.3", "256.0.0", "1.0.65536", "1.0.x"] {
            assert_eq!(v(bad), None, "{bad}");
        }
        let both = (v("1.2.3").unwrap(), v("0.4.0").unwrap());
        for perms in [0, perm::DISPLAY_DIRECT] {
            let b = Meta::build_with("a.b", "A", "", &["sms"], perms, both, &[]).unwrap();
            let m = Meta::parse(&b).unwrap();
            assert_eq!((m.version, m.min_os, m.permissions, m.schemes().count()), (both.0, both.1, perms, 1));
        }
    }

    #[test]
    fn languages_round_trip_and_decide_what_the_app_speaks() {
        let v = (Version::parse("1.0.0").unwrap(), Version::parse("0.9.2").unwrap());
        for (perms, versions) in [(0, Default::default()), (perm::CAMERA, v)] {
            let b = Meta::build_with("a.b", "A", "", &["sms"], perms, versions, &["en", "uk"]).unwrap();
            let m = Meta::parse(&b).unwrap();
            assert_eq!(m.languages().collect::<std::vec::Vec<_>>(), [*b"en\0\0", *b"uk\0\0"]);
            assert_eq!((m.permissions, m.version, m.min_os, m.schemes().collect::<std::vec::Vec<_>>()), (perms, versions.0, versions.1, std::vec!["sms"]));
            assert_eq!((m.language_for(*b"uk\0\0"), m.language_for(*b"pl\0\0")), (*b"uk\0\0", *b"en\0\0"));
        }
        // a package that does not tell gets the language of the phone
        let old = Meta::build("a.b", "A", "", &["sms"]).unwrap();
        let m = Meta::parse(&old).unwrap();
        assert_eq!((m.languages().len(), m.language_for(*b"uk\0\0")), (0, *b"uk\0\0"));
        for bad in [&["en", "en"][..], &["EN"], &["e"], &["ukrai"], &["e1"], &["en"; 17]] {
            assert!(Meta::build_with("a.b", "A", "", &[], 0, Default::default(), bad).is_err(), "{bad:?}");
        }
        // the flag without the list, and a count beyond the section
        for tail in [&[][..], &[0], &[2, b'e', b'n', 0, 0, 2]] {
            let mut b = Meta::build("a.b", "A", "", &[]).unwrap();
            b[6] = META_FLAG_LANGS;
            b.extend_from_slice(tail);
            b[0] = b.len() as u8;
            assert!(Meta::parse(&b).is_err(), "{tail:?}");
        }
    }

    #[test]
    fn kind_category_and_displays_round_trip() {
        let both = (Version::parse("1.0.0").unwrap(), Version::parse("0.9.3").unwrap());
        for screens in [&[][..], &[(240, 320)], &[(240, 320), (128, 160)]] {
            for langs in [&[][..], &["uk"]] {
                let b = Meta::build_about("a.b", "A", "me", &["sms"], perm::CAMERA, both, langs, Some((Kind::Input, Category::Tools, screens))).unwrap();
                let m = Meta::parse(&b).unwrap();
                assert_eq!((m.kind, m.category, m.permissions, m.version, m.min_os), (Kind::Input, Category::Tools, perm::CAMERA, both.0, both.1));
                assert_eq!(m.screens().collect::<std::vec::Vec<_>>(), screens);
                assert_eq!((m.languages().count(), m.schemes().collect::<std::vec::Vec<_>>()), (langs.len(), std::vec!["sms"]));
            }
        }
        let old = Meta::build("a.b", "A", "", &[]).unwrap();
        let m = Meta::parse(&old).unwrap();
        assert_eq!((m.kind, m.category, m.screens().count()), (Kind::App, Category::Other, 0));
        let mut b = Meta::build_about("a.b", "A", "", &[], 0, Default::default(), &[], Some((Kind::App, Category::Games, &[(240, 320)]))).unwrap();
        let n = b.len();
        b[n - 2] = 77;
        assert_eq!(Meta::parse(&b).unwrap().category, Category::Other, "a category of the future");
        for (at, v) in [(n - 3, 77), (n - 1, 2), (n - 1, 9), (n - 5, 0)] {
            let mut c = b.clone();
            c[at] = v;
            if at == n - 5 {
                c[at + 1] = 0; // a display without height
            }
            assert!(Meta::parse(&c).is_err(), "{at}");
        }
    }

    #[test]
    fn a_package_may_be_only_data() {
        let meta = Meta::build("a.b", "A", "", &[]).unwrap();
        let res = build_resources(&[(DATA_RES, RES_BINARY, b"words")]).unwrap();
        let total = (HEADER_SIZE + meta.len() + res.len()) as u32;
        let hdr = Header { flags: FLAG_DATA | FLAG_RESOURCES, total_size: total, entry_offset: 0, code_size: 0, data_size: 0, bss_size: 0, reloc_count: 0 };
        let mut hb = [0; HEADER_SIZE];
        hdr.write(&mut hb);
        let h = Header::parse(&hb, total).unwrap();
        let lay = h.layout(meta.len() as u32, |_, _| panic!("nothing to read")).unwrap();
        assert_eq!((lay.res_off, lay.image_size), (total - res.len() as u32, 0));
        for bad in [Header { code_size: 4, ..hdr }, Header { flags: FLAG_DATA, ..hdr }, Header { flags: hdr.flags | FLAG_LZMA, ..hdr }, Header { flags: hdr.flags | FLAG_SIM_NATIVE, ..hdr }, Header { entry_offset: 1, ..hdr }] {
            bad.write(&mut hb);
            assert!(Header::parse(&hb, total).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_signature_is_not_part_of_the_content() {
        let mut h = Header { flags: FLAG_LZMA | FLAG_SIGNED, total_size: 32 + 7 + 12 + 24 + 8 + 64, ..hdr() };
        let mut b = [0; HEADER_SIZE];
        h.write(&mut b);
        assert_eq!(Header::parse(&b, h.total_size), Ok(h));
        assert_eq!(h.content_end(), 83);
        assert_eq!(h.layout(7, plain).unwrap().res_off, 83);
        // one byte between the relocations and the signature is refused
        h.total_size += 1;
        assert!(h.layout(7, plain).is_err());
        h.total_size = 64 + 38;
        h.write(&mut b);
        assert_eq!(Header::parse(&b, h.total_size), Err(HeaderError::BadLayout));
    }

    #[test]
    fn header_roundtrip_and_layout() {
        let p = package(None);
        let h = Header::parse(&p, p.len() as u32).unwrap();
        let m = Meta::parse(&p[HEADER_SIZE..HEADER_SIZE + meta_size([p[32], p[33]]).unwrap() as usize]).unwrap();
        assert_eq!((m.id, m.name, m.vendor), ("com.x.app", "App", "X"));
        assert_eq!(m.schemes().collect::<std::vec::Vec<_>>(), ["sms", "tel"]);
        let l = h.layout(m.size as u32, plain).unwrap();
        assert_eq!(l.exec_off as usize, HEADER_SIZE + m.size as usize + PACK_FIXED);
        assert_eq!(l.res_off, h.total_size);
        assert_eq!(h.mem_size(), Some(24 + 8));
    }

    #[test]
    fn rejects_malformed_headers() {
        let p = package(None);
        let n = p.len() as u32;
        let mut bad = p.clone();
        bad[0] = b'X';
        assert_eq!(Header::parse(&bad, n), Err(HeaderError::BadMagic));
        let mut bad = p.clone();
        bad[4] = 2;
        assert_eq!(Header::parse(&bad, n), Err(HeaderError::BadVersion));
        let mut bad = p.clone();
        // reserved; not packed, as before 0.7.0; a packed simulator package
        for flags in [FLAG_LZMA | 0x10, 0, FLAG_HOLES, FLAG_SIM_NATIVE | FLAG_LZMA] {
            bad[5] = flags;
            assert_eq!(Header::parse(&bad, n), Err(HeaderError::BadFlags));
        }
        let mut bad = p.clone();
        bad[6] = 28;
        assert_eq!(Header::parse(&bad, n), Err(HeaderError::BadLayout));
        assert_eq!(Header::parse(&p, n + 1), Err(HeaderError::BadLayout)); // total != file size
        assert_eq!(Header::parse(&p[..20], n), Err(HeaderError::TooShort));
        let mut bad = p.clone();
        bad[12..16].copy_from_slice(&16u32.to_le_bytes()); // entry == code_size: outside code
        assert_eq!(Header::parse(&bad, n), Err(HeaderError::BadLayout));
        let mut bad = p.clone();
        bad[16..20].copy_from_slice(&0xFFFF_FFFCu32.to_le_bytes()); // code_size overflow
        let h = Header::parse(&bad, n);
        assert!(h.is_err() || h.unwrap().layout(40, plain).is_err());
    }

    #[test]
    fn layout_rejects_overflow_and_mismatches() {
        let p = package(None);
        let h = Header::parse(&p, p.len() as u32).unwrap();
        assert!(Header { reloc_count: u32::MAX, ..h }.layout(40, plain).is_err());
        assert!(Header { data_size: u32::MAX - 3, ..h }.layout(40, plain).is_err());
        assert!(h.layout(u32::MAX, plain).is_err());
        assert!(Header { flags: FLAG_LZMA | FLAG_RESOURCES, ..h }.layout(meta_size([p[32], p[33]]).unwrap(), plain).is_err());
        assert!(Header { total_size: h.total_size + 8, ..h }.layout(meta_size([p[32], p[33]]).unwrap(), plain).is_err());
    }

    #[test]
    fn metadata_validation() {
        assert!(Meta::build("com.x", "A", "", &[]).is_ok());
        assert!(Meta::build("Com.X", "A", "", &[]).is_err()); // uppercase id
        assert!(Meta::build("", "A", "", &[]).is_err());
        assert!(Meta::build("a", &"n".repeat(48), "", &[]).is_err());
        assert!(Meta::build("a", "A", "", &["Sms"]).is_err());
        assert!(Meta::build("a", "A", "", &["a", "b", "c", "d", "e", "f", "g", "h", "i"]).is_err());
        let mut m = Meta::build("a", "A", "V", &["sms"]).unwrap();
        m.push(0); // trailing junk / size mismatch
        assert!(Meta::parse(&m).is_err());
        let mut m = Meta::build("a", "A", "V", &["sms"]).unwrap();
        m[6] = 1; // metadata flags must be zero
        assert!(Meta::parse(&m).is_err());
        let mut m = Meta::build("a", "A", "V", &["sms"]).unwrap();
        m[5] = 2; // scheme count disagrees with the data
        assert!(Meta::parse(&m).is_err());
        assert!(meta_size([6, 0]).is_err() && meta_size([0, 3]).is_err());
    }

    #[test]
    fn resources_find_and_validate() {
        let icon = [0xA5u8; icon_bytes(24)];
        let id = icon_res_id(24).unwrap();
        let res = build_resources(&[(id, RES_BITMAP, &icon), (7, RES_TEXT, b"hello")]).unwrap();
        let p = package(Some(&res));
        let h = Header::parse(&p, p.len() as u32).unwrap();
        let l = h.layout(meta_size([p[32], p[33]]).unwrap(), plain).unwrap();
        let sect = &p[l.res_off as usize..];
        let rd = |o: u32, b: &mut [u8]| match sect.get(o as usize..o as usize + b.len()) {
            Some(s) => {
                b.copy_from_slice(s);
                true
            }
            None => false,
        };
        let (o, s) = find_resource(sect.len() as u32, id, rd).unwrap().unwrap();
        assert_eq!(&sect[o as usize..(o + s) as usize], &icon);
        let (o, s) = find_resource(sect.len() as u32, 7, rd).unwrap().unwrap();
        assert_eq!(&sect[o as usize..(o + s) as usize], b"hello");
        assert_eq!(find_resource(sect.len() as u32, 8, rd).unwrap(), None);
        // Entry pointing past the section is rejected.
        let mut bad = sect.to_vec();
        bad[RES_DIR_HEADER + 8..RES_DIR_HEADER + 12].copy_from_slice(&1_000_000u32.to_le_bytes());
        let rdb = |o: u32, b: &mut [u8]| match bad.get(o as usize..o as usize + b.len()) {
            Some(s) => {
                b.copy_from_slice(s);
                true
            }
            None => false,
        };
        assert!(find_resource(bad.len() as u32, 7, rdb).is_err());
        assert!(build_resources(&[(1, RES_BINARY, b"a"), (1, RES_BINARY, b"b")]).is_err());
    }

    #[test]
    fn icon_ids_are_distinct_and_reserved() {
        let ids: [u16; 2] = ICON_SIDES.map(|s| icon_res_id(s).unwrap());
        assert_eq!(ids, [0xFFF0, 0xFFF1]);
        assert_eq!(icon_res_id(40), None);
        assert_eq!(icon_bytes(48), 6912);
    }
}
