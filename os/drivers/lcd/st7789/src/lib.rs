//! Sitronix ST7789(V) 240x320 RGB565 panel: identification and init sequence only.
//! Pixels are moved by the SoC display DMA, so there is no `Display` impl here.
//!
//! The init sequence is the one the vendor firmware uses for this panel family (gamma, voltage
//! and porch values are module-specific; they are proven on hardware by the fpdoom project).
#![no_std]
use sc_hal::{LcdBus, McuTiming};

/// Value of the "read display ID" (0x04) response, low 24 bits, for this controller.
pub const ID: u32 = 0x858552;
pub const WIDTH: u16 = 240;
pub const HEIGHT: u16 = 320;
pub const TIMING: McuTiming = McuTiming { rcss: 60, rlpw: 80, rhpw: 90, wcss: 60, wlpw: 80, whpw: 80 };

pub fn read_id<B: LcdBus>(bus: &mut B) -> u32 {
    bus.read(0x04, 4) & 0xff_ffff
}

fn cmd<B: LcdBus>(bus: &mut B, c: u8, data: &[u8]) {
    bus.write_cmd(c);
    if !data.is_empty() {
        bus.write_data(data);
    }
}

/// Wake the controller and configure it. `madctl` is the memory-access byte (rotation/RGB order).
/// Ends with the write pointer at (0,0) and RAMWR issued, ready for DMA pixel data.
pub fn init<B: LcdBus>(bus: &mut B, madctl: u8) {
    bus.delay_ms(120);
    cmd(bus, 0x11, &[]); // SLPOUT
    bus.delay_ms(120);
    cmd(bus, 0xb2, &[0x0c, 0x0c, 0x00, 0x33, 0x33]); // porch
    cmd(bus, 0xb7, &[0x35]); // gate control
    cmd(bus, 0xbb, &[0x2b]); // VCOM
    cmd(bus, 0xc0, &[0x2c]);
    cmd(bus, 0xc2, &[0x01]);
    cmd(bus, 0xc3, &[0x17]); // VRH
    cmd(bus, 0xc4, &[0x20]); // VDV
    cmd(bus, 0xc6, &[0x0b]); // frame rate
    cmd(bus, 0xca, &[0x0f]);
    cmd(bus, 0xc8, &[0x08]);
    cmd(bus, 0x55, &[0x90]);
    cmd(bus, 0xd0, &[0xa4, 0xa1]); // power control
    cmd(bus, 0x3a, &[0x55]); // COLMOD: 16 bit/pixel
    cmd(bus, 0xe0, &[0xf0, 0x00, 0x0a, 0x10, 0x12, 0x1b, 0x39, 0x44, 0x47, 0x28, 0x12, 0x10, 0x16, 0x1b]);
    cmd(bus, 0xe1, &[0xf0, 0x00, 0x0a, 0x10, 0x11, 0x1a, 0x3b, 0x34, 0x4e, 0x3a, 0x17, 0x16, 0x21, 0x22]);
    cmd(bus, 0x29, &[]); // DISPON
    cmd(bus, 0x36, &[madctl]);
    cmd(bus, 0x2a, &[0, 0, ((WIDTH - 1) >> 8) as u8, (WIDTH - 1) as u8]);
    cmd(bus, 0x2b, &[0, 0, ((HEIGHT - 1) >> 8) as u8, (HEIGHT - 1) as u8]);
    cmd(bus, 0x2c, &[]); // RAMWR
}
