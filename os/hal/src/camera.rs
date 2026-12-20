//! Camera types shared by the HAL, the kernel shims and the platform drivers, and the pure part of sensor identification.
//!
//! What is known (see docs/CAMERA.md): the stock firmware has drivers for three small SPI-interface sensors, `bf3a01`,
//! `GC6153` and `bf30a2` (all about 0.3 MP). The sensor is controlled over I2C0 (SCL0/SDA0) and powered by the VCAM LDOs.
//! Which one is fitted to a given phone is not known; the probe reads what answers on the bus.

/// A working sensor, as the OS describes it to apps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraInfo {
    pub width: u16,
    pub height: u16,
    pub name: [u8; 12],
    /// The torch LED can serve as flash.
    pub flash: bool,
}

impl CameraInfo {
    pub fn named(width: u16, height: u16, name: &str, flash: bool) -> CameraInfo {
        let mut n = [0u8; 12];
        let b = name.as_bytes();
        n[..b.len().min(12)].copy_from_slice(&b[..b.len().min(12)]);
        CameraInfo { width, height, name: n, flash }
    }

    pub fn name_str(&self) -> &str {
        let end = self.name.iter().position(|&c| c == 0).unwrap_or(12);
        core::str::from_utf8(&self.name[..end]).unwrap_or("")
    }
}

/// Sensors the stock firmware knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sensor {
    Unknown,
    Bf30a2,
    Gc6153,
    Bf3a01,
}

impl Sensor {
    pub fn name(self) -> &'static str {
        match self {
            Sensor::Unknown => "unknown",
            Sensor::Bf30a2 => "BF30A2",
            Sensor::Gc6153 => "GC6153",
            Sensor::Bf3a01 => "BF3A01",
        }
    }
}

/// Registers the probe reads from every device that answers: the two ID pairs vendors of these sensors use.
pub const ID_REGS: [u8; 4] = [0xf0, 0xf1, 0xfc, 0xfd];

/// Identify the sensor from the bytes read at `ID_REGS` (`f0`, `f1`, `fc`, `fd`). BF30A2: fc = 0x3b, fd = 0x02 (the stock
/// sensor table at ps.bin 0xa6124, and read back on an E281 at I2C address 0x6e: f0 f1 fc fd = d3 00 3b 02). The other two
/// patterns are guesses, not verified on hardware.
pub fn identify(id: [u8; 4]) -> Sensor {
    match id {
        [0x61, 0x53, _, _] => Sensor::Gc6153,
        [_, _, 0x3b, 0x02] => Sensor::Bf30a2,
        [_, _, 0x3a, 0x01] => Sensor::Bf3a01,
        _ => Sensor::Unknown,
    }
}

/// One device that answered on the sensor I2C bus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BusDevice {
    /// 7-bit address.
    pub addr: u8,
    /// Bytes read at `ID_REGS`; `ok` bit i says byte i was read.
    pub id: [u8; 4],
    pub ok: u8,
}

/// Result of `Platform::camera_probe`, for the Tests page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraProbe {
    /// The platform can probe at all.
    pub supported: bool,
    /// Sensor supply (VCAM LDOs) was switched on for the probe.
    pub powered: bool,
    /// Sensor power-down pin released, master clock running.
    pub released: bool,
    /// I2C controller worked (bus not stuck).
    pub bus_ok: bool,
    pub devices: [BusDevice; 4],
    pub n_devices: u8,
    /// Raw state of SCL and SDA before any transfer (bit 0 SCL, bit 1 SDA): both 1 = pulled up and idle.
    pub lines: u8,
    /// How the I2C0 block's clock came on: 255 = not at all, 254 = it already was, else the APB enable bit that did it.
    pub bus_clock: u8,
    /// Times the sensor master clock was toggled by software while waiting for the bus (0 = not done).
    pub mclk_toggles: u32,
    /// SCL0/SDA0 pad registers as set for the first try.
    pub pads: [u32; 2],
    /// Levels of SCL0/SDA0 as GPIO inputs: bit 0 SCL, bit 1 SDA without pull-up; bit 2 SCL, bit 3 SDA with it.
    pub gpio_lv: u8,
    /// I2C0 CONTROL register before and after enabling the module.
    pub ctrl: [u32; 2],
    /// Which pad function pair answered: index into (0,0) (0,1) (1,1) (1,0) for (SCL, SDA); 255 = none.
    pub fn_hit: u8,
}

/// Result of `Platform::camera_capture_test`: one frame requested the way the stock firmware starts its preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptureProbe {
    /// The platform can try.
    pub supported: bool,
    /// Sensor register table written without a bus error.
    pub sensor_ok: bool,
    /// DCAM interrupt status values seen while waiting (first changes), 0 = none.
    pub status: [u32; 4],
    /// Polls of the status register until the first non-zero value (0 = never).
    pub polls: u32,
    /// DCAM registers read back after the configuration: 0x00, 0x04, 0x20, 0x64.
    pub regs: [u32; 4],
    /// Bytes of the Y plane that are not zero, of 76800.
    pub nonzero: u32,
    /// Mean of the Y plane.
    pub mean: u32,
}

/// Size of the test frame: 320 x 240, Y plane then an interleaved Cb/Cr plane of the same size.
pub const TEST_W: usize = 320;
pub const TEST_H: usize = 240;

impl CameraProbe {
    /// Best identification among the devices that answered.
    pub fn sensor(&self) -> Sensor {
        self.devices[..self.n_devices as usize]
            .iter()
            .map(|d| if d.ok == 0xf { identify(d.id) } else { Sensor::Unknown })
            .find(|s| *s != Sensor::Unknown)
            .unwrap_or(Sensor::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identify_by_id_bytes() {
        assert_eq!(identify([0x61, 0x53, 0, 0]), Sensor::Gc6153);
        assert_eq!(identify([0xd3, 0, 0x3b, 0x02]), Sensor::Bf30a2);
        assert_eq!(identify([0xff, 0xff, 0x3a, 0x01]), Sensor::Bf3a01);
        assert_eq!(identify([0; 4]), Sensor::Unknown);
        assert_eq!(identify([0xff; 4]), Sensor::Unknown);
    }

    #[test]
    fn probe_picks_the_first_known_sensor_among_devices() {
        let mut p = CameraProbe { n_devices: 2, ..CameraProbe::default() };
        p.devices[0] = BusDevice { addr: 0x50, id: [0xff; 4], ok: 0xf };
        p.devices[1] = BusDevice { addr: 0x20, id: [0x61, 0x53, 0, 0], ok: 0xf };
        assert_eq!(p.sensor(), Sensor::Gc6153);
        p.devices[1].ok = 0x3; // a partial read is not trusted
        assert_eq!(p.sensor(), Sensor::Unknown);
    }

    #[test]
    fn info_names() {
        let i = CameraInfo::named(640, 480, "GC6153", true);
        assert_eq!(i.name_str(), "GC6153");
        assert_eq!(CameraInfo::named(1, 1, "AVERYLONGNAMEHERE", false).name_str().len(), 12);
    }
}
