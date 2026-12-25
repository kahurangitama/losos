//! LCM bus + generic MIPI-DCS style (ST7789-like) 240x320 panel model.
pub const W: usize = 240;
pub const H: usize = 320;

pub struct Lcd {
    pub fb: Vec<u16>, // RGB565
    cmd: u8,
    params: Vec<u8>,
    rd_idx: usize,
    col: (usize, usize),
    row: (usize, usize),
    cx: usize,
    cy: usize,
    pub display_on: bool,
    pub sleeping: bool,
    pub dirty: bool,
    pub writes: u64,
}

impl Lcd {
    pub fn new() -> Self {
        Lcd {
            fb: vec![0; W * H],
            cmd: 0,
            params: Vec::new(),
            rd_idx: 0,
            col: (0, W - 1),
            row: (0, H - 1),
            cx: 0,
            cy: 0,
            display_on: false,
            sleeping: true,
            dirty: false,
            writes: 0,
        }
    }

    pub fn write_cmd(&mut self, c: u32) {
        self.cmd = c as u8;
        if std::env::var("LCMTRACE").is_ok() { eprintln!("[lcm cmd {:02x}]", c); } else if matches!(c, 0x10 | 0x11 | 0x28 | 0x29) && std::env::var("LCDLOG").is_ok() { eprintln!("[lcm cmd {:02x}]", c); }
        self.params.clear();
        self.rd_idx = 0;
        match self.cmd {
            0x11 => self.sleeping = false,
            0x10 => self.sleeping = true,
            0x29 => self.display_on = true,
            0x28 => self.display_on = false,
            0x2c => {
                self.cx = self.col.0;
                self.cy = self.row.0;
            }
            _ => {}
        }
    }

    pub fn write_data(&mut self, d: u32) {
        match self.cmd {
            0x2c | 0x3c => {
                if self.cy <= self.row.1 {
                    self.fb[self.cy.min(H - 1) * W + self.cx.min(W - 1)] = d as u16;
                    self.writes += 1;
                    self.dirty = true;
                }
                self.cx += 1;
                if self.cx > self.col.1 {
                    self.cx = self.col.0;
                    self.cy += 1;
                }
            }
            _ => {
                if std::env::var("LCMTRACE").is_ok() { eprintln!("[lcm data {:02x}]", d); }
                self.params.push(d as u8);
                let p = &self.params;
                match self.cmd {
                    0x2a if p.len() == 4 => {
                        self.col = ((((p[0] as usize) << 8) | p[1] as usize).min(W - 1), (((p[2] as usize) << 8) | p[3] as usize).min(W - 1))
                    }
                    0x2b if p.len() == 4 => {
                        self.row = ((((p[0] as usize) << 8) | p[1] as usize).min(H - 1), (((p[2] as usize) << 8) | p[3] as usize).min(H - 1))
                    }
                    _ => {}
                }
            }
        }
    }

    /// Push a pixel stream (used by LCDC DMA-style blits).
    pub fn pixel(&mut self, v: u16) {
        if self.cmd != 0x2c {
            self.cmd = 0x2c;
            self.start_pixels();
        }
        self.write_data(v as u32);
    }

    pub fn read_data(&mut self) -> u32 {
        let i = self.rd_idx;
        self.rd_idx += 1;
        // ST7789V identity
        let id: &[u8] = match self.cmd {
            0x04 => &[0x00, 0x85, 0x85, 0x52],
            0xd3 => &[0x00, 0x00, 0x77, 0x89],
            0xda => &[0x85],
            0xdb => &[0x85],
            0xdc => &[0x52],
            0x09 => &[0x00, 0x00, 0x61, 0x00, 0x00],
            _ => &[],
        };
        id.get(i).copied().unwrap_or(0) as u32
    }

    pub fn start_pixels(&mut self) {
        self.cx = self.col.0;
        self.cy = self.row.0;
    }
}
