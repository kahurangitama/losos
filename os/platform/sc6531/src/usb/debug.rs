//! Lab-only vendor interface, mutually exclusive with USB mass storage.
use super::*;
use sc_hal::KeyEvent;

#[derive(Default)]
pub(crate) struct Console {
    started: bool,
    /// `USB_GENERATION` this console last initialised for.
    generation: u32,
    trace: [u8; 14],
    retry_at: Option<u32>,
    held: Option<(u16, u32)>,
    #[cfg(feature = "lab")]
    value: u32,
}

// SC6531E §3.5.2.1, PIN_CTRL_REG0 bit 0 releases the active-low PHY reset.
const PIN_CTRL_REG0: usize = 0x8c00_0000;

impl Console {
    pub(crate) fn status(&self) -> &str {
        match (r(CFG_VALUE) & 255, (r(USB_STS) >> 7) & 7) {
            (1, _) => "USB debug configured",
            (_, 1) => "USB debug addressed",
            (_, 3..=5) => "USB suspended",
            _ if rd(PIN_CTRL_REG0) & 1 == 0 => "USB PHY in reset",
            _ if self.started && r(USB_CTRL) & 1 == 0 => {
                core::str::from_utf8(&self.trace).unwrap_or("USB controller off")
            }
            _ if r(REQ_SETUP_LOW) != 0 => "USB setup pending",
            _ => "USB default",
        }
    }
}

fn control() {
    let req = r(REQ_SETUP_LOW).to_le_bytes();
    let len = (r(REQ_SETUP_HIGH) >> 16) as usize;
    let device = sc_usb_msc::device_descriptor();
    let mut config = sc_usb_msc::config_descriptor(0x83, 2);
    config[14..17].copy_from_slice(&[0xff, 0x65, 1]);
    match req {
        [0x80, 6, 0, 1] => ep0_send(&device[..len.min(device.len())]),
        [0x80, 6, 0, 2] => ep0_send(&config[..len.min(config.len())]),
        [0x80, 8, _, _] if len == 1 => ep0_send(&[r(CFG_VALUE) as u8]),
        [0x80..=0x82, 0, _, _] if len == 2 => ep0_send(&[0, 0]),
        [ty, 1 | 3 | 5 | 9 | 10 | 11, _, _] if ty & 0x60 == 0 => {} // hardware
        _ => w(ENDP0_CTRL, r(ENDP0_CTRL) | STALL),
    }
    w(INT_CLR_ENDP0, 0x3fff);
}

// Only aligned 32-bit status/configuration words already sampled by the board
// drivers. Clock-gated blocks, FIFO reads and acknowledge registers are excluded.
fn sample(addr: u32) -> Option<u32> {
    match addr {
        0x8b00_0040 | 0x8b00_004c | 0x8b00_00a8 | 0x8b00_01c4 | 0x8d20_0038 | 0x8d20_0040
        | 0x2050_0080 | 0x2050_0160 | 0x9000_0000 | 0x9000_0004 | 0x9000_0054 | 0x8700_0008
        | 0x8700_002c | 0x20d0_0000 | 0x20d0_0004 => Some(rd(addr as usize)),
        0x8c00_0100..=0x8c00_0138 if addr & 3 == 0 => Some(rd(addr as usize)),
        // E281 pad comparison. These are read-only samples after OS startup.
        0x2050_00e0 | 0x8b00_0228 | 0x8c00_0004 | 0x8c00_0008 | 0x8c00_013c | 0x8c00_0148
        | 0x8c00_019c | 0x8c00_01a0 | 0x8c00_01b4 | 0x8c00_01b8 | 0x8c00_01bc => {
            Some(rd(addr as usize))
        }
        // What the start sets up (boot.rs): the PSRAM and flash controllers, clocks, the PSRAM chip's id. Always clocked, and
        // none of these changes by being read.
        0x2000_0000 | 0x2000_0004 | 0x2000_0008 | 0x2000_0020..=0x2000_0038 | 0x2000_0050 | 0x2000_0054 | 0x2000_005c
        | 0x2000_0080..=0x2000_008c | 0x2000_0094 | 0x2000_00a0 | 0x20a0_0000 | 0x20a0_0014..=0x20a0_0020 | 0x20a0_0028
        | 0x20a0_0040..=0x20a0_0048 | 0x20a0_0070 | 0x20a0_0200 | 0x2050_0168 | 0x8b00_01a0 | 0x8d20_002c | 0x8d20_0030
            if addr & 3 == 0 =>
        {
            Some(rd(addr as usize))
        }
        // Screen backlight (WHTLED_CTRL) and keypad light (KPLED_CTRL).
        0x8200_153c | 0x8200_1540 => Some(adi_read(addr)),
        // Analog-die reset status (base 0x82001400 + 0x168..=0x17c): read-only ADI reads.
        0x8200_1568..=0x8200_157c if addr & 3 == 0 => Some(adi_read(addr)),
        0x2020_0000 | 0x2020_0004 | 0x2020_000c | 0x2020_0020 | 0x2020_0064
            if rd(0x2050_0080) & 2 != 0 =>
        {
            Some(rd(addr as usize))
        }
        _ => None,
    }
}

