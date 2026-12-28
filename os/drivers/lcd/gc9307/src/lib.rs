//! GalaxyCore GC9307 240x320 RGB565 panel: identification and init sequences only.
//!
//! `init` is what the stock Ergo E281 firmware sends when it sets the panel up itself. `init_alt` comes from the fpdoom
//! project, for other phones with this controller: voltages and curves belong to the module, not to the controller.
#![no_std]
use sc_hal::{LcdBus, McuTiming, Picture};

/// "Read display id" (0x04) response, low 24 bits.
pub const ID: u32 = 0x009307;
pub const WIDTH: u16 = 240;
pub const HEIGHT: u16 = 320;
/// Memory access control: MX + BGR (what the stock firmware writes for this controller).
pub const MADCTL: u8 = 0x48;
pub const TIMING: McuTiming = McuTiming { rcss: 30, rlpw: 150, rhpw: 150, wcss: 40, wlpw: 50, whpw: 50 };

pub fn read_id<B: LcdBus>(bus: &mut B) -> u32 {
    bus.read(0x04, 4) & 0xff_ffff
}

fn cmd<B: LcdBus>(bus: &mut B, c: u8, data: &[u8]) {
    bus.write_cmd(c);
    if !data.is_empty() {
        bus.write_data(data);
    }
}

fn finish<B: LcdBus>(bus: &mut B, madctl: u8) {
    cmd(bus, 0x36, &[madctl]);
    cmd(bus, 0x2a, &[0, 0, ((WIDTH - 1) >> 8) as u8, (WIDTH - 1) as u8]);
    cmd(bus, 0x2b, &[0, 0, ((HEIGHT - 1) >> 8) as u8, (HEIGHT - 1) as u8]);
    cmd(bus, 0x2c, &[]); // RAMWR
}

/// Voltages and curves of a module. Datasheet 6.4.4 to 6.4.14: C3h and C4h place the swing (and so its middle, which must
/// match the module, or the picture flickers and stays on the glass), C9h is its size, F0h..F3h are the curves.
struct Tuning {
    c3: u8,
    c4: u8,
    /// vrh, 6 bits: the swing is 3.7 V + 0.02 V * vrh in both polarities, whatever C3h and C4h are.
    c9: u8,
    /// Negative polarity F0h, F1h, then positive F2h, F3h.
    gamma: [[u8; 6]; 4],
}

/// What the stock E281 firmware sets (`0x72e24` in its ps image).
const STOCK: Tuning = Tuning {
    c3: 0x1c,
    c4: 0x08,
    c9: 0x10,
    gamma: [
        [0x88, 0x00, 0x1f, 0x16, 0x0b, 0x37],
        [0x4c, 0xb7, 0x97, 0x22, 0x23, 0xbf],
        [0x4b, 0x00, 0x00, 0x19, 0x0d, 0x35],
        [0x47, 0xf5, 0xb4, 0x1a, 0x1c, 0xcf],
    ],
};

/// fpdoom `cmd9307_chip1`, for other phones; ours used it until 0.9.2.
const SOFT: Tuning = Tuning {
    c3: 0x2f,
    c4: 0x0b,
    c9: 0x0a,
    gamma: [
        [0x47, 0x0c, 0x0c, 0x0f, 0x1e, 0x49],
        [0x59, 0x95, 0x94, 0x28, 0x29, 0xaf],
        [0x47, 0x0c, 0x0c, 0x0f, 0x1e, 0x49],
        [0x59, 0x95, 0x94, 0x28, 0x29, 0xaf],
    ],
};

/// One step of contrast in C9h: 0.04 V.
const CONTRAST_STEP: i32 = 2;
/// One step of the middle tones, in the codes of levels 20 and 43 (7 bits).
const TONES_STEP: i32 = 3;

fn tuned(p: Picture) -> Tuning {
    let mut t = if p.soft { SOFT } else { STOCK };
    let steps = |v: i8| v.clamp(-Picture::STEPS, Picture::STEPS) as i32;
    t.c9 = (t.c9 as i32 + steps(p.contrast) * CONTRAST_STEP).clamp(0, 0x3f) as u8;
    // Levels 20 and 43 hold up the middle of the curve; those between and around them follow, the ends stay.
    // Both polarities move alike, or the crystals would get a constant voltage.
    let d = steps(p.tones) * TONES_STEP;
    for (set, at) in [(0, 5), (1, 0), (2, 5), (3, 0)] {
        let v = &mut t.gamma[set][at];
        *v = (*v as i32 + d).clamp(0, 0x7f) as u8;
    }
    t
}

fn tune<B: LcdBus>(bus: &mut B, t: &Tuning) {
    cmd(bus, 0xc3, &[t.c3]);
    cmd(bus, 0xc4, &[t.c4]);
    cmd(bus, 0xc9, &[t.c9]);
    for (i, g) in t.gamma.iter().enumerate() {
        cmd(bus, 0xf0 + i as u8, g);
    }
}

/// Change the picture of a panel that is running. The bus must be in command mode.
pub fn set_picture<B: LcdBus>(bus: &mut B, p: Picture) {
    cmd(bus, 0xfe, &[]);
    cmd(bus, 0xef, &[]);
    tune(bus, &tuned(p));
}

