//! Game Boy sound: two pulse channels (one with sweep), wave, noise, frame sequencer. Mixed to mono.
//!
//! Timing is sample-driven: for each output sample the channels advance by the CPU dots between samples and are
//! then point-sampled (cheap; high notes alias a little). Length, envelope and sweep follow the 512 Hz sequencer.

const DUTY: [u8; 4] = [0b0000_0001, 0b1000_0001, 0b1000_0111, 0b0111_1110];
const BUF: usize = 2048;

#[derive(Clone, Copy)]
struct Square {
    on: bool,
    dac: bool,
    duty: u8,
    pos: u8,
    timer: i32,
    freq: u16,
    len: u16,
    len_en: bool,
    vol: u8,
    env_init: u8,
    env_up: bool,
    env_period: u8,
    env_timer: u8,
    // sweep (channel 1 only)
    sw_period: u8,
    sw_down: bool,
    sw_shift: u8,
    sw_timer: u8,
    sw_on: bool,
    shadow: u16,
}

impl Square {
    const fn new() -> Self {
        Square {
            on: false,
            dac: false,
            duty: 0,
            pos: 0,
            timer: 0,
            freq: 0,
            len: 0,
            len_en: false,
            vol: 0,
            env_init: 0,
            env_up: false,
            env_period: 0,
            env_timer: 0,
            sw_period: 0,
            sw_down: false,
            sw_shift: 0,
            sw_timer: 0,
            sw_on: false,
            shadow: 0,
        }
    }
    fn period(&self) -> i32 {
        (2048 - self.freq as i32) * 4
    }
    fn sweep_calc(&mut self) -> u16 {
        let d = self.shadow >> self.sw_shift;
        let n = if self.sw_down { self.shadow.wrapping_sub(d) } else { self.shadow + d };
        if n > 2047 && !self.sw_down {
            self.on = false;
        }
        n
    }
    fn trigger(&mut self, has_sweep: bool) {
        self.on = self.dac;
        if self.len == 0 {
            self.len = 64;
        }
        self.timer = self.period();
        self.env_timer = if self.env_period == 0 { 8 } else { self.env_period };
        self.vol = self.env_init;
        if has_sweep {
            self.shadow = self.freq;
            self.sw_timer = if self.sw_period == 0 { 8 } else { self.sw_period };
            self.sw_on = self.sw_period != 0 || self.sw_shift != 0;
            if self.sw_shift != 0 {
                self.sweep_calc();
            }
        }
    }
    fn advance(&mut self, d: i32) {
        self.timer -= d;
        if self.timer <= 0 {
            let p = self.period();
            let steps = (-self.timer) / p + 1;
            self.timer += steps * p;
            self.pos = (self.pos + steps as u8) & 7;
        }
    }
    fn clock_len(&mut self) {
        if self.len_en && self.len > 0 {
            self.len -= 1;
            if self.len == 0 {
                self.on = false;
            }
        }
    }
    fn clock_env(&mut self) {
        if self.env_period != 0 {
            self.env_timer = self.env_timer.saturating_sub(1);
            if self.env_timer == 0 {
                self.env_timer = self.env_period;
                if self.env_up && self.vol < 15 {
                    self.vol += 1;
                } else if !self.env_up && self.vol > 0 {
                    self.vol -= 1;
                }
            }
        }
    }
    fn clock_sweep(&mut self) {
        self.sw_timer = self.sw_timer.saturating_sub(1);
        if self.sw_timer == 0 {
            self.sw_timer = if self.sw_period == 0 { 8 } else { self.sw_period };
            if self.sw_on && self.sw_period != 0 {
                let n = self.sweep_calc();
                if n <= 2047 && self.sw_shift != 0 {
                    self.shadow = n;
                    self.freq = n;
                    self.sweep_calc();
                }
            }
        }
    }
}

