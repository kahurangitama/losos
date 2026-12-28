//! The part of the shell's state that is saved in flash.
use crate::draw::{hue, set_hue, set_theme, theme_index, HUES, THEMES};
use crate::lang::ENGLISH;
use crate::launcher::tile_hash;
use crate::wallpaper::{COLORS, SPEEDS};
use crate::{clock, Shell, BACKLIGHT_TIMES, LOCK_TIMES, MAX_TILES, PROFILES};
use crate::write::Templates;
use sc_hal::Picture;

/// Version 2 saves the launcher order as name hashes; version 1 saved a permutation of the nine old entries.
const VERSION: u8 = 2;
/// The launcher entries of version 1, in the numbering its saved order used.
const V1_MENU: [&str; 9] = ["Phone", "Contacts", "Messages", "Music", "Camera", "Gallery", "Files", "Settings", "Tools"];
const PATH: usize = 160;
/// Enough for [`Shell::encode_settings`].
pub const ENCODED_MAX: usize = 24 + PATH + 4 + 2 * MAX_TILES + 12 + Templates::SAVED + 1 + BOND + 1 + Grants::MOST * 8 + 2 * (1 + PATH) + 5 + 33;
/// `sc_kernel::System::bt_bond`
const BOND: usize = core::mem::size_of::<sc_kernel::bluetooth::Bond>();
const _: () = assert!(ENCODED_MAX <= sc_hal::records::capacity(sc_hal::records::SETTINGS));

/// Where the wallpaper came from: `#2` or `#1:` and its look for a built-in one, a path for a picture, empty if none was chosen.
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

    /// A picture on the card, not a built-in wallpaper.
    pub fn is_file(&self) -> bool {
        self.len > 0 && self.buf[0] != b'#'
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }
}

/// What the user allowed the apps: a hash of the id and `perm::*` bits for each.
#[derive(Clone, Copy)]
pub(crate) struct Grants {
    list: [(u32, u32); Self::MOST],
    len: usize,
}

impl Grants {
    pub const MOST: usize = 32;
    pub const NONE: Self = Self { list: [(0, 0); Self::MOST], len: 0 };