impl Console {
    pub(super) fn initialize(&mut self) {
        // Retry once after startup if USB_EN did not stick. Preserve live FDL sessions.
        let retry = self
            .retry_at
            .is_some_and(|t| millis().wrapping_sub(t) < 0x8000_0000);
        if retry {
            self.retry_at = None;
        }
        if !self.started || (retry && r(CFG_VALUE) & 255 == 0 && r(USB_CTRL) & 1 == 0) {
            // E281 stock Thumb 0x3389e..0x338d6, literals 0x33bc4/8.
            // Enable the bus before touching USB_CTRL. Keep inherited USB power.
            if !self.started {
                self.trace = *b"USB ---/--- --";
            }
            let i = if self.started { 8 } else { 4 };
            ahb_power_on(1 << 4);
            set(0x8b00_0220, 1 << 5);
            self.trace[12] = b'0' + ((rd(0x2050_0080) >> 4) & 1) as u8;
            self.trace[13] = b'0' + ((rd(0x8b00_0220) >> 5) & 1) as u8;
            adi_write_clr(LDO_USB_REG0 as u32, 1);
            delay_ms(2);
            set(PIN_CTRL_REG0, 1);
            delay_ms(2);
            let ctrl = r(USB_CTRL);
            self.trace[i] = b'0' + (ctrl & 3) as u8;
            w(USB_CTRL, ctrl | 2); // SELF_PWR
            w(USB_CTRL, r(USB_CTRL) | 1); // USB_EN
            self.trace[i + 1] = b'0' + (r(USB_CTRL) & 3) as u8;
            w(ENDP_RST, 0xfff);
            w(ENDP_RST, 0);
            setup_endpoints();
            self.trace[i + 2] = b'0' + (r(USB_CTRL) & 3) as u8;
            if !self.started {
                self.retry_at = Some(millis().wrapping_add(1000));
            }
            self.started = true;
        }
    }

    pub(super) fn receive(&mut self) -> Option<([u8; PKT], usize)> {
        let sts = r(INT_STS);
        if sts & (1 << 3) != 0 {
            setup_endpoints();
        }
        if sts & (1 << 8) != 0 && r(INT_STS_ENDP0) & (1 << 8) != 0 {
            control();
        }
        w(INT_CLR, 0x7f);
        if r(CFG_VALUE) & 0xff != 1 || sts & (1 << 10) == 0 || r(INT_STS_ENDP2) & 1 == 0 {
            return None;
        }
        let mut req = [0; PKT];
        let n = ep2_recv(&mut req);
        w(INT_CLR_ENDP2, 0x3fff);
        Some((req, n))
    }