pub(crate) struct Apu {
    on: bool,
    regs: [u8; 0x30],
    sq: [Square; 2],
    // wave
    w_on: bool,
    w_dac: bool,
    w_freq: u16,
    w_len: u16,
    w_len_en: bool,
    w_vol: u8,
    w_pos: u8,
    w_timer: i32,
    wave: [u8; 16],
    // noise
    n_on: bool,
    n_dac: bool,
    n_len: u16,
    n_len_en: bool,
    n_vol: u8,
    n_env_init: u8,
    n_env_up: bool,
    n_env_period: u8,
    n_env_timer: u8,
    n_shift: u8,
    n_width: bool,
    n_div: u8,
    n_lfsr: u16,
    n_timer: i32,
    nr50: u8,
    nr51: u8,
    fs_acc: u32,
    fs_step: u8,
    // output
    rate: u32,
    period_fp: u32,
    step_dots: i32,
    budget_fp: u32,
    buf: [i16; BUF],
    rd: u16,
    wr: u16,
}

const READ_MASK: [u8; 0x30] = [
    0x80, 0x3f, 0x00, 0xff, 0xbf, // NR10-14
    0xff, 0x3f, 0x00, 0xff, 0xbf, // NR20-24 (NR20 unused)
    0x7f, 0xff, 0x9f, 0xff, 0xbf, // NR30-34
    0xff, 0xff, 0x00, 0x00, 0xbf, // NR40-44 (NR40 unused)
    0x00, 0x00, 0x70, // NR50-52
    0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, // unused 0x17..0x1f
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // wave RAM (handled apart)
];

impl Apu {
    pub(crate) fn reset_boot(&mut self) {
        // boot ROM state: sound on, channel 1 configured for the startup beep but silent
        self.on = true;
        self.nr50 = 0x77;
        self.nr51 = 0xf3;
        self.regs[0x14] = 0x77;
        self.regs[0x15] = 0xf3;
        self.regs[0x16] = 0xf1;
        self.sq[0].duty = 2;
        self.n_lfsr = 0x7fff;
        self.sq[1].duty = 0;
        // default wave RAM pattern
        for i in 0..16 {
            self.wave[i] = if i & 1 == 0 { 0x00 } else { 0xff };
        }
    }

    pub(crate) fn set_rate(&mut self, rate: u32) {
        self.rate = rate;
        self.budget_fp = 0;
        self.rd = 0;
        self.wr = 0;
        if rate != 0 {
            self.period_fp = (((4_194_304u64) << 8) / rate as u64) as u32;
            self.step_dots = (self.period_fp >> 8) as i32;
        }
    }

    pub(crate) fn drain(&mut self, out: &mut [i16]) -> usize {
        let mut n = 0;
        while n < out.len() && self.rd != self.wr {
            out[n] = self.buf[(self.rd as usize) % BUF];
            self.rd = self.rd.wrapping_add(1);
            n += 1;
        }
        n
    }

    pub(crate) fn run(&mut self, dots: u32) {
        if !self.on {
            // keep the sequencer position meaningless but output silence
            if self.rate != 0 {
                self.silence(dots);
            }
            return;
        }
        if self.rate == 0 {
            self.fs_acc += dots;
            while self.fs_acc >= 8192 {
                self.fs_acc -= 8192;
                self.fs_clock();
            }
            return;
        }
        self.budget_fp += dots << 8;
        while self.budget_fp >= self.period_fp {
            self.budget_fp -= self.period_fp;
            self.advance(self.step_dots);
            let s = self.mix();
            self.push(s);
        }
    }

    fn silence(&mut self, dots: u32) {
        self.budget_fp += dots << 8;
        while self.budget_fp >= self.period_fp {
            self.budget_fp -= self.period_fp;
            self.push(0);
        }
    }

    fn push(&mut self, s: i16) {
        // drop the oldest sample when the host is not draining
        if self.wr.wrapping_sub(self.rd) as usize >= BUF {
            self.rd = self.rd.wrapping_add(1);
        }
        self.buf[(self.wr as usize) % BUF] = s;
        self.wr = self.wr.wrapping_add(1);
    }

