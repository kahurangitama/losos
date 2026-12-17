//! NES APU (2A03): 2 pulse, triangle, noise and DMC channels, frame counter, non-linear mixer.
//!
//! Audio is rendered *lazily*: the CPU core reports how many cycles it has run (`run`), and whole output
//! samples are produced from the channel state at that point, advancing every channel timer analytically (no
//! per-CPU-cycle work, no floating point at run time, no division in the common case). Register writes take
//! effect immediately, so timing is accurate to one scanline (~114 cycles), well below what is audible.
//!
//! Not modelled: frame/DMC IRQs reaching the CPU (the flags are visible in $4015), DMC DMA cycle stealing,
//! per-channel anti-aliasing (output is point-sampled; very high pulse notes alias a little).

const NTSC_HZ: u32 = 1_789_773;
const PAL_HZ: u32 = 1_662_607;

const LEN: [u8; 32] = [
    10, 254, 20, 2, 40, 4, 80, 6, 160, 8, 60, 10, 14, 12, 26, 14, 12, 16, 24, 18, 48, 20, 96, 22, 192, 24, 72, 26, 16, 28, 32, 30,
];
const DUTY: [[u8; 8]; 4] = [[0, 1, 0, 0, 0, 0, 0, 0], [0, 1, 1, 0, 0, 0, 0, 0], [0, 1, 1, 1, 1, 0, 0, 0], [1, 0, 0, 1, 1, 1, 1, 1]];
const TRI: [u8; 32] = [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
const NOISE_PERIOD: [u16; 16] = [4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068];
const DMC_RATE: [u16; 16] = [428, 380, 340, 320, 286, 254, 226, 214, 190, 160, 142, 128, 106, 84, 72, 54];

/// Frame-counter step times in CPU cycles since the last $4017 write, and the sequence length.
const FC_NTSC4: [u32; 4] = [7457, 14913, 22371, 29829];
const FC_NTSC5: [u32; 5] = [7457, 14913, 22371, 29829, 37281];
const FC_PAL4: [u32; 4] = [8313, 16627, 24939, 33253];
const FC_PAL5: [u32; 5] = [8313, 16627, 24939, 33253, 41565];

/// Mixer scale: 1.0 of the NES' unsigned output = `SCALE`. After DC removal the swing is about +-SCALE/2.
const SCALE: f64 = 36000.0;

const PULSE_TBL: [u16; 31] = {
    let mut t = [0u16; 31];
    let mut i = 1;
    while i < 31 {
        t[i] = (95.88 / (8128.0 / i as f64 + 100.0) * SCALE + 0.5) as u16;
        i += 1;
    }
    t
};
const TND_TBL: [u16; 203] = {
    let mut t = [0u16; 203];
    let mut i = 1;
    while i < 203 {
        t[i] = (159.79 / (100.0 + 1.0 / (i as f64 / 22638.0)) * SCALE + 0.5) as u16;
        i += 1;
    }
    t
};

/// Output queue (samples). One frame is ~370 samples at 22 kHz.
const RING: usize = 2048;

/// Number of `period`-cycle steps contained in `*acc` cycles (the remainder stays in `*acc`).
#[inline(always)]
fn steps(acc: &mut u32, period: u32) -> u32 {
    if *acc < period {
        return 0;
    }
    if *acc < period * 4 {
        let mut k = 0;
        while *acc >= period {
            *acc -= period;
            k += 1;
        }
        k
    } else {
        let k = *acc / period;
        *acc -= k * period;
        k
    }
}

#[derive(Clone, Copy)]
struct Envelope {
    start: bool,
    div: u8,
    decay: u8,
    vol: u8, // period / constant volume
    constant: bool,
    halt: bool, // also the length-counter halt / loop flag
}

impl Envelope {
    fn clock(&mut self) {
        if self.start {
            self.start = false;
            self.decay = 15;
            self.div = self.vol;
        } else if self.div == 0 {
            self.div = self.vol;
            if self.decay > 0 {
                self.decay -= 1;
            } else if self.halt {
                self.decay = 15;
            }
        } else {
            self.div -= 1;
        }
    }
    fn volume(&self) -> u8 {
        if self.constant {
            self.vol
        } else {
            self.decay
        }
    }
}

#[derive(Clone, Copy)]
struct Pulse {
    env: Envelope,
    duty: u8,
    phase: u8,
    timer: u16,
    acc: u32,
    len: u8,
    enabled: bool,
    ones_complement: bool, // pulse 1 subtracts one more when sweeping down
    sweep_en: bool,
    sweep_period: u8,
    sweep_neg: bool,
    sweep_shift: u8,
    sweep_reload: bool,
    sweep_div: u8,
}

impl Pulse {
    fn target(&self) -> i32 {
        let ch = (self.timer >> self.sweep_shift) as i32;
        if self.sweep_neg {
            self.timer as i32 - ch - self.ones_complement as i32
        } else {
            self.timer as i32 + ch
        }
    }
    fn muted(&self) -> bool {
        self.timer < 8 || self.target() > 0x7ff
    }
    fn clock_sweep(&mut self) {
        if self.sweep_div == 0 && self.sweep_en && self.sweep_shift != 0 && !self.muted() {
            self.timer = self.target() as u16;
        }
        if self.sweep_div == 0 || self.sweep_reload {
            self.sweep_div = self.sweep_period;
            self.sweep_reload = false;
        } else {
            self.sweep_div -= 1;
        }
    }
    fn clock_length(&mut self) {
        if !self.env.halt && self.len > 0 {
            self.len -= 1;
        }
    }
    fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => {
                self.duty = v >> 6;
                self.env.halt = v & 0x20 != 0;
                self.env.constant = v & 0x10 != 0;
                self.env.vol = v & 15;
            }
            1 => {
                self.sweep_en = v & 0x80 != 0;
                self.sweep_period = (v >> 4) & 7;
                self.sweep_neg = v & 8 != 0;
                self.sweep_shift = v & 7;
                self.sweep_reload = true;
            }
            2 => self.timer = (self.timer & 0x700) | v as u16,
            _ => {
                self.timer = (self.timer & 0xff) | ((v as u16 & 7) << 8);
                if self.enabled {
                    self.len = LEN[(v >> 3) as usize];
                }
                self.phase = 0;
                self.env.start = true;
            }
        }
    }
    #[inline(always)]
    fn advance(&mut self, cycles: u32) {
        self.acc += cycles;
        let k = steps(&mut self.acc, (self.timer as u32 + 1) * 2);
        self.phase = (self.phase.wrapping_add(k as u8)) & 7;
    }
    #[inline(always)]
    fn out(&self) -> u8 {
        if !self.enabled || self.len == 0 || self.muted() || DUTY[self.duty as usize][self.phase as usize] == 0 {
            0
        } else {
            self.env.volume()
        }
    }
}