    pub(crate) fn poll(&mut self, pixels: &[u16], width: u16, height: u16) -> Option<KeyEvent> {
        // SAFETY: single-threaded, see the statics.
        if unsafe { *core::ptr::addr_of!(MSC_OWNS_USB) } {
            return None; // a USB storage session has the controller
        }
        let generation = unsafe { *core::ptr::addr_of!(USB_GENERATION) };
        if generation != self.generation {
            // after a USB storage session: full start, so the host sees the console again
            self.generation = generation;
            self.started = false;
            self.retry_at = None;
        }
        self.initialize();
        let now = millis();
        if let Some((key, until)) = self.held {
            if now.wrapping_sub(until) < 0x8000_0000 {
                self.held = None;
                return Some(KeyEvent {
                    key,
                    pressed: false,
                });
            }
        }
        let (req, n) = self.receive()?;
        if n != 16 || &req[..4] != b"EDB1" || req[5] != 0 {
            return None;
        }
        let arg = u32::from_le_bytes(req[8..12].try_into().unwrap());
        let ms = u32::from_le_bytes(req[12..16].try_into().unwrap());
        let mut reply = [0u8; PKT];
        reply[..8].copy_from_slice(&req[..8]);
        let mut key = None;
        match req[4] {
            1 => {
                reply[8..12].copy_from_slice(&now.to_le_bytes());
                reply[12..14].copy_from_slice(&width.to_le_bytes());
                reply[14..16].copy_from_slice(&height.to_le_bytes());
                let tag = option_env!("E281_DEBUG_ID").unwrap_or("local").as_bytes();
                let n = tag.len().min(48);
                reply[16..16 + n].copy_from_slice(&tag[..n]);
            }
            2 if matches!(arg, 1..=13 | 16..=25) && (20..=5000).contains(&ms) => {
                if self.held.is_some() {
                    reply[5] = 2;
                } else {
                    key = Some(arg as u16);
                }
            }
            3 => match sample(arg) {
                Some(v) => reply[8..12].copy_from_slice(&v.to_le_bytes()),
                None => reply[5] = 1,
            },
            4 => reply[8..12].copy_from_slice(&(pixels.len() as u32 * 2).to_le_bytes()),
            // RST2 prevents new hosts from arming the incorrect WDG map in older images.
            5 if arg == 0x52535432 => {
                if !crate::watchdog::arm_debug_reset() {
                    reply[5] = 3;
                }
            }
            // Only HWRST_RTC (analog 0x17c, RTC-domain scratch, plain RW): arg = 'RTC' << 8 | value.
            6 if arg >> 8 == 0x0052_5443 => {
                adi_write(0x8200_157c, arg & 0xff);
                reply[8..12].copy_from_slice(&adi_read(0x8200_157c).to_le_bytes());
            }
            #[cfg(feature = "lab")]
            10 => match crate::bt::sample(arg) {
                Some(v) => reply[8..12].copy_from_slice(&v.to_le_bytes()),
                None => reply[5] = 1,
            },
            // Word `arg` of the Camera frame register snapshot (RAM copy, no hardware access): address, value, total.
            8 => match crate::camera::snapshot_word(arg) {
                Some((a, v)) => {
                    reply[8..12].copy_from_slice(&v.to_le_bytes());
                    reply[12..16].copy_from_slice(&a.to_le_bytes());
                    reply[16..20].copy_from_slice(&(crate::camera::SNAP_WORDS as u32).to_le_bytes());
                }
                None => reply[5] = 1,
            },
            // Entry `arg` of the last USB storage session log: tag, value, total.
            9 => {
                // SAFETY: single-threaded plain reads.
                let (n, log) = unsafe { (*core::ptr::addr_of!(MSC_LOG_N), &*core::ptr::addr_of!(MSC_LOG)) };
                match log[..n].get(arg as usize) {
                    Some(&(tag, v)) => {
                        reply[8..12].copy_from_slice(&v.to_le_bytes());
                        reply[12..16].copy_from_slice(&(tag as u32).to_le_bytes());
                        reply[16..20].copy_from_slice(&(n as u32).to_le_bytes());
                    }
                    None => reply[5] = 1,
                }
            }
            // FM receiver bring-up, one register at a time: 11 = remember a value, 12 = write it, 13 = read.
            #[cfg(feature = "lab")]
            11 => self.value = arg,
            #[cfg(feature = "lab")]
            12 if crate::fm::is_register(arg) => wr(arg as usize, self.value),
            // Word `arg` of what the JPEG encoder made last.
            #[cfg(feature = "lab")]
            14 => match crate::jpeg::made(arg as usize) {
                Some(v) => reply[8..12].copy_from_slice(&v.to_le_bytes()),
                None => reply[5] = 1,
            },
            #[cfg(feature = "lab")]
            13 if arg & 3 == 0 && matches!(arg, 0x8200_1180..=0x8200_11d7 | 0x8200_1400..=0x8200_15ff) => reply[8..12].copy_from_slice(&adi_read(arg).to_le_bytes()),
            #[cfg(feature = "lab")]
            13 if arg & 3 == 0 && matches!(arg, 0x8b00_0000..=0x8b00_03ff) => reply[8..12].copy_from_slice(&rd(arg as usize).to_le_bytes()),
            #[cfg(feature = "lab")]
            13 if crate::fm::is_register(arg) => reply[8..12].copy_from_slice(&rd(arg as usize).to_le_bytes()),
            // The recording for Bluetooth: DMA position, samples, rate; halves lost; times dry, queue, refused.
            #[cfg(feature = "lab")]
            15 => {
                for (out, v) in reply[8..36].chunks_exact_mut(4).zip(crate::audio::fm::record::seen().into_iter().chain([crate::audio::fm::record::lost()]).chain(crate::bt::sound::seen())) {
                    out.copy_from_slice(&v.to_le_bytes());
                }
            }
            // Nothing runs for `arg` ms, as while flash is erased: how the radio stands it.
            #[cfg(feature = "lab")]
            16 if arg <= 1000 => crate::irq::masked(|| {
                let t = crate::hw::millis();
                while crate::hw::millis().wrapping_sub(t) < arg {}
            }),
            // The same as a save does it; answers whether it was the time for it.
            #[cfg(feature = "lab")]
            17 if arg <= 1000 => {
                reply[8] = crate::dsp::service::quiet(|| crate::irq::masked(|| {
                    let t = crate::hw::millis();
                    while crate::hw::millis().wrapping_sub(t) < arg {}
                })).is_some() as u8;
            }
            #[cfg(feature = "lab")]
            18 => match crate::dsp::trace_word(arg as usize) {
                Some(v) => reply[8..12].copy_from_slice(&v.to_le_bytes()),
                None => reply[5] = 1,
            },
            // Connection `arg` of the last four, see `dsp::line::Log`.
            #[cfg(all(feature = "usb-debug", feature = "https"))]
            21 => match crate::net::logs().get(arg as usize) {
                Some(log) => {
                    for (out, v) in reply[8..52].chunks_exact_mut(4).zip(log) {
                        out.copy_from_slice(&v.to_le_bytes());
                    }
                }
                None => reply[5] = 1,
            },
            // The sound of the call that goes on, see `audio::voice::measure`.
            #[cfg(feature = "usb-debug")]
            22 => match crate::audio::voice::measure(arg) {
                Some(v) => {
                    for (out, v) in reply[8..60].chunks_exact_mut(4).zip(v) {
                        out.copy_from_slice(&v.to_le_bytes());
                    }
                }
                None => reply[5] = 1,
            },
            // A tone on the earpiece, see `audio::bench`.
            #[cfg(feature = "usb-debug")]
            23 => match crate::audio::bench::set(arg) {
                Some(v) => {
                    for (out, v) in reply[8..40].chunks_exact_mut(4).zip(v) {
                        out.copy_from_slice(&v.to_le_bytes());
                    }
                }
                None => reply[5] = 1,
            },
            // How well the sound is kept going, see `audio::meter`.
            #[cfg(feature = "usb-debug")]
            24 if arg <= 100 => {
                for (out, v) in reply[8..56].chunks_exact_mut(4).zip(crate::audio::meter::ask(arg as usize)) {
                    out.copy_from_slice(&v.to_le_bytes());
                }
            }
            // When the start got where, see `cpu::marks`.
            #[cfg(feature = "usb-debug")]
            20 => {
                for (out, v) in reply[8..32].chunks_exact_mut(4).zip(crate::cpu::marks()) {
                    out.copy_from_slice(&v.to_le_bytes());
                }
            }
            // The flash: 0xff its id and status registers, 0xfe (RAM trial) stays in QPI, otherwise the speed of mode `arg`:
            // KiB/s, state, in use, name.
            #[cfg(feature = "usb-debug")]
            19 if arg == 0xff => {
                for (out, v) in reply[8..16].chunks_exact_mut(4).zip(crate::nor::speed::registers()) {
                    out.copy_from_slice(&v.to_le_bytes());
                }
            }
            #[cfg(feature = "lab")]
            19 if arg == 0xfe => reply[8] = crate::nor::speed::stay_in_qpi() as u8,
            #[cfg(feature = "usb-debug")]
            19 => match crate::nor::speed::measure(arg as usize) {
                Some(s) => {
                    reply[8..12].copy_from_slice(&s.kib_s.to_le_bytes());
                    (reply[12], reply[13]) = (s.state as u8, s.active as u8);
                    let n = s.name.len().min(32);
                    reply[16..16 + n].copy_from_slice(&s.name.as_bytes()[..n]);
                }
                None => reply[5] = 1,
            },
            #[cfg(feature = "ram-resident")]
            7 => {
                reply[8..12].copy_from_slice(b"RAM2");
                reply[12] = if crate::cpu::trial() { 2 } else { 1 };
                reply[16..48].copy_from_slice(RAM_PUBLIC);
            }
            _ => reply[5] = 1,
        }
        if !ep3_send(&reply) || reply[5] != 0 {
            return None;
        }
        if req[4] == 4 {
            // One host read for the whole frame. Keep a disconnected host bounded.
            for chunk in pixels.chunks(PKT / 2) {
                let mut packet = [0; PKT];
                for (dst, pixel) in packet.chunks_exact_mut(2).zip(chunk) {
                    dst.copy_from_slice(&pixel.to_le_bytes());
                }
                if millis().wrapping_sub(now) > 5000 || !ep3_send(&packet[..chunk.len() * 2]) {
                    break;
                }
            }
        } else if req[4] == 5 {
            // Stop feeding for one existing watchdog period. Recover if reset fails.
            delay_ms((crate::watchdog::PERIOD_S + 2) * 1000);
        }
        key.map(|key| {
            self.held = Some((key, millis().wrapping_add(ms)));
            KeyEvent { key, pressed: true }
        })
    }
}
