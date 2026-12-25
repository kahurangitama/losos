//! Spreadtrum 2-wire (I2C) master at 0x86000000 with a fake camera sensor on the bus.
//! Command reg (+4): [15:8] data, bit0 int_ack, bit1 tx_ack, bit2 write, bit3 read, bit4 stop, bit5 start.
//! Commands complete instantly; the "interrupt" bit in +0 is always set (driver polls it).

pub struct I2c {
    data: u8,
    ack: bool, // true = NACK
    cmd: u32,
    after_start: bool,
    selected: bool,
    read_mode: bool,
    got_reg: bool,
    reg: u8,
    pub log: bool,
}

impl Default for I2c {
    fn default() -> Self {
        I2c { data: 0, ack: false, cmd: 0, after_start: false, selected: false, read_mode: false, got_reg: false, reg: 0, log: false }
    }
}

const SENSOR_ADDR: u8 = 0x6e; // 8-bit 0xdc/0xdd
/// ID registers of the stand-in sensor (expected by the firmware identify routine at 0x8516c: reg 0xfc=0x00, 0xfd=0x01)
fn sensor_reg(r: u8) -> u8 {
    if let Ok(e) = std::env::var("SENSOR_REGS") {
        for kv in e.split(',') {
            if let Some((k, v)) = kv.split_once('=') {
                if u8::from_str_radix(k, 16).ok() == Some(r) {
                    return u8::from_str_radix(v, 16).unwrap_or(0);
                }
            }
        }
        return 0;
    }
    match r {
        0xfc => 0x00,
        0xfd => 0x01,
        _ => 0,
    }
}

impl I2c {
    pub fn read(&self, off: u32, ctl: u32) -> u32 {
        match off {
            0 => (ctl | 1) & !2 | if self.ack { 2 } else { 0 },
            4 => ((self.data as u32) << 8) | (self.cmd & 0x7f) | if self.ack { 0x80 } else { 0 },
            _ => 0,
        }
    }

    pub fn write_cmd(&mut self, v: u32) {
        if v & 1 != 0 {
            return; // int_ack: only clears the interrupt, nothing executes
        }
        self.cmd = v & 0xff;
        let d = ((v >> 8) & 0xff) as u8;
        if v & 0x20 != 0 {
            self.after_start = true;
            self.selected = false;
        }
        if v & 4 != 0 {
            if self.after_start {
                self.after_start = false;
                self.selected = d >> 1 == SENSOR_ADDR;
                self.read_mode = d & 1 != 0;
                self.got_reg = false;
                self.ack = !self.selected;
            } else if self.selected {
                if !self.got_reg {
                    self.reg = d;
                    self.got_reg = true;
                }
                self.ack = false;
            } else {
                self.ack = true;
            }
        }
        if v & 8 != 0 {
            if self.selected {
                self.data = sensor_reg(self.reg);
                self.reg = self.reg.wrapping_add(1);
            } else {
                self.data = 0xff;
            }
            self.ack = false;
        }
        if v & 0x10 != 0 {
            self.selected = false;
            self.after_start = false;
        }
        if self.log {
            eprintln!("[i2c cmd={:x} data={:02x} sel={} ack_n={} rx={:02x}]", v, d, self.selected, self.ack, self.data);
        }
    }
}
