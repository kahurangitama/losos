//! Dates of letters. The clock of the phone shows local time and knows no zone; this is Ukrainian time, with summer time as in Europe.
use core::fmt::Write;
use losos_mail::Buf;

const DAY: i64 = 86_400;
const MONTHS: &[u8; 36] = b"JanFebMarAprMayJunJulAugSepOctNovDec";
const DAYS: &[u8; 21] = b"ThuFriSatSunMonTueWed";

/// Days since 1970 of a date.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = y - (m <= 2) as i64;
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * ((m + 9) % 12) + 2) / 5 + d - 1 - 719_468
}

/// Year, month, day of a day since 1970.
fn date(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

/// `Mon, 28 Dec 2026 00:01:02 +0200`: seconds since 1970, 0 = cannot be read.
pub fn parse(s: &str) -> i64 {
    let s = s.split_once(',').map_or(s, |s| s.1);
    let mut p = s.split_ascii_whitespace();
    let read = |p: &mut core::str::SplitAsciiWhitespace| -> Option<i64> {
        let d: i64 = p.next()?.parse().ok()?;
        let name = p.next()?;
        let m = (0..12).find(|&i| name.as_bytes().get(..3).is_some_and(|n| n.eq_ignore_ascii_case(&MONTHS[i * 3..i * 3 + 3])))? as i64 + 1;
        let y: i64 = p.next()?.parse().ok()?;
        let mut t = p.next()?.split(':').map(|n| n.parse::<i64>().unwrap_or(0));
        let (h, min, sec) = (t.next()?, t.next()?, t.next().unwrap_or(0));
        let zone = p.next().and_then(|z| {
            let n: i64 = z.get(1..5)?.parse().ok()?;
            let n = n / 100 * 3600 + n % 100 * 60;
            Some(if z.starts_with('-') { -n } else { n })
        });
        let y = if y < 100 { y + 2000 } else { y };
        ((1..=31).contains(&d) && (1970..2100).contains(&y)).then(|| days(y, m, d) * DAY + h * 3600 + min * 60 + sec - zone.unwrap_or(0))
    };
    read(&mut p).unwrap_or(0)
}

/// Seconds that the clock here is ahead of UTC at that moment.
fn ahead(utc: i64) -> i64 {
    let (y, ..) = date(utc.div_euclid(DAY));
    // the last Sunday of the month, at one o'clock UTC; 1970-01-01 was a Thursday
    let sunday = |m| {
        let last = days(y, m, 31);
        (last - (last + 4).rem_euclid(7)) * DAY + 3600
    };
    if (sunday(3)..sunday(10)).contains(&utc) { 3 * 3600 } else { 2 * 3600 }
}

pub fn local(utc: i64) -> i64 {
    utc + ahead(utc)
}
/// The other way round.
pub fn utc(local: i64) -> i64 {
    local - ahead(local - 2 * 3600)
}

/// For the list: the time today, else the date. Both local.
pub fn short(at: i64, now: i64, uk: bool, out: &mut Buf<24>) {
    out.clear();
    if at == 0 {
        return;
    }
    let (day, sec) = (at.div_euclid(DAY), at.rem_euclid(DAY));
    let (y, m, d) = date(day);
    let _ = if day == now.div_euclid(DAY) {
        write!(out, "{}:{:02}", sec / 3600, sec / 60 % 60)
    } else if y == date(now.div_euclid(DAY)).0 {
        const UK: [&str; 12] = ["січ", "лют", "бер", "кві", "тра", "чер", "лип", "сер", "вер", "жов", "лис", "гру"];
        let en = core::str::from_utf8(&MONTHS[m as usize * 3 - 3..m as usize * 3]).unwrap_or("");
        write!(out, "{d} {}", if uk { UK[m as usize - 1] } else { en })
    } else {
        write!(out, "{d:02}.{m:02}.{:02}", y % 100)
    };
}

pub fn long(at: i64, out: &mut Buf<24>) {
    out.clear();
    if at != 0 {
        let (y, m, d) = date(at.div_euclid(DAY));
        let sec = at.rem_euclid(DAY);
        let _ = write!(out, "{d:02}.{m:02}.{y}, {}:{:02}", sec / 3600, sec / 60 % 60);
    }
}

/// For a letter of ours, from local time.
pub fn header(local: i64, out: &mut Buf<40>) {
    out.clear();
    let (day, sec) = (local.div_euclid(DAY), local.rem_euclid(DAY));
    let (y, m, d) = date(day);
    let name = |of: &'static [u8], i: usize| core::str::from_utf8(&of[i * 3..i * 3 + 3]).unwrap_or("");
    let _ = write!(
        out, "{}, {d} {} {y} {:02}:{:02}:{:02} +0{}00", name(DAYS, day.rem_euclid(7) as usize), name(MONTHS, m as usize - 1), sec / 3600, sec / 60 % 60, sec % 60, ahead(utc(local)) / 3600
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_and_back() {
        let t = parse("Mon, 28 Dec 2026 00:01:02 +0200");
        assert_eq!(t, 1_798_408_862);
        assert_eq!((parse("27 Dec 2026 22:01:02 GMT"), parse("Sun, 27 Dec 2026 14:01:02 -0800 (PST)"), parse("nonsense"), parse("1 Foo 2026 1:1")), (t, t, 0, 0));
        let mut o = Buf::new();
        header(local(t), &mut o);
        assert_eq!(o.text(), Ok("Mon, 28 Dec 2026 00:01:02 +0200"));
        let summer = parse("Wed, 1 Jul 2026 12:00:00 +0300");
        header(local(summer), &mut o);
        assert_eq!((o.text(), utc(local(summer))), (Ok("Wed, 1 Jul 2026 12:00:00 +0300"), summer));
        let mut s = Buf::new();
        let mut is = |at, want| {
            short(at, local(t), true, &mut s);
            assert_eq!(s.text(), Ok(want));
        };
        is(local(t), "0:01");
        is(local(summer), "1 лип");
        is(local(t) - 366 * DAY, "27.12.25");
        is(0, "");
        for y in 1990..2040 {
            for m in 1..=12 {
                assert_eq!(date(days(y, m, 28)), (y, m, 28));
            }
        }
    }
}