    /// The records as they are saved, 8 bytes each. Less than a whole one at the end is ignored.
    pub fn read(b: &[u8]) -> Self {
        let mut g = Self::NONE;
        for r in b.chunks_exact(8).take(Self::MOST) {
            g.list[g.len] = (u32::from_le_bytes([r[0], r[1], r[2], r[3]]), u32::from_le_bytes([r[4], r[5], r[6], r[7]]));
            g.len += 1;
        }
        g
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn of(&self, id: u32) -> u32 {
        self.list[..self.len].iter().find(|g| g.0 == id).map_or(0, |g| g.1)
    }

    /// The app is gone: another start of it asks again.
    pub fn forget(&mut self, id: u32) {
        if let Some(i) = self.list[..self.len].iter().position(|g| g.0 == id) {
            self.list.copy_within(i + 1..self.len, i);
            self.len -= 1;
        }
    }

    /// When there is no room, whoever was allowed first is asked again.
    pub fn allow(&mut self, id: u32, bits: u32) {
        if let Some(g) = self.list[..self.len].iter_mut().find(|g| g.0 == id) {
            g.1 = bits;
            return;
        }
        if self.len == Self::MOST {
            self.list.rotate_left(1);
            self.len -= 1;
        }
        self.list[self.len] = (id, bits);
        self.len += 1;
    }
}

impl Shell {
    pub(crate) fn encode_settings(&self, out: &mut [u8; ENCODED_MAX]) -> usize {
        out.fill(0);
        out[0] = VERSION;
        // brightness is 1..=8 (bits 0-3), the layout is 0 or 1 (bits 4-5; 2 and 3 were layouts of older versions), bit 6 = moving wallpaper, bit 7 = loudspeaker amplifier off
        out[1] = self.brightness.div_ceil(2) as u8 | (self.menu_layout as u8) << 4 | (self.wallpaper_moves as u8) << 6 | (self.speaker_off as u8) << 7;
        // older versions: eight steps for each profile
        (out[2], out[3]) = (self.mixer[0] / 2, self.mixer[0] / 2);
        out[5] = self.profile as u8;
        out[6] = self.backlight_time as u8;
        out[7] = self.lock_time as u8;
        // bits 0-1 the font size as older versions know it (1 = large), 2-3 the speed and 4-7 the colours of the wallpaper
        out[8] = (self.font_size > sc_nui::TEXT_SIZE) as u8 | (self.wallpaper_speed as u8) << 2 | (self.wallpaper_colors as u8) << 4;
        // bit 7: no notices on the lock screen
        out[9] = theme_index() as u8 | (!self.lock_notices as u8) << 7;
        if let Some((offset, rtc)) = self.clock_offset {
            out[10] = 1;
            out[11..19].copy_from_slice(&offset.to_le_bytes());
            out[19..23].copy_from_slice(&rtc.to_le_bytes());
        }
        let path = self.wallpaper_source.as_str().as_bytes();
        out[23] = path.len() as u8;
        out[24..24 + path.len()].copy_from_slice(path);
        // alarm, then the launcher order, follow the path
        let end = 24 + path.len();
        out[end] = self.alarm_on as u8;
        out[end + 1] = self.alarm_h;
        out[end + 2] = self.alarm_m;
        let n = self.saved_len.min(MAX_TILES);
        out[end + 3] = n as u8;
        for (i, h) in self.saved_order[..n].iter().enumerate() {
            out[end + 4 + 2 * i..end + 6 + 2 * i].copy_from_slice(&h.to_le_bytes());
        }
        let end = end + 4 + 2 * n;
        out[end..end + 4].copy_from_slice(&self.language);
        out[end + 4..end + 8].copy_from_slice(&self.input_method);
        // the picture: bit 0 the soft set; contrast (low four bits) and tones (high), each from 0 = the lowest
        let step = |v: i8| (v + Picture::STEPS) as u8;
        out[end + 8] = self.picture.soft as u8;
        out[end + 9] = step(self.picture.contrast) | step(self.picture.tones) << 4;
        out[end + 10] = self.font_size;
        out[end + 11] = self.saving as u8 | (self.saving_low as u8) << 1 | (self.charge_limit as u8) << 2 | (hue() as u8) << 3;
        let mut end = end + 12 + self.templates.encode(&mut out[end + 12..]);
        // the paired device and the permissions of the apps
        out[end] = self.bond.is_some() as u8;
        end += 1;
        if let Some(b) = self.bond {
            out[end..end + BOND].copy_from_slice(&b);
            end += BOND;
        }
        out[end] = self.grants.len as u8;
        end += 1;
        for (id, bits) in &self.grants.list[..self.grants.len] {
            out[end..end + 4].copy_from_slice(&id.to_le_bytes());
            out[end + 4..end + 8].copy_from_slice(&bits.to_le_bytes());
            end += 8;
        }
        for t in &self.ring_tones {
            let path = t.as_str().as_bytes();
            out[end] = path.len() as u8;
            out[end + 1..end + 1 + path.len()].copy_from_slice(path);
            end += 1 + path.len();
        }
        out[end..end + 3].copy_from_slice(&self.mixer);
        out[end + 3] = self.speaker_off as u8;
        out[end + 4] = self.brightness as u8;
        if let Some(key) = &self.vault {
            out[end + 5] = 1;
            out[end + 6..end + 38].copy_from_slice(key);
        }
        end + 38
    }

