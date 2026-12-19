//! Cartridge header parsing and the ROM bank cache.

/// Where ROM bytes come from. The app implements it on top of the SD card; tests use a `Vec`.
pub trait RomSource {
    /// Fill `dst` with the ROM bytes starting at `offset`. Return false if they could not be read.
    fn read(&mut self, offset: usize, dst: &mut [u8]) -> bool;
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RomError {
    /// The header could not be read.
    Unreadable,
    /// Header checksum is wrong or the logo is missing: not a Game Boy ROM.
    BadHeader,
    /// Mapper chip not implemented.
    Unsupported(u8),
    /// Cartridge RAM larger than this build holds.
    RamTooBig,
    /// ROM size in the header is bigger than the file or than 8 MiB.
    BadSize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mbc {
    None,
    M1,
    M2,
    M3,
    M5,
}

#[derive(Clone, Copy, Debug)]
pub struct CartInfo {
    pub mbc: Mbc,
    pub banks: usize,
    pub ram_bytes: usize,
    pub battery: bool,
    pub rtc: bool,
    /// Header says the game supports (0x80) or requires (0xC0) Game Boy Color.
    pub cgb: bool,
    pub title: [u8; 16],
}

/// Parse the 0x150-byte header. `rom_len` is the file size.
pub fn parse_header(h: &[u8], rom_len: usize) -> Result<CartInfo, RomError> {
    if h.len() < 0x150 {
        return Err(RomError::Unreadable);
    }
    let mut sum = 0u8;
    for &b in &h[0x134..0x14d] {
        sum = sum.wrapping_sub(b).wrapping_sub(1);
    }
    if sum != h[0x14d] {
        return Err(RomError::BadHeader);
    }
    let ty = h[0x147];
    let (mbc, battery, rtc) = match ty {
        0x00 | 0x08 => (Mbc::None, false, false),
        0x09 => (Mbc::None, true, false),
        0x01 | 0x02 => (Mbc::M1, false, false),
        0x03 => (Mbc::M1, true, false),
        0x05 => (Mbc::M2, false, false),
        0x06 => (Mbc::M2, true, false),
        0x0f | 0x10 => (Mbc::M3, true, true),
        0x11 | 0x12 => (Mbc::M3, false, false),
        0x13 => (Mbc::M3, true, false),
        0x19 | 0x1a | 0x1c | 0x1d => (Mbc::M5, false, false),
        0x1b | 0x1e => (Mbc::M5, true, false),
        t => return Err(RomError::Unsupported(t)),
    };
    let banks = match h[0x148] {
        n @ 0..=8 => 2usize << n,
        0x52 => 72,
        0x53 => 80,
        0x54 => 96,
        _ => return Err(RomError::BadSize),
    };
    if rom_len < 0x8000 {
        return Err(RomError::BadSize);
    }
    let ram_bytes = if mbc == Mbc::M2 {
        512
    } else {
        match h[0x149] {
            0 | 1 => 0,
            2 => 0x2000,
            3 => 0x8000,
            4 => 0x20000,
            5 => 0x10000,
            _ => 0,
        }
    };
    if ram_bytes > crate::RAM_MAX {
        return Err(RomError::RamTooBig);
    }
    let mut title = [0u8; 16];
    for (i, &b) in h[0x134..0x144].iter().enumerate() {
        title[i] = if (0x20..0x7f).contains(&b) { b } else { 0 };
    }
    Ok(CartInfo { mbc, banks, ram_bytes, battery, rtc, cgb: h[0x143] & 0x80 != 0, title })
}
