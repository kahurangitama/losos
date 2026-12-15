//! Proleptic Gregorian date arithmetic. No clock access, no division-heavy tricks.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Date {
    pub y: u16,
    pub m: u8, // 1..=12
    pub d: u8, // 1..=31
}

pub const MIN_YEAR: u16 = 1900;
pub const MAX_YEAR: u16 = 2099;

pub fn is_leap(y: u16) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: u16, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => if is_leap(y) { 29 } else { 28 },
    }
}

/// Day of week, 0 = Monday .. 6 = Sunday (Sakamoto's method).
pub fn weekday(y: u16, m: u8, d: u8) -> u8 {
    const T: [u16; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let yy = if m < 3 { y - 1 } else { y };
    let sun0 = (yy + yy / 4 - yy / 100 + yy / 400 + T[m as usize - 1] + d as u16) % 7; // 0 = Sunday
    ((sun0 + 6) % 7) as u8
}

impl Date {
    pub fn next_day(self) -> Date {
        if self.d < days_in_month(self.y, self.m) {
            Date { d: self.d + 1, ..self }
        } else if self.m < 12 {
            Date { m: self.m + 1, d: 1, ..self }
        } else if self.y < MAX_YEAR {
            Date { y: self.y + 1, m: 1, d: 1 }
        } else {
            self
        }
    }

    pub fn prev_day(self) -> Date {
        if self.d > 1 {
            Date { d: self.d - 1, ..self }
        } else if self.m > 1 {
            Date { m: self.m - 1, d: days_in_month(self.y, self.m - 1), ..self }
        } else if self.y > MIN_YEAR {
            Date { y: self.y - 1, m: 12, d: 31 }
        } else {
            self
        }
    }

    pub fn add_days(mut self, n: i32) -> Date {
        for _ in 0..n.unsigned_abs() {
            self = if n > 0 { self.next_day() } else { self.prev_day() };
        }
        self
    }

    /// Same day-of-month in another month, clamped to that month's length.
    pub fn add_months(self, n: i32) -> Date {
        let idx = self.y as i32 * 12 + (self.m as i32 - 1) + n;
        let (y, m) = (idx.div_euclid(12), idx.rem_euclid(12) as u8 + 1);
        let y = y.clamp(MIN_YEAR as i32, MAX_YEAR as i32) as u16;
        let m = if y as i32 != idx.div_euclid(12) { if n > 0 { 12 } else { 1 } } else { m };
        Date { y, m, d: self.d.min(days_in_month(y, m)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn d(y: u16, m: u8, d: u8) -> Date { Date { y, m, d } }

    #[test]
    fn leap_years() {
        assert!(is_leap(2000) && is_leap(2024) && !is_leap(1900) && !is_leap(2026));
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
    }

    #[test]
    fn known_weekdays() {
        assert_eq!(weekday(2026, 12, 15), 1); // Tuesday
        assert_eq!(weekday(2000, 1, 1), 5); // Saturday
        assert_eq!(weekday(2024, 2, 29), 3); // Thursday
        assert_eq!(weekday(1970, 1, 1), 3); // Thursday
        assert_eq!(weekday(2099, 12, 31), 3); // Thursday
    }

    #[test]
    fn day_steps_cross_boundaries() {
        assert_eq!(d(2026, 12, 31).next_day(), d(2027, 1, 1));
        assert_eq!(d(2027, 1, 1).prev_day(), d(2026, 12, 31));
        assert_eq!(d(2024, 2, 28).next_day(), d(2024, 2, 29));
        assert_eq!(d(2024, 3, 1).prev_day(), d(2024, 2, 29));
        assert_eq!(d(2026, 12, 15).add_days(7), d(2026, 12, 22));
        assert_eq!(d(2026, 12, 29).add_days(7), d(2027, 1, 5));
        assert_eq!(d(2026, 1, 3).add_days(-7), d(2025, 12, 27));
        assert_eq!(d(2099, 12, 31).next_day(), d(2099, 12, 31)); // clamped at the end
        assert_eq!(d(1900, 1, 1).prev_day(), d(1900, 1, 1));
    }

    #[test]
    fn month_steps_clamp_day() {
        assert_eq!(d(2026, 1, 31).add_months(1), d(2026, 2, 28));
        assert_eq!(d(2024, 1, 31).add_months(1), d(2024, 2, 29));
        assert_eq!(d(2026, 12, 15).add_months(1), d(2027, 1, 15));
        assert_eq!(d(2026, 1, 15).add_months(-1), d(2025, 12, 15));
        assert_eq!(d(2026, 6, 15).add_months(12), d(2027, 6, 15));
        assert_eq!(d(2099, 12, 1).add_months(1), d(2099, 12, 1)); // clamped
        assert_eq!(d(1900, 1, 1).add_months(-1), d(1900, 1, 1));
    }
}
