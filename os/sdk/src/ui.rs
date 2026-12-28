//! Safe wrapper over `UiApi`: widgets provided by the OS. Get one with [`crate::Sys::ui`].
pub use sc_abi::{align, font};
use sc_abi::{UiApi, UiObj};

#[derive(Clone, Copy)]
pub struct Ui(&'static UiApi);

/// A widget. Valid until an ancestor is cleared or the app returns.
#[derive(Clone, Copy)]
pub struct Obj {
    api: &'static UiApi,
    raw: UiObj,
}

/// A calendar date and time of day.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WallTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl WallTime {
    /// From seconds since 2000-01-01 00:00 (the System API's wall clock).
    pub fn from_seconds(s: i64) -> WallTime {
        let days = s.div_euclid(86_400);
        let rest = s.rem_euclid(86_400);
        let (mut year, mut d) = (2000i64, days);
        loop {
            let len = if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 { 366 } else { 365 };
            if d < len {
                break;
            }
            d -= len;
            year += 1;
        }
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let lengths = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let mut month = 0;
        while d >= lengths[month] {
            d -= lengths[month];
            month += 1;
        }
        WallTime { year: year as u16, month: month as u8 + 1, day: d as u8 + 1, hour: (rest / 3600) as u8, minute: (rest / 60 % 60) as u8, second: (rest % 60) as u8 }
    }
}

impl Ui {
    /// The wall-clock time in seconds since 2000-01-01, if this firmware provides it and the user has set the clock.
    pub fn wall_seconds(&self) -> Option<i64> {
        let api = self.0;
        if (api.size as usize) < core::mem::offset_of!(UiApi, wall_clock) + core::mem::size_of::<usize>() {
            return None;
        }
        let s = (api.wall_clock)();
        (s >= 0).then_some(s)
    }

    pub fn wall_time(&self) -> Option<WallTime> {
        self.wall_seconds().map(WallTime::from_seconds)
    }

    pub(crate) fn new(api: &UiApi) -> Ui {
        // SAFETY: the OS keeps the table alive for longer than any app run.
        Ui(unsafe { &*(api as *const UiApi) })
    }
    /// The app's full-screen root object.
    pub fn screen(&self) -> Obj {
        Obj { api: self.0, raw: (self.0.screen)() }
    }
    /// Width of `text` as one line of a label in `font`, and the height of a line. `None` on a system that does not tell (before 0.9.5).
    pub fn text_size(&self, font: u32, text: &str) -> Option<(i32, i32)> {
        let api = self.0;
        if (api.size as usize) < core::mem::offset_of!(UiApi, text_size) + core::mem::size_of::<usize>() {
            return None;
        }
        let n = (api.text_size)(font, text.as_ptr(), text.len());
        Some(((n & 0xffff) as i32, (n >> 16) as i32))
    }
    /// Clear the screen and draw the standard page: status bar, title, soft-key labels.
    pub fn page(&self, title: &str, left: &str, right: &str) -> Obj {
        let s = self.screen();
        s.clear();
        (self.0.page)(s.raw, title.as_ptr(), title.len(), left.as_ptr(), left.len(), right.as_ptr(), right.len());
        s
    }
}

impl Obj {
    /// Draw the OS status bar (clock, battery) on top of this object; for apps that draw their own page instead of [`Ui::page`].
    pub fn status_bar(self) {
        if self.api.size as usize >= core::mem::offset_of!(UiApi, status_bar) + core::mem::size_of::<usize>() {
            (self.api.status_bar)(self.raw)
        }
    }
    pub fn clear(self) {
        (self.api.clear)(self.raw)
    }
    /// A new transparent rectangle inside this object.
    pub fn rect(self, x: i32, y: i32, w: i32, h: i32) -> Obj {
        Obj { api: self.api, raw: (self.api.rect)(self.raw, x, y, w, h) }
    }
    pub fn fill(self, rgb: u32, radius: i32) -> Obj {
        self.fill_opa(rgb, 255, radius)
    }
    pub fn fill_opa(self, rgb: u32, opa: u8, radius: i32) -> Obj {
        (self.api.fill)(self.raw, rgb, opa as u32, radius);
        self
    }
    pub fn gradient(self, rgb: u32) -> Obj {
        (self.api.gradient)(self.raw, rgb);
        self
    }
    pub fn border(self, rgb: u32, width: i32) -> Obj {
        (self.api.border)(self.raw, rgb, width);
        self
    }
    pub fn scrollable(self) -> Obj {
        (self.api.scrollable)(self.raw);
        self
    }
    pub fn scroll_to(self, y: i32, animated: bool) {
        (self.api.scroll_to)(self.raw, y, animated as u32)
    }
    /// `font` and `align` are constants from [`font`] and [`align`].
    pub fn label(self, x: i32, y: i32, w: i32, font: u32, rgb: u32, align: u32, text: &str) -> Obj {
        Obj { api: self.api, raw: (self.api.label)(self.raw, x, y, w, font, rgb, align, text.as_ptr(), text.len()) }
    }
    pub fn set_text(self, text: &str) {
        (self.api.set_text)(self.raw, text.as_ptr(), text.len())
    }
    /// Show `w * h` RGB565 pixels at (x, y). The pixels must stay valid while the object exists; one image at a time.
    pub fn image(self, x: i32, y: i32, w: i32, h: i32, px: &[u16]) -> Obj {
        assert!(px.len() >= (w * h) as usize);
        Obj { api: self.api, raw: (self.api.image)(self.raw, x, y, w, h, px.as_ptr()) }
    }
    pub fn resize(self, w: i32, h: i32) {
        (self.api.resize)(self.raw, w, h)
    }
    pub fn set_pos(self, x: i32, y: i32) {
        (self.api.set_pos)(self.raw, x, y)
    }
    pub fn ellipsis(self, h: i32) -> Obj {
        (self.api.ellipsis)(self.raw, h);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_time_from_seconds() {
        assert_eq!(WallTime::from_seconds(0), WallTime { year: 2000, month: 1, day: 1, hour: 0, minute: 0, second: 0 });
        // 2000-02-29 is day 59 (leap year)
        assert_eq!(WallTime::from_seconds(59 * 86_400 + 3661).day, 29);
        assert_eq!(WallTime::from_seconds(60 * 86_400).month, 3);
        // 2026-12-18 12:34:56
        let days = (0..26).map(|y| if (2000 + y) % 4 == 0 { 366 } else { 365 }).sum::<i64>() + 334 + 17;
        let t = WallTime::from_seconds(days * 86_400 + 12 * 3600 + 34 * 60 + 56);
        assert_eq!((t.year, t.month, t.day, t.hour, t.minute, t.second), (2026, 12, 18, 12, 34, 56));
    }
}
