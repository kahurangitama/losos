//! UI and playback loop.
use crate::cover::{self, SIZE};
use crate::decode::{Decoder, Info, Kind, FRAME_MAX};
use crate::library::{Library, MAX_TRACKS};
use crate::notes::Notes;
use crate::src::{SdFile, Src};
use crate::tags::{self, Cover, CoverKind, Tags};
use core::ptr::addr_of_mut;
use sc_sdk::ui::Ui;
use sc_sdk::*;

#[path = "modern.rs"]
mod modern;

const BG: u16 = rgb(14, 14, 20);
const FG: u16 = rgb(240, 240, 245);
const DIM: u16 = rgb(130, 135, 155);
const ACCENT: u16 = rgb(255, 72, 110);
const SEL: u16 = rgb(48, 40, 66);
const BAR: u16 = rgb(26, 26, 36);
const TRACK_BG: u16 = rgb(52, 52, 66);

const ROW_H: u16 = 24;
const ROWS: usize = 11;
const LIST_Y: u16 = 24;
/// The player shows this one as a volume bar.
const VOLUME_TOAST: &str = "Volume";
/// Left / Right held this long in the player winds through the song instead of changing it.
const HOLD_MS: u32 = 450;

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Songs,
    Playlists,
    Queue,
    /// the tracks of one playlist or artist
    Playlist,
    Artists,
    Home,
    Playing,
}

#[derive(Clone, Copy, PartialEq)]
enum Repeat {
    Off,
    All,
    One,
}

struct State {
    screen: Screen,
    /// screen to return to from Playing
    back: Screen,
    sel: [usize; 6],
    top: [usize; 6],
    /// the first track of each artist, by name
    artists: [u16; MAX_TRACKS],
    artist_count: usize,
    /// where the open playlist or artist was picked
    view_from: Screen,
    /// tracks of the open playlist or artist
    view: [u16; MAX_TRACKS],
    view_len: usize,
    queue: [u16; MAX_TRACKS],
    qlen: usize,
    /// playback order: a permutation of queue positions
    order: [u16; MAX_TRACKS],
    at: usize,
    shuffle: bool,
    repeat: Repeat,
    rng: u32,
    // current track
    loaded: bool,
    paused: bool,
    path: [u8; 512],
    path_len: usize,
    size: u32,
    tags: Tags,
    has_cover: bool,
    error: &'static str,
    failures: usize,
    /// when the decoder has finished: the time to move on (lets the output queue drain)
    ended: Option<u32>,
    pcm: [i16; FRAME_MAX],
    pcm_at: usize,
    pcm_len: usize,
    // drawing
    dirty: bool,
    shown_second: u32,
    toast: &'static str,
    toast_until: u32,
    /// playback health, shown under the progress bar: queue should run empty at `end_ms`
    end_ms: u32,
    armed: bool,
    dry: u32,
    late_max: u32,
    dec_max: u32,
    dec_sum: u32,
    dec_n: u32,
    loop_max: u32,
    last_pump: u32,
    /// Left or Right is down in the player, since when
    held: Option<(u16, u32)>,
    /// winding: the position to continue from, and when it last moved
    wind: Option<(u32, u32)>,
}

static mut LIB: Library = Library::new();
static mut DEC: Decoder = Decoder::new();
static mut ART: cover::Image = [0; SIZE * SIZE];
static mut ST: State = State {
    screen: Screen::Songs, back: Screen::Songs, sel: [0; 6], top: [0; 6], artists: [0; MAX_TRACKS], artist_count: 0, view_from: Screen::Playlists,
    view: [0; MAX_TRACKS], view_len: 0, queue: [0; MAX_TRACKS], qlen: 0, order: [0; MAX_TRACKS], at: 0,
    shuffle: false, repeat: Repeat::Off, rng: 1,
    loaded: false, paused: false, path: [0; 512], path_len: 0, size: 0, tags: Tags::new(), has_cover: false,
    error: "", failures: 0, ended: None, pcm: [0; FRAME_MAX], pcm_at: 0, pcm_len: 0,
    dirty: true, shown_second: 0, toast: "", toast_until: 0,
    end_ms: 0, armed: false, dry: 0, late_max: 0, dec_max: 0, dec_sum: 0, dec_n: 0, loop_max: 0, last_pump: 0, held: None, wind: None,
};

struct App<'a> {
    sys: Sys<'a>,
    lib: &'static mut Library,
    dec: &'static mut Decoder,
    /// Instead of `dec` for a MIDI file.
    notes: Option<Notes<'a>>,
    art: &'static mut cover::Image,
    st: &'static mut State,
    /// The widget toolkit, if this firmware has it (the pixel screens are the fallback).
    ui: Option<Ui>,
    w: modern::Widgets,
}

