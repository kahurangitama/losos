//! Lab-only vendor interface, mutually exclusive with USB mass storage.
use super::*;
use sc_hal::KeyEvent;

#[derive(Default)]
pub(crate) struct Console {
    started: bool,
    held: Option<(u16, u32)>,
}

pub(crate) fn status() -> &'static str {
    match (r(CFG_VALUE) & 255, (r(USB_STS) >> 7) & 7) {
        (1, _) => "USB debug configured",
        (_, 1) => "USB debug addressed",
        _ => "USB debug waiting",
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
        0x2020_0000 | 0x2020_0004 | 0x2020_000c | 0x2020_0020 | 0x2020_0064
            if rd(0x2050_0080) & 2 != 0 =>
        {
            Some(rd(addr as usize))
        }
        _ => None,
    }
}

impl Console {
    pub(crate) fn poll(&mut self, pixels: &[u16], width: u16, height: u16) -> Option<KeyEvent> {
        if !self.started {
            adi_write_clr(LDO_USB_REG0 as u32, 1);
            delay_ms(2);
            w(USB_CTRL, r(USB_CTRL) | 1);
            w(ENDP_RST, 0xfff);
            w(ENDP_RST, 0);
            setup_endpoints();
            self.started = true;
        }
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