    fn advance(&mut self, d: i32) {
        self.fs_acc += d as u32;
        if self.fs_acc >= 8192 {
            self.fs_acc -= 8192;
            self.fs_clock();
        }
        for s in self.sq.iter_mut() {
            if s.on {
                s.advance(d);
            }
        }
        if self.w_on {
            self.w_timer -= d;
            if self.w_timer <= 0 {
                let p = (2048 - self.w_freq as i32) * 2;
                let steps = (-self.w_timer) / p + 1;
                self.w_timer += steps * p;
                self.w_pos = ((self.w_pos as i32 + steps) & 31) as u8;
            }
        }
        if self.n_on {
            self.n_timer -= d;
            if self.n_timer <= 0 {
                let p = self.noise_period();
                let steps = (-self.n_timer) / p + 1;
                self.n_timer += steps * p;
                for _ in 0..steps.min(64) {
                    let x = (self.n_lfsr ^ (self.n_lfsr >> 1)) & 1;
                    self.n_lfsr = (self.n_lfsr >> 1) | (x << 14);
                    if self.n_width {
                        self.n_lfsr = (self.n_lfsr & !0x40) | (x << 6);
                    }
                }
            }
        }
    }

    fn noise_period(&self) -> i32 {
        let div = if self.n_div == 0 { 8 } else { self.n_div as i32 * 16 };
        div << self.n_shift.min(14)
    }

    fn fs_clock(&mut self) {
        let st = self.fs_step;
        self.fs_step = (st + 1) & 7;
        if st & 1 == 0 {
            self.sq[0].clock_len();
            self.sq[1].clock_len();
            if self.w_len_en && self.w_len > 0 {
                self.w_len -= 1;
                if self.w_len == 0 {
                    self.w_on = false;
                }
            }
            if self.n_len_en && self.n_len > 0 {
                self.n_len -= 1;
                if self.n_len == 0 {
                    self.n_on = false;
                }
            }
        }
        if st == 2 || st == 6 {
            self.sq[0].clock_sweep();
        }
        if st == 7 {
            self.sq[0].clock_env();
            self.sq[1].clock_env();
            if self.n_env_period != 0 {
                self.n_env_timer = self.n_env_timer.saturating_sub(1);
                if self.n_env_timer == 0 {
                    self.n_env_timer = self.n_env_period;
                    if self.n_env_up && self.n_vol < 15 {
                        self.n_vol += 1;
                    } else if !self.n_env_up && self.n_vol > 0 {
                        self.n_vol -= 1;
                    }
                }
            }
        }
    }

    fn mix(&mut self) -> i16 {
        // each channel: -15..15 centred, 0 when silent
        let mut ch = [0i32; 4];
        for i in 0..2 {
            let s = &self.sq[i];
            if s.on {
                let hi = (DUTY[s.duty as usize] >> (7 - s.pos)) & 1 != 0;
                ch[i] = if hi { s.vol as i32 } else { -(s.vol as i32) };
            }
        }
        if self.w_on {
            let b = self.wave[(self.w_pos >> 1) as usize];
            let n = if self.w_pos & 1 == 0 { b >> 4 } else { b & 0xf };
            let sh = match self.w_vol {
                0 => 4,
                1 => 0,
                2 => 1,
                _ => 2,
            };
            ch[2] = ((n >> sh) as i32) * 2 - 15;
            if self.w_vol == 0 {
                ch[2] = 0;
            }
        }
        if self.n_on {
            ch[3] = if self.n_lfsr & 1 == 0 { self.n_vol as i32 } else { -(self.n_vol as i32) };
        }
        let (mut l, mut r) = (0i32, 0i32);
        for i in 0..4 {
            if self.nr51 & (0x10 << i) != 0 {
                l += ch[i];
            }
            if self.nr51 & (1 << i) != 0 {
                r += ch[i];
            }
        }
        let lv = ((self.nr50 >> 4) & 7) as i32 + 1;
        let rv = (self.nr50 & 7) as i32 + 1;
        let v = (l * lv + r * rv) * 16; // max 60*8*2*16 = 15360
        v.clamp(-32768, 32767) as i16
    }

    // ------------------------------------------------------------------------------------------------ registers

    pub(crate) fn read(&self, a: u8) -> u8 {
        let i = (a - 0x10) as usize;
        if a >= 0x30 {
            return self.wave[(a - 0x30) as usize];
        }
        if a == 0x26 {
            return 0x70
                | if self.on { 0x80 } else { 0 }
                | self.sq[0].on as u8
                | (self.sq[1].on as u8) << 1
                | (self.w_on as u8) << 2
                | (self.n_on as u8) << 3;
        }
        self.regs[i] | READ_MASK[i]
    }

