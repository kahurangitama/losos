//! SFC: Spreadtrum serial-flash controller (0x20A00000) with a SPI-NOR chip model.
//! Software drives the chip through 12 command buffers + 3 type-info registers.

pub struct Sfc {
    pub reg: [u32; 0x100], // 0x20A00000..+0x400 (word indexed)
    pub int_raw: bool,
    wel: bool,
    status: u8,
    pub dirty: bool,
    pub jedec: [u8; 3],
    pub log: bool,
}

impl Sfc {
    pub fn new() -> Sfc {
        Sfc { reg: [0; 0x100], int_raw: false, wel: false, status: 0, dirty: false, jedec: [0xc8, 0x40, 0x16], log: std::env::var("SFCLOG").is_ok() }
    }

    pub fn read(&mut self, off: u32) -> u32 {
        match off {
            0x10 => (self.int_raw as u32) | 2,
            0x208 => self.int_raw as u32,
            0x20c => self.int_raw as u32 & self.reg[0x204 / 4],
            _ => self.reg[(off as usize / 4) & 0xff],
        }
    }

    pub fn write(&mut self, off: u32, v: u32, flash: &mut [u8]) {
        match off {
            0x04 => {
                if v & 1 != 0 {
                    self.run(flash);
                }
            }
            0x08 => {
                if v & 1 != 0 {
                    for i in 0..3 {
                        self.reg[0x70 / 4 + i] = 0;
                    }
                }
            }
            0x0c => {
                if v & 3 != 0 {
                    self.int_raw = false;
                }
            }
            0x10 | 0x208 | 0x20c => {}
            _ => self.reg[(off as usize / 4) & 0xff] = v,
        }
    }

    fn run(&mut self, flash: &mut [u8]) {
        let mut tx: Vec<u8> = Vec::new();
        let mut reads: Vec<(usize, usize, bool)> = Vec::new(); // (buf index, nbytes, msb-first)
        for i in 0..12usize {
            let ti = self.reg[0x70 / 4 + i / 4] >> ((i % 4) * 8);
            if ti & 1 == 0 {
                continue;
            }
            let n = ((ti >> 3) & 3) as usize + 1;
            let op = (ti >> 5) & 3;
            let rev = ti & 0x80 != 0;
            let word = self.reg[0x40 / 4 + i];
            match op {
                0 => {
                    let b = word.to_le_bytes();
                    if rev {
                        for k in (0..n).rev() {
                            tx.push(b[k]);
                        }
                    } else {
                        for k in 0..n {
                            tx.push(b[k]);
                        }
                    }
                }
                1 => reads.push((i, n, rev)),
                _ => {}
            }
        }
        let cmd = tx.first().copied().unwrap_or(0);
        if self.log {
            eprintln!("[sfc cmd tx={:02x?} reads={:?}]", tx, reads);
        }
        if !reads.is_empty() {
            let total: usize = reads.iter().map(|r| r.1).sum();
            let data = self.respond(cmd, &tx, total, flash);
            let mut pos = 0;
            for (i, n, rev) in reads {
                let mut w = 0u32;
                for k in 0..n {
                    let b = *data.get(pos + k).unwrap_or(&0xff) as u32;
                    if rev {
                        w |= b << (8 * k);
                    } else {
                        w |= b << (24 - 8 * k);
                    }
                }
                pos += n;
                if self.log {
                    eprintln!("[sfc  -> buf{} = {:08x}]", i, w);
                }
                self.reg[0x40 / 4 + i] = w;
            }
        } else if !tx.is_empty() {
            self.exec(cmd, &tx, flash);
        }
        self.int_raw = true;
    }

    fn respond(&mut self, cmd: u8, tx: &[u8], n: usize, flash: &[u8]) -> Vec<u8> {
        match cmd {
            0x9f => {
                let mut v = self.jedec.to_vec();
                v.resize(n, 0);
                v
            }
            0x05 => vec![self.status | if self.wel { 2 } else { 0 }; n],
            0x35 | 0x15 => vec![0; n],
            0x90 => vec![self.jedec[0], self.jedec[2]],
            0xab => vec![self.jedec[2]; n],
            0x03 | 0x0b | 0x3b | 0x6b | 0xeb | 0xbb => {
                let a = if tx.len() >= 4 { ((tx[1] as usize) << 16) | ((tx[2] as usize) << 8) | tx[3] as usize } else { 0 };
                (0..n).map(|k| *flash.get(a + k).unwrap_or(&0xff)).collect()
            }
            _ => vec![0xff; n],
        }
    }

    fn exec(&mut self, cmd: u8, tx: &[u8], flash: &mut [u8]) {
        let addr = if tx.len() >= 4 { ((tx[1] as usize) << 16) | ((tx[2] as usize) << 8) | tx[3] as usize } else { 0 };
        match cmd {
            0x06 => self.wel = true,
            0x04 => self.wel = false,
            0x01 | 0x31 => {
                if let Some(&b) = tx.get(1) {
                    if cmd == 0x01 {
                        self.status = b & 0xfc;
                    }
                }
                self.wel = false;
            }
            0x20 | 0x52 | 0xd8 => {
                if self.wel {
                    let sz = match cmd {
                        0x20 => 0x1000,
                        0x52 => 0x8000,
                        _ => 0x10000,
                    };
                    let a = addr & !(sz - 1) & (flash.len() - 1);
                    for b in &mut flash[a..a + sz] {
                        *b = 0xff;
                    }
                    self.dirty = true;
                }
                self.wel = false;
            }
            0xc7 | 0x60 => {
                if self.wel {
                    flash.fill(0xff);
                    self.dirty = true;
                }
                self.wel = false;
            }
            0x02 | 0x32 | 0x38 => {
                if self.wel && tx.len() > 4 {
                    // page program: wraps within 256-byte page
                    let page = addr & !0xff;
                    let mut o = addr & 0xff;
                    for &b in &tx[4..] {
                        let a = (page + o) & (flash.len() - 1);
                        flash[a] &= b;
                        o = (o + 1) & 0xff;
                    }
                    self.dirty = true;
                }
                self.wel = false;
            }
            _ => {}
        }
    }
}
