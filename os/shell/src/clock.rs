//! Wall clock: a date and time set by the user, advanced by the millisecond counter. To survive a reboot it is saved as
//! an offset from the board's RTC (see `settings`).
use crate::draw::{tr, Text};
use core::ptr::addr_of_mut;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DateTime {
    pub year: u16,
    /// 1..=12
    pub month: u8,
    /// 1..=31
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

pub const DEFAULT: DateTime = DateTime { year: 2026, month: 1, day: 1, hour: 12, minute: 0 };

pub fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl DateTime {
    /// Minutes since 2000-01-01 00:00.
    pub(crate) fn to_minutes(self) -> u32 {
        let mut days = 0u32;
        for y in 2000..self.year {
            days += if days_in_month(y, 2) == 29 { 366 } else { 365 };
        }
        for m in 1..self.month {
            days += days_in_month(self.year, m) as u32;
        }
        ((days + self.day as u32 - 1) * 24 + self.hour as u32) * 60 + self.minute as u32
    }

    pub(crate) fn from_minutes(n: u32) -> DateTime {
        let mut t = DateTime { year: 2000, month: 1, day: 1, hour: 0, minute: 0 };
        t.add_minutes(n);
        t
    }

    fn add_minutes(&mut self, n: u32) {
        let m = self.minute as u32 + n;
        self.minute = (m % 60) as u8;
        let h = self.hour as u32 + m / 60;
        self.hour = (h % 24) as u8;
        for _ in 0..h / 24 {
            if self.day < days_in_month(self.year, self.month) {
                self.day += 1;
            } else {
                self.day = 1;
                self.month = self.month % 12 + 1;
                self.year += (self.month == 1) as u16;
            }
        }
    }

    /// 0 = Monday.
    fn weekday(&self) -> usize {
        // Sakamoto's method
        const T: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let y = self.year as u32 - (self.month < 3) as u32;
        let sunday0 = (y + y / 4 - y / 100 + y / 400 + T[self.month as usize - 1] + self.day as u32) % 7;
        (sunday0 as usize + 6) % 7
    }

    /// The number of the week (ISO 8601): that of its Thursday.
    #[cfg(any(test, not(feature = "compact")))]
    pub(crate) fn week(&self) -> u32 {
        let days = |t: &DateTime| t.to_minutes() / 1440;
        let new_year = |year| days(&DateTime { year, month: 1, day: 1, hour: 0, minute: 0 });
        let thursday = days(self) + 3 - self.weekday() as u32;
        let year = (self.year.saturating_sub(1).max(2000)..=self.year + 1).rev().find(|&y| new_year(y) <= thursday).unwrap_or(self.year);
        (thursday - new_year(year)) / 7 + 1
    }

    /// "09:05"
    pub fn time<'b>(&self, buf: &'b mut [u8; 5]) -> &'b str {
        let d = |v: u8| [b'0' + v / 10, b'0' + v % 10];
        let ([a, b], [c, e]) = (d(self.hour), d(self.minute));
        *buf = [a, b, b':', c, e];
        core::str::from_utf8(buf).unwrap_or("")
    }

    /// "17 December"
    pub(crate) fn day_month(&self) -> Text {
        let mut t = Text::new();
        t.say("{} {}", &[&self.day, &tr(MONTHS[self.month.clamp(1, 12) as usize - 1])]);
        t
    }

    /// "Thursday, 17 December"
    pub fn date(&self) -> Text {
        let mut t = Text::new();
        t.say("{}, {} {}", &[&tr(DAYS[self.weekday()]), &self.day, &tr(MONTHS[self.month as usize - 1])]);
        t
    }
}

const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// The day of a stamp of a message or a call, and how many days ago it was, if the clock is set.
fn day_of(t: [u8; 5], now: u32) -> (DateTime, Option<u32>) {
    let d = DateTime { year: 2000 + t[0] as u16, month: t[1].clamp(1, 12), day: t[2].max(1), ..DEFAULT };
    let midnight = |d: DateTime| d.to_minutes() / 1440;
    (d, get(now).and_then(|n| midnight(n).checked_sub(midnight(d))))
}

/// "Today", "Yesterday" or "Sunday, 20 December".
pub(crate) fn day_name(t: [u8; 5], now: u32) -> Text {
    let mut s = Text::new();
    match day_of(t, now) {
        (_, Some(0)) => s.say("Today", &[]),
        (_, Some(1)) => s.say("Yesterday", &[]),
        (d, _) => return d.date(),
    }
    s
}

/// "Today", "Yesterday", the day of the last week, or "02.12".
pub(crate) fn day_short(t: [u8; 5], now: u32) -> Text {
    let mut s = Text::new();
    match day_of(t, now) {
        (_, Some(0 | 1)) => return day_name(t, now),
        (d, Some(2..=6)) => s.say("{}", &[&tr(DAYS[d.weekday()])]),
        _ => s.say("{}", &[&format_args!("{:02}.{:02}", t[2], t[1])]),
    }
    s
}