fn clipped(s: &str, chars: usize) -> &str {
    &s[..s.len().min(chars)] // labels are ASCII
}

impl App<'_> {
    pub(crate) fn info(&self) -> Info {
        self.notes.as_ref().map_or(self.dec.info, |n| n.info)
    }

    pub(crate) fn position_ms(&self) -> u32 {
        self.notes.as_ref().map_or_else(|| self.dec.position_ms(), Notes::position_ms)
    }

    /// Of the phone, not our own.
    pub(crate) fn volume(&self) -> u8 {
        self.sys.system_volume(0).unwrap_or(sc_sdk::VOLUME_MAX)
    }

    fn toast(&mut self, msg: &'static str) {
        self.st.toast = msg;
        self.st.toast_until = self.sys.millis().wrapping_add(1800);
        self.st.dirty = true;
    }

    fn random(&mut self) -> u32 {
        let mut x = self.st.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.st.rng = x;
        x
    }

    /// Rebuild the play order so that queue position `first` is playing now.
    fn reorder(&mut self, first: usize) {
        let n = self.st.qlen;
        for i in 0..n {
            self.st.order[i] = i as u16;
        }
        if self.st.shuffle && n > 0 {
            self.st.order.swap(0, first);
            for i in (2..n).rev() {
                let j = 1 + self.random() as usize % i;
                self.st.order.swap(i, j);
            }
            self.st.at = 0;
        } else {
            self.st.at = first;
        }
    }

    fn current(&self) -> Option<usize> {
        (self.st.qlen > 0).then(|| self.st.queue[self.st.order[self.st.at] as usize] as usize)
    }

    fn load(&mut self) {
        let Some(id) = self.current() else { return };
        let p = self.lib.path(id).as_bytes();
        self.st.path[..p.len()].copy_from_slice(p);
        (self.st.path_len, self.st.size) = (p.len(), self.lib.size(id));
        (self.st.loaded, self.st.paused, self.st.ended, self.st.error) = (false, false, None, "");
        (self.st.pcm_at, self.st.pcm_len, self.st.shown_second, self.st.dirty) = (0, 0, u32::MAX, true);
        self.sys.audio_close();
        (self.st.armed, self.st.dry, self.st.late_max, self.st.dec_max, self.st.loop_max) = (false, 0, 0, 0, 0);
        (self.st.dec_sum, self.st.dec_n) = (0, 0);
        unsafe { (crate::src::SD_MAX, crate::src::SD_SUM, crate::src::SD_N) = (0, 0, 0) };
        let path = core::str::from_utf8(&self.st.path[..self.st.path_len]).unwrap_or("");
        let mut f = SdFile { sys: self.sys, path, size: self.st.size };
        self.st.tags = tags::read(&mut f);
        self.st.has_cover = match self.st.tags.cover {
            Some(c) => cover::decode(&mut f, &c, self.art),
            None => false,
        };
        if !self.st.has_cover {
            self.st.has_cover = folder_cover(self.sys, path, self.art);
        }
        if self.st.has_cover && self.ui.is_some() {
            modern::prepare_cover(self.art);
        }
        let mut f = SdFile { sys: self.sys, path, size: self.st.size };
        self.notes = None; // gives its memory back
        let opened = match Kind::from_name(path) {
            Some(Kind::Midi) => Notes::open(self.sys, &mut f).map(|n| self.notes.insert(n).info),
            Some(k) => self.dec.open(&mut f, k),
            None => Err("Unsupported file"),
        };
        match opened {
            Ok(info) => {
                if self.sys.audio_open(info.rate) {
                    self.st.loaded = true;
                } else {
                    self.st.error = "No audio output";
                }
            }
            Err(e) => self.st.error = e,
        }
        if self.st.loaded {
            self.st.failures = 0;
        } else {
            // show the reason for a moment, then move on (but not forever if nothing plays)
            self.st.failures += 1;
            if self.st.failures < self.st.qlen {
                self.st.ended = Some(self.sys.millis().wrapping_add(2000));
            }
        }
    }

    fn step(&mut self, forward: bool, by_user: bool) {
        let n = self.st.qlen;
        if n == 0 {
            return;
        }
        if !by_user && self.st.repeat == Repeat::One && self.st.loaded {
            return self.load();
        }
        if forward {
            if self.st.at + 1 < n {
                self.st.at += 1;
            } else if by_user || self.st.repeat != Repeat::Off {
                self.st.at = 0;
            } else {
                // end of the queue
                (self.st.loaded, self.st.ended, self.st.dirty) = (false, None, true);
                self.sys.audio_close();
                return;
            }
        } else {
            self.st.at = (self.st.at + n - 1) % n;
        }
        self.load();
    }

    fn play_list(&mut self, ids: impl Iterator<Item = u16>, first: usize) {
        self.st.qlen = 0;
        for id in ids.take(MAX_TRACKS) {
            self.st.queue[self.st.qlen] = id;
            self.st.qlen += 1;
        }
        if self.st.qlen == 0 {
            return;
        }
        self.st.rng ^= self.sys.millis() | 1;
        self.reorder(first);
        self.st.failures = 0;
        if self.st.screen != Screen::Playing {
            self.st.back = self.st.screen;
            self.st.screen = Screen::Playing;
        }
        self.load();
    }

    /// Keep the output queue full. Returns false when there is nothing to do right now.
    fn pump(&mut self) -> bool {
        if let Some(t) = self.st.ended {
            if !self.st.paused && self.sys.millis().wrapping_sub(t) < u32::MAX / 2 {
                self.step(true, false);
            }
            return false;
        }
        if !self.st.loaded || self.st.paused || self.st.wind.is_some() {
            return false;
        }
        let now = self.sys.millis();
        if self.st.last_pump != 0 {
            self.st.loop_max = self.st.loop_max.max(now.wrapping_sub(self.st.last_pump));
        }
        self.st.last_pump = now;
        if self.st.pcm_at == self.st.pcm_len {
            let path = core::str::from_utf8(&self.st.path[..self.st.path_len]).unwrap_or("");
            let t0 = self.sys.millis();
            let got = match &mut self.notes {
                Some(n) => n.read(&mut self.st.pcm),
                None => self.dec.read(&mut SdFile { sys: self.sys, path, size: self.st.size }, &mut self.st.pcm),
            };
            let dt = self.sys.millis().wrapping_sub(t0);
            self.st.dec_max = self.st.dec_max.max(dt);
            self.st.dec_sum = self.st.dec_sum.wrapping_add(dt);
            self.st.dec_n += 1;
            match got {
                Some(n) => (self.st.pcm_at, self.st.pcm_len) = (0, n),
                None => {
                    self.st.ended = Some(self.sys.millis().wrapping_add(200));
                    return false;
                }
            }
            if self.st.pcm_len == 0 {
                return true;
            }
        }
        let left = self.st.pcm_len - self.st.pcm_at;
        // every write reprograms DMA on the phone: don't dribble samples in
        if self.sys.audio_space() < left.min(512) {
            return false;
        }
        let n = self.sys.audio_write(&self.st.pcm[self.st.pcm_at..self.st.pcm_len]);
        self.st.pcm_at += n;
        if n > 0 {
            // when will what we have queued run out? (not before it has all been played)
            let now = self.sys.millis();
            let ms = (n as u64 * 1000 / self.info().rate.max(1) as u64) as u32;
            let behind = now.wrapping_sub(self.st.end_ms);
            if self.st.armed && behind != 0 && behind < u32::MAX / 2 {
                self.st.dry += 1;
                self.st.late_max = self.st.late_max.max(behind);
                self.st.end_ms = now;
            }
            if !self.st.armed {
                (self.st.armed, self.st.end_ms) = (true, now);
            }
            self.st.end_ms = self.st.end_ms.wrapping_add(ms);
        }
        n > 0
    }

    /// While Left / Right is held: move the position, 10 times the normal speed and 30 times after two seconds.
    fn wind(&mut self) {
        let Some((k, since)) = self.st.held else { return };
        let now = self.sys.millis();
        let held = now.wrapping_sub(since);
        if held < HOLD_MS || !self.st.loaded {
            return;
        }
        let (at, last) = self.st.wind.unwrap_or((self.position_ms(), now));
        let by = now.wrapping_sub(last) * if held < HOLD_MS + 2000 { 10 } else { 30 };
        let to = if k == key::RIGHT { (at + by).min(self.info().duration_ms) } else { at.saturating_sub(by) };
        self.st.wind = Some((to, now));
    }

    /// Left / Right released: continue from the new place, or change the song after a short press.
    fn release(&mut self, k: u16) {
        if !self.st.held.is_some_and(|h| h.0 == k) {
            return;
        }
        self.st.held = None;
        if let Some((to, _)) = self.st.wind.take() {
            self.seek_to(to);
        } else {
            self.key(k);
        }
    }

    fn seek(&mut self, delta_ms: i32) {
        self.seek_to((self.position_ms() as i32 + delta_ms).max(0) as u32);
    }

    fn seek_to(&mut self, to: u32) {
        if !self.st.loaded {
            return;
        }
        let path = core::str::from_utf8(&self.st.path[..self.st.path_len]).unwrap_or("");
        match &mut self.notes {
            Some(n) => n.seek(to),
            None => self.dec.seek(&mut SdFile { sys: self.sys, path, size: self.st.size }, to),
        }
        (self.st.pcm_at, self.st.pcm_len, self.st.ended, self.st.shown_second) = (0, 0, None, u32::MAX);
        // re-opening drops what is queued from the old position
        self.sys.audio_open(self.info().rate);
    }

    // ---------------------------------------------------------------- drawing

    fn text(&self, x: u16, y: u16, s: &str, fg: u16, bg: u16) {
        self.sys.text(x, y, s, fg, bg);
    }

    fn centered(&self, y: u16, s: &str, fg: u16) {
        let s = clipped(s, 29);
        self.sys.fill_rect(0, y, 240, 8, BG);
        self.text(120 - s.len() as u16 * 4, y, s, fg, BG);
    }

    fn footer(&self, hint: &str) {
        self.sys.fill_rect(0, 304, 240, 16, BAR);
        if self.st.toast.is_empty() {
            self.text(4, 308, hint, DIM, BAR);
        } else {
            self.text(4, 308, self.st.toast, ACCENT, BAR);
        }
    }

    fn list_len(&self) -> usize {
        match self.st.screen {
            Screen::Songs => self.lib.count,
            Screen::Playlists => self.lib.list_count,
            Screen::Queue => self.st.qlen,
            Screen::Playlist => self.st.view_len,
            Screen::Artists => self.st.artist_count,
            Screen::Home => 5,
            Screen::Playing => 0,
        }
    }

    fn draw_list(&mut self) {
        let k = self.st.screen as usize;
        let len = self.list_len();
        self.st.sel[k] = self.st.sel[k].min(len.saturating_sub(1));
        let sel = self.st.sel[k];
        if sel < self.st.top[k] {
            self.st.top[k] = sel;
        }
        if sel >= self.st.top[k] + ROWS {
            self.st.top[k] = sel + 1 - ROWS;
        }
        let tab = if self.st.screen == Screen::Playlist { 1 } else { k };
        for (i, name) in ["Songs", "Playlists", "Queue"].iter().enumerate() {
            let (x, on) = (i as u16 * 80, i == tab);
            self.sys.fill_rect(x, 0, 80, 22, BAR);
            self.text(x + 40 - name.len() as u16 * 4, 7, name, if on { FG } else { DIM }, BAR);
            if on {
                self.sys.fill_rect(x + 8, 19, 64, 3, ACCENT);
            }
        }
        self.sys.fill_rect(0, 22, 240, 282, BG);
        if len == 0 {
            let (a, b) = match self.st.screen {
                Screen::Songs => ("No music on the SD card", "Add .mp3 .m4a .aac .wav .mid"),
                Screen::Playlists => ("No playlists", "Add .m3u files to the card"),
                Screen::Playlist => ("Nothing to play here", "No listed file was found"),
                _ => ("The queue is empty", "* on a song adds it"),
            };
            self.centered(130, a, FG);
            self.centered(146, b, DIM);
        }
        let playing = self.current();
        for row in 0..ROWS {
            let i = self.st.top[k] + row;
            if i >= len {
                break;
            }
            let y = LIST_Y + row as u16 * ROW_H;
            let bg = if i == sel { SEL } else { BG };
            self.sys.fill_rect(0, y, 236, ROW_H, bg);
            if i == sel {
                self.sys.fill_rect(0, y, 3, ROW_H, ACCENT);
            }
            if self.st.screen == Screen::Playlists {
                let path = self.lib.list_path(i).0;
                let name = path.rsplit('/').next().unwrap_or(path);
                let l = crate::text::Label::from_utf8(name.rsplit_once('.').map_or(name, |x| x.0).as_bytes());
                self.text(8, y + 8, clipped(l.as_str(), 28), FG, bg);
            } else {
                let (id, is_current) = match self.st.screen {
                    Screen::Songs => (i, playing == Some(i)),
                    Screen::Playlist => (self.st.view[i] as usize, playing == Some(self.st.view[i] as usize)),
                    _ => (self.st.queue[i] as usize, self.st.order[self.st.at] as usize == i),
                };
                let artist = self.lib.artist(id);
                let ty = if artist.is_empty() { y + 8 } else { y + 3 };
                self.text(8, ty, clipped(self.lib.title(id), 28), if is_current { ACCENT } else { FG }, bg);
                if !artist.is_empty() {
                    self.text(8, y + 13, clipped(artist, 28), DIM, bg);
                }
            }
        }
        if len > ROWS {
            let h = (264 * ROWS / len).max(12) as u16;
            let y = LIST_Y + ((264 - h as usize) * self.st.top[k] / (len - ROWS)) as u16;
            self.sys.fill_rect(237, y, 3, h, TRACK_BG);
        }
        self.footer(match self.st.screen {
            Screen::Songs => "OK play  * queue  # rescan",
            Screen::Playlists => "OK open        LSK player",
            Screen::Playlist => "OK play  * queue  RSK back",
            _ => "OK play        LSK player",
        });
    }

    fn draw_playing(&mut self) {
        self.sys.fill_rect(0, 0, 240, 304, BG);
        if self.st.has_cover {
            self.sys.blit((240 - SIZE as u16) / 2, 10, SIZE as u16, SIZE as u16, &self.art[..]);
        } else {
            // placeholder: a note on a tile
            self.sys.fill_rect(40, 10, 160, 160, BAR);
            self.sys.fill_rect(128, 52, 8, 70, DIM);
            self.sys.fill_rect(128, 52, 30, 12, DIM);
            self.sys.fill_rect(98, 108, 38, 26, DIM);
        }
        if let Some(id) = self.current() {
            let t = self.lib.title(id);
            self.centered(180, t, FG);
            if t.len() > 29 {
                self.centered(190, &t[29..], FG);
            }
            self.centered(206, self.lib.artist(id), ACCENT);
            self.centered(219, self.st.tags.album.as_str(), DIM);
        }
        if !self.st.error.is_empty() {
            self.centered(234, self.st.error, ACCENT);
        } else if self.st.qlen > 0 {
            let mut b = [0u8; 10];
            let n = fmt_u32(self.st.at as u32 + 1, &mut b);
            self.text(16, 234, n, DIM, BG);
            let x = 16 + n.len() as u16 * 8;
            self.text(x, 234, "/", DIM, BG);
            let mut b2 = [0u8; 10];
            self.text(x + 8, 234, fmt_u32(self.st.qlen as u32, &mut b2), DIM, BG);
            if self.st.shuffle {
                self.text(104, 234, "shuffle", ACCENT, BG);
            }
            match self.st.repeat {
                Repeat::Off => {}
                Repeat::All => self.text(176, 234, "rep all", ACCENT, BG),
                Repeat::One => self.text(176, 234, "rep one", ACCENT, BG),
            }
        }
        self.sys.fill_rect(16, 284, 8, 8, BG);
        self.text(16, 284, "vol", DIM, BG);
        let volume = self.volume() as u16;
        for i in 0..sc_sdk::VOLUME_MAX as u16 {
            self.sys.fill_rect(48 + i * 11, 284, 9, 8, if i < volume { ACCENT } else { TRACK_BG });
        }
        self.footer("OK pause  4/6 seek  * #");
        self.st.shown_second = u32::MAX;
    }

    fn draw_progress(&mut self) {
        let dur = self.info().duration_ms;
        let pos = if self.st.loaded { self.st.wind.map_or(self.position_ms(), |w| w.0).min(dur) } else { 0 };
        let second = pos / 1000 + if self.st.paused { 1 << 30 } else { 0 };
        if second == self.st.shown_second {
            return;
        }
        self.st.shown_second = second;
        let w = if dur > 0 && self.st.loaded { (pos as u64 * 208 / dur as u64) as u16 } else { 0 };
        self.sys.fill_rect(16, 250, w, 5, ACCENT);
        self.sys.fill_rect(16 + w, 250, 208 - w, 5, TRACK_BG);
        self.sys.fill_rect(0, 262, 240, 10, BG);
        let mut b = [0u8; 8];
        self.text(16, 263, clock(pos / 1000, &mut b), DIM, BG);
        let mut b2 = [0u8; 8];
        let total = clock(if self.st.loaded { dur / 1000 } else { 0 }, &mut b2);
        self.text(224 - total.len() as u16 * 8, 263, total, DIM, BG);
        if self.st.paused {
            self.text(96, 263, "paused", FG, BG);
        }
    }

    // ---------------------------------------------------------------- input

    fn rescan(&mut self) {
        self.sys.audio_close();
        (self.st.qlen, self.st.loaded, self.st.ended, self.st.view_len) = (0, false, None, 0);
        let sys = self.sys;
        let label = self.ui.map(|ui| self.draw_scan_ui(ui));
        if label.is_none() {
            sys.fill_rect(0, 0, 240, 320, BG);
            self.centered(130, "Looking for music...", FG);
        }
        sys.poll_event(0); // present the message
        let mut early = None;
        self.lib.scan(sys, |found| {
            let mut b = [0u8; 10];
            let n = fmt_u32(found as u32, &mut b);
            if let Some(l) = label {
                l.set_text(n);
            } else {
                sys.fill_rect(0, 150, 240, 8, BG);
                sys.text(120 - n.len() as u16 * 4, 150, n, ACCENT, BG);
            }
            // presents the counter, and lets End cancel out of the app afterwards
            if let Some(e) = sys.poll_event(0) {
                if e.kind == EV_QUIT {
                    early = Some(());
                }
            }
        });
        if self.lib.truncated {
            self.toast("Library full, some skipped");
        }
        self.find_artists();
        self.st.screen = if self.ui.is_some() { Screen::Home } else { Screen::Songs };
        self.st.dirty = true;
    }

    fn find_artists(&mut self) {
        self.st.artist_count = 0;
        for id in 0..self.lib.count {
            let folded = |id: usize| self.lib.artist(id).bytes().map(|b| b.to_ascii_lowercase());
            if self.lib.artist(id).is_empty() {
                continue;
            }
            let n = self.st.artist_count;
            if let Err(at) = self.st.artists[..n].binary_search_by(|&t| folded(t as usize).cmp(folded(id))) {
                self.st.artists.copy_within(at..n, at + 1);
                self.st.artists[at] = id as u16;
                self.st.artist_count += 1;
            }
        }
    }

    fn home_key(&mut self, k: u16) -> bool {
        let sel = self.st.sel[Screen::Home as usize];
        self.st.sel[Screen::Home as usize] = match k {
            key::UP => [4, 4, 0, 1, 2][sel],
            key::DOWN => [2, 3, 4, 4, 0][sel],
            key::LEFT => (sel + 4) % 5,
            key::RIGHT => (sel + 1) % 5,
            _ => sel,
        };
        match k {
            key::SOFT_R => return false,
            key::POUND => self.rescan(),
            key::OK | key::SOFT_L => match sel {
                0 => self.st.screen = Screen::Songs,
                1 => self.st.screen = Screen::Artists,
                2 => self.st.screen = Screen::Playlists,
                3 => self.st.screen = Screen::Queue,
                _ if self.st.qlen > 0 => (self.st.back, self.st.screen) = (Screen::Home, Screen::Playing),
                _ if self.lib.count > 0 => {
                    self.st.rng ^= self.sys.millis() | 1;
                    let first = self.random() as usize % self.lib.count;
                    self.st.shuffle = true;
                    let n = self.lib.count as u16;
                    self.play_list(0..n, first);
                }
                _ => {}
            },
            _ => {}
        }
        true
    }

    fn pause_or_play(&mut self) {
        if self.st.loaded {
            self.st.paused = !self.st.paused;
        } else if self.st.ended.is_none() && self.st.qlen > 0 {
            self.st.failures = 0;
            self.load();
        }
    }

    /// To the start of the track, or to the one before it near the start.
    fn back(&mut self) {
        if self.st.loaded && self.position_ms() > 3000 {
            self.load();
        } else {
            self.step(false, true);
        }
    }

    /// A button of Bluetooth headphones, on any screen. They do not learn our state, so play and pause both switch it.
    fn media(&mut self, k: u16) {
        self.st.dirty = true;
        match k {
            key::MEDIA_PLAY | key::MEDIA_PAUSE => self.pause_or_play(),
            key::MEDIA_STOP => self.st.paused |= self.st.loaded,
            key::MEDIA_NEXT => self.step(true, true),
            key::MEDIA_PREV => self.back(),
            _ => {}
        }
    }

    fn key(&mut self, k: u16) -> bool {
        const D4: u16 = key::DIGIT0 + 4;
        const D6: u16 = key::DIGIT0 + 6;
        self.st.dirty = true;
        let screen = self.st.screen;
        if screen == Screen::Playing {
            match k {
                key::OK => self.pause_or_play(),
                key::UP | key::DOWN => {
                    self.sys.system_volume(if k == key::UP { 1 } else { -1 });
                    if self.ui.is_some() {
                        self.toast(VOLUME_TOAST);
                    }
                }
                key::RIGHT => self.step(true, true),
                key::LEFT => self.back(),
                D4 => self.seek(-10_000),
                D6 => self.seek(10_000),
                key::STAR => {
                    self.st.shuffle = !self.st.shuffle;
                    if self.st.qlen > 0 {
                        self.reorder(self.st.order[self.st.at] as usize);
                    }
                }
                key::POUND => {
                    self.st.repeat = match self.st.repeat {
                        Repeat::Off => Repeat::All,
                        Repeat::All => Repeat::One,
                        Repeat::One => Repeat::Off,
                    }
                }
                key::SOFT_L if self.ui.is_some() => {
                    self.st.screen = Screen::Queue;
                    self.st.sel[Screen::Queue as usize] = if self.st.qlen > 0 { self.st.order[self.st.at] as usize } else { 0 };
                }
                key::SOFT_R | key::SOFT_L => self.st.screen = self.st.back,
                _ => {}
            }
            return true;
        }
        if screen == Screen::Home {
            return self.home_key(k);
        }
        let i = screen as usize;
        let len = self.list_len();
        let sel = self.st.sel[i];
        match k {
            key::UP if len > 0 => self.st.sel[i] = (sel + len - 1) % len,
            key::DOWN if len > 0 => self.st.sel[i] = (sel + 1) % len,
            // a page up or down
            key::LEFT if self.ui.is_some() => self.st.sel[i] = sel.saturating_sub(modern::ROWS_M),
            key::RIGHT if self.ui.is_some() => self.st.sel[i] = (sel + modern::ROWS_M).min(len.saturating_sub(1)),
            key::LEFT | key::RIGHT => {
                let tabs = [Screen::Songs, Screen::Playlists, Screen::Queue];
                let cur = if screen == Screen::Playlist { 1 } else { i };
                self.st.screen = tabs[(cur + if k == key::RIGHT { 1 } else { 2 }) % 3];
            }
            key::SOFT_L if self.st.qlen > 0 => {
                self.st.back = screen;
                self.st.screen = Screen::Playing;
            }
            key::SOFT_R => match screen {
                Screen::Playlist => self.st.screen = self.st.view_from,
                _ if self.ui.is_some() => self.st.screen = Screen::Home,
                _ => return false,
            },
            key::POUND if screen == Screen::Songs => self.rescan(),
            key::STAR if len > 0 && matches!(screen, Screen::Songs | Screen::Playlist) => {
                if self.st.qlen < MAX_TRACKS {
                    let id = if screen == Screen::Songs { sel as u16 } else { self.st.view[sel] };
                    let q = self.st.qlen;
                    (self.st.queue[q], self.st.order[q]) = (id, q as u16);
                    self.st.qlen += 1;
                    self.toast("Added to queue");
                } else {
                    self.toast("Queue is full");
                }
            }
            key::OK if len > 0 => match screen {
                Screen::Songs => {
                    let n = self.lib.count;
                    self.play_list((0..n).map(|x| x as u16), sel);
                }
                Screen::Playlist => {
                    let view = self.st.view;
                    let n = self.st.view_len;
                    self.play_list(view[..n].iter().copied(), sel);
                }
                Screen::Playlists => {
                    self.st.view_len = self.lib.load_playlist(self.sys, sel, &mut self.st.view);
                    (self.st.screen, self.st.view_from) = (Screen::Playlist, Screen::Playlists);
                    (self.st.sel[3], self.st.top[3]) = (0, 0);
                }
                Screen::Artists => {
                    let artist = self.lib.artist(self.st.artists[sel] as usize);
                    self.st.view_len = 0;
                    for id in (0..self.lib.count).filter(|&id| self.lib.artist(id).eq_ignore_ascii_case(artist)) {
                        self.st.view[self.st.view_len] = id as u16;
                        self.st.view_len += 1;
                    }
                    (self.st.screen, self.st.view_from) = (Screen::Playlist, Screen::Artists);
                    (self.st.sel[3], self.st.top[3]) = (0, 0);
                }
                _ => {
                    self.reorder(sel);
                    self.st.failures = 0;
                    self.st.back = Screen::Queue;
                    self.st.screen = Screen::Playing;
                    self.load();
                }
            },
            _ => {}
        }
        true
    }
}

