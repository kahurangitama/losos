//! E281 panel selection: the phone ships a GC9307 module; an ST7789 id (what the emulator reports,
//! and a plausible second-source part) is also accepted. Anything else is refused: an unknown
//! controller is never sent an init sequence.
use drv_lcd_gc9307 as gc9307;
use drv_lcd_st7789 as st7789;
use sc_hal::{LcdBus, McuTiming};
use soc_sc6531e::lcd::{LcdcDisplay, Lcm};

#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Gc9307,
    St7789,
}

/// Read the controller id and map it to a supported panel.
pub fn identify(id: u32) -> Option<Panel> {
    match id {
        gc9307::ID => Some(Panel::Gc9307),
        st7789::ID => Some(Panel::St7789),
        _ => None,
    }
}

pub fn read_id(lcm: &mut Lcm) -> u32 {
    // both controllers answer the standard 0x04 id read
    lcm.read(0x04, 4) & 0xff_ffff
}

pub fn timing(p: Panel) -> &'static McuTiming {
    match p {
        Panel::Gc9307 => &gc9307::TIMING,
        Panel::St7789 => &st7789::TIMING,
    }
}

/// Select the panel's bus timing, then run its (default) init sequence.
pub fn init(lcm: &mut Lcm, p: Panel) {
    lcm.set_timing(timing(p));
    match p {
        Panel::Gc9307 => gc9307::init(lcm, gc9307::MADCTL),
        Panel::St7789 => st7789::init(lcm, 0x00),
    }
}

/// Let the user's picture settings reach the panel. The ST7789 has no such settings here.
#[allow(dead_code)] // not used by the bring-up binary
pub fn tunable(lcd: &mut LcdcDisplay, p: Panel) {
    if p == Panel::Gc9307 {
        lcd.on_picture(gc9307::set_picture);
    }
}

/// Use the panel's bus timing without sending any init (bring-up: panel left as the vendor ps set it).
#[allow(dead_code)] // used by the bring-up binary only
pub fn timing_only(lcm: &mut Lcm, p: Panel) {
    lcm.set_timing(timing(p));
}