    /// Apply saved settings. Values this version does not know are clamped; anything unreadable is ignored.
    pub(crate) fn decode_settings(&mut self, data: &[u8]) {
        let path_end = 24 + data.get(23).copied().unwrap_or(0) as usize;
        if data.len() < 24 || !matches!(data[0], 1 | 2) || data.len() < path_end {
            return;
        }
        let rest = data.len() - path_end;
        let v1 = data[0] == 1;
        // the language and the text entry layout (4 bytes each) the picture (2), the font size and the saving mode (1 each) and the templates follow the order; older saves end before them
        let order_len = data.get(path_end + 3).map_or(0, |&n| 2 * n as usize);
        let ok = rest == 0 || if v1 { matches!(rest, 9 | 12) } else { rest >= 4 && data[path_end + 3] as usize <= MAX_TILES && match rest.checked_sub(4 + order_len) {
            Some(0 | 4 | 8 | 10) => true,
            Some(12..) => Templates::decode(split(&data[path_end + 4 + order_len + 12..]).0).is_some(),
            _ => false,
        } };
        if !ok {
            return;
        }
        let index = |v: u8, len: usize| (v as usize).min(len - 1);
        self.brightness = (data[1] as u32 & 0xf).clamp(1, 8) * 2;
        self.menu_layout = ((data[1] >> 4) & 3 == 1) as usize;
        self.wallpaper_moves = data[1] & 0x40 != 0;
        // until there was a mixer the loudspeaker could be off, and was forgotten so: it is on again, and nothing begins loud on it
        let old = sc_hal::mixer::from_eight(data[2]);
        self.mixer = [old.min(8), old.clamp(8, 10), crate::LEVELS[2]];
        self.speaker_off = false;
        self.profile = index(data[5], PROFILES.len());
        self.backlight_time = index(data[6], BACKLIGHT_TIMES.len());
        self.lock_time = index(data[7], LOCK_TIMES.len());
        self.font_size = sc_nui::TEXT_SIZE + (data[8] & 3 == 1) as u8;
        self.wallpaper_speed = index(data[8] >> 2 & 3, SPEEDS.len());
        self.wallpaper_colors = index(data[8] >> 4, COLORS.len());
        set_theme(index(data[9] & 0x7f, THEMES.len()));
        self.lock_notices = data[9] & 0x80 == 0;
        self.clock_offset = (data[10] == 1).then(|| {
            (i64::from_le_bytes(data[11..19].try_into().unwrap()), u32::from_le_bytes(data[19..23].try_into().unwrap()))
        });
        self.wallpaper_source = core::str::from_utf8(&data[24..path_end]).map_or(Source::NONE, Source::new);
        self.saved_len = 0;
        self.alarm_on = false;
        let code = |i: usize| data.get(path_end + 4 + order_len + 4 * i..).and_then(|d| d.first_chunk::<4>()).copied().filter(|_| !v1);
        self.language = code(0).unwrap_or(ENGLISH);
        self.input_method = code(1).unwrap_or([0; 4]);
        self.picture = match data.get(path_end + 4 + order_len + 8..) {
            Some(&[set, steps, ..]) if !v1 => {
                let step = |v: u8| index(v, 2 * Picture::STEPS as usize + 1) as i8 - Picture::STEPS;
                Picture { soft: set & 1 != 0, contrast: step(steps & 0xf), tones: step(steps >> 4) }
            }
            _ => Picture::default(),
        };
        set_hue(0);
        (self.saving, self.saving_low, self.charge_limit, self.templates) = (false, false, false, Templates::new());
        (self.bond, self.grants, self.ring_tones, self.vault) = (None, Grants::NONE, [Source::NONE; 2], None);
        if let Some(&[size, saving, ref texts @ ..]) = data.get(path_end + 4 + order_len + 10..).filter(|_| !v1) {
            self.font_size = size.clamp(*sc_nui::TEXT_SIZES.start(), *sc_nui::TEXT_SIZES.end());
            (self.saving, self.saving_low, self.charge_limit) = (saving & 1 != 0, saving & 2 != 0, saving & 4 != 0);
            set_hue(index(saving >> 3 & 7, HUES.len()));
            let (texts, rest) = split(texts);
            self.templates = Templates::decode(texts).unwrap_or(Templates::new());
            let grants = match rest {
                [1, rest @ ..] => rest.split_first_chunk::<BOND>().map(|(b, rest)| {
                    self.bond = Some(*b);
                    rest
                }),
                [_, rest @ ..] => Some(rest),
                [] => None,
            };
            if let Some(&[n, ref list @ ..]) = grants {
                let (list, mut tones) = list.split_at(list.len().min(n as usize * 8));
                self.grants = Grants::read(list);
                for t in &mut self.ring_tones {
                    let Some((path, rest)) = tones.split_first().and_then(|(&n, rest)| rest.split_at_checked(n as usize)) else { break };
                    (*t, tones) = (core::str::from_utf8(path).map_or(Source::NONE, Source::new), rest);
                }
                if let &[a, b, c, off, ..] = tones {
                    self.mixer = [a, b, c].map(|v| v.min(crate::LOUDEST));
                    self.speaker_off = off == 1;
                    if let Some(&b) = tones.get(4) {
                        self.brightness = (b as u32).clamp(1, crate::BRIGHTEST);
                    }
                    if let Some(&[1, ref key @ ..]) = tones.get(5..) {
                        self.vault = key.first_chunk().copied();
                    }
                }
            }
        }
        if v1 {
            if rest >= 9 {
                // only a permutation of the nine old entries is an order; "Tools" no longer exists
                let o = &data[path_end..path_end + 9];
                if (0..9u8).all(|v| o.contains(&v)) {
                    for &e in o.iter().filter(|&&e| V1_MENU[e as usize] != "Tools") {
                        self.saved_order[self.saved_len] = tile_hash(V1_MENU[e as usize]);
                        self.saved_len += 1;
                    }
                }
            }
            if rest == 12 {
                self.alarm_on = data[path_end + 9] == 1;
                (self.alarm_h, self.alarm_m) = (data[path_end + 10].min(23), data[path_end + 11].min(59));
            }
        } else if rest >= 4 {
            self.alarm_on = data[path_end] == 1;
            (self.alarm_h, self.alarm_m) = (data[path_end + 1].min(23), data[path_end + 2].min(59));
            self.saved_len = data[path_end + 3] as usize;
            for i in 0..self.saved_len {
                self.saved_order[i] = u16::from_le_bytes([data[path_end + 4 + 2 * i], data[path_end + 5 + 2 * i]]);
            }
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

    /// The RTC value at which the alarm rings next.
    pub(crate) fn alarm_rtc(&self, rtc: Option<u32>) -> Option<u32> {
        const DAY: i64 = 86_400;
        let ((offset, _), rtc) = (self.clock_offset.filter(|_| self.alarm_on)?, rtc? as i64);
        let ahead = (self.alarm_h as i64 * 3600 + self.alarm_m as i64 * 60 - (rtc + offset)).rem_euclid(DAY);
        u32::try_from(rtc + if ahead == 0 { DAY } else { ahead }).ok()
    }

}

/// The saved templates, which begin with their length, and what follows them.
fn split(b: &[u8]) -> (&[u8], &[u8]) {
    let n = b.first_chunk::<2>().map_or(0, |n| 2 + u16::from_le_bytes(*n) as usize);
    b.split_at_checked(n).unwrap_or((b, &[]))
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    /// The theme and its colour are global: a test that reads settings holds this.
    static THEMED: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn alarm_in_rtc_time() {
        let mut s = Shell::new();
        // the RTC reads 1000 at 07:00:00 of some day
        s.clock_offset = Some((5 * 86_400 + 7 * 3600 - 1000, 1000));
        (s.alarm_h, s.alarm_m) = (7, 30);
        assert_eq!(s.alarm_rtc(Some(1000)), None);
        s.alarm_on = true;
        assert_eq!(s.alarm_rtc(Some(1000)), Some(2800));
        assert_eq!(s.alarm_rtc(Some(2799)), Some(2800));
        assert_eq!(s.alarm_rtc(Some(2800)), Some(2800 + 86_400)); // ringing now: the next one is tomorrow
        assert_eq!(s.alarm_rtc(Some(2801)), Some(2800 + 86_400));
        assert_eq!(s.alarm_rtc(None), None);
        s.clock_offset = None;
        assert_eq!(s.alarm_rtc(Some(1000)), None);
    }

    #[test]
    fn the_paired_device_and_the_permissions_are_kept() {
        let _themed = THEMED.lock();
        let mut a = Shell::new();
        assert!(a.templates.put(None, "Ok"));
        for bond in [None, Some([7; BOND])] {
            a.bond = bond;
            for i in 0..40 {
                a.grants.allow(i, 5);
            }
            a.grants.allow(39, 7);
            let mut b = [0; ENCODED_MAX];
            let n = a.encode_settings(&mut b);
            let mut c = Shell::new();
            c.decode_settings(&b[..n]);
            assert_eq!((c.bond, c.grants.len, c.templates.count()), (bond, Grants::MOST, a.templates.count()));
            assert_eq!([7, 8, 39, 40].map(|i| c.grants.of(i)), [0, 5, 7, 0], "the first eight made room");
            // saved before there was any of it
            // (after it come two empty tones, the mixer and the key)
            let end = n - 40 - 2 - Grants::MOST * 8 - if bond.is_some() { BOND } else { 0 };
            c.decode_settings(&b[..end]);
            assert_eq!((c.bond, c.grants.is_empty(), c.templates.count()), (None, true, a.templates.count()));
        }
    }

    #[test]
    fn round_trip() {
        let _themed = THEMED.lock();
        let mut a = Shell::new();
        a.brightness = 3;
        a.mixer = [5, 2, 16];
        (a.profile, a.backlight_time, a.lock_time, a.font_size) = (2, 4, 0, 17);
        a.menu_layout = 1;
        a.speaker_off = true;
        a.wallpaper_moves = true;
        (a.wallpaper_speed, a.wallpaper_colors) = (SPEEDS.len() - 1, COLORS.len() - 1);
        (a.alarm_on, a.alarm_h, a.alarm_m) = (true, 6, 45);
        a.saved_order[..3].copy_from_slice(&[tile_hash("Settings"), tile_hash("Phone"), tile_hash("nes")]);
        a.saved_len = 3;
        a.clock_offset = Some((-12345, 999));
        a.wallpaper_source = Source::new("/Photos/beach.jpg");
        a.language = *b"uk\0\0";
        a.input_method = *b"uk\0\x80";
        a.picture = Picture { soft: true, contrast: -4, tones: 3 };
        (a.saving, a.saving_low, a.charge_limit) = (true, true, true);
        a.ring_tones = [Source::new("/Мелодії/Марш.mid"), Source::NONE];
        a.vault = Some([9; 32]);
        a.templates.remove(1);
        assert!(a.templates.put(Some(0), "Буду за годину") && a.templates.put(None, "Ok"));
        set_hue(3);
        let texts = a.templates.encode(&mut [0; Templates::SAVED]);
        let mut buf = [0; ENCODED_MAX];
        let n = a.encode_settings(&mut buf);
        let mut b = Shell::new();
        b.decode_settings(&buf[..n]);
        assert_eq!((b.brightness, b.mixer, b.profile, b.backlight_time, b.lock_time, b.font_size), (3, [5, 2, 16], 2, 4, 0, 17));
        assert_eq!(b.menu_layout, 1);
        assert!(b.speaker_off && b.wallpaper_moves);
        assert_eq!((b.wallpaper_speed, b.wallpaper_colors), (a.wallpaper_speed, a.wallpaper_colors));
        assert_eq!((b.alarm_on, b.alarm_h, b.alarm_m), (true, 6, 45));
        assert_eq!(b.saved_len, 3);
        assert_eq!(b.saved_order[..3], a.saved_order[..3]);
        assert_eq!(b.clock_offset, Some((-12345, 999)));
        assert_eq!(b.wallpaper_source.as_str(), "/Photos/beach.jpg");
        assert_eq!((b.language, b.input_method), (*b"uk\0\0", *b"uk\0\x80"));
        assert_eq!((b.ring_tones[0].as_str(), b.ring_tones[1].as_str()), ("/Мелодії/Марш.mid", ""));
        assert_eq!((b.picture, b.vault), (a.picture, a.vault));
        assert!(b.saving && b.saving_low && b.charge_limit && hue() == 3);
        assert_eq!((b.templates.count(), b.templates.get(0), b.templates.get(1), b.templates.get(6)), (7, Some("Буду за годину"), Some("I cannot talk, please write an SMS"), Some("Ok")));
        // a save from before there was a mixer: no louder than the middle, and the loudspeaker is on
        let n = n - 38;
        b.decode_settings(&buf[..n]);
        assert_eq!((b.mixer, b.speaker_off, b.ring_tones[0].as_str(), b.brightness), ([6, 8, 7], false, "/Мелодії/Марш.mid", 4));
        // a save from before there were tones
        let n = n - 2 - a.ring_tones[0].as_str().len();
        b.decode_settings(&buf[..n]);
        assert_eq!((b.ring_tones[0].as_str(), b.templates.count()), ("", 7));
        let n = n - texts - 2; // no paired device, no permissions
        // a save from before the font had a size in points: large was one step more
        b.decode_settings(&buf[..n - 2]);
        assert_eq!((b.font_size, b.saving, b.templates.count(), b.picture), (14, false, 7, a.picture));
        // a save from before the picture could be set
        b.decode_settings(&buf[..n - 4]);
        assert_eq!((b.picture, b.input_method), (Picture::default(), *b"uk\0\x80"));
        // a save from before the layout was kept
        b.decode_settings(&buf[..n - 8]);
        assert_eq!((b.language, b.input_method, b.saved_len), (*b"uk\0\0", [0; 4], 3));
        // a save from before there were languages
        b.decode_settings(&buf[..n - 12]);
        assert_eq!((b.language, b.saved_len), (ENGLISH, 3));
        // a cut-off order is not an order
        let mut c = Shell::new();
        c.decode_settings(&buf[..n - 1]);
        assert_eq!(c.saved_len, 0);
        assert_eq!(c.brightness, Shell::new().brightness);
    }

    #[test]
    fn version_1_saves_keep_their_order() {
        let _themed = THEMED.lock();
        let mut a = Shell::new();
        a.encode_settings(&mut [0; ENCODED_MAX]);
        // version 1: 24-byte header (no path), then the nine-entry order and the alarm
        let mut old = [0u8; 24 + 12];
        old[0] = 1;
        old[1] = 3;
        old[2..5].copy_from_slice(&[5, 2, 1]);
        old[24..33].copy_from_slice(&[3, 1, 2, 0, 4, 5, 6, 8, 7]); // Music, Contacts, Messages, Phone, Camera, Gallery, Files, Tools, Settings
        old[33] = 1;
        old[34] = 6;
        old[35] = 45;
        a.decode_settings(&old);
        assert_eq!(a.mixer, [8, 10, 7]);
        assert_eq!((a.alarm_on, a.alarm_h, a.alarm_m), (true, 6, 45));
        let want = ["Music", "Contacts", "Messages", "Phone", "Camera", "Gallery", "Files", "Settings"].map(tile_hash);
        assert_eq!(a.saved_len, 8);
        assert_eq!(a.saved_order[..8], want);
        // not a permutation: default order
        old[24] = 3;
        old[25] = 3;
        a.decode_settings(&old);
        assert_eq!(a.saved_len, 0);
    }

    #[test]
    fn garbage_is_clamped_or_ignored() {
        let _themed = THEMED.lock();
        let mut s = Shell::new();
        s.decode_settings(&[9; 10]);
        assert_eq!(s.brightness, 16);
        let mut d = [255u8; 24];
        d[0] = VERSION;
        d[23] = 0;
        s.decode_settings(&d);
        assert!(s.brightness == 16 && s.mixer == [8, 10, 7] && s.profile == 2);
    }
}