struct Clock {
    value: DateTime,
    /// The millisecond count at which `value` became the current minute.
    since_ms: u32,
}

impl Clock {
    /// Moves `value` forward by the whole minutes that have passed. Being called at least once per wrap of the
    /// counter (49 days) is enough.
    fn read(&mut self, now_ms: u32) -> DateTime {
        let elapsed = now_ms.wrapping_sub(self.since_ms);
        // The status bar reads the UI's timestamp, which can be a little older than the one the clock was set with.
        if elapsed > u32::MAX / 2 {
            return self.value;
        }
        let minutes = elapsed / 60_000;
        self.value.add_minutes(minutes);
        self.since_ms = self.since_ms.wrapping_add(minutes * 60_000);
        self.value
    }
}

static mut CLOCK: Option<Clock> = None;
/// The time the user just entered, in seconds since 2000, until it has been taken for saving.
static mut ENTERED: Option<i64> = None;

/// Set the clock to what the user entered.
pub fn set(value: DateTime, now_ms: u32) {
    // SAFETY: the OS is single-threaded.
    unsafe {
        addr_of_mut!(CLOCK).write(Some(Clock { value, since_ms: now_ms }));
        addr_of_mut!(ENTERED).write(Some(value.to_minutes() as i64 * 60));
    }
}

/// Set the clock from a saved source, in seconds since 2000-01-01.
pub fn restore(seconds: i64, now_ms: u32) {
    // up to the end of 2099
    if !(0..3_155_760_000).contains(&seconds) {
        return;
    }
    let value = DateTime::from_minutes((seconds / 60) as u32);
    let since_ms = now_ms.wrapping_sub((seconds % 60) as u32 * 1000);
    // SAFETY: the OS is single-threaded.
    unsafe { addr_of_mut!(CLOCK).write(Some(Clock { value, since_ms })) }
}

/// The time the user entered since the last call, in seconds since 2000-01-01.
pub fn take_entered() -> Option<i64> {
    // SAFETY: the OS is single-threaded.
    unsafe { (*addr_of_mut!(ENTERED)).take() }
}

/// `None` until the user has set the clock.
pub fn get(now_ms: u32) -> Option<DateTime> {
    // SAFETY: the OS is single-threaded, and the reference does not outlive this call.
    unsafe { (*addr_of_mut!(CLOCK)).as_mut().map(|c| c.read(now_ms)) }
}

/// The time in seconds since 1970, as far as the clock knows it: it shows local time.
pub fn unix(now_ms: u32) -> Option<u64> {
    get(now_ms).map(|t| 946_684_800 + t.to_minutes() as u64 * 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: u16, month: u8, day: u8, hour: u8, minute: u8) -> DateTime {
        DateTime { year, month, day, hour, minute }
    }

    #[test]
    fn rolls_over_midnight_months_and_years() {
        let mut t = at(2026, 12, 31, 23, 59);
        t.add_minutes(1);
        assert_eq!(t, at(2027, 1, 1, 0, 0));
        let mut t = at(2028, 2, 28, 23, 30);
        t.add_minutes(60);
        assert_eq!(t, at(2028, 2, 29, 0, 30));
        t.add_minutes(24 * 60);
        assert_eq!(t, at(2028, 3, 1, 0, 30));
    }

    #[test]
    fn keeps_time_across_a_counter_wrap() {
        let mut c = Clock { value: at(2026, 6, 1, 10, 0), since_ms: u32::MAX - 30_000 };
        assert_eq!(c.read(29_000), at(2026, 6, 1, 10, 0));
        assert_eq!(c.read(31_000), at(2026, 6, 1, 10, 1));
        assert_eq!(c.read(150_500), at(2026, 6, 1, 10, 3));
    }

    #[test]
    fn a_slightly_older_timestamp_does_not_move_the_clock() {
        let mut c = Clock { value: at(2026, 12, 31, 23, 59), since_ms: 10_000 };
        assert_eq!(c.read(9_950), at(2026, 12, 31, 23, 59));
        assert_eq!(c.read(70_000), at(2027, 1, 1, 0, 0));
    }

    #[test]
    fn minutes_round_trip() {
        for t in [at(2000, 1, 1, 0, 0), at(2024, 2, 29, 23, 59), at(2026, 12, 17, 9, 5), at(2099, 12, 31, 23, 59)] {
            assert_eq!(DateTime::from_minutes(t.to_minutes()), t);
        }
        assert_eq!(at(2000, 1, 2, 0, 0).to_minutes(), 24 * 60);
    }

    #[test]
    fn formats() {
        let mut t = [0; 5];
        assert_eq!(at(2026, 12, 17, 9, 5).time(&mut t), "09:05");
        assert_eq!(at(2026, 12, 17, 9, 5).date().as_str(), "Thursday, 17 December");
        assert_eq!(at(2027, 1, 3, 0, 0).date().as_str(), "Sunday, 3 January");
    }
}