#[derive(Clone, Copy)]
struct Triangle {
    control: bool, // length halt + linear-counter control
    reload_val: u8,
    reload: bool,
    linear: u8,
    timer: u16,
    acc: u32,
    phase: u8,
    len: u8,
    enabled: bool,
}

impl Triangle {
    fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => {
                self.control = v & 0x80 != 0;
                self.reload_val = v & 0x7f;
            }
            2 => self.timer = (self.timer & 0x700) | v as u16,
            3 => {
                self.timer = (self.timer & 0xff) | ((v as u16 & 7) << 8);
                if self.enabled {
                    self.len = LEN[(v >> 3) as usize];
                }
                self.reload = true;
            }
            _ => {}
        }
    }
    fn clock_linear(&mut self) {
        if self.reload {
            self.linear = self.reload_val;
        } else if self.linear > 0 {
            self.linear -= 1;
        }
        if !self.control {
            self.reload = false;
        }
    }
    fn clock_length(&mut self) {
        if !self.control && self.len > 0 {
            self.len -= 1;
        }
    }
    #[inline(always)]
    fn advance(&mut self, cycles: u32) {
        if self.len == 0 || self.linear == 0 {
            self.acc = 0; // sequencer halted: output holds
            return;
        }
        self.acc += cycles;
        let k = steps(&mut self.acc, self.timer as u32 + 1);
        self.phase = (self.phase.wrapping_add(k as u8)) & 31;
    }
    #[inline(always)]
    fn out(&self) -> u8 {
        if self.timer < 2 {
            return 7; // ultrasonic: the real DAC averages this to the middle
        }
        TRI[self.phase as usize]
    }
}

