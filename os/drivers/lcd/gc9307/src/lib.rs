//! GalaxyCore GC9307 240x320 RGB565 panel: identification and init sequences only.
//!
//! The stock Ergo E281 firmware never sends an init sequence on its own path (it reads the id and
//! sets MADCTL 0x48 + the window), so the sequences below come from the fpdoom project, which runs
//! on several GC9307 phones. Module-specific values (gamma, voltage) can differ between panels:
//! `init_chip1` is the default (first match in fpdoom's table), `init_alt` the other 8-bit-bus variant.
#![no_std]
use sc_hal::{LcdBus, McuTiming};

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

/// Default init (fpdoom `cmd9307_chip1`).
pub fn init<B: LcdBus>(bus: &mut B, madctl: u8) {
    init_chip1(bus, madctl)
}

pub fn init_chip1<B: LcdBus>(bus: &mut B, madctl: u8) {
    cmd(bus, 0xfe, &[]); // inter register enable 1
    cmd(bus, 0xef, &[]); // inter register enable 2
    cmd(bus, 0x3a, &[0x05]); // 16 bit/pixel
    cmd(bus, 0x21, &[]);
    cmd(bus, 0x86, &[0x98]);
    cmd(bus, 0x89, &[0x03]);
    cmd(bus, 0x8b, &[0x84]);
    cmd(bus, 0x8d, &[0x33]);
    cmd(bus, 0x8e, &[0x0f]);
    cmd(bus, 0xe8, &[0x12, 0x00]);
    cmd(bus, 0xff, &[0x62]);
    cmd(bus, 0x99, &[0x3e]);
    cmd(bus, 0x9d, &[0x4b]);
    cmd(bus, 0x98, &[0x3e]);
    cmd(bus, 0x9c, &[0x4b]);
    cmd(bus, 0xc3, &[0x2f]);
    cmd(bus, 0xc4, &[0x0b]);
    cmd(bus, 0xc9, &[0x0a]);
    cmd(bus, 0xf0, &[0x47, 0x0c, 0x0c, 0x0f, 0x1e, 0x49]);
    cmd(bus, 0xf1, &[0x59, 0x95, 0x94, 0x28, 0x29, 0xaf]);
    cmd(bus, 0xf2, &[0x47, 0x0c, 0x0c, 0x0f, 0x1e, 0x49]);
    cmd(bus, 0xf3, &[0x59, 0x95, 0x94, 0x28, 0x29, 0xaf]);
    cmd(bus, 0x35, &[0x00]); // tearing effect line off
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
