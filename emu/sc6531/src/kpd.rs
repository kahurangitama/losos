//! Keypad controller at 0x87000000 (up to 4 simultaneous keys, matrix idx = a*5+b).
#[derive(Default)]
pub struct Kpd {
    pub ctrl: u32,
    pub int_en: u32,
    pub raw: u32,
    slots: [Option<usize>; 4],
    status: u32,
    freeable: [bool; 4],
}

impl Kpd {
    fn refresh(&mut self) {
        let mut st = 0u32;
        for (s, k) in self.slots.iter().enumerate() {
            if let Some(i) = k {
                let (a, b) = ((i / 5) as u32, (i % 5) as u32);
                st |= (a | (b << 4)) << (8 * s);
            }
        }
        self.status = st;
    }
    pub fn press(&mut self, idx: usize) {
        for s in 0..4 {
            if self.freeable[s] {
                self.slots[s] = None;
                self.freeable[s] = false;
            }
        }
        if let Some(s) = self.slots.iter().position(|s| s.is_none()) {
            self.slots[s] = Some(idx);
            self.refresh();
            self.raw |= 1 << s;
        }
    }
    pub fn release(&mut self, idx: usize) {
        if let Some(s) = self.slots.iter().position(|s| *s == Some(idx)) {
            self.raw |= 1 << (4 + s);
        }
    }
    pub fn read(&self, off: u32) -> u32 {
        match off {
            0x00 => self.ctrl,
            0x04 => self.int_en,
            0x08 => self.raw & 0xff,
            0x0c => self.raw & self.int_en,
            0x2c => self.status,
            _ => 0,
        }
    }
    pub fn write(&mut self, off: u32, v: u32) {
        match off {
            0x00 => self.ctrl = v,
            0x04 => self.int_en = v,
            0x10 => {
                // clear (slot data stays readable until the slot is reused)
                for s in 0..4 {
                    if v & (1 << (4 + s)) != 0 && self.raw & (1 << (4 + s)) != 0 {
                        self.freeable[s] = true;
                    }
                }
                self.raw &= !v;
            }
            _ => {}
        }
    }
    pub fn irq(&self) -> bool {
        self.raw & self.int_en != 0
    }
}