#[derive(Clone, Copy)]
struct Noise {
    env: Envelope,
    short: bool,
    period: u16,
    acc: u32,
    lfsr: u16,
    len: u8,
    enabled: bool,
}

impl Noise {
    fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => {
                self.env.halt = v & 0x20 != 0;
                self.env.constant = v & 0x10 != 0;
                self.env.vol = v & 15;
            }
            2 => {
                self.short = v & 0x80 != 0;
                self.period = NOISE_PERIOD[(v & 15) as usize];
            }
            3 => {
                if self.enabled {
                    self.len = LEN[(v >> 3) as usize];
                }
                self.env.start = true;
            }
            _ => {}
        }
    }
    fn clock_length(&mut self) {
        if !self.env.halt && self.len > 0 {
            self.len -= 1;
        }
    }
    #[inline(always)]
    fn advance(&mut self, cycles: u32) {
        self.acc += cycles;
        let k = steps(&mut self.acc, self.period.max(4) as u32).min(64);
        for _ in 0..k {
            let fb = (self.lfsr & 1) ^ ((self.lfsr >> if self.short { 6 } else { 1 }) & 1);
            self.lfsr = (self.lfsr >> 1) | (fb << 14);
        }
    }
    #[inline(always)]
    fn out(&self) -> u8 {
        if !self.enabled || self.len == 0 || self.lfsr & 1 != 0 {
            0
        } else {
            self.env.volume()
        }
    }
}

#[derive(Clone, Copy)]
struct Dmc {
    irq_en: bool,
    looping: bool,
    period: u16,
    acc: u32,
    out: u8,
    addr: u16,
    length: u16,
    cur_addr: u16,
    remaining: u16,
    buf: u8,
    buf_full: bool,
    shift: u8,
    bits: u8,
    silent: bool,
    irq: bool,
}

impl Dmc {
    fn write(&mut self, reg: u16, v: u8) {
        match reg & 3 {
            0 => {
                self.irq_en = v & 0x80 != 0;
                self.looping = v & 0x40 != 0;
                self.period = DMC_RATE[(v & 15) as usize];
                if !self.irq_en {
                    self.irq = false;
                }
            }
            1 => self.out = v & 0x7f,
            2 => self.addr = 0xc000 | ((v as u16) << 6),
            _ => self.length = ((v as u16) << 4) | 1,
        }
    }
    fn restart(&mut self) {
        self.cur_addr = self.addr;
        self.remaining = self.length;
    }
    /// Fetch the next sample byte into the buffer if it is empty.
    fn fill(&mut self, prg: &[*const u8; 4]) {
        if self.buf_full || self.remaining == 0 {
            return;
        }
        let a = self.cur_addr;
        self.buf = if a >= 0x8000 { unsafe { *prg[((a >> 13) & 3) as usize].add((a & 0x1fff) as usize) } } else { 0 };
        self.buf_full = true;
        self.cur_addr = if a == 0xffff { 0x8000 } else { a + 1 };
        self.remaining -= 1;
        if self.remaining == 0 {
            if self.looping {
                self.restart();
            } else if self.irq_en {
                self.irq = true;
            }
        }
    }
    fn advance(&mut self, cycles: u32, prg: &[*const u8; 4]) {
        if self.period == 0 {
            return;
        }
        self.acc += cycles;
        let k = steps(&mut self.acc, self.period as u32);
        for _ in 0..k {
            if !self.silent {
                if self.shift & 1 != 0 {
                    if self.out <= 125 {
                        self.out += 2;
                    }
                } else if self.out >= 2 {
                    self.out -= 2;
                }
                self.shift >>= 1;
            }
            if self.bits == 0 {
                self.bits = 8;
            }
            self.bits -= 1;
            if self.bits == 0 {
                self.bits = 8;
                if self.buf_full {
                    self.shift = self.buf;
                    self.buf_full = false;
                    self.silent = false;
                } else {
                    self.silent = true;
                }
            }
            self.fill(prg);
        }
    }
}

