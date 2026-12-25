//! RTC in the analog die (0x82001180): the counter/alarm update path and its interrupt (datasheet 5.12).
//!
//! A write to an update register takes about 125 ms to reach the RTC domain, then sets a raw status bit: 8..11 for the second,
//! minute, hour and day counters, 12..15 for the alarm registers. MOCOR waits for these interrupts after setting the clock.
//! Not modelled: the counters do not tick, so there are no second/minute/hour/day or alarm interrupts (bits 0..4).

const UPDATE_NS: u64 = 125_000_000;

#[derive(Default)]
pub struct Rtc {
    cnt: [u16; 4],
    alm: [u16; 4],
    /// Updates on their way: (completion time, value). 0..3 = counters, 4..7 = alarm.
    pending: [Option<(u64, u16)>; 8],
    int_en: u16,
    raw: u16,
}

impl Rtc {
    /// Register read, `off` from 0x82001180. None = not one of ours.
    pub fn read(&self, off: u32) -> Option<u16> {
        Some(match off {
            0x00..=0x0c => self.cnt[off as usize / 4],
            0x30 => self.int_en,
            0x34 => self.raw,
            0x3c => self.raw & self.int_en,
            _ => return None,
        })
    }

    pub fn write(&mut self, off: u32, v: u16, now: u64) {
        match off {
            0x10..=0x2c => {
                // an update written while the previous one is still on its way is lost
                let p = &mut self.pending[(off as usize - 0x10) / 4];
                if p.is_none() {
                    *p = Some((now + UPDATE_NS, v));
                }
            }
            0x30 => self.int_en = v,
            0x38 => self.raw &= !v,
            _ => {}
        }
    }

    pub fn update(&mut self, now: u64) {
        for (i, p) in self.pending.iter_mut().enumerate() {
            if let Some((_, v)) = p.take_if(|(t, _)| now >= *t) {
                if i < 4 { self.cnt[i] = v } else { self.alm[i - 4] = v }
                self.raw |= 1 << (8 + i);
            }
        }
    }

    pub fn irq(&self) -> bool {
        self.raw & self.int_en != 0
    }

    pub fn next_event_ns(&self) -> Option<u64> {
        self.pending.iter().flatten().map(|p| p.0).min()
    }
}
