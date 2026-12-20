//! Music on the OS widget toolkit: the same screens and keys as the pixel version in `app.rs`, drawn with the UI toolkit.
use super::*;
use sc_sdk::ui::{align, font, Obj, Ui};

const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x93a4b5;
const PINK: u32 = 0xff486e;
const SEL: u32 = 0x9f2a4a;
const SEL_BOTTOM: u32 = 0x6e1d38;
const CHIP: u32 = 0x1a2938;
const TRACK: u32 = 0x34404f;

const ROWS_M: usize = 5;
const ROW_M: i32 = 42;
const LIST_TOP: i32 = 78;

/// Widgets that change while a track plays.
#[derive(Clone, Copy)]
pub struct Widgets {
    pub fill: Option<Obj>,
    pub now: Option<Obj>,
    pub total: Option<Obj>,
    pub dbg: Option<Obj>,
}

pub const NO_WIDGETS: Widgets = Widgets { fill: None, now: None, total: None, dbg: None };

/// A little text builder for the info line.
struct Line {
    b: [u8; 64],
    n: usize,
}

impl Line {
    fn push(&mut self, s: &str) {
        let k = s.len().min(self.b.len() - self.n);
        self.b[self.n..self.n + k].copy_from_slice(&s.as_bytes()[..k]);
        self.n += k;
    }
    fn num(&mut self, v: u32) {
        let mut t = [0u8; 10];
        self.push(fmt_u32(v, &mut t));
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}

impl App<'_> {
    pub(super) fn draw_list_ui(&mut self, ui: Ui) {
        let k = self.st.screen as usize;
        let len = self.list_len();
        self.st.sel[k] = self.st.sel[k].min(len.saturating_sub(1));
        let sel = self.st.sel[k];
        if sel < self.st.top[k] {
            self.st.top[k] = sel;
        }
        if sel >= self.st.top[k] + ROWS_M {
            self.st.top[k] = sel + 1 - ROWS_M;
        }
        let tab = if self.st.screen == Screen::Playlist { 1 } else { k };
        let title = match self.st.screen {
            Screen::Songs => "Music",
            Screen::Playlists => "Playlists",
            Screen::Playlist => "Playlist",
            _ => "Queue",
        };
        let root = ui.page(title, if self.st.qlen > 0 { "Player" } else { "" }, if self.st.screen == Screen::Playlist { "Back" } else { "Exit" });
        for (i, name) in ["Songs", "Playlists", "Queue"].iter().enumerate() {
            let chip = root.rect(6 + i as i32 * 77, 52, 75, 22);
            if i == tab {
                chip.fill(PINK, 11);
            } else {
                chip.fill(CHIP, 11);
            }
            chip.label(0, 3, 75, font::S12, TEXT, align::CENTER, name);
        }
        if len == 0 {
            let (a, b) = match self.st.screen {
                Screen::Songs => ("No music on the SD card", "Add .mp3 .m4a .aac .wav files"),
                Screen::Playlists => ("No playlists", "Add .m3u files to the card"),
                Screen::Playlist => ("Nothing to play here", "No listed file was found"),
                _ => ("The queue is empty", "* on a song adds it"),
            };
            root.label(10, 150, 220, font::S14, TEXT, align::CENTER, a);
            root.label(10, 174, 220, font::S12, SUB, align::CENTER, b);
        }
        let playing = self.current();
        for row in 0..ROWS_M {
            let i = self.st.top[k] + row;
            if i >= len {
                break;
            }
            let y = LIST_TOP + row as i32 * ROW_M;
            let r = root.rect(6, y, 228, ROW_M - 2);
            if i == sel {
                r.fill(SEL, 10).gradient(SEL_BOTTOM).border(PINK, 1);
            }
            if self.st.screen == Screen::Playlists {
                let path = self.lib.list_path(i).0;
                let name = path.rsplit('/').next().unwrap_or(path);
                let l = crate::text::Label::from_utf8(name.rsplit_once('.').map_or(name, |x| x.0).as_bytes());
                r.label(10, 10, 208, font::S14, TEXT, align::LEFT, l.as_str()).ellipsis(18);
            } else {
                let (id, is_current) = match self.st.screen {
                    Screen::Songs => (i, playing == Some(i)),
                    Screen::Playlist => (self.st.view[i] as usize, playing == Some(self.st.view[i] as usize)),
                    _ => (self.st.queue[i] as usize, self.st.order[self.st.at] as usize == i),
                };
                let artist = self.lib.artist(id);
                let colour = if is_current && i != sel { PINK } else { TEXT };
                r.label(10, if artist.is_empty() { 10 } else { 3 }, 208, font::S14, colour, align::LEFT, self.lib.title(id)).ellipsis(18);
                if !artist.is_empty() {
                    r.label(10, 22, 208, font::S12, if i == sel { TEXT } else { SUB }, align::LEFT, artist).ellipsis(14);
                }
            }
        }
        if !self.st.toast.is_empty() {
            let t = root.rect(30, 252, 180, 26).fill_opa(0x0b1620, 235, 13).border(PINK, 1);
            t.label(0, 5, 180, font::S12, TEXT, align::CENTER, self.st.toast);
        }
    }

