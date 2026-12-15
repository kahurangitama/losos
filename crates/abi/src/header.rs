//! `.app` file layout (all little-endian):
//!
//! ```text
//! [0..128)   AppHeader
//! [128..)    image (image_size bytes): code+data, linked at address 0
//!            then reloc table: reloc_count * u32 offsets into the image; the loader
//!            adds the load base to the u32 word at each offset.
//! ```
//! `mem_size >= image_size`; the tail is zero-filled (.bss) by the loader.

pub const HEADER_SIZE: usize = 128;
pub const NAME_LEN: usize = 24;
pub const ICON_SIZE: usize = 24; // 24x24, 1 bit per pixel, row-major, MSB first
pub const ICON_BYTES: usize = ICON_SIZE * ICON_SIZE / 8;
const MAGIC: [u8; 4] = *b"SCAP";

/// Header flag: image is a host-native app (simulator only; `entry_offset` is a table index).
pub const FLAG_SIM_NATIVE: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderError {
    TooShort,
    BadMagic,
    BadVersion,
    BadLayout,
}

#[derive(Clone, Copy)]
pub struct AppHeader {
    pub abi_version: u16,
    pub flags: u32,
    pub image_size: u32,
    pub mem_size: u32,
    /// Offset of entry point inside the image. Bit 0 set => Thumb.
    pub entry_offset: u32,
    pub reloc_count: u32,
    pub name: [u8; NAME_LEN], // NUL padded UTF-8
    pub icon: [u8; ICON_BYTES],
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

impl AppHeader {
    pub fn parse(b: &[u8]) -> Result<Self, HeaderError> {
        if b.len() < HEADER_SIZE {
            return Err(HeaderError::TooShort);
        }
        if b[0..4] != MAGIC {
            return Err(HeaderError::BadMagic);
        }
        let abi_version = u16le(b, 4);
        if abi_version != crate::ABI_VERSION {
            return Err(HeaderError::BadVersion);
        }
        if u16le(b, 6) as usize != HEADER_SIZE {
            return Err(HeaderError::BadLayout);
        }
        let h = AppHeader {
            abi_version,
            flags: u32le(b, 8),
            image_size: u32le(b, 12),
            mem_size: u32le(b, 16),
            entry_offset: u32le(b, 20),
            reloc_count: u32le(b, 24),
            name: b[32..32 + NAME_LEN].try_into().unwrap(),
            icon: b[56..56 + ICON_BYTES].try_into().unwrap(),
        };
        let sim = h.flags & FLAG_SIM_NATIVE != 0;
        if h.mem_size < h.image_size
            || h.image_size % 4 != 0
            || (!sim && (h.entry_offset & !1) >= h.image_size)
        {
            return Err(HeaderError::BadLayout);
        }
        Ok(h)
    }

    pub fn write(&self, out: &mut [u8; HEADER_SIZE]) {
        out.fill(0);
        out[0..4].copy_from_slice(&MAGIC);
        out[4..6].copy_from_slice(&self.abi_version.to_le_bytes());
        out[6..8].copy_from_slice(&(HEADER_SIZE as u16).to_le_bytes());
        out[8..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..16].copy_from_slice(&self.image_size.to_le_bytes());
        out[16..20].copy_from_slice(&self.mem_size.to_le_bytes());
        out[20..24].copy_from_slice(&self.entry_offset.to_le_bytes());
        out[24..28].copy_from_slice(&self.reloc_count.to_le_bytes());
        out[32..32 + NAME_LEN].copy_from_slice(&self.name);
        out[56..56 + ICON_BYTES].copy_from_slice(&self.icon);
    }

    pub fn name_str(&self) -> &str {
        let end = self.name.iter().position(|&c| c == 0).unwrap_or(NAME_LEN);
        core::str::from_utf8(&self.name[..end]).unwrap_or("?")
    }

    /// Total file length implied by the header.
    pub fn file_size(&self) -> u32 {
        HEADER_SIZE as u32 + self.image_size + self.reloc_count * 4
    }
}
