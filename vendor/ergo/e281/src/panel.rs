//! Panel selection. An image with the passport of a phone (`sc_hal::phone`) knows the panels of that phone and nothing else; one without is for
//! the E281, which ships a GC9307 module; an ST7789 id (what the emulator reports, and a plausible second-source part) is also accepted there.
//! Anything else is refused: an unknown controller is never sent an init sequence.
use drv_lcd_gc9307 as gc9307;
use drv_lcd_st7789 as st7789;
use sc_hal::{LcdBus, McuTiming};
use soc_sc6531e::lcd::{LcdcDisplay, Lcm};

/// The display this image is made for.
pub const SIZE: (u16, u16) = if cfg!(feature = "s160x128") {
    (160, 128)
} else if cfg!(feature = "s120x160") {
    (120, 160)
} else if cfg!(feature = "compact") {
    (128, 160)
} else {
    (240, 320)
};

#[derive(Clone, Copy)]
pub enum Panel {
    Gc9307,
    St7789,
    /// From the passport.
    Listed(sc_hal::phone::Panel<'static>),
}

/// Read the controller id and map it to a supported panel.
pub fn identify(id: u32) -> Option<Panel> {
    if let Some(p) = soc_sc6531e::phone() {
        return p.panels().find(|p| p.id == id && (p.width, p.height) == SIZE).map(Panel::Listed);
    }
    if SIZE != (240, 320) {
        return None; // no board of ours has a small panel: such an image lives by its passport
    }
    match id {
        gc9307::ID => Some(Panel::Gc9307),
        st7789::ID => Some(Panel::St7789),
        _ => None,
    }
}

pub fn read_id(lcm: &mut Lcm) -> u32 {
    // all controllers here answer the standard 0x04 id read
    lcm.read(0x04, 4) & 0xff_ffff
}

pub fn timing(p: &Panel) -> &McuTiming {
    match p {
        Panel::Gc9307 => &gc9307::TIMING,
        Panel::St7789 => &st7789::TIMING,
        Panel::Listed(p) => &p.timing,
    }
}

/// Select the panel's bus timing, then run its (default) init sequence.
pub fn init(lcm: &mut Lcm, p: Panel) {
    lcm.set_timing(timing(&p));
    match p {
        Panel::Gc9307 => gc9307::init(lcm, gc9307::MADCTL),
        Panel::St7789 => st7789::init(lcm, 0x00),
        Panel::Listed(p) => p.init(lcm),
    }
}

/// Let the user's picture settings reach the panel. The ST7789 has no such settings here, and those of the GC9307 are for the module of the E281.
#[allow(dead_code)] // not used by the bring-up binary
pub fn tunable(lcd: &mut LcdcDisplay, p: Panel) {
    if matches!(p, Panel::Gc9307) {
        lcd.on_picture(gc9307::set_picture);
    }
}

/// Use the panel's bus timing without sending any init (bring-up: panel left as the vendor ps set it).
#[allow(dead_code)] // used by the bring-up binary only
pub fn timing_only(lcm: &mut Lcm, p: Panel) {
    lcm.set_timing(timing(&p));
}