    pub(super) fn draw_playing_ui(&mut self, ui: Ui) {
        let root = ui.page("Now playing", "List", "Back");
        if self.st.has_cover {
            root.image(40, 46, SIZE as i32, SIZE as i32, &self.art[..]);
        } else {
            let tile = root.rect(40, 46, 160, 160).fill(0x2a3a4d, 14).gradient(0x16202b);
            tile.label(0, 52, 160, font::S48, 0x6b7f94, align::CENTER, "\u{f001}");
        }
        if let Some(id) = self.current() {
            root.label(10, 210, 220, font::S16, TEXT, align::CENTER, self.lib.title(id)).ellipsis(21);
            root.label(10, 232, 220, font::S14, PINK, align::CENTER, self.lib.artist(id)).ellipsis(17);
        }
        let mut line = Line { b: [0; 64], n: 0 };
        if !self.st.error.is_empty() {
            line.push(self.st.error);
        } else {
            if self.st.paused {
                line.push("Paused  ");
            }
            if self.st.qlen > 0 {
                line.num(self.st.at as u32 + 1);
                line.push("/");
                line.num(self.st.qlen as u32);
            }
            if self.st.shuffle {
                line.push("  Shuffle");
            }
            match self.st.repeat {
                Repeat::Off => {}
                Repeat::All => line.push("  Rep all"),
                Repeat::One => line.push("  Rep one"),
            }
            line.push("  Vol ");
            line.num(self.st.volume as u32);
        }
        root.label(6, 251, 228, font::S12, SUB, align::CENTER, line.as_str()).ellipsis(14);
        root.rect(16, 271, 208, 4).fill(TRACK, 2);
        self.w.fill = Some(root.rect(16, 271, 1, 4).fill(PINK, 2));
        self.w.now = Some(root.label(16, 277, 90, font::S12, SUB, align::LEFT, "0:00"));
        self.w.total = Some(root.label(134, 277, 90, font::S12, SUB, align::RIGHT, "0:00"));
        self.w.dbg = Some(root.label(6, 288, 228, font::S12, 0xffb020, align::CENTER, ""));
        self.st.shown_second = u32::MAX;
    }

    pub(super) fn draw_progress_ui(&mut self) {
        let dur = self.dec.info.duration_ms;
        let pos = if self.st.loaded { self.dec.position_ms().min(dur) } else { 0 };
        if pos / 1000 == self.st.shown_second {
            return;
        }
        self.st.shown_second = pos / 1000;
        let w = if dur > 0 && self.st.loaded { (pos as u64 * 208 / dur as u64) as i32 } else { 0 };
        if let Some(f) = self.w.fill {
            f.resize(w.max(1), 4);
        }
        let mut b = [0u8; 8];
        if let Some(l) = self.w.now {
            l.set_text(clock(pos / 1000, &mut b));
        }
        let mut b2 = [0u8; 8];
        if let Some(l) = self.w.total {
            l.set_text(clock(if self.st.loaded { dur / 1000 } else { 0 }, &mut b2));
        }
        if let Some(l) = self.w.dbg {
            let mut t = Line { b: [0; 64], n: 0 };
            // SAFETY: single-threaded counters, see src.rs
            let (sd_max, sd_sum, sd_n) = unsafe { (crate::src::SD_MAX, crate::src::SD_SUM, crate::src::SD_N) };
            t.push("dry ");
            t.num(self.st.dry);
            t.push(" late ");
            t.num(self.st.late_max);
            t.push(" dec ");
            t.num(self.st.dec_max);
            t.push("/");
            t.num(self.st.dec_sum / self.st.dec_n.max(1));
            t.push(" sd ");
            t.num(sd_max);
            t.push("/");
            t.num(sd_sum / sd_n.max(1));
            t.push(" n");
            t.num(sd_n);
            l.set_text(t.as_str());
        }
    }
}
