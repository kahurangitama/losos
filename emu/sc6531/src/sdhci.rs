//! SD Host Controller (SD Host Controller Standard v2.0 layout, as in the SC6531E at 0x20700000) with an
//! attached SD/SDHC card backed by an image file (env SDCARD=path). Read-only card; PIO and SDMA transfers.

const INT_CMD: u32 = 1 << 0;
const INT_XFER: u32 = 1 << 1;
const INT_DMA: u32 = 1 << 3;
const INT_BUF_RD: u32 = 1 << 5;
const INT_INSERT: u32 = 1 << 6;

pub struct Sdhci {
    pub img: Option<Vec<u8>>,
    sysaddr: u32,
    blk: u32,
    arg: u32,
    trmode: u32,
    resp: [u32; 4],
    hostpwr: u32,
    clk: u32,
    int_stat: u32,
    int_en: u32,
    sig_en: u32,
    // card
    rca: u32,
    app: bool,
    selected: bool,
    // pending PIO read data
    data: Vec<u8>,
    pos: usize,
    blocks_left: u32,
    pub log: bool,
}

impl Sdhci {
    pub fn new() -> Self {
        let img = std::env::var("SDCARD").ok().and_then(|p| std::fs::read(p).ok());
        let mut s = Sdhci {
            img,
            sysaddr: 0,
            blk: 0,
            arg: 0,
            trmode: 0,
            resp: [0; 4],
            hostpwr: 0,
            clk: 0,
            int_stat: 0,
            int_en: 0,
            sig_en: 0,
            rca: 0,
            app: false,
            selected: false,
            data: Vec::new(),
            pos: 0,
            blocks_left: 0,
            log: std::env::var("SDLOG").is_ok(),
        };
        s.reset_all();
        s
    }

    fn present(&self) -> bool {
        self.img.is_some()
    }

    fn reset_all(&mut self) {
        self.sysaddr = 0;
        self.blk = 0;
        self.arg = 0;
        self.trmode = 0;
        self.resp = [0; 4];
        self.hostpwr = 0;
        self.int_stat = if self.present() { INT_INSERT } else { 0 };
        self.int_en = 0;
        self.sig_en = 0;
        self.rca = 0;
        self.app = false;
        self.selected = false;
        self.data.clear();
        self.pos = 0;
        self.blocks_left = 0;
        // keep clk ctrl enable bits cleared
        self.clk &= 0x00ff_0000;
    }