/// All-zero is a valid initial value (see `Nes::init`); call `reset` afterwards.
pub(crate) struct Apu {
    pulse: [Pulse; 2],
    tri: Triangle,
    noise: Noise,
    dmc: Dmc,

    // frame counter
    five: bool,
    irq_inhibit: bool,
    frame_irq: bool,
    fc_cycle: u32,
    fc_step: u8,
    pal: bool,

    // sample generation
    rate: u32,
    step_fp: u32, // CPU cycles per output sample, 16.16
    frac: u32,
    pending: u32,
    px: i32,
    py: i32,
    ring: [i16; RING],
    head: u16,
    len: u16,
}

impl Apu {
    pub(crate) fn reset(&mut self, pal: bool) {
        self.pal = pal;
        self.noise.lfsr = 1;
        self.noise.period = NOISE_PERIOD[0];
        self.pulse[0].ones_complement = true;
        self.dmc.period = DMC_RATE[0];
        self.dmc.bits = 8;
        self.dmc.silent = true;
        self.set_rate(self.rate);
    }

    /// Start (`rate_hz` > 0) or stop (0) sample generation. Stopping keeps the channel state running so
    /// games that poll $4015 (length counters) behave identically with sound off.
    pub(crate) fn set_rate(&mut self, rate_hz: u32) {
        self.rate = rate_hz;
        let hz = if self.pal { PAL_HZ } else { NTSC_HZ };
        // Silent mode ticks about once per scanline.
        let eff = if rate_hz == 0 { 15_700 } else { rate_hz };
        self.step_fp = (((hz as u64) << 16) / eff as u64) as u32;
        self.frac = 0;
        self.pending = 0;
        self.head = 0;
        self.len = 0;
        // Start the DC blocker at the current level so a constant output (e.g. an idle triangle) is silence.
        self.px = self.mix();
        self.py = 0;
    }

    #[inline(always)]
    fn mix(&self) -> i32 {
        let p = self.pulse[0].out() as usize + self.pulse[1].out() as usize;
        let t = 3 * self.tri.out() as usize + 2 * self.noise.out() as usize + self.dmc.out as usize;
        PULSE_TBL[p] as i32 + TND_TBL[t] as i32
    }

    pub(crate) fn write(&mut self, addr: u16, v: u8) {
        match addr {
            0x4000..=0x4003 => self.pulse[0].write(addr, v),
            0x4004..=0x4007 => self.pulse[1].write(addr, v),
            0x4008..=0x400b => self.tri.write(addr, v),
            0x400c..=0x400f => self.noise.write(addr, v),
            0x4010..=0x4013 => self.dmc.write(addr, v),
            0x4015 => {
                self.pulse[0].enabled = v & 1 != 0;
                self.pulse[1].enabled = v & 2 != 0;
                self.tri.enabled = v & 4 != 0;
                self.noise.enabled = v & 8 != 0;
                if v & 1 == 0 {
                    self.pulse[0].len = 0;
                }
                if v & 2 == 0 {
                    self.pulse[1].len = 0;
                }
                if v & 4 == 0 {
                    self.tri.len = 0;
                }
                if v & 8 == 0 {
                    self.noise.len = 0;
                }
                self.dmc.irq = false;
                if v & 0x10 == 0 {
                    self.dmc.remaining = 0;
                } else if self.dmc.remaining == 0 {
                    self.dmc.restart();
                }
            }
            0x4017 => {
                self.five = v & 0x80 != 0;
                self.irq_inhibit = v & 0x40 != 0;
                if self.irq_inhibit {
                    self.frame_irq = false;
                }
                self.fc_cycle = 0;
                self.fc_step = 0;
                if self.five {
                    self.quarter();
                    self.half();
                }
            }
            _ => {}
        }
    }

