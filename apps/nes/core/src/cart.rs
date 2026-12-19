//! iNES parsing and mappers (bank switching, mirroring, MMC3 IRQ).
use crate::Nes;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RomError {
    BadMagic,
    Truncated,
    /// Mapper number not implemented.
    Unsupported(u16),
}

#[derive(Debug, Clone, Copy)]
pub struct RomInfo {
    pub mapper: u16,
    pub prg_offset: usize,
    pub prg_len: usize,
    pub chr_offset: usize,
    pub chr_len: usize,
    pub vertical: bool,
    pub four_screen: bool,
    pub battery: bool,
    pub pal: bool,
}

/// Parse an iNES / NES 2.0 header and locate PRG/CHR inside `rom`.
pub fn parse_header(rom: &[u8]) -> Result<RomInfo, RomError> {
    if rom.len() < 16 || &rom[0..4] != b"NES\x1a" {
        return Err(RomError::BadMagic);
    }
    let (f6, f7) = (rom[6], rom[7]);
    let nes2 = f7 & 0x0c == 0x08;
    // Old dumps put junk ("DiskDude!") in bytes 7..15: only trust the high mapper nibble when 12..15 are clean.
    let clean = rom[12..16].iter().all(|&b| b == 0);
    let mut mapper = (f6 >> 4) as u16;
    if nes2 || clean {
        mapper |= (f7 & 0xf0) as u16;
    }
    let (mut prg_units, mut chr_units) = (rom[4] as usize, rom[5] as usize);
    if nes2 {
        mapper |= ((rom[8] & 0x0f) as u16) << 8;
        prg_units |= ((rom[9] & 0x0f) as usize) << 8;
        chr_units |= ((rom[9] >> 4) as usize) << 8;
    }
    let trainer = if f6 & 4 != 0 { 512 } else { 0 };
    let prg_len = prg_units * 16384;
    let chr_len = chr_units * 8192;
    let prg_offset = 16 + trainer;
    let chr_offset = prg_offset + prg_len;
    if prg_len == 0 || rom.len() < chr_offset + chr_len {
        return Err(RomError::Truncated);
    }
    match mapper {
        0 | 1 | 2 | 3 | 4 | 7 | 11 | 66 => {}
        m => return Err(RomError::Unsupported(m)),
    }
    let pal = if nes2 { rom[12] & 3 == 1 } else { clean && rom[9] & 1 != 0 };
    Ok(RomInfo { mapper, prg_offset, prg_len, chr_offset, chr_len, vertical: f6 & 1 != 0, four_screen: f6 & 8 != 0, battery: f6 & 2 != 0, pal })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mirror {
    Horizontal,
    Vertical,
    Single0,
    Single1,
    Four,
}

pub struct Mapper {
    pub id: u16,
    pub nprg8: u32,
    pub nchr1: u32,
    pub header_mirror: Mirror,
    // MMC1
    m1_shift: u8,
    m1_count: u8,
    m1_ctrl: u8,
    m1_chr0: u8,
    m1_chr1: u8,
    m1_prg: u8,
    // MMC3
    m3_cmd: u8,
    m3_regs: [u8; 8],
    m3_latch: u8,
    m3_counter: u8,
    m3_reload: bool,
    m3_irq_en: bool,
}

impl Mapper {
    pub fn new(info: &RomInfo) -> Mapper {
        Mapper {
            id: info.mapper,
            nprg8: (info.prg_len / 8192) as u32,
            nchr1: if info.chr_len == 0 { 8 } else { (info.chr_len / 1024) as u32 },
            header_mirror: if info.four_screen {
                Mirror::Four
            } else if info.vertical {
                Mirror::Vertical
            } else {
                Mirror::Horizontal
            },
            m1_shift: 0,
            m1_count: 0,
            m1_ctrl: 0x0c,
            m1_chr0: 0,
            m1_chr1: 0,
            m1_prg: 0,
            m3_cmd: 0,
            m3_regs: [0, 2, 4, 5, 6, 7, 0, 1],
            m3_latch: 0,
            m3_counter: 0,
            m3_reload: false,
            m3_irq_en: false,
        }
    }
}

impl Nes {
    pub(crate) fn set_prg8(&mut self, slot: usize, bank: u32) {
        let b = bank % self.mapper.nprg8;
        self.prg[slot] = unsafe { self.prg_rom.as_ptr().add(b as usize * 0x2000) };
    }

    pub(crate) fn set_prg16(&mut self, slot: usize, bank16: u32) {
        self.set_prg8(slot, bank16 * 2);
        self.set_prg8(slot + 1, bank16 * 2 + 1);
    }

    pub(crate) fn set_prg32(&mut self, bank32: u32) {
        self.set_prg16(0, bank32 * 2);
        self.set_prg16(2, bank32 * 2 + 1);
    }

    pub(crate) fn set_chr1(&mut self, slot: usize, bank: u32) {
        let b = (bank % self.mapper.nchr1) as usize;
        self.chr[slot] = if self.chr_is_ram {
            unsafe { self.chr_ram.as_ptr().add(b * 0x400) }
        } else {
            unsafe { self.chr_rom.as_ptr().add(b * 0x400) }
        };
    }

    pub(crate) fn set_chr8(&mut self, bank8: u32) {
        for i in 0..8 {
            self.set_chr1(i, bank8 * 8 + i as u32);
        }
    }

    pub(crate) fn set_mirror(&mut self, m: Mirror) {
        self.nt_map = match m {
            Mirror::Vertical => [0, 0x400, 0, 0x400],
            Mirror::Horizontal => [0, 0, 0x400, 0x400],
            Mirror::Single0 => [0; 4],
            Mirror::Single1 => [0x400; 4],
            Mirror::Four => [0, 0x400, 0x800, 0xc00],
        };
    }

    pub(crate) fn cart_reset(&mut self, _info: &RomInfo) {
        let hm = self.mapper.header_mirror;
        self.set_mirror(hm);
        let last = self.mapper.nprg8 - 1;
        match self.mapper.id {
            0 => {
                // 16 KB images appear twice
                self.set_prg8(0, 0);
                self.set_prg8(1, 1);
                self.set_prg8(2, 0);
                self.set_prg8(3, 1);
                if self.mapper.nprg8 >= 4 {
                    self.set_prg32(0);
                }
                self.set_chr8(0);
            }
            1 => {
                self.mapper.m1_ctrl = 0x0c;
                self.mmc1_apply();
            }
            2 => {
                self.set_prg16(0, 0);
                self.set_prg8(2, last - 1);
                self.set_prg8(3, last);
                self.set_chr8(0);
            }
            3 | 66 | 11 => {
                self.set_prg32(0);
                self.set_chr8(0);
            }
            4 => {
                self.mmc3_apply();
            }
            7 => {
                self.set_prg32(0);
                self.set_chr8(0);
                self.set_mirror(Mirror::Single0);
            }
            _ => {}
        }
    }

    fn mmc1_apply(&mut self) {
        let m = &self.mapper;
        let (ctrl, c0, c1, p) = (m.m1_ctrl, m.m1_chr0 as u32, m.m1_chr1 as u32, m.m1_prg as u32);
        self.set_mirror(match ctrl & 3 {
            0 => Mirror::Single0,
            1 => Mirror::Single1,
            2 => Mirror::Vertical,
            _ => Mirror::Horizontal,
        });
        let last16 = self.mapper.nprg8 / 2 - 1;
        match (ctrl >> 2) & 3 {
            0 | 1 => self.set_prg32((p & 0x0f) >> 1),
            2 => {
                self.set_prg16(0, 0);
                self.set_prg16(2, p & 0x0f);
            }
            _ => {
                self.set_prg16(0, p & 0x0f);
                self.set_prg16(2, last16);
            }
        }
        if ctrl & 0x10 == 0 {
            for i in 0..8 {
                self.set_chr1(i, (c0 & !1) * 4 + i as u32);
            }
        } else {
            for i in 0..4 {
                self.set_chr1(i, c0 * 4 + i as u32);
                self.set_chr1(4 + i, c1 * 4 + i as u32);
            }
        }
    }

    fn mmc3_apply(&mut self) {
        let r = self.mapper.m3_regs;
        let chr_mode = self.mapper.m3_cmd & 0x80 != 0;
        let (two_a, two_b, ones) = if chr_mode { (4usize, 6usize, 0usize) } else { (0, 2, 4) };
        let (r0, r1) = ((r[0] & 0xfe) as u32, (r[1] & 0xfe) as u32);
        self.set_chr1(two_a, r0);
        self.set_chr1(two_a + 1, r0 + 1);
        self.set_chr1(two_b, r1);
        self.set_chr1(two_b + 1, r1 + 1);
        for k in 0..4 {
            self.set_chr1(ones + k, r[2 + k] as u32);
        }
        let last = self.mapper.nprg8 - 1;
        let (r6, r7) = ((r[6] & 0x3f) as u32, (r[7] & 0x3f) as u32);
        if self.mapper.m3_cmd & 0x40 == 0 {
            self.set_prg8(0, r6);
            self.set_prg8(1, r7);
            self.set_prg8(2, last - 1);
        } else {
            self.set_prg8(0, last - 1);
            self.set_prg8(1, r7);
            self.set_prg8(2, r6);
        }
        self.set_prg8(3, last);
    }

    /// CPU write to $8000-$FFFF.
    pub(crate) fn mapper_write(&mut self, addr: u16, val: u8) {
        match self.mapper.id {
            1 => {
                if val & 0x80 != 0 {
                    self.mapper.m1_shift = 0;
                    self.mapper.m1_count = 0;
                    self.mapper.m1_ctrl |= 0x0c;
                    self.mmc1_apply();
                    return;
                }
                self.mapper.m1_shift |= (val & 1) << self.mapper.m1_count;
                self.mapper.m1_count += 1;
                if self.mapper.m1_count == 5 {
                    let v = self.mapper.m1_shift;
                    match (addr >> 13) & 3 {
                        0 => self.mapper.m1_ctrl = v,
                        1 => self.mapper.m1_chr0 = v,
                        2 => self.mapper.m1_chr1 = v,
                        _ => self.mapper.m1_prg = v,
                    }
                    self.mapper.m1_shift = 0;
                    self.mapper.m1_count = 0;
                    self.mmc1_apply();
                }
            }
            2 => {
                let n16 = self.mapper.nprg8 / 2;
                self.set_prg16(0, (val as u32) % n16);
            }
            3 => self.set_chr8(val as u32),
            4 => self.mmc3_write(addr, val),
            7 => {
                self.set_prg32((val & 7) as u32);
                self.set_mirror(if val & 0x10 != 0 { Mirror::Single1 } else { Mirror::Single0 });
            }
            11 => {
                self.set_prg32((val & 3) as u32);
                self.set_chr8((val >> 4) as u32);
            }
            66 => {
                self.set_prg32(((val >> 4) & 3) as u32);
                self.set_chr8((val & 3) as u32);
            }
            _ => {}
        }
    }

    fn mmc3_write(&mut self, addr: u16, val: u8) {
        let odd = addr & 1 != 0;
        match (addr >> 13) & 3 {
            0 => {
                if !odd {
                    self.mapper.m3_cmd = val;
                } else {
                    let k = (self.mapper.m3_cmd & 7) as usize;
                    self.mapper.m3_regs[k] = val;
                }
                self.mmc3_apply();
            }
            1 => {
                if !odd && self.mapper.header_mirror != Mirror::Four {
                    self.set_mirror(if val & 1 == 0 { Mirror::Vertical } else { Mirror::Horizontal });
                }
            }
            2 => {
                if !odd {
                    self.mapper.m3_latch = val;
                } else {
                    self.mapper.m3_counter = 0;
                    self.mapper.m3_reload = true;
                }
            }
            _ => {
                if !odd {
                    self.mapper.m3_irq_en = false;
                    self.irq_line = false;
                } else {
                    self.mapper.m3_irq_en = true;
                }
            }
        }
    }

    /// Called once per rendered line while the PPU is rendering (stand-in for the A12 edge).
    pub(crate) fn mapper_scanline(&mut self) {
        if self.mapper.id != 4 {
            return;
        }
        let m = &mut self.mapper;
        if m.m3_counter == 0 || m.m3_reload {
            m.m3_counter = m.m3_latch;
            m.m3_reload = false;
        } else {
            m.m3_counter -= 1;
        }
        if m.m3_counter == 0 && m.m3_irq_en {
            self.irq_line = true;
        }
    }
}