    pub fn irq(&self) -> bool {
        self.int_stat & self.sig_en != 0
    }

    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x00 => self.sysaddr,
            0x04 => self.blk,
            0x08 => self.arg,
            0x0c => self.trmode,
            0x10 => self.resp[0],
            0x14 => self.resp[1],
            0x18 => self.resp[2],
            0x1c => self.resp[3],
            0x20 => {
                let mut v = 0u32;
                for i in 0..4 {
                    v |= (*self.data.get(self.pos + i).unwrap_or(&0) as u32) << (8 * i);
                }
                self.pos += 4;
                let blksz = ((self.blk & 0xfff) as usize).max(4);
                if !self.data.is_empty() && self.pos % blksz == 0 {
                    self.finish_block();
                }
                v
            }
            0x24 => {
                let mut v = 0;
                if self.present() {
                    v |= (1 << 16) | (1 << 17) | (1 << 18) | (1 << 19); // inserted, stable, CD level, not write-protected
                }
                if !self.data.is_empty() {
                    v |= 1 << 9; // read buffer enable
                }
                v
            }
            0x28 => self.hostpwr,
            0x2c => self.clk,
            0x30 => self.int_stat,
            0x34 => self.int_en,
            0x38 => self.sig_en,
            0x40 => 0x01e0_30b0 | (48 << 8), // capabilities: 3.3V, SDMA, 48 MHz base clock, 512B blocks
            0xfc => 0x0000_0001, // spec version 2.0
            _ => 0,
        }
    }

    /// Called after each 32-bit word of the buffer port is consumed: a block boundary raises BUF_RD or XFER_COMPLETE.
    fn finish_block(&mut self) {
        self.blocks_left = self.blocks_left.saturating_sub(1);
        if self.blocks_left == 0 {
            self.data.clear();
            self.pos = 0;
            self.int_stat |= INT_XFER;
        } else {
            self.int_stat |= INT_BUF_RD;
        }
    }

    /// Returns Some((addr, bytes)) when an SDMA transfer must be written to memory.
    pub fn write(&mut self, off: u32, size: u32, v: u32) -> Option<(u32, Vec<u8>)> {
        let cur = self.read_raw(off & !3);
        let sh = (off & 3) * 8;
        let mask = match size {
            1 => 0xffu32 << sh,
            2 => 0xffffu32 << sh,
            _ => 0xffff_ffff,
        };
        let w = if size == 4 { v } else { (cur & !mask) | ((v << sh) & mask) };
        self.write32(off & !3, w, size == 4 || (sh >= 16 && off & !3 == 0x0c))
    }

    fn read_raw(&self, off: u32) -> u32 {
        match off {
            0x00 => self.sysaddr,
            0x04 => self.blk,
            0x08 => self.arg,
            0x0c => self.trmode,
            0x28 => self.hostpwr,
            0x2c => self.clk,
            0x30 => self.int_stat,
            0x34 => self.int_en,
            0x38 => self.sig_en,
            _ => 0,
        }
    }

    fn write32(&mut self, off: u32, w: u32, full: bool) -> Option<(u32, Vec<u8>)> {
        match off {
            0x00 => self.sysaddr = w,
            0x04 => self.blk = w,
            0x08 => self.arg = w,
            0x0c => {
                self.trmode = w & 0xffff;
                let cmd = w >> 16;
                // the command is issued when the upper half (CMD register) is written
                if full {
                    return self.issue(cmd);
                }
            }
            0x28 => self.hostpwr = w,
            0x2c => {
                let rst = w >> 24;
                if rst & 1 != 0 {
                    self.reset_all();
                } else if rst & 6 != 0 {
                    self.data.clear();
                    self.pos = 0;
                    self.blocks_left = 0;
                }
                let mut c = w & 0x00ff_ffff;
                // internal clock stable follows internal clock enable
                c = (c & !2) | if c & 1 != 0 { 2 } else { 0 };
                self.clk = c;
            }
            0x30 => self.int_stat &= !w, // write-1-to-clear
            0x34 => self.int_en = w,
            0x38 => self.sig_en = w,
            _ => {}
        }
        None
    }

    fn sectors(&self) -> u64 {
        self.img.as_ref().map_or(0, |i| (i.len() / 512) as u64)
    }

    fn r1(&mut self) {
        let st = 0x0900 | if self.app { 0x20 } else { 0 };
        self.resp = [st, 0, 0, 0];
    }

    fn issue(&mut self, cmdreg: u32) -> Option<(u32, Vec<u8>)> {
        let idx = (cmdreg >> 8) & 0x3f;
        let arg = self.arg;
        let was_app = self.app;
        self.app = false;
        if self.log {
            eprintln!("[sd cmd{}{} arg={:08x} trmode={:04x}]", if was_app { "a" } else { "" }, idx, arg, self.trmode);
        }
        if !self.present() {
            return None; // no card: command never completes (driver times out)
        }
        let mut data: Option<(Vec<u8>, u32)> = None; // (bytes, blocks)
        match (was_app, idx) {
            (_, 0) => {
                self.selected = false;
                self.resp = [0; 4];
            }
            (false, 8) => self.resp = [arg & 0xfff, 0, 0, 0],
            (false, 55) => {
                self.app = true;
                self.r1();
                self.app = true;
            }
            (true, 41) => self.resp = [0xc0ff_8000, 0, 0, 0],
            (false, 2) => {
                // CID: manufacturer 0x03, OEM "SD", product "EMU", serial; CRC byte stripped by the controller
                let cid: u128 = 0x0353_4453_4d45_5530_0010_0000_1234_5600u128 >> 8;
                self.resp = [cid as u32, (cid >> 32) as u32, (cid >> 64) as u32, (cid >> 96) as u32];
            }
            (false, 3) => {
                self.rca = 0x1234;
                self.resp = [(self.rca << 16) | 0x0500, 0, 0, 0];
            }
            (false, 9) => {
                let c_size = (self.sectors() / 1024).saturating_sub(1) as u128;
                let csd: u128 = (1u128 << 126) | (0x0eu128 << 112) | (0x5au128 << 104) | (0x5bu128 << 96) | (0x59u128 << 84) | (c_size << 48) | (1 << 46) | (0x7fu128 << 39) | (0x0au128 << 32) | (0x40u128 << 24);
                let r = csd >> 8;
                self.resp = [r as u32, (r >> 32) as u32, (r >> 64) as u32, (r >> 96) as u32];
            }
            (false, 7) => {
                self.selected = (arg >> 16) == self.rca;
                self.r1();
            }
            (false, 13) | (false, 16) | (true, 6) | (false, 12) => self.r1(),
            (true, 51) => {
                self.r1();
                data = Some((vec![0x02, 0x35, 0x80, 0x00, 0, 0, 0, 0], 1));
            }
            (false, 17) | (false, 18) => {
                self.r1();
                let nblk = if idx == 17 { 1 } else { (self.blk >> 16).max(1) };
                let lba = arg as usize; // SDHC: block addressing
                let img = self.img.as_ref().unwrap();
                let start = lba * 512;
                let end = (start + nblk as usize * 512).min(img.len());
                let mut bytes = if start < img.len() { img[start..end].to_vec() } else { Vec::new() };
                bytes.resize(nblk as usize * 512, 0);
                data = Some((bytes, nblk));
            }
            _ => self.r1(),
        }
        self.int_stat |= INT_CMD;
        if let Some((bytes, nblk)) = data {
            if self.trmode & 1 != 0 {
                // SDMA: deliver straight to memory
                self.int_stat |= INT_XFER;
                if self.int_stat & INT_DMA != 0 { /* not raised: transfer fits in one go */ }
                return Some((self.sysaddr, bytes));
            }
            self.blocks_left = nblk;
            self.data = bytes;
            self.pos = 0;
            self.int_stat |= INT_BUF_RD;
            // keep only one block visible at a time
        }
        None
    }
}
