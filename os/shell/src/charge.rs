//! The charge the user sees. One converter step is about a percent, so the measured value flickers; this one does not.
use sc_hal::Battery;

/// Readings in a row that have to agree before the shown value moves by one percent.
const AGREE: u8 = 5;
/// While charging the value only rises and on battery it only falls, unless the reading is this far on the other side.
const AGAINST: u8 = 5;
/// From this far off fewer readings are enough: the voltage has another scale on the cable, so it differs at once by up to
/// 20 percent when the cable is pulled, and the shown value walks there.
const FAR: u8 = 10;
const AGREE_FAR: u8 = 2;

#[derive(Clone, Copy, Default)]
pub struct Charge {
    shown: Option<u8>,
    agree: u8,
}

impl Charge {
    /// Take in a reading. Starts afresh when the battery comes or goes.
    pub fn update(&mut self, battery: Option<Battery>) {
        let Some(b) = battery.filter(|b| b.present) else {
            *self = Self::default();
            return;
        };
        let Some(shown) = self.shown else {
            *self = Self { shown: Some(b.percent), agree: 0 };
            return;
        };
        let up = b.percent > shown;
        let needed = if up == b.charging { 1 } else { AGAINST };
        let off = b.percent.abs_diff(shown);
        if off < needed {
            self.agree = 0;
            return;
        }
        self.agree += 1;
        if self.agree >= if off >= FAR { AGREE_FAR } else { AGREE } {
            self.agree = 0;
            self.shown = Some(if up { shown + 1 } else { shown - 1 });
        }
    }

    pub fn percent(&self) -> Option<u8> {
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(c: &mut Charge, charging: bool, percents: &[u8]) -> Option<u8> {
        for &percent in percents {
            c.update(Some(Battery { percent, millivolts: 3800, raw: 0, calibration: (0, 0), charging, charger: 0, detect: 0, present: true }));
        }
        c.percent()
    }

    #[test]
    fn flicker_does_not_show() {
        for charging in [false, true] {
            let mut c = Charge::default();
            assert_eq!(run(&mut c, charging, &[50]), Some(50));
            for _ in 0..50 {
                assert_eq!(run(&mut c, charging, &[51, 49, 50, 49, 51]), Some(50));
            }
        }
    }

    #[test]
    fn follows_a_real_change() {
        let mut c = Charge::default();
        run(&mut c, false, &[50]);
        assert_eq!(run(&mut c, false, &[48; 10]), Some(48));
        assert_eq!(run(&mut c, false, &[51; 50]), Some(48), "does not rise on battery");
        assert_eq!(run(&mut c, false, &[60; 100]), Some(56), "unless it was well off");
        assert_eq!(run(&mut c, true, &[57; 5]), Some(57));
        assert_eq!(run(&mut c, false, &[36]), Some(57), "pulling the cable does not jump");
        assert_eq!(run(&mut c, false, &[36; 23]), Some(45));
        assert_eq!(run(&mut c, false, &[36; 45]), Some(36));
        c.update(None);
        assert_eq!(c.percent(), None);
        assert_eq!(run(&mut c, false, &[0]), Some(0));
    }
}
