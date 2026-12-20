//! Settings, favourites and recently played games, kept in `/saves/GB.CFG` (one small file, rewritten whenever they change).
use super::NAME_MAX;

pub const FAVS: usize = 16;
pub const RECENTS: usize = 8;
const MAGIC: &[u8; 4] = b"GBC1";
const SETTINGS: usize = 8;
/// File size: magic, settings, then the two name lists (length byte per entry first).
pub const FILE_BYTES: usize = 4 + SETTINGS + FAVS + FAVS * NAME_MAX + RECENTS + RECENTS * NAME_MAX;

pub struct Cfg {
    /// 0 = 1.5x (smoothed), 1 = 1x.
    pub scale: u8,
    /// Index into `menus::PALETTES` (monochrome games only).
    pub palette: u8,
    /// 0 off, 1 minimal, 2 bar, 3 debug.
    pub hud: u8,
    /// 0 = skip frames when late, 1 = never skip (the game slows down instead).
    pub frameskip: u8,
    pub sound: bool,
    /// 0..=3, see `VOLUMES`.
    pub volume: u8,
    pub turbo_a: bool,
    pub turbo_b: bool,
    fav: [[u8; NAME_MAX]; FAVS],
    fav_len: [u8; FAVS],
    rec: [[u8; NAME_MAX]; RECENTS],
    rec_len: [u8; RECENTS],
}

pub const VOLUMES: [u8; 4] = [60, 120, 190, 255];

impl Cfg {
    pub const fn new() -> Cfg {
        Cfg {
            scale: 0,
            palette: 0,
            hud: 1,
            frameskip: 0,
            sound: true,
            volume: 3,
            turbo_a: false,
            turbo_b: false,
            fav: [[0; NAME_MAX]; FAVS],
            fav_len: [0; FAVS],
            rec: [[0; NAME_MAX]; RECENTS],
            rec_len: [0; RECENTS],
        }
    }

    pub fn from_bytes(b: &[u8]) -> Cfg {
        let mut c = Cfg::new();
        if b.len() < FILE_BYTES || &b[..4] != MAGIC {
            return c;
        }
        let s = &b[4..4 + SETTINGS];
        // out-of-range values (a damaged file) fall back to the defaults
        let pick = |v: u8, max: u8, d: u8| if v <= max { v } else { d };
        c.scale = pick(s[0], 1, 0);
        c.palette = pick(s[1], super::menus::PALETTES.len() as u8 - 1, 0);
        c.hud = pick(s[2], 3, 1);
        c.frameskip = pick(s[3], 1, 0);
        c.sound = s[4] != 0;
        c.volume = pick(s[5], 3, 3);
        c.turbo_a = s[6] != 0;
        c.turbo_b = s[7] != 0;
        let mut p = 4 + SETTINGS;
        let lens = |n: usize, p: &mut usize| {
            let l = &b[*p..*p + n];
            *p += n;
            l
        };
        let fl = lens(FAVS, &mut p);
        for i in 0..FAVS {
            c.fav_len[i] = fl[i].min(NAME_MAX as u8);
            c.fav[i].copy_from_slice(&b[p + i * NAME_MAX..p + (i + 1) * NAME_MAX]);
        }
        p += FAVS * NAME_MAX;
        let rl = lens(RECENTS, &mut p);
        for i in 0..RECENTS {
            c.rec_len[i] = rl[i].min(NAME_MAX as u8);
            c.rec[i].copy_from_slice(&b[p + i * NAME_MAX..p + (i + 1) * NAME_MAX]);
        }
        c
    }

    pub fn to_bytes(&self, out: &mut [u8; FILE_BYTES]) {
        out[..4].copy_from_slice(MAGIC);
        out[4..4 + SETTINGS].copy_from_slice(&[
            self.scale,
            self.palette,
            self.hud,
            self.frameskip,
            self.sound as u8,
            self.volume,
            self.turbo_a as u8,
            self.turbo_b as u8,
        ]);
        let mut p = 4 + SETTINGS;
        out[p..p + FAVS].copy_from_slice(&self.fav_len);
        p += FAVS;
        for n in &self.fav {
            out[p..p + NAME_MAX].copy_from_slice(n);
            p += NAME_MAX;
        }
        out[p..p + RECENTS].copy_from_slice(&self.rec_len);
        p += RECENTS;
        for n in &self.rec {
            out[p..p + NAME_MAX].copy_from_slice(n);
            p += NAME_MAX;
        }
    }

