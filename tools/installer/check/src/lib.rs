//! What the installer asks a phone beyond reading its flash (../reader/reader.c calls [`check`]). It runs in the internal RAM and uses the
//! very code our system starts with; nothing here can reach the flash controller's commands.
//!
//! | what | at, n | answer |
//! |---|---|---|
//! | 16 start | | 1 or 0 = unknown PSRAM, its id, words of it that failed, the first one that did |
//! | 17 pin | register, value | |
//! | 18 panel | chip select, 0 | answers to the commands 04h, D3h (4 bytes each), DAh DBh DCh (one each, packed) |
//! | 19 send | 0 command or 1 data, byte | |
//! | 20 picture | width << 16 + height, 0 | |
//! | 21 light | percent, 0; or 1000 + the bare value, as the vendor writes it | |
//! | 24 analog | register of the analog die, 0 | its value: only read |
//! | 23 line | GPIO, level | |
//! | 25 sound | 0 off, 1 tone (its loudness), 9 listen, 10 loudspeaker on, 11 amplifier (0 = A, 1 = B); value | what `audio::bench::set` gives |
//! | 26 jack | | the four readings of the headset detector, 1 if they mean "plugged in"; the reading by which the vendor chooses the amplifier |
//! | 32 image | bytes, how many of them stay in use | |
//! | 33 part | offset, bytes (multiple of 4) | the bytes come behind the request; the answer has their sum |
//! | 34 go | | then the image runs, and this program is gone |
//! | 22 keys | rows << 8 + columns, 0 | place of the last key pressed + 1, how many presses there were, 1 while the power key is held |
#![no_std]
#![cfg(target_os = "none")]
mod launch;
use sc_hal::{Keypad, LcdBus};
use soc_sc6531e::{audio, hw, lcd, power, periph::SprdKeypad};

const RAM: usize = 0x0400_0000;
const RAM_WORDS: usize = (4 << 20) / 4;
const REMAP: usize = 0x2050_00e0;
/// The place of a key + 1, so that 0 stays "none".
static PLACES: [u16; 40] = { let mut m = [0; 40]; let mut i = 0; while i < 40 { m[i] = i as u16 + 1; i += 1 } m };
const POWER: u16 = 100;
const LIGHT: u32 = 0x8200_153c;

struct State {
    started: bool,
    panel: Option<lcd::Lcm>,
    keys: Option<SprdKeypad>,
    last: u32,
    presses: u32,
    power: u32,
}
static mut STATE: State = State { started: false, panel: None, keys: None, last: 0, presses: 0, power: 0 };

/// Every word gets its own number, then the opposite of it: a line that sticks, or a chip that is smaller, is seen.
fn try_ram() -> (u32, u32) {
    let (mut bad, mut first) = (0, 0);
    for flip in [0x5a5a_a5a5u32, 0xa5a5_5a5a] {
        // SAFETY: all of the PSRAM, which nothing uses: code, stack and data are in the internal RAM.
        (0..RAM_WORDS).for_each(|i| hw::wr(RAM + i * 4, (i as u32).wrapping_mul(0x0001_0001) ^ flip));
        for i in 0..RAM_WORDS {
            if hw::rd(RAM + i * 4) != (i as u32).wrapping_mul(0x0001_0001) ^ flip {
                if bad == 0 { first = (RAM + i * 4) as u32 }
                bad += 1;
            }
        }
    }
    (bad, first)
}

/// Bars of red, green, blue and white in a white frame, with a dark corner at the top left: colours, size and direction can be told.
fn picture(p: &mut lcd::Lcm, w: u32, h: u32) {
    for (c, end) in [(0x2a, w - 1), (0x2b, h - 1)] {
        p.write_cmd(c);
        p.write_data(&[0, 0, (end >> 8) as u8, end as u8]);
    }
    p.write_cmd(0x2c);
    for y in 0..h {
        for x in 0..w {
            let c: u16 = if x < 2 || y < 2 || x >= w - 2 || y >= h - 2 { 0xffff } else if x < w / 4 && y < h / 8 { 0 } else { [0xf800, 0x07e0, 0x001f, 0xffff][(y * 4 / h) as usize] };
            p.write_data(&c.to_be_bytes());
        }
    }
}

