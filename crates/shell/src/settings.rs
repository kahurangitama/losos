//! The part of the shell's state that is saved in flash.
use crate::draw::{set_theme, theme_index, THEMES};
use crate::{clock, Shell, BACKLIGHT_TIMES, FONT_SIZES, LOCK_TIMES, MENU_LAYOUTS, PROFILES};

const VERSION: u8 = 1;
const PATH: usize = 160;
/// Enough for [`Shell::encode_settings`].
pub const ENCODED_MAX: usize = 24 + PATH + 12;

/// Where the wallpaper came from: `#2` for a built-in one, a path for a picture, empty if none was chosen.
#[derive(Clone, Copy)]
pub struct Source {
    buf: [u8; PATH],
    len: u8,
}

impl Source {
    pub const NONE: Source = Source { buf: [0; PATH], len: 0 };

    pub fn new(s: &str) -> Source {
        let mut out = Source::NONE;
        if s.len() <= PATH {
            out.buf[..s.len()].copy_from_slice(s.as_bytes());
            out.len = s.len() as u8;
        }
        out
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }
}

impl Shell {
    pub(crate) fn encode_settings(&self, out: &mut [u8; ENCODED_MAX]) -> usize {
        out.fill(0);
        out[0] = VERSION;
        out[1] = self.brightness as u8 | (self.menu_layout as u8) << 4; // brightness is 1..=8: the high bits were free
        for (o, &v) in out[2..5].iter_mut().zip(&self.volumes) {
            *o = v as u8;
        }
        out[5] = self.profile as u8;
        out[6] = self.backlight_time as u8;
        out[7] = self.lock_time as u8;
        out[8] = self.font_size as u8;
        out[9] = theme_index() as u8;
        if let Some((offset, rtc)) = self.clock_offset {
            out[10] = 1;
            out[11..19].copy_from_slice(&offset.to_le_bytes());
            out[19..23].copy_from_slice(&rtc.to_le_bytes());
        }
        let path = self.wallpaper_source.as_str().as_bytes();
        out[23] = path.len() as u8;
        out[24..24 + path.len()].copy_from_slice(path);
        // the launcher order follows the path (older saves end after the path)
        let end = 24 + path.len();
        out[end..end + 9].copy_from_slice(&self.menu_order);
        out[end + 9] = self.alarm_on as u8;
        out[end + 10] = self.alarm_h;
        out[end + 11] = self.alarm_m;
        end + 12
    }

    /// Apply saved settings. Values this version does not know are clamped; anything unreadable is ignored.
    pub(crate) fn decode_settings(&mut self, data: &[u8]) {
        let path_end = 24 + data.get(23).copied().unwrap_or(0) as usize;
        if data.len() < 24 || data[0] != VERSION || data.len() < path_end || !matches!(data.len() - path_end, 0 | 9 | 12) {
            return;
        }
        let index = |v: u8, len: usize| (v as usize).min(len - 1);
        self.brightness = (data[1] as u32 & 0xf).clamp(1, 8);
        self.menu_layout = index(data[1] >> 4, MENU_LAYOUTS.len());
        for (v, &b) in self.volumes.iter_mut().zip(&data[2..5]) {
            *v = index(b, 9);
        }
        self.profile = index(data[5], PROFILES.len());
        self.backlight_time = index(data[6], BACKLIGHT_TIMES.len());
        self.lock_time = index(data[7], LOCK_TIMES.len());
        self.font_size = index(data[8], FONT_SIZES.len());
        set_theme(index(data[9], THEMES.len()));
        self.clock_offset = (data[10] == 1).then(|| {
            (i64::from_le_bytes(data[11..19].try_into().unwrap()), u32::from_le_bytes(data[19..23].try_into().unwrap()))
        });
        self.wallpaper_source = core::str::from_utf8(&data[24..path_end]).map_or(Source::NONE, Source::new);
        self.menu_order = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        self.alarm_on = false;
        if data.len() >= path_end + 9 {
            let o = &data[path_end..path_end + 9];
            // only a permutation of 0..9 is a launcher order
            if (0..9u8).all(|v| o.contains(&v)) {
                self.menu_order.copy_from_slice(o);
            }
        }
        if data.len() == path_end + 12 {
            self.alarm_on = data[path_end + 9] == 1;
            (self.alarm_h, self.alarm_m) = (data[path_end + 10].min(23), data[path_end + 11].min(59));
        }
    }

    /// Start the clock from the RTC, if the saved offset still applies to it.
    pub(crate) fn restore_clock(&mut self, rtc: Option<u32>, now_ms: u32) {
        match (self.clock_offset, rtc) {
            // an RTC that reads less than it once did has lost power and started over
            (Some((offset, then)), Some(rtc)) if rtc >= then => clock::restore(rtc as i64 + offset, now_ms),
            (Some(_), Some(_)) => self.clock_offset = None,
            _ => {}
        }
    }

    /// Call after the user may have set the clock.
    pub(crate) fn note_clock(&mut self, rtc: Option<u32>) {
        if let Some(wall) = clock::take_entered() {
            self.clock_offset = rtc.map(|r| (wall - r as i64, r));
        }
    }

    pub(crate) fn font_is_large(&self) -> bool {
        self.font_size == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut a = Shell::new();
        a.brightness = 3;
        a.volumes = [5, 2, 1];
        (a.profile, a.backlight_time, a.lock_time, a.font_size) = (2, 4, 0, 1);
        a.menu_layout = 1;
        (a.alarm_on, a.alarm_h, a.alarm_m) = (true, 6, 45);
        a.menu_order = [3, 1, 2, 0, 4, 5, 6, 8, 7];
        a.clock_offset = Some((-12345, 999));
        a.wallpaper_source = Source::new("/Photos/beach.jpg");
        let mut buf = [0; ENCODED_MAX];
        let n = a.encode_settings(&mut buf);
        let mut b = Shell::new();
        b.decode_settings(&buf[..n]);
        assert_eq!((b.brightness, b.volumes, b.profile, b.backlight_time, b.lock_time, b.font_size), (3, [5, 2, 1], 2, 4, 0, 1));
        assert_eq!(b.menu_layout, 1);
        assert_eq!((b.alarm_on, b.alarm_h, b.alarm_m), (true, 6, 45));
        assert_eq!(b.menu_order, [3, 1, 2, 0, 4, 5, 6, 8, 7]);
        // a save from before the order existed keeps the default one, and a broken order is dropped
        let mut old = Shell::new();
        old.decode_settings(&buf[..n - 12]);
        assert_eq!(old.menu_order, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        buf[n - 4] = 3;
        old.decode_settings(&buf[..n]);
        assert_eq!(old.menu_order, [0, 1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(b.clock_offset, Some((-12345, 999)));
        assert_eq!(b.wallpaper_source.as_str(), "/Photos/beach.jpg");
    }

    #[test]
    fn garbage_is_clamped_or_ignored() {
        let mut s = Shell::new();
        s.decode_settings(&[9; 10]);
        assert_eq!(s.brightness, 8);
        let mut d = [255u8; 24];
        d[0] = VERSION;
        d[23] = 0;
        s.decode_settings(&d);
        assert!(s.brightness == 8 && s.volumes == [8; 3] && s.profile == 2);
    }
}