    pub(crate) fn write(&mut self, a: u8, v: u8) {
        if a >= 0x30 {
            self.wave[(a - 0x30) as usize] = v;
            return;
        }
        if a == 0x26 {
            let on = v & 0x80 != 0;
            if self.on && !on {
                for r in &mut self.regs[..0x16] {
                    *r = 0;
                }
                let keep = self.wave;
                self.sq = [Square::new(); 2];
                self.w_on = false;
                self.w_dac = false;
                self.w_len_en = false;
                self.n_on = false;
                self.n_dac = false;
                self.n_len_en = false;
                self.nr50 = 0;
                self.nr51 = 0;
                self.wave = keep;
            } else if !self.on && on {
                self.fs_step = 0;
                self.fs_acc = 0;
            }
            self.on = on;
            return;
        }
        if !self.on {
            return;
        }
        let i = (a - 0x10) as usize;
        self.regs[i] = v;
        match a {
            0x10 => {
                let s = &mut self.sq[0];
                s.sw_period = (v >> 4) & 7;
                s.sw_down = v & 8 != 0;
                s.sw_shift = v & 7;
            }
            0x11 | 0x16 => {
                let s = &mut self.sq[(a == 0x16) as usize];
                s.duty = v >> 6;
                s.len = 64 - (v & 0x3f) as u16;
            }
            0x12 | 0x17 => {
                let s = &mut self.sq[(a == 0x17) as usize];
                s.env_init = v >> 4;
                s.env_up = v & 8 != 0;
                s.env_period = v & 7;
                s.dac = v & 0xf8 != 0;
                if !s.dac {
                    s.on = false;
                }
            }
            0x13 | 0x18 => {
                let s = &mut self.sq[(a == 0x18) as usize];
                s.freq = (s.freq & 0x700) | v as u16;
            }
            0x14 | 0x19 => {
                let ch = (a == 0x19) as usize;
                let s = &mut self.sq[ch];
                s.freq = (s.freq & 0xff) | ((v as u16 & 7) << 8);
                s.len_en = v & 0x40 != 0;
                if v & 0x80 != 0 {
                    s.trigger(ch == 0);
                }
            }
            0x1a => {
                self.w_dac = v & 0x80 != 0;
                if !self.w_dac {
                    self.w_on = false;
                }
            }
            0x1b => self.w_len = 256 - v as u16,
            0x1c => self.w_vol = (v >> 5) & 3,
            0x1d => self.w_freq = (self.w_freq & 0x700) | v as u16,
            0x1e => {
                self.w_freq = (self.w_freq & 0xff) | ((v as u16 & 7) << 8);
                self.w_len_en = v & 0x40 != 0;
                if v & 0x80 != 0 {
                    self.w_on = self.w_dac;
                    if self.w_len == 0 {
                        self.w_len = 256;
                    }
                    self.w_timer = (2048 - self.w_freq as i32) * 2;
                    self.w_pos = 0;
                }
            }
            0x20 => self.n_len = 64 - (v & 0x3f) as u16,
            0x21 => {
                self.n_env_init = v >> 4;
                self.n_env_up = v & 8 != 0;
                self.n_env_period = v & 7;
                self.n_dac = v & 0xf8 != 0;
                if !self.n_dac {
                    self.n_on = false;
                }
            }
            0x22 => {
                self.n_shift = v >> 4;
                self.n_width = v & 8 != 0;
                self.n_div = v & 7;
            }
            0x23 => {
                self.n_len_en = v & 0x40 != 0;
                if v & 0x80 != 0 {
                    self.n_on = self.n_dac;
                    if self.n_len == 0 {
                        self.n_len = 64;
                    }
                    self.n_timer = self.noise_period();
                    self.n_env_timer = if self.n_env_period == 0 { 8 } else { self.n_env_period };
                    self.n_vol = self.n_env_init;
                    self.n_lfsr = 0x7fff;
                }
            }
            0x24 => self.nr50 = v,
            0x25 => self.nr51 = v,
            _ => {}
        }
    }
}