/// # Safety
/// `to` has room for 8 words. Called from one place only, with no interrupts.
#[no_mangle]
pub unsafe extern "C" fn check(what: u32, at: u32, n: u32, to: *mut u32) -> i32 {
    let from = to as *const u32;
    // SAFETY: the only user, see above.
    let (s, to) = unsafe { (&mut *core::ptr::addr_of_mut!(STATE), core::slice::from_raw_parts_mut(to, 8)) };
    if what != 16 && !s.started {
        return -1; // clocks and the analog die come with the start
    }
    match what {
        16 => {
            // as after a start from the flash: the flash at 0, the PSRAM at its place. We are in the internal RAM, so nothing is lost.
            hw::wr(REMAP, 0);
            let ok = soc_sc6531e::start();
            s.started = true;
            let (bad, first) = if ok { try_ram() } else { (0, 0) };
            to[..4].copy_from_slice(&[ok as u32, hw::rd(0x2050_0168), bad, first]);
            4
        }
        17 if (0x8c00_0000..0x8c00_0400).contains(&at) || (0x8200_1000..0x8200_2000).contains(&at) => {
            hw::apply_pinmap(&[(at, n)]);
            0
        }
        18 if at < 2 => {
            // `Lcm::new` leaves a panel alone whose light is on, and after power-on the light may look so: it has to be reset here
            lcd::set_backlight_percent(0);
            let p = s.panel.insert(lcd::Lcm::new(at));
            p.command_mode();
            let (a, b) = (p.read(0x04, 4), p.read(0xd3, 4));
            let c = [0xda, 0xdb, 0xdc].iter().fold(0, |v, c| v << 8 | p.read(*c, 1) & 0xff);
            to[..3].copy_from_slice(&[a, b, c]);
            3
        }
        19 if n < 256 => {
            let Some(p) = &mut s.panel else { return -1 };
            if at == 0 { p.write_cmd(n as u8) } else { p.write_data(&[n as u8]) }
            0
        }
        20 => {
            let (Some(p), w, h) = (&mut s.panel, at >> 16, at & 0xffff) else { return -1 };
            if !(64..=480).contains(&w) || !(64..=480).contains(&h) {
                return -1;
            }
            picture(p, w, h);
            0
        }
        21 if at <= 100 => {
            lcd::set_backlight_percent(at);
            0
        }
        23 if (1..64).contains(&at) && n < 2 => {
            soc_sc6531e::board::gpio_out(at as usize, n != 0);
            0
        }
        21 if (1000..1032).contains(&at) => {
            hw::adi_write(LIGHT, at - 1000);
            0
        }
        24 if (0x8200_1000..0x8200_1800).contains(&at) && at % 4 == 0 => {
            to[0] = hw::adi_read_checked(at).unwrap_or(u32::MAX);
            1
        }
        // the loudness is limited in `bench`; the loudspeaker is always silent while it or its amplifier changes
        25 if matches!((at, n), (0 | 9, 0) | (1, 0..=1000) | (10 | 11, 0..=1)) => {
            let set = |what: u32, v: u32| audio::bench::set(what << 24 | v);
            if at == 11 {
                set(10, 0);
                audio::tune_set(0, n as u8 + 1);
            }
            let Some(a) = set(if at == 11 { 10 } else { at }, if at == 11 { 1 } else { n }) else { return -1 };
            to.copy_from_slice(&a);
            8
        }
        26 => {
            let jack = power::jack_raw();
            to[..3].copy_from_slice(&[u32::from_le_bytes(jack), audio::voice::plugged(jack) as u32, power::speaker_select_reading().map_or(u32::MAX, |v| v as u32)]);
            3
        }
        32 => if launch::room(at as usize, n as usize) { 0 } else { -1 },
        // SAFETY: the caller has `n` bytes at `to`, it took them in just now.
        33 => if unsafe { launch::put(at as usize, from, n as usize / 4) } { 0 } else { -1 },
        34 => if launch::whole() { 0 } else { -1 },
        22 if at < 0x10000 => {
            let k = s.keys.get_or_insert_with(|| SprdKeypad::new(&PLACES, at >> 8, at & 0xff, POWER));
            for _ in 0..8 {
                match k.poll() {
                    Some(e) if e.key == POWER => s.power = e.pressed as u32,
                    Some(e) if e.pressed => (s.last, s.presses) = (e.key as u32, s.presses + 1),
                    Some(_) => {}
                    None => break,
                }
            }
            to[..3].copy_from_slice(&[s.last, s.presses, s.power]);
            3
        }
        _ => -1,
    }
}
