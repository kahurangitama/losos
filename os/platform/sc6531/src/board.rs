//! Registers that could decide whether the battery voltage reaches the ADC: analog-die configuration and GPIOs. Our
//! firmware saves them (`adc-capture`), and the `adcfind` hook compares them with what the vendor firmware has.
use crate::hw::{adi_read, apb_power_on, clr, rd, set};

/// Analog-die register ranges, as `(first address, registers)`: pin control, then audio/global/power/charger.
const ANALOG: [(u32, usize); 2] = [(0x8200_1100, 32), (0x8200_1380, 144)];
pub const ANALOG_COUNT: usize = ANALOG[0].1 + ANALOG[1].1;
pub const GPIO_BANKS: usize = 5;
/// Data, data mask, direction of each bank.
pub const GPIO_OFFSETS: [usize; 3] = [0x00, 0x04, 0x08];
pub const GPIO_COUNT: usize = GPIO_BANKS * 3;

/// Where the capture is kept in flash: a sector of the messages record, which such a build does without.
pub const CAPTURE_AT: usize = 0x39_c000;
pub const MAGIC: u32 = u32::from_le_bytes(*b"ADC1");
pub const BYTES: usize = 4 + ANALOG_COUNT * 2 + GPIO_COUNT * 4;

/// Where the `adcfind` hook logs what it does, 16 bytes per entry, to be read from a flash dump.
pub const LOG_AT: usize = 0x39_d000;

#[cfg(feature = "adcfind")]
pub use crate::nor::leave_qpi;

#[cfg(feature = "adcfind")]
pub fn log(tag: u32, a: u32, b: u32, c: u32) {
    static mut NEXT: usize = 0;
    let mut entry = [0; 16];
    for (o, v) in entry.chunks_exact_mut(4).zip([tag, a, b, c]) {
        o.copy_from_slice(&v.to_le_bytes());
    }
    // SAFETY: single-threaded.
    unsafe {
        let at = core::ptr::addr_of!(NEXT).read();
        core::ptr::addr_of_mut!(NEXT).write(at + 1);
        crate::nor::log_program(at * 16, &entry);
    }
}

pub fn analog_address(mut i: usize) -> u32 {
    for (base, n) in ANALOG {
        if i < n {
            return base + i as u32 * 4;
        }
        i -= n;
    }
    0
}

/// The torch LED: GPIO number 1 = bank 0, bit 1, active high (stock board table entry 89, see docs/TORCH.md).
pub const TORCH_GPIO: usize = 1;

/// Enables the boost converter of the USB type A output: GPIO 18 = bank 1, bit 2, active high (stock board table entry 90,
/// see docs/refs/POWER_BANK.all.md). Stock drives it low at boot.
pub const POWER_BANK_GPIO: usize = 18;

/// Drive GPIO `pin` (bank = pin / 16, 16 bits per bank; datasheet 5.17: DATA, DMSK, DIR at +0, +4, +8) as an output.
/// The pin's function must already be GPIO (pin mux); nothing here changes it.
pub fn gpio_out(pin: usize, high: bool) {
    let (base, bit) = (0x8a00_0000 + pin / 16 * 0x80, 1u32 << (pin % 16));
    apb_power_on(0x80_0080);
    set(base + 4, bit); // DMSK: the bit may be written
    set(base + 8, bit); // DIR: output
    if high {
        set(base, bit);
    } else {
        clr(base, bit);
    }
}

pub fn gpio_address(i: usize) -> usize {
    0x8a00_0000 + i / 3 * 0x80 + GPIO_OFFSETS[i % 3]
}

pub struct Snapshot {
    pub analog: [u16; ANALOG_COUNT],
    pub gpio: [u32; GPIO_COUNT],
}

impl Snapshot {
    pub fn read() -> Snapshot {
        apb_power_on(0x80_0080); // GPIO registers are not readable unclocked
        let mut s = Snapshot { analog: [0; ANALOG_COUNT], gpio: [0; GPIO_COUNT] };
        for (i, v) in s.analog.iter_mut().enumerate() {
            *v = adi_read(analog_address(i)) as u16;
        }
        for (i, v) in s.gpio.iter_mut().enumerate() {
            *v = rd(gpio_address(i));
        }
        s
    }

    pub fn to_bytes(&self) -> [u8; BYTES] {
        let mut out = [0; BYTES];
        out[..4].copy_from_slice(&MAGIC.to_le_bytes());
        let (a, g) = out[4..].split_at_mut(ANALOG_COUNT * 2);
        for (o, v) in a.chunks_exact_mut(2).zip(&self.analog) {
            o.copy_from_slice(&v.to_le_bytes());
        }
        for (o, v) in g.chunks_exact_mut(4).zip(&self.gpio) {
            o.copy_from_slice(&v.to_le_bytes());
        }
        out
    }

    /// The capture in flash, if there is one.
    pub fn saved() -> Option<Snapshot> {
        let byte = |i: usize| unsafe { core::ptr::read_volatile((CAPTURE_AT + i) as *const u8) };
        if u32::from_le_bytes(core::array::from_fn(byte)) != MAGIC {
            return None;
        }
        let mut s = Snapshot { analog: [0; ANALOG_COUNT], gpio: [0; GPIO_COUNT] };
        for (i, v) in s.analog.iter_mut().enumerate() {
            *v = u16::from_le_bytes([byte(4 + i * 2), byte(5 + i * 2)]);
        }
        for (i, v) in s.gpio.iter_mut().enumerate() {
            *v = u32::from_le_bytes(core::array::from_fn(|k| byte(4 + ANALOG_COUNT * 2 + i * 4 + k)));
        }
        Some(s)
    }
}