/// The init sequence of the stock E281 firmware.
pub fn init<B: LcdBus>(bus: &mut B, madctl: u8) {
    cmd(bus, 0xfe, &[]); // inter register enable 1
    cmd(bus, 0xef, &[]); // inter register enable 2
    cmd(bus, 0x3a, &[0x05]); // 16 bit/pixel
    cmd(bus, 0x21, &[]);
    cmd(bus, 0x86, &[0x98]);
    cmd(bus, 0x89, &[0x33]);
    cmd(bus, 0x8b, &[0x84]);
    cmd(bus, 0x8d, &[0x33]);
    cmd(bus, 0x8e, &[0x0f]);
    cmd(bus, 0xe8, &[0x12, 0x00]);
    cmd(bus, 0xec, &[0x33, 0x07, 0x01]);
    cmd(bus, 0xff, &[0x62]);
    cmd(bus, 0x99, &[0x3e]);
    cmd(bus, 0x9d, &[0x4b]);
    cmd(bus, 0x98, &[0x3e]);
    cmd(bus, 0x9c, &[0x4b]);
    tune(bus, &STOCK);
    cmd(bus, 0x35, &[0x00]); // tearing effect line on, V-blank only
    cmd(bus, 0x44, &[0x00, 0x0a]);
    cmd(bus, 0x11, &[]); // sleep out
    bus.delay_ms(120);
    cmd(bus, 0x29, &[]); // display on
    finish(bus, madctl);
}

/// Alternative init (fpdoom `cmd9307`, a different module's gamma/voltage set).
pub fn init_alt<B: LcdBus>(bus: &mut B, madctl: u8) {
    cmd(bus, 0xfe, &[]);
    cmd(bus, 0xef, &[]);
    cmd(bus, 0x3a, &[0x05]);
    cmd(bus, 0x35, &[0x00]);
    cmd(bus, 0x44, &[0x00, 0x10]);
    cmd(bus, 0x21, &[]);
    cmd(bus, 0x86, &[0x99]);
    cmd(bus, 0x87, &[0x79]);
    cmd(bus, 0x89, &[0x03]);
    cmd(bus, 0xe8, &[0x22, 0x70]);
    cmd(bus, 0x8b, &[0x80]);
    cmd(bus, 0x8d, &[0x22]);
    cmd(bus, 0x8e, &[0x0f]);
    cmd(bus, 0xc3, &[0x2a]);
    cmd(bus, 0xc4, &[0x05]);
    cmd(bus, 0xc9, &[0x0a]);
    cmd(bus, 0xff, &[0x62]);
    cmd(bus, 0x99, &[0x3e]);
    cmd(bus, 0x9d, &[0x4b]);
    cmd(bus, 0x8a, &[0x40]);
    cmd(bus, 0xf6, &[0x00]);
    cmd(bus, 0xf0, &[0x81, 0x00, 0x13, 0x14, 0x0b, 0x45]);
    cmd(bus, 0xf1, &[0x58, 0x77, 0x76, 0x2b, 0x34, 0x6f]);
    cmd(bus, 0xf2, &[0x44, 0x00, 0x19, 0x17, 0x0d, 0x46]);
    cmd(bus, 0xf3, &[0x55, 0xb7, 0xd5, 0x28, 0x24, 0xff]);
    cmd(bus, 0x11, &[]);
    bus.delay_ms(120);
    cmd(bus, 0x29, &[]);
    finish(bus, madctl);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Highest and lowest voltage of each polarity, in 0.01 V (datasheet 6.4.4 to 6.4.6).
    fn volts(t: &Tuning) -> [i32; 4] {
        let (vbp, vbn, vrh) = (t.c3 as i32, t.c4 as i32, t.c9 as i32);
        [(vrh + vbp) * 2 + 400, vbp * 2 + 30, vbn * 2 + 30, (vbn - vrh) * 2 - 340]
    }

    #[test]
    fn contrast_keeps_the_middle_of_the_swing() {
        for soft in [false, true] {
            let middle = |contrast| volts(&tuned(Picture { soft, contrast, tones: 0 })).iter().sum::<i32>();
            let swing = |contrast| {
                let [a, b, c, d] = volts(&tuned(Picture { soft, contrast, tones: 0 }));
                assert_eq!(a - b, c - d);
                a - b
            };
            for c in -Picture::STEPS..=Picture::STEPS {
                assert_eq!(middle(c), middle(0));
                // the datasheet's own default is 4.5 V
                assert!((370..=450).contains(&swing(c)), "{c}: {}", swing(c));
                assert!(c == -Picture::STEPS || swing(c) > swing(c - 1));
            }
        }
    }

    #[test]
    fn tones_move_both_polarities_alike_and_keep_the_order() {
        for soft in [false, true] {
            let was = tuned(Picture { soft, ..Picture::default() });
            for tones in -Picture::STEPS..=Picture::STEPS {
                let t = tuned(Picture { soft, contrast: 0, tones });
                let d = tones as i32 * TONES_STEP;
                for (set, at) in [(0, 5), (1, 0), (2, 5), (3, 0)] {
                    assert_eq!(t.gamma[set][at] as i32, was.gamma[set][at] as i32 + d);
                }
                assert!(t.gamma[0][5] < t.gamma[1][0] && t.gamma[2][5] < t.gamma[3][0]);
                assert_eq!((t.c3, t.c4, t.c9), (was.c3, was.c4, was.c9));
            }
        }
    }

    #[test]
    fn values_from_storage_cannot_leave_the_range() {
        let (most, wild) = (tuned(Picture { soft: false, contrast: 4, tones: 4 }), tuned(Picture { soft: false, contrast: 127, tones: 127 }));
        assert_eq!((most.c9, most.gamma), (wild.c9, wild.gamma));
    }
}