    pub(crate) fn read_status(&mut self) -> u8 {
        let s = (self.pulse[0].len > 0) as u8
            | ((self.pulse[1].len > 0) as u8) << 1
            | ((self.tri.len > 0) as u8) << 2
            | ((self.noise.len > 0) as u8) << 3
            | ((self.dmc.remaining > 0) as u8) << 4
            | (self.frame_irq as u8) << 6
            | (self.dmc.irq as u8) << 7;
        self.frame_irq = false;
        s
    }

    fn quarter(&mut self) {
        self.pulse[0].env.clock();
        self.pulse[1].env.clock();
        self.noise.env.clock();
        self.tri.clock_linear();
    }

    fn half(&mut self) {
        self.pulse[0].clock_length();
        self.pulse[1].clock_length();
        self.pulse[0].clock_sweep();
        self.pulse[1].clock_sweep();
        self.tri.clock_length();
        self.noise.clock_length();
    }

    fn frame_counter(&mut self, cycles: u32) {
        self.fc_cycle += cycles;
        let (times4, times5): (&[u32], &[u32]) = if self.pal { (&FC_PAL4, &FC_PAL5) } else { (&FC_NTSC4, &FC_NTSC5) };
        let times = if self.five { times5 } else { times4 };
        while self.fc_cycle >= times[self.fc_step as usize] {
            let s = self.fc_step as usize;
            let last = s == times.len() - 1;
            match (self.five, s) {
                (_, 0) | (_, 2) => self.quarter(),
                (false, 1) | (false, 3) | (true, 1) | (true, 4) => {
                    self.quarter();
                    self.half();
                }
                _ => {} // 5-step: step 3 does nothing
            }
            if !self.five && last && !self.irq_inhibit {
                self.frame_irq = true;
            }
            self.fc_step += 1;
            if last {
                // The sequence repeats; a few cycles of slack are lost, which is inaudible.
                self.fc_cycle -= times[s];
                self.fc_step = 0;
            }
        }
    }

    /// Advance by `cycles` CPU cycles, producing the output samples that became due.
    pub(crate) fn run(&mut self, cycles: u32, prg: &[*const u8; 4]) {
        self.pending += cycles;
        loop {
            let f = self.frac + self.step_fp;
            let n = f >> 16;
            if self.pending < n {
                return;
            }
            self.pending -= n;
            self.frac = f & 0xffff;
            self.frame_counter(n);
            self.pulse[0].advance(n);
            self.pulse[1].advance(n);
            self.tri.advance(n);
            self.noise.advance(n);
            self.dmc.advance(n, prg);
            if self.rate != 0 {
                let x = self.mix();
                // DC blocker (~14 Hz high-pass): y = x - x' + y * (1 - 1/256)
                let y = x - self.px + self.py - (self.py >> 8);
                self.px = x;
                self.py = y;
                self.push(y.clamp(-32768, 32767) as i16);
            }
        }
    }

    fn push(&mut self, s: i16) {
        if (self.len as usize) < RING {
            self.ring[(self.head as usize + self.len as usize) % RING] = s;
            self.len += 1;
        } // else: the app is not draining; drop the newest sample
    }

    /// Move up to `out.len()` generated samples into `out`.
    pub(crate) fn drain(&mut self, out: &mut [i16]) -> usize {
        let n = out.len().min(self.len as usize);
        for o in out.iter_mut().take(n) {
            *o = self.ring[self.head as usize];
            self.head = ((self.head as usize + 1) % RING) as u16;
        }
        self.len -= n as u16;
        n
    }
}