    fn at<'a>(names: &'a [[u8; NAME_MAX]], lens: &[u8], i: usize) -> &'a str {
        core::str::from_utf8(&names[i][..lens[i] as usize]).unwrap_or("")
    }

    pub fn is_fav(&self, name: &str) -> bool {
        (0..FAVS).any(|i| self.fav_len[i] > 0 && Self::at(&self.fav, &self.fav_len, i) == name)
    }

    pub fn set_fav(&mut self, name: &str, on: bool) {
        let have = (0..FAVS).find(|&i| self.fav_len[i] > 0 && Self::at(&self.fav, &self.fav_len, i) == name);
        match (have, on) {
            (Some(i), false) => self.fav_len[i] = 0,
            (None, true) if name.len() <= NAME_MAX => {
                if let Some(i) = (0..FAVS).find(|&i| self.fav_len[i] == 0) {
                    self.fav[i][..name.len()].copy_from_slice(name.as_bytes());
                    self.fav_len[i] = name.len() as u8;
                }
            }
            _ => {}
        }
    }

    /// Number of recently played games (newest first).
    pub fn recents(&self) -> usize {
        (0..RECENTS).take_while(|&i| self.rec_len[i] > 0).count()
    }

    pub fn recent(&self, i: usize) -> &str {
        Self::at(&self.rec, &self.rec_len, i)
    }

    /// `name` becomes the newest entry (an older copy of it moves up).
    pub fn push_recent(&mut self, name: &str) {
        if name.len() > NAME_MAX {
            return;
        }
        let n = self.recents();
        let at = (0..n).find(|&i| self.recent(i) == name).unwrap_or((n).min(RECENTS - 1));
        for i in (1..=at).rev() {
            self.rec[i] = self.rec[i - 1];
            self.rec_len[i] = self.rec_len[i - 1];
        }
        self.rec[0] = [0; NAME_MAX];
        self.rec[0][..name.len()].copy_from_slice(name.as_bytes());
        self.rec_len[0] = name.len() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_everything() {
        let mut c = Cfg::new();
        c.palette = 3;
        c.hud = 2;
        c.turbo_b = true;
        c.set_fav("Tetris.gb", true);
        c.set_fav("Zelda.gbc", true);
        c.push_recent("A.gb");
        c.push_recent("B.gb");
        let mut b = [0u8; FILE_BYTES];
        c.to_bytes(&mut b);
        let d = Cfg::from_bytes(&b);
        assert_eq!((d.palette, d.hud, d.turbo_b, d.sound, d.volume), (3, 2, true, true, 3));
        assert!(d.is_fav("Tetris.gb") && d.is_fav("Zelda.gbc") && !d.is_fav("Other.gb"));
        assert_eq!((d.recents(), d.recent(0), d.recent(1)), (2, "B.gb", "A.gb"));
    }

    #[test]
    fn a_damaged_file_gives_defaults() {
        assert_eq!(Cfg::from_bytes(&[1, 2, 3]).hud, 1);
        let mut b = [0xffu8; FILE_BYTES];
        b[..4].copy_from_slice(MAGIC);
        let d = Cfg::from_bytes(&b);
        assert_eq!((d.scale, d.palette, d.hud, d.volume), (0, 0, 1, 3));
    }

    #[test]
    fn favourites_toggle_and_recents_stay_unique_and_bounded() {
        let mut c = Cfg::new();
        c.set_fav("X.gb", true);
        c.set_fav("X.gb", true);
        c.set_fav("X.gb", false);
        assert!(!c.is_fav("X.gb"));
        for i in 0..12 {
            let mut n = [b'a', b'.', b'g', b'b'];
            n[0] = b'a' + i;
            c.push_recent(core::str::from_utf8(&n).unwrap());
        }
        assert_eq!(c.recents(), RECENTS);
        assert_eq!(c.recent(0), "l.gb");
        c.push_recent("h.gb");
        assert_eq!((c.recents(), c.recent(0), c.recent(1)), (RECENTS, "h.gb", "l.gb"));
        assert_eq!((0..c.recents()).filter(|&i| c.recent(i) == "h.gb").count(), 1);
    }
}
