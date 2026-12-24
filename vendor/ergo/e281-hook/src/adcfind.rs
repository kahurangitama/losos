//! Finds what the battery ADC needs. Runs with everything as the vendor firmware left it right after a successful
//! conversion, and puts each register that differs from our firmware's capture back to our value, one after another.
//! If conversions stop, that one is needed: it is recorded and restored.
use super::draw_text;
use sc_gfx::rgb;
use sc_hal::Display;
use soc_sc6531e::board::{self, log, Snapshot};
use soc_sc6531e::{hw, power};

#[derive(Clone, Copy)]
struct Found {
    address: u32,
    ours: u32,
    stock: u32,
}

pub struct Report {
    status: &'static [u8],
    differing: u32,
    found: [Found; 20],
    n: usize,
}

fn works() -> bool {
    power::converts() && power::converts() && power::converts()
}

/// Everything is logged to flash as it happens, and every register is logged before it is touched: if the phone hangs,
/// the last entry says on what.
pub fn search(stock: &Snapshot) -> Report {
    let none = Found { address: 0, ours: 0, stock: 0 };
    let mut r = Report { status: b"done", differing: 0, found: [none; 20], n: 0 };
    let Some(ours) = Snapshot::saved() else {
        log(3, 0, 0, 0);
        r.status = b"no capture";
        return r;
    };
    let ok = works();
    let regs = power::battery_registers();
    log(4, ok as u32, (regs[0] as u32) << 16 | regs[1] as u32, (regs[2] as u32) << 16 | regs[3] as u32);
    if !ok {
        r.status = b"ADC fails as stock left it";
        return r;
    }
    let reading = |address: u32| {
        hw::delay_ms(150);
        log(0x20, address, power::raw().map_or(0xffff, u32::from), 0);
    };
    reading(0);
    let total = board::ANALOG_COUNT + board::GPIO_COUNT;
    for i in 0..total {
        let f = match i.checked_sub(board::ANALOG_COUNT) {
            None => Found { address: board::analog_address(i), ours: ours.analog[i] as u32, stock: stock.analog[i] as u32 },
            Some(g) => Found { address: board::gpio_address(g) as u32, ours: ours.gpio[g], stock: stock.gpio[g] },
        };
        if f.ours == f.stock {
            continue;
        }
        r.differing += 1;
        log(0x10, f.address, f.ours, f.stock);
        let write = |v: u32| if i < board::ANALOG_COUNT { hw::adi_write(f.address, v) } else { hw::wr(f.address as usize, v) };
        write(f.ours);
        hw::delay_ms(30);
        if works() {
            reading(f.address);
            continue;
        }
        write(f.stock);
        hw::delay_ms(30);
        log(0x11, f.address, f.ours, f.stock);
        if r.n < r.found.len() {
            r.found[r.n] = f;
            r.n += 1;
        }
        if !works() {
            power::reset();
            if !works() {
                log(0x12, f.address, 0, 0);
                r.status = b"stopped: ADC did not come back";
                break;
            }
        }
    }
    r
}

fn hex(v: u32, out: &mut [u8]) {
    let n = out.len();
    for (i, o) in out.iter_mut().enumerate() {
        *o = b"0123456789abcdef"[(v >> ((n - 1 - i) * 4) & 0xf) as usize];
    }
}

impl Report {
    pub fn draw<D: Display>(&self, d: &mut D) {
        let (bg, fg, hi) = (rgb(0, 0, 0), rgb(230, 230, 230), rgb(255, 200, 0));
        draw_text(d, 0, 4, b"Battery ADC search", hi, bg);
        draw_text(d, 0, 20, self.status, fg, bg);
        let mut line = *b"differing 000   needed 00";
        hex(self.differing, &mut line[10..13]);
        hex(self.n as u32, &mut line[23..25]);
        draw_text(d, 0, 34, &line, fg, bg);
        draw_text(d, 0, 56, b"register  ours     stock", hi, bg);
        for (i, f) in self.found[..self.n].iter().enumerate() {
            let mut l = *b"00000000  00000000 00000000";
            hex(f.address, &mut l[..8]);
            hex(f.ours, &mut l[10..18]);
            hex(f.stock, &mut l[19..]);
            draw_text(d, 0, 70 + i as u16 * 10, &l, fg, bg);
        }
    }
}