fn clock(secs: u32, out: &mut [u8; 8]) -> &str {
    let (m, s) = ((secs / 60).min(9999), secs % 60);
    let mut b = [0u8; 10];
    let mins = fmt_u32(m, &mut b).as_bytes();
    let n = mins.len();
    out[..n].copy_from_slice(mins);
    out[n..n + 3].copy_from_slice(&[b':', b'0' + (s / 10) as u8, b'0' + (s % 10) as u8]);
    core::str::from_utf8(&out[..n + 3]).unwrap_or("")
}

/// cover.jpg / folder.jpg / front.jpg (or .png) next to the track.
fn folder_cover(sys: Sys, track: &str, out: &mut cover::Image) -> bool {
    let dir = track.rsplit_once('/').map_or("", |x| x.0);
    let list_dir = if dir.is_empty() { "/" } else { dir };
    let mut name = [0u8; 256];
    for index in 0.. {
        let Some((n, size, is_dir)) = sys.dir_list_long(list_dir, index, &mut name) else { break };
        let Ok(nm) = core::str::from_utf8(&name[..n]) else { continue };
        let Some((stem, ext)) = nm.rsplit_once('.') else { continue };
        let kind = if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
            CoverKind::Jpeg
        } else if ext.eq_ignore_ascii_case("png") {
            CoverKind::Png
        } else {
            continue;
        };
        if is_dir || !["cover", "folder", "front"].iter().any(|s| stem.eq_ignore_ascii_case(s)) || dir.len() + 1 + n > 512 {
            continue;
        }
        let mut path = [0u8; 512];
        path[..dir.len()].copy_from_slice(dir.as_bytes());
        path[dir.len()] = b'/';
        path[dir.len() + 1..dir.len() + 1 + n].copy_from_slice(&name[..n]);
        let Ok(path) = core::str::from_utf8(&path[..dir.len() + 1 + n]) else { continue };
        let mut f = SdFile { sys, path, size };
        let c = Cover { offset: 0, len: f.size(), kind };
        if cover::decode(&mut f, &c, out) {
            return true;
        }
    }
    false
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    // SAFETY: the app is single-threaded and entered once per load; these are only reached through `app`.
    let mut app = unsafe {
        App { sys, lib: &mut *addr_of_mut!(LIB), dec: &mut *addr_of_mut!(DEC), notes: None, art: &mut *addr_of_mut!(ART), st: &mut *addr_of_mut!(ST), ui: sys.ui(), w: modern::NO_WIDGETS }
    };
    if !sys.has_audio() || !sys.has_extended_api() {
        app.centered(150, "Update the OS to use Music", FG);
        while let Some(e) = sys.poll_event(u32::MAX) {
            if matches!(e.kind, EV_QUIT | EV_KEY_DOWN) {
                break;
            }
        }
        return 1;
    }
    app.rescan();
    loop {
        if !app.st.toast.is_empty() && sys.millis().wrapping_sub(app.st.toast_until) < u32::MAX / 2 {
            (app.st.toast, app.st.dirty) = ("", true);
        }
        if app.st.dirty {
            app.st.dirty = false;
            match (app.st.screen == Screen::Playing, app.ui) {
                (true, Some(ui)) => app.draw_playing_ui(ui),
                (true, None) => app.draw_playing(),
                (false, Some(ui)) if app.st.screen == Screen::Home => app.draw_home_ui(ui),
                (false, Some(ui)) => app.draw_list_ui(ui),
                (false, None) => app.draw_list(),
            }
        }
        if app.st.screen == Screen::Playing {
            if app.ui.is_some() {
                app.draw_progress_ui();
            } else {
                app.draw_progress();
            }
        }
        let shown = (app.st.path_len, app.st.loaded, app.current());
        app.wind();
        let busy = app.pump();
        if shown != (app.st.path_len, app.st.loaded, app.current()) {
            app.st.dirty = true;
        }
        let wait = if busy {
            0
        } else if app.st.held.is_some() {
            20
        } else if (app.st.loaded && !app.st.paused) || app.st.ended.is_some() {
            5
        } else {
            250
        };
        if let Some(e) = sys.poll_event(wait) {
            match e.kind {
                EV_QUIT => break,
                EV_KEY_DOWN if app.st.screen == Screen::Playing && matches!(e.key, key::LEFT | key::RIGHT) => {
                    (app.st.held, app.st.wind) = (Some((e.key, sys.millis())), None);
                }
                EV_KEY_DOWN => {
                    (app.st.held, app.st.wind) = (None, None);
                    if !app.key(e.key) {
                        break;
                    }
                }
                EV_KEY_UP => app.release(e.key),
                EV_MEDIA => app.media(e.key),
                _ => {}
            }
        }
    }
    sys.audio_close();
    0
}
