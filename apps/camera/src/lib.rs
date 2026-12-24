//! Camera: landing page, viewfinder, timer, zoom, exposure, flash setting, review, settings. Pictures are JPEG files in
//! `/DCIM/IMG_nnnn.JPG`, which the Gallery shows. The picture comes from the sensor when the OS reports one
//! (`camera_open`), otherwise from a generated landscape, marked "TEST IMAGE" in the viewfinder.
//!
//! Layout (240x320): the viewfinder fills the screen (the sensor's 240x320 portrait frame, 1:1); over it translucent
//! bars: status bar and pills 0..52, controls 238..290, soft keys 292.
#![cfg_attr(not(test), no_std)]

mod film;
mod level;
mod scene;

use film::{Film, FORMATS};
use sc_3d::font::{self as pf, Txt};
use sc_image::encode::encode_rgb565;
use sc_sdk::ui::{align, font, Obj, Ui};
use sc_sdk::*;

// ---------------------------------------------------------------------------------------------------- look

const BG: u32 = 0x0a1030;
const BG_BOTTOM: u32 = 0x050818;
const HDR_TOP: u32 = 0x211d5c;
const HDR_BOTTOM: u32 = 0x0c1233;
const CARD: u32 = 0x151c3d;
const CARD_SEL: u32 = 0x4a35b0;
const CARD_SEL_BOTTOM: u32 = 0x2b2078;
const ACCENT_L: u32 = 0xb9a4ff;
const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x9aa5cc;
const DIM: u32 = 0x5b6592;
const LINE: u32 = 0x262d5a;

mod sym {
    pub const IMAGE: &str = "\u{f03e}";
    pub const LEFT: &str = "\u{f053}";
    pub const RIGHT: &str = "\u{f054}";
    pub const BARS: &str = "\u{f0c9}";
    pub const OK: &str = "\u{f00c}";
    pub const TRASH: &str = "\u{f2ed}";
    pub const SETTINGS: &str = "\u{f013}";
    pub const EYE: &str = "\u{f06e}";
    pub const EDIT: &str = "\u{f304}";
    pub const VIDEO: &str = "\u{f008}";
    pub const COPY: &str = "\u{f0c5}";
}

const CY: i32 = 54;
/// Live view: the whole screen.
const VW: usize = 240;
const VH: usize = 320;
/// Review box under the status bar: pictures are fitted into it.
const RW: usize = 240;
const RH: usize = 180;
/// Translucent black of the bars over the live picture.
const SHADE: u8 = 110;
const PHOTO_MAX: usize = 640 * 480;
const JPEG_MAX: usize = 112 * 1024;
const DCIM: &str = "/DCIM";
/// The amplifier's step 6 of 7: above it there is more noise but no more voice.
const MIC_GAIN: u8 = 208;
const CFG_PATH: &str = "/CAMERA.CFG";

// ---------------------------------------------------------------------------------------------------- settings

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Config {
    /// 0 Auto, 1 On, 2 Off, 3 Fill.
    pub flash: u8,
    /// Index into [`TIMERS`].
    pub timer: u8,
    /// Exposure in half stops, -4..=4.
    pub ev: i8,
    /// Zoom in tenths, 10..=40.
    pub zoom: u8,
    pub grid: bool,
    /// 0: 640x480, 1: 320x240.
    pub size: u8,
    /// 0 Low, 1 Normal, 2 High.
    pub quality: u8,
    pub stamp: bool,
    /// Index into [`FORMATS`]: the kind of file for films.
    pub format: u8,
}

pub const TIMERS: [u8; 4] = [0, 3, 5, 10];
const FLASH: [&str; 4] = ["Auto", "On", "Off", "Fill"];

impl Config {
    pub const fn new() -> Config {
        Config { flash: 0, timer: 0, ev: 0, zoom: 10, grid: false, size: 0, quality: 1, stamp: false, format: 0 }
    }

    pub fn encode(&self) -> [u8; 10] {
        [b'C', self.flash, self.timer, self.ev as u8, self.zoom, self.grid as u8, self.size, self.quality, self.stamp as u8, self.format]
    }

    pub fn decode(b: &[u8]) -> Config {
        let mut c = Config::new();
        if b.len() >= 9 && b[0] == b'C' {
            c.flash = b[1].min(3);
            c.timer = b[2].min(3);
            c.ev = (b[3] as i8).clamp(-4, 4);
            c.zoom = b[4].clamp(10, 40);
            c.grid = b[5] != 0;
            c.size = b[6].min(1);
            c.quality = b[7].min(2);
            c.stamp = b[8] != 0;
            // files of older versions end here
            c.format = b.get(9).map_or(0, |f| if (*f as usize) < FORMATS.len() { *f } else { 0 });
        }
        c
    }

    pub fn dims(&self) -> (usize, usize) {
        if self.size == 0 {
            (640, 480)
        } else {
            (320, 240)
        }
    }

    pub fn jpeg_quality(&self) -> u32 {
        [50, 70, 85][self.quality as usize]
    }
}

// ---------------------------------------------------------------------------------------------------- picture processing

/// Exposure gain in sixteenths for -4..=4 half stops (about 2^(ev/2), softened).
const GAIN: [u32; 9] = [7, 9, 11, 13, 16, 19, 23, 28, 34];

pub fn apply_ev(px: &mut [u16], ev: i8) {
    if ev == 0 {
        return;
    }
    let g = GAIN[(ev + 4) as usize];
    for p in px.iter_mut() {
        let v = *p as u32;
        let r = (((v >> 11) & 31) * g / 16).min(31);
        let gg = (((v >> 5) & 63) * g / 16).min(63);
        let b = ((v & 31) * g / 16).min(31);
        *p = ((r << 11) | (gg << 5) | b) as u16;
    }
}

/// Digital zoom (`zoom` in tenths, >= 10) about the centre, done in place: every output pixel reads one nearer the centre,
/// so walking each half away from the centre never reads a pixel that was already replaced.
pub fn zoom_in_place(px: &mut [u16], w: usize, h: usize, zoom: u32) {
    if zoom <= 10 {
        return;
    }
    let (cx, cy) = (w as i32 / 2, h as i32 / 2);
    let src = |v: i32, c: i32| c + (v - c) * 10 / zoom as i32;
    for pass_y in 0..2 {
        for k in 0..(if pass_y == 0 { cy } else { h as i32 - cy }) {
            let y = if pass_y == 0 { k } else { h as i32 - 1 - k };
            let sy = src(y, cy) as usize;
            for pass_x in 0..2 {
                for i in 0..(if pass_x == 0 { cx } else { w as i32 - cx }) {
                    let x = if pass_x == 0 { i } else { w as i32 - 1 - i };
                    px[y as usize * w + x as usize] = px[sy * w + src(x, cx) as usize];
                }
            }
        }
    }
}

/// Nearest-neighbour downscale of a `sw` x `sh` picture into `dw` x `dh`.
pub fn shrink(src: &[u16], sw: usize, sh: usize, dst: &mut [u16], dw: usize, dh: usize) {
    for y in 0..dh {
        let row = &src[(y * sh / dh) * sw..];
        for x in 0..dw {
            dst[y * dw + x] = row[x * sw / dw];
        }
    }
}

pub fn rgb565(c: u32) -> u16 {
    (((c >> 8) & 0xf800) | ((c >> 5) & 0x07e0) | ((c >> 3) & 0x001f)) as u16
}

/// Next free `IMG_nnnn.JPG` number given the names present.
pub fn next_number(max_seen: u32) -> u32 {
    (max_seen + 1).min(9999)
}

/// Number in `IMG_nnnn.JPG` or `VID_nnnn.AVI` (any case), if the name has that shape.
pub fn parse_name(name: &[u8], start: &[u8; 4], extension: &[u8; 3]) -> Option<u32> {
    if name.len() != 12 || !name[..4].eq_ignore_ascii_case(start) || name[8] != b'.' || !name[9..].eq_ignore_ascii_case(extension) {
        return None;
    }
    let mut n = 0;
    for &c in &name[4..8] {
        if !c.is_ascii_digit() {
            return None;
        }
        n = n * 10 + (c - b'0') as u32;
    }
    Some(n)
}

// ---------------------------------------------------------------------------------------------------- the app

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Landing,
    Finder,
    /// A film is being taken.
    Film,
    Modes,
    Quick,
    Zoom,
    Exposure,
    Flash,
    Timer,
    Review,
    Full,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Sensor,
    Test,
    Lost,
}

impl Source {
    /// Picture size: the sensor's portrait frame (exactly what the viewfinder shows), or the configured test size.
    fn photo_dims(self, cfg: &Config) -> (usize, usize) {
        if self == Self::Sensor { (240, 320) } else { cfg.dims() }
    }
}

/// The largest `w` x `h` with the picture's aspect that fits in `bw` x `bh` (both even, at least 2).
pub fn fit(pw: usize, ph: usize, bw: usize, bh: usize) -> (usize, usize) {
    let (w, h) = if pw * bh > ph * bw { (bw, ph * bw / pw) } else { (pw * bh / ph, bh) };
    ((w & !1).max(2), (h & !1).max(2))
}

/// `shrink` of the middle 4:3 part of a picture (all of it if it is 4:3 or wider).
pub fn shrink_4_3(src: &[u16], sw: usize, sh: usize, dst: &mut [u16], dw: usize, dh: usize) {
    let lines = (sw * 3 / 4).min(sh);
    let top = (sh - lines) / 2;
    shrink(&src[top * sw..], sw, lines, dst, dw, dh);
}

struct Mem {
    preview: [u16; VW * VH],
    photo: [u16; PHOTO_MAX],
    jpeg: [u8; JPEG_MAX],
    thumb: [u16; 40 * 30],
}

static mut MEM: Mem = Mem { preview: [0; VW * VH], photo: [0; PHOTO_MAX], jpeg: [0; JPEG_MAX], thumb: [0; 40 * 30] };

struct App<'a> {
    sys: Sys<'a>,
    ui: Ui,
    m: &'static mut Mem,
    screen: Screen,
    source: Source,
    cfg: Config,
    sel: usize,
    last: Option<LastShot>,
    have_thumb: bool,
    /// The viewfinder takes films instead of pictures.
    video: bool,
    countdown_end: Option<u32>,
    /// The live picture's UI image on the viewfinder page (touched after every frame so the OS redraws it).
    view: Option<Obj>,
    notice: Option<(Txt, u32)>,
    quit: bool,
}

#[derive(Clone, Copy)]
struct LastShot {
    number: u32,
    size: u32,
    w: u16,
    h: u16,
}

impl App<'_> {
    // ---- chrome

    fn bg(&self) -> Obj {
        let root = self.ui.screen();
        root.clear();
        root.fill(BG, 0).gradient(BG_BOTTOM);
        root
    }

    fn page(&self, title: &str, icon: &str, left: &str, right: &str) -> Obj {
        let root = self.bg();
        root.rect(0, 0, 240, 52).fill(HDR_TOP, 0).gradient(HDR_BOTTOM);
        root.rect(0, 51, 240, 1).fill(LINE, 0);
        root.status_bar();
        if !icon.is_empty() {
            root.label(10, 29, 24, font::S16, ACCENT_L, align::CENTER, icon);
        }
        root.label(if icon.is_empty() { 12 } else { 40 }, 27, 190, font::S18, TEXT, align::LEFT, title);
        self.softkeys(root, left, right);
        root
    }

    fn softkeys(&self, root: Obj, left: &str, right: &str) {
        root.rect(0, 292, 240, 28).fill_opa(BG_BOTTOM, 235, 0);
        root.rect(0, 292, 240, 1).fill(LINE, 0);
        root.label(12, 298, 100, font::S14, TEXT, align::LEFT, left);
        root.label(128, 298, 100, font::S14, TEXT, align::RIGHT, right);
        root.label(104, 297, 32, font::S16, SUB, align::CENTER, sym::BARS);
    }

    fn card(&self, parent: Obj, x: i32, y: i32, w: i32, h: i32, on: bool) -> Obj {
        let c = parent.rect(x, y, w, h);
        if on {
            c.fill(CARD_SEL, 10).gradient(CARD_SEL_BOTTOM).border(ACCENT_L, 2)
        } else {
            c.fill(CARD, 10)
        }
    }

    fn pill(&self, root: Obj, x: i32, w: i32, text: &str, on: bool) {
        let p = root.rect(x, 28, w, 20).fill(if on { CARD_SEL } else { CARD }, 10);
        p.label(0, 2, w, font::S12, if on { TEXT } else { SUB }, align::CENTER, text);
    }

    // ---- source

    fn open_source(&mut self) {
        self.source = Source::Test;
        if let Some(info) = self.sys.camera_open() {
            if info.width as u32 * info.height as u32 >= 240 * 320 {
                self.source = Source::Sensor;
            } else {
                self.sys.camera_close();
            }
        }
    }

    /// Fill `dst` (`w` x `h`) with the current view, before zoom and exposure.
    fn grab(&mut self, w: usize, h: usize, photo: bool) -> bool {
        let t = self.sys.millis();
        let dst: &mut [u16] = if photo { &mut self.m.photo[..w * h] } else { &mut self.m.preview[..w * h] };
        match self.source {
            Source::Lost => false,
            Source::Test => {
                scene::render(dst, w, h, t);
                true
            }
            Source::Sensor => {
                for _ in 0..if photo { 20 } else { 1 } {
                    match self.sys.camera_frame(dst, w as u16, h as u16) {
                        Some(true) => return true,
                        // the live view leaves the keys to `run`
                        Some(false) if !photo => return false,
                        Some(false) => {
                            if matches!(self.sys.poll_event(20), Some(e) if e.kind == EV_QUIT) {
                                self.quit = true;
                                return false;
                            }
                        }
                        None => {
                            self.sys.camera_close();
                            self.source = Source::Lost;
                            self.countdown_end = None;
                            self.m.preview.fill(0);
                            pf::draw(&mut self.m.preview, VW, VH, 24, VH as i32 / 2 - 8, "CAMERA LOST", 2, rgb565(TEXT));
                            self.show_view();
                            return false;
                        }
                    }
                }
                false
            }
        }
    }

    // ---- landing

    fn landing(&mut self) {
        if self.source == Source::Sensor {
            self.sys.camera_close();
        }
        self.source = Source::Test;
        self.screen = Screen::Landing;
        let root = self.page("Camera", sym::IMAGE, "Select", "Exit");
        root.label(0, CY + 6, 240, font::S14, SUB, align::CENTER, "Capture your world");
        let photo = "Take a picture";
        let rows = [("Photo", sym::IMAGE, photo, 0x6d5af2), ("Video", sym::VIDEO, "Record with sound", 0xc2477f), ("Scan", sym::EYE, "Coming soon", DIM), ("Settings", sym::SETTINGS, "Size, quality, grid", 0x4a74e8)];
        for (i, (name, icon, sub, tile)) in rows.into_iter().enumerate() {
            let c = self.card(root, 8, CY + 34 + i as i32 * 50, 224, 44, i == self.sel);
            let t = c.rect(8, 6, 32, 32).fill(tile, 9);
            t.label(0, 7, 32, font::S16, TEXT, align::CENTER, icon);
            let on = i != 2;
            c.label(50, 4, 170, font::S16, if on { TEXT } else { SUB }, align::LEFT, name);
            c.label(50, 25, 170, font::S12, SUB, align::LEFT, sub);
        }
    }

    // ---- viewfinder

    fn finder(&mut self) {
        self.screen = Screen::Finder;
        let root = self.ui.screen();
        root.clear();
        root.fill(0, 0);
        // the live picture under everything, then the bars over it
        self.view = Some(root.image(0, 0, VW as i32, VH as i32, &self.m.preview));
        root.rect(0, 0, 240, 52).fill_opa(0, SHADE, 0);
        root.status_bar();
        if self.video {
            return self.video_finder(root);
        }
        let c = self.cfg;
        let t = Txt::new().s("F:").s(FLASH[c.flash as usize]);
        self.pill(root, 6, 58, t.as_str(), c.flash != 2);
        let t = match self.source.photo_dims(&c) {
            (640, _) => "4:3 0.3M",
            (240, 320) => "3:4 0.08M",
            _ => "4:3 0.08M",
        };
        self.pill(root, 68, 72, t, false);
        self.pill(root, 144, 38, "HDR", false);
        let t = if c.timer == 0 { Txt::new().s("T:Off") } else { Txt::new().s("T:").n(TIMERS[c.timer as usize] as u32).s("s") };
        self.pill(root, 186, 48, t.as_str(), c.timer != 0);
        // thumbnail frame, shutter, EV buttons, video button
        root.rect(0, 238, 240, 54).fill_opa(0, SHADE, 0);
        root.rect(8, 247, 44, 34).fill(CARD, 6);
        if self.have_thumb {
            root.image(10, 249, 40, 30, &self.m.thumb);
        }
        root.label(66, 254, 24, font::S18, SUB, align::CENTER, sym::LEFT);
        root.rect(96, 242, 48, 48).fill(0xffffff, 24).border(ACCENT_L, 3);
        root.label(150, 254, 24, font::S18, SUB, align::CENTER, sym::RIGHT);
        root.rect(192, 248, 40, 36).fill(CARD, 18).label(0, 8, 40, font::S16, DIM, align::CENTER, sym::VIDEO);
        self.softkeys(root, "Options", "Mode");
        self.draw_view();
    }

    /// The bars of the viewfinder for films.
    fn video_finder(&mut self, root: Obj) {
        self.pill(root, 6, 58, "VIDEO", true);
        self.pill(root, 68, 72, FORMATS[self.cfg.format as usize].name(), false);
        self.pill(root, 144, 90, "240x320", false);
        root.rect(0, 238, 240, 54).fill_opa(0, SHADE, 0);
        root.rect(8, 247, 44, 34).fill(CARD, 6);
        if self.have_thumb {
            root.image(10, 249, 40, 30, &self.m.thumb);
        }
        root.rect(96, 242, 48, 48).fill(0xe5484d, 24).border(0xffffff, 3);
        root.rect(192, 248, 40, 36).fill(CARD, 18).label(0, 8, 40, font::S16, TEXT, align::CENTER, sym::IMAGE);
        self.softkeys(root, "Settings", "Mode");
        self.draw_view();
    }

    /// Have the OS redraw the live picture (and the bars over it) from `preview`.
    fn show_view(&mut self) {
        // only while the viewfinder page (which owns the image) is up
        if let (Screen::Finder, Some(v)) = (self.screen, self.view) {
            v.set_pos(0, 0);
        }
    }

    /// Redraw the live picture with its overlays. Does nothing on the other screens.
    fn draw_view(&mut self) {
        if !self.grab(VW, VH, false) {
            return;
        }
        // films are made from the sensor's own picture
        let c = if self.video { Config { zoom: 10, ev: 0, ..self.cfg } } else { self.cfg };
        zoom_in_place(&mut self.m.preview, VW, VH, c.zoom as u32);
        apply_ev(&mut self.m.preview, c.ev);
        let white = rgb565(0xf1f5f9);
        if c.grid {
            for i in 1..3 {
                for x in 0..VW {
                    self.m.preview[(i * VH / 3) * VW + x] = white;
                }
                for y in 0..VH {
                    self.m.preview[y * VW + i * VW / 3] = white;
                }
            }
        }
        if c.zoom > 10 {
            let t = Txt::new().tenths(c.zoom as u32).s("X");
            pf::draw(&mut self.m.preview, VW, VH, 6, 58, t.as_str(), 2, white);
        }
        if c.ev != 0 {
            let t = Txt::new().s(if c.ev < 0 { "EV-" } else { "EV+" }).tenths(c.ev.unsigned_abs() as u32 * 5);
            pf::draw(&mut self.m.preview, VW, VH, VW as i32 - 6 - pf::width(t.len(), 2), 58, t.as_str(), 2, white);
        }
        if self.source == Source::Test {
            pf::draw(&mut self.m.preview, VW, VH, 6, 222, "TEST IMAGE", 2, rgb565(0xffd166));
        }
        if let Some((t, until)) = self.notice {
            if self.sys.millis().wrapping_sub(until) < 0x8000_0000 {
                self.notice = None;
            } else {
                let w = pf::width(t.len(), 3);
                pf::draw(&mut self.m.preview, VW, VH, (VW as i32 - w) / 2, VH as i32 / 2 - 12, t.as_str(), 3, rgb565(0xffd166));
            }
        }
        if let Some(end) = self.countdown_end {
            let left = end.wrapping_sub(self.sys.millis()) as i32;
            let s = (left.max(0) as u32).div_ceil(1000);
            let t = Txt::new().n(s);
            pf::draw(&mut self.m.preview, VW, VH, (VW as i32 - pf::width(t.len(), 14)) / 2, VH as i32 / 2 - 56, t.as_str(), 14, white);
        }
        self.show_view();
    }

    fn finder_key(&mut self, k: u16) {
        if self.countdown_end.is_some() {
            if matches!(k, key::SOFT_R | key::END | key::OK) {
                self.countdown_end = None;
                self.notice = Some((Txt::new().s("CANCELLED"), self.sys.millis().wrapping_add(900)));
            }
            return;
        }
        if self.video {
            match k {
                key::OK | key::EXT_B => self.record(),
                key::STAR => self.cfg.grid ^= true,
                key::SOFT_L | key::CALL => {
                    self.sel = 6;
                    self.settings();
                }
                key::SOFT_R => self.modes(),
                key::END => self.landing(),
                _ => {}
            }
            return;
        }
        let c = &mut self.cfg;
        match k {
            key::OK | key::EXT_B => self.shutter(),
            key::UP => c.zoom = (c.zoom + 1).min(40),
            key::DOWN => c.zoom = c.zoom.saturating_sub(1).max(10),
            key::LEFT => c.ev = (c.ev - 1).max(-4),
            key::RIGHT => c.ev = (c.ev + 1).min(4),
            key::STAR => c.grid ^= true,
            key::POUND => {
                c.timer = (c.timer + 1) % 4;
                return self.finder();
            }
            key::SOFT_L => {
                self.sel = 0;
                return self.quick();
            }
            key::CALL => {
                self.sel = 0;
                return self.settings();
            }
            key::SOFT_R => return self.modes(),
            key::END => return self.landing(),
            _ => {}
        }
    }

    fn shutter(&mut self) {
        let secs = TIMERS[self.cfg.timer as usize] as u32;
        if secs == 0 {
            self.capture();
        } else {
            self.countdown_end = Some(self.sys.millis().wrapping_add(secs * 1000));
        }
    }

    // ---- capture

    fn capture(&mut self) {
        let c = self.cfg;
        let (w, h) = self.source.photo_dims(&c);
        self.notice = Some((Txt::new().s("SAVING"), self.sys.millis().wrapping_add(60_000)));
        self.draw_view();
        self.notice = None;
        if !self.grab(w, h, true) {
            self.notice = Some((Txt::new().s("NO PICTURE"), self.sys.millis().wrapping_add(1500)));
            return;
        }
        zoom_in_place(&mut self.m.photo[..w * h], w, h, c.zoom as u32);
        apply_ev(&mut self.m.photo[..w * h], c.ev);
        if c.stamp {
            if let Some(t) = self.ui.wall_time() {
                let s = Txt::new().n(t.year as u32).s("-").n_pad(t.month as u32, 2).s("-").n_pad(t.day as u32, 2).s(" ").n_pad(t.hour as u32, 2).s(":").n_pad(t.minute as u32, 2);
                let unit = (w / 160) as i32;
                pf::draw(&mut self.m.photo[..w * h], w, h, w as i32 - pf::width(s.len(), unit) - 6 * unit, h as i32 - 8 * unit, s.as_str(), unit, rgb565(0xffd166));
            }
        }
        let mut q = c.jpeg_quality();
        let n = loop {
            if let Some(n) = encode_rgb565(&self.m.photo[..w * h], w, h, q, &mut self.m.jpeg) {
                break Some(n);
            }
            if q <= 30 {
                break None;
            }
            q -= 20;
        };
        let Some(n) = n else {
            self.notice = Some((Txt::new().s("TOO BIG"), self.sys.millis().wrapping_add(1500)));
            return;
        };
        let num = self.new_number(b"IMG_", b"JPG");
        let mut buf = [0u8; 24];
        let path = path_for(num, &mut buf);
        if !self.sys.write_file(path, &self.m.jpeg[..n]) {
            self.notice = Some((Txt::new().s("SAVE FAILED"), self.sys.millis().wrapping_add(1500)));
            return;
        }
        shrink_4_3(&self.m.photo, w, h, &mut self.m.thumb, 40, 30);
        self.have_thumb = true;
        self.last = Some(LastShot { number: num, size: n as u32, w: w as u16, h: h as u16 });
        self.review();
    }

    /// The next free number for a file in `DCIM`, which is made if it is missing.
    fn new_number(&self, start: &[u8; 4], extension: &[u8; 3]) -> u32 {
        let mut max = 0;
        self.sys.dir_each(DCIM, |name, _, dir| {
            if !dir {
                if let Some(v) = parse_name(name, start, extension) {
                    max = max.max(v);
                }
            }
        });
        self.sys.make_dir(DCIM);
        next_number(max)
    }

    // ---- films

    /// Take a film until a key is pressed. Sound, if there is a microphone, tells the time.
    fn record(&mut self) {
        let extension = FORMATS[self.cfg.format as usize].extension();
        let mut name = *b"/DCIM/VID_0000.AVI";
        name[15..].copy_from_slice(extension);
        let n = self.new_number(b"VID_", extension);
        digits(&mut name[10..14], n);
        let path = core::str::from_utf8(&name).unwrap_or("");
        let quality = self.cfg.jpeg_quality();

        self.screen = Screen::Film;
        let root = self.ui.screen();
        root.clear();
        root.fill(0, 0);
        let view = root.image(0, 0, VW as i32, VH as i32, &self.m.preview);
        self.view = None;

        let sys = &self.sys;
        let Mem { preview, photo, jpeg, thumb } = &mut *self.m;
        // SAFETY: any bits are a u8 and an i16, and nobody else has `photo` while the film lasts
        let (buf, rest) = photo.split_at_mut(film::BUFFER / 2 + 16);
        let buf = unsafe { buf.align_to_mut::<Aligned>().1.align_to_mut::<u8>().1 };
        let (pcm, parts) = rest.split_at_mut(film::PIECE);
        let pcm = unsafe { pcm.align_to_mut::<i16>().1 };
        let lead = jpeg.as_ptr().align_offset(256);
        let jpeg = &mut jpeg[lead..];
        let len = jpeg.len() & !255;
        let jpeg = &mut jpeg[..len];

        let sound = sys.mic_open(film::RATE, MIC_GAIN);
        let mut film = Film::new(buf, parts, pcm, sound);
        let mut level = level::Level::new();
        let mut head = [0; film::HEAD];
        film.head(0, &mut head);
        let mut card = Card { sys, path };
        let mut ok = sys.write_file(path, &head);
        let begin = sys.millis();
        let (mut heard, mut lost, mut turn) = ([0i16; 512], false, 0u32);
        let mut last_picture = begin;
        while ok && !film.full() && !lost && !self.quit {
            while let (true, true) = (sound, ok) {
                match sys.mic_read(&mut heard) {
                    Some(0) => break,
                    Some(n) => {
                        level.run(&mut heard[..n]);
                        ok = film.sound(&heard[..n], &mut card);
                    }
                    None => {
                        lost = true;
                        break;
                    }
                }
            }
            let now = sys.millis().wrapping_sub(begin);
            // every second picture is enough for the screen
            let shown = turn % 2 == 0;
            turn += 1;
            let n = match self.source {
                Source::Sensor => match sys.camera_film(shown.then_some((&mut preview[..], VW as u16, VH as u16)), quality, jpeg) {
                    Some(n) => n,
                    None => {
                        lost = true;
                        0
                    }
                },
                _ => {
                    scene::render(preview, VW, VH, now);
                    encode_rgb565(preview, VW, VH, quality, jpeg).unwrap_or(0)
                }
            };
            let moment = film.moment().unwrap_or((now as u64 * film::FPS as u64 / 1000) as u32);
            ok = ok && film.picture(&jpeg[..n], moment, &mut card);
            if n != 0 {
                last_picture = sys.millis();
            }
            lost |= sys.millis().wrapping_sub(last_picture) > 3000;
            if shown {
                let s = now / 1000;
                let t = Txt::new().n_pad(s / 60, 2).s(":").n_pad(s % 60, 2);
                pf::draw(preview, VW, VH, 28, 10, t.as_str(), 3, rgb565(TEXT));
                if s % 2 == 0 {
                    for y in 13..25 {
                        preview[y * VW + 8..][..12].fill(rgb565(0xe5484d));
                    }
                }
                view.set_pos(0, 0);
            }
            // the sensor sets the pace itself
            let pause = if self.source == Source::Sensor { 0 } else { 1000 / film::FPS };
            match sys.poll_event(pause) {
                Some(e) if e.kind == EV_QUIT => self.quit = true,
                Some(e) if e.kind == EV_KEY_DOWN && matches!(e.key, key::OK | key::EXT_B | key::SOFT_L | key::SOFT_R | key::END) => break,
                _ => {}
            }
        }
        if sound {
            sys.mic_close();
        }
        // after a failed write nothing more can be added; the film plays up to there
        let moment = film.moment().unwrap_or(film.frames);
        ok = ok && film.finish(moment, &mut card);
        shrink_4_3(preview, VW, VH, thumb, 40, 30);
        self.have_thumb = true;
        if self.quit {
            return;
        }
        let t = if !ok { "CARD FULL OR LOST" } else if lost { "STOPPED" } else { "SAVED" };
        self.notice = Some((Txt::new().s(t), self.sys.millis().wrapping_add(1500)));
        self.finder();
    }

    // ---- review

    fn review(&mut self) {
        self.screen = Screen::Review;
        self.sel = 0;
        let Some(shot) = self.last else { return self.finder() };
        let root = self.bg();
        root.status_bar();
        let (sw, sh) = (shot.w as usize, shot.h as usize);
        let (w, h) = fit(sw, sh, RW, RH);
        shrink(&self.m.photo, sw, sh, &mut self.m.preview, w, h);
        root.image(((RW - w) / 2) as i32, CY + ((RH - h) / 2) as i32, w as i32, h as i32, &self.m.preview[..w * h]);
        let mut buf = [0u8; 24];
        let name = path_for(shot.number, &mut buf);
        root.label(8, 238, 150, font::S14, TEXT, align::LEFT, &name[6..]);
        let kb = shot.size.div_ceil(1024);
        let t = Txt::new().n(shot.w as u32).s("x").n(shot.h as u32).s("  ").n(kb).s(" KB");
        root.label(8, 256, 224, font::S12, SUB, align::LEFT, t.as_str());
        let acts = [(sym::EYE, "View", true), (sym::EDIT, "Edit", false), (sym::COPY, "Share", false), (sym::TRASH, "Delete", true)];
        for (i, (icon, name, on)) in acts.into_iter().enumerate() {
            let x = 8 + i as i32 * 56;
            let c = self.card(root, x, 270, 52, 20, i == self.sel);
            c.label(0, 2, 52, font::S12, if on { TEXT } else { DIM }, align::CENTER, name);
            let _ = icon;
        }
        self.softkeys(root, "Select", "Back");
    }

    fn review_key(&mut self, k: u16) {
        match k {
            key::LEFT => self.sel = (self.sel + 3) % 4,
            key::RIGHT => self.sel = (self.sel + 1) % 4,
            key::OK | key::SOFT_L => match self.sel {
                0 => return self.full(),
                3 => {
                    if let Some(s) = self.last.take() {
                        let mut b = [0u8; 24];
                        self.sys.remove_file(path_for(s.number, &mut b));
                        self.have_thumb = false;
                    }
                    return self.finder();
                }
                _ => {
                    self.notice = Some((Txt::new().s("NOT YET"), self.sys.millis().wrapping_add(1200)));
                    return;
                }
            },
            key::SOFT_R | key::END => return self.finder(),
            _ => return,
        }
        self.review();
    }

    fn full(&mut self) {
        self.screen = Screen::Full;
        let Some(s) = self.last else { return };
        let root = self.ui.screen();
        root.clear();
        root.fill(0, 0);
        // the whole picture, as large as the screen allows
        let (sw, sh) = (s.w as usize, s.h as usize);
        let (w, h) = fit(sw, sh, VW, VH);
        shrink(&self.m.photo, sw, sh, &mut self.m.preview, w, h);
        root.image(((VW - w) / 2) as i32, ((VH - h) / 2) as i32, w as i32, h as i32, &self.m.preview[..w * h]);
    }

    // ---- quick controls, lists

    fn quick(&mut self) {
        self.screen = Screen::Quick;
        let root = self.page("Quick controls", sym::SETTINGS, "Select", "Back");
        let c = self.cfg;
        let zoom = Txt::new().tenths(c.zoom as u32).s("x");
        let ev = if c.ev == 0 { Txt::new().s("0.0") } else { Txt::new().s(if c.ev < 0 { "-" } else { "+" }).tenths(c.ev.unsigned_abs() as u32 * 5) };
        let timer = if c.timer == 0 { Txt::new().s("Off") } else { Txt::new().n(TIMERS[c.timer as usize] as u32).s(" s") };
        let cells = [
            ("Flash", Txt::new().s(FLASH[c.flash as usize])),
            ("Timer", timer),
            ("Exposure", ev),
            ("Zoom", zoom),
            ("HDR", Txt::new().s("n/a")),
            ("Grid", Txt::new().s(if c.grid { "On" } else { "Off" })),
        ];
        for (i, (name, val)) in cells.iter().enumerate() {
            let (col, row) = (i as i32 % 2, i as i32 / 2);
            let card = self.card(root, 8 + col * 114, CY + 6 + row * 78, 110, 70, i == self.sel);
            card.label(0, 10, 110, font::S12, SUB, align::CENTER, name);
            card.label(0, 32, 110, font::S18, if i == 4 { DIM } else { TEXT }, align::CENTER, val.as_str());
        }
    }

    fn quick_key(&mut self, k: u16) {
        match k {
            key::LEFT | key::RIGHT => self.sel ^= 1,
            key::UP => self.sel = (self.sel + 4) % 6,
            key::DOWN => self.sel = (self.sel + 2) % 6,
            key::OK | key::SOFT_L => match self.sel {
                0 => {
                    self.sel = self.cfg.flash as usize;
                    return self.list(Screen::Flash);
                }
                1 => {
                    self.sel = self.cfg.timer as usize;
                    return self.list(Screen::Timer);
                }
                2 => return self.exposure(),
                3 => return self.zoom(),
                4 => {}
                _ => self.cfg.grid ^= true,
            },
            key::SOFT_R | key::END => return self.finder(),
            _ => return,
        }
        self.quick();
    }

    fn list(&mut self, which: Screen) {
        self.screen = which;
        let (title, rows): (&str, [(&str, &str, bool); 5]) = match which {
            Screen::Modes => ("Capture mode", [("Photo", "Still pictures", true), ("Video", "Films with sound", true), ("Panorama", "Coming soon", false), ("Night", "Coming soon", false), ("Time-lapse", "Coming soon", false)]),
            Screen::Flash => ("Flash", [("Auto", "", true), ("On", "", true), ("Off", "", true), ("Fill", "", true), ("", "", false)]),
            _ => ("Timer", [("Off", "", true), ("3 s", "", true), ("5 s", "", true), ("10 s", "", true), ("", "", false)]),
        };
        let root = self.page(title, sym::SETTINGS, "Select", "Back");
        for (i, (name, sub, on)) in rows.into_iter().enumerate() {
            if name.is_empty() {
                continue;
            }
            let h = if sub.is_empty() { 36 } else { 44 };
            let c = self.card(root, 8, CY + 4 + i as i32 * (h + 4), 224, h, i == self.sel);
            c.label(14, if sub.is_empty() { 9 } else { 5 }, 180, font::S16, if on { TEXT } else { DIM }, align::LEFT, name);
            if !sub.is_empty() {
                c.label(14, 25, 180, font::S12, SUB, align::LEFT, sub);
            }
            if i == self.current(which) {
                c.label(190, if sub.is_empty() { 9 } else { 13 }, 24, font::S16, ACCENT_L, align::CENTER, sym::OK);
            }
        }
    }

    fn current(&self, which: Screen) -> usize {
        match which {
            Screen::Flash => self.cfg.flash as usize,
            Screen::Timer => self.cfg.timer as usize,
            Screen::Modes => self.video as usize,
            _ => 0,
        }
    }

    fn list_key(&mut self, k: u16) {
        let n = if self.screen == Screen::Modes { 5 } else { 4 };
        match k {
            key::UP => self.sel = (self.sel + n - 1) % n,
            key::DOWN => self.sel = (self.sel + 1) % n,
            key::OK | key::SOFT_L => {
                match self.screen {
                    Screen::Flash => self.cfg.flash = self.sel as u8,
                    Screen::Timer => self.cfg.timer = self.sel as u8,
                    _ if self.sel > 1 => return,
                    _ => self.video = self.sel == 1,
                }
                return self.finder();
            }
            key::SOFT_R | key::END => {
                return match self.screen {
                    Screen::Modes => self.finder(),
                    Screen::Flash => {
                        self.sel = 0;
                        self.quick()
                    }
                    _ => {
                        self.sel = 1;
                        self.quick()
                    }
                };
            }
            _ => return,
        }
        self.list(self.screen);
    }

    fn modes(&mut self) {
        self.sel = self.video as usize;
        self.list(Screen::Modes);
    }

    // ---- zoom and exposure

    fn zoom(&mut self) {
        self.screen = Screen::Zoom;
        let root = self.page("Zoom", sym::SETTINGS, "OK", "Back");
        let t = Txt::new().tenths(self.cfg.zoom as u32).s("x");
        root.label(0, CY + 40, 240, font::S48, TEXT, align::CENTER, t.as_str());
        root.rect(20, CY + 130, 200, 6).fill(CARD, 3);
        let x = 20 + (self.cfg.zoom as i32 - 10) * 200 / 30;
        root.rect(20, CY + 130, x - 20, 6).fill(ACCENT_L, 3);
        root.rect(x - 8, CY + 123, 16, 20).fill(TEXT, 8);
        root.label(10, CY + 150, 60, font::S12, SUB, align::LEFT, "1.0x");
        root.label(170, CY + 150, 60, font::S12, SUB, align::RIGHT, "4.0x");
        root.label(0, CY + 190, 240, font::S12, SUB, align::CENTER, "Left/Right: zoom");
    }

    fn zoom_key(&mut self, k: u16) {
        match k {
            key::LEFT | key::DOWN => self.cfg.zoom = self.cfg.zoom.saturating_sub(1).max(10),
            key::RIGHT | key::UP => self.cfg.zoom = (self.cfg.zoom + 1).min(40),
            key::OK | key::SOFT_L | key::SOFT_R | key::END => return self.finder(),
            _ => return,
        }
        self.zoom();
    }

    fn exposure(&mut self) {
        self.screen = Screen::Exposure;
        let root = self.page("Exposure (EV)", sym::SETTINGS, "OK", "Back");
        for (i, name) in ["EV", "WB", "ISO"].into_iter().enumerate() {
            let p = root.rect(12 + i as i32 * 58, CY + 6, 52, 22).fill(if i == 0 { CARD_SEL } else { CARD }, 11);
            p.label(0, 3, 52, font::S12, if i == 0 { TEXT } else { DIM }, align::CENTER, name);
        }
        let track_top = CY + 44;
        root.rect(116, track_top, 8, 160).fill(CARD, 4);
        for i in 0..5 {
            let y = track_top + i * 40 - 1;
            root.rect(104, y, 32, 2).fill(LINE, 1);
            let t = ["+2", "+1", "0", "-1", "-2"][i as usize];
            root.label(150, y - 8, 40, font::S12, SUB, align::LEFT, t);
        }
        let ky = track_top + 80 - self.cfg.ev as i32 * 20;
        root.rect(106, ky - 6, 28, 12).fill(ACCENT_L, 6);
        let v = if self.cfg.ev == 0 { Txt::new().s("0.0") } else { Txt::new().s(if self.cfg.ev < 0 { "-" } else { "+" }).tenths(self.cfg.ev.unsigned_abs() as u32 * 5) };
        root.label(12, track_top + 70, 80, font::S18, TEXT, align::LEFT, v.as_str());
    }

    fn exposure_key(&mut self, k: u16) {
        match k {
            key::UP | key::RIGHT => self.cfg.ev = (self.cfg.ev + 1).min(4),
            key::DOWN | key::LEFT => self.cfg.ev = (self.cfg.ev - 1).max(-4),
            key::OK | key::SOFT_L | key::SOFT_R | key::END => return self.finder(),
            _ => return,
        }
        self.exposure();
    }

    // ---- settings

    fn settings(&mut self) {
        self.screen = Screen::Settings;
        let root = self.page("Camera settings", sym::SETTINGS, "Change", "Back");
        let c = self.cfg;
        let rows: [(&str, &str); 7] = [
            ("Max size", if c.size == 0 { "640x480" } else { "320x240" }),
            ("Aspect ratio", "4:3"),
            ("Image quality", ["Low", "Normal", "High"][c.quality as usize]),
            ("Save location", "/DCIM"),
            ("Grid lines", if c.grid { "On" } else { "Off" }),
            ("Timestamp", if c.stamp { "On" } else { "Off" }),
            ("Video format", FORMATS[c.format as usize].name()),
        ];
        for (i, (name, val)) in rows.into_iter().enumerate() {
            let card = self.card(root, 8, CY + 3 + i as i32 * 33, 224, 31, i == self.sel);
            card.label(10, 7, 120, font::S14, TEXT, align::LEFT, name);
            card.label(120, 7, 96, font::S14, if i == 1 || i == 3 { DIM } else { SUB }, align::RIGHT, val);
        }
    }

    fn settings_key(&mut self, k: u16) {
        match k {
            key::UP => self.sel = (self.sel + 6) % 7,
            key::DOWN => self.sel = (self.sel + 1) % 7,
            key::OK | key::SOFT_L | key::LEFT | key::RIGHT => {
                let c = &mut self.cfg;
                match self.sel {
                    0 => c.size ^= 1,
                    2 => c.quality = (c.quality + if k == key::LEFT { 2 } else { 1 }) % 3,
                    4 => c.grid ^= true,
                    5 => c.stamp ^= true,
                    6 => c.format = (c.format + 1) % FORMATS.len() as u8,
                    _ => {}
                }
            }
            key::SOFT_R | key::END => {
                self.sel = 3;
                return self.landing();
            }
            _ => return,
        }
        self.settings();
    }

    // ---- main loop

    fn key(&mut self, k: u16) {
        self.dispatch(k);
    }

    fn dispatch(&mut self, k: u16) {
        match self.screen {
            Screen::Landing => match k {
                key::UP => self.sel = (self.sel + 3) % 4,
                key::DOWN => self.sel = (self.sel + 1) % 4,
                key::OK | key::SOFT_L | key::RIGHT if self.sel < 2 => {
                    self.video = self.sel == 1;
                    self.open_source();
                    return self.finder();
                }
                key::OK | key::SOFT_L | key::RIGHT if self.sel == 3 => {
                    self.sel = 0;
                    return self.settings();
                }
                key::SOFT_R | key::END => self.quit = true,
                _ => return,
            },
            Screen::Finder => return self.finder_key(k),
            Screen::Modes | Screen::Flash | Screen::Timer => return self.list_key(k),
            Screen::Quick => return self.quick_key(k),
            Screen::Zoom => return self.zoom_key(k),
            Screen::Exposure => return self.exposure_key(k),
            Screen::Review => return self.review_key(k),
            Screen::Full => return self.review(),
            // `record` reads its keys itself
            Screen::Film => return,
            Screen::Settings => return self.settings_key(k),
        }
        if !self.quit {
            self.landing();
        }
    }

    fn run(&mut self) {
        self.landing();
        while !self.quit {
            let live = self.screen == Screen::Finder;
            // The sensor paces the live view (camera_frame waits for the next frame), so only look for keys then.
            let wait = if live && self.source == Source::Sensor {
                0
            } else if live {
                30
            } else {
                u32::MAX
            };
            match self.sys.poll_event(wait) {
                Some(e) if e.kind == EV_QUIT => break,
                Some(e) if e.kind == EV_KEY_DOWN => self.key(e.key),
                _ => {
                    if live {
                        if let Some(end) = self.countdown_end {
                            if end.wrapping_sub(self.sys.millis()) as i32 <= 0 {
                                self.countdown_end = None;
                                self.capture();
                                continue;
                            }
                        }
                        self.draw_view();
                    }
                }
            }
        }
    }

    fn save(&self) {
        self.sys.write_file(CFG_PATH, &self.cfg.encode());
    }
}

fn digits(out: &mut [u8], mut n: u32) {
    for d in out.iter_mut().rev() {
        *d = b'0' + (n % 10) as u8;
        n /= 10;
    }
}

/// As the card's DMA wants its data.
#[repr(align(32))]
struct Aligned(#[allow(dead_code)] [u8; 32]);

struct Card<'a> {
    sys: &'a Sys<'a>,
    path: &'a str,
}

impl film::File for Card<'_> {
    fn append(&mut self, data: &[u8]) -> bool {
        self.sys.append_file(self.path, data)
    }
    fn patch(&mut self, at: u32, data: &[u8]) -> bool {
        self.sys.patch_file(self.path, at, data)
    }
}

fn path_for(n: u32, buf: &mut [u8; 24]) -> &str {
    let s = b"/DCIM/IMG_0000.JPG";
    buf[..s.len()].copy_from_slice(s);
    digits(&mut buf[10..14], n);
    core::str::from_utf8(&buf[..s.len()]).unwrap_or("")
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let Some(ui) = sys.ui() else {
        sys.text(8, 8, "Camera needs the new firmware", 0xffff, 0);
        while !matches!(sys.poll_event(u32::MAX), Some(e) if e.kind == EV_QUIT || e.kind == EV_KEY_DOWN) {}
        return 1;
    };
    // SAFETY: single-threaded, and `app_main` is entered once per launch.
    let m = unsafe { &mut *core::ptr::addr_of_mut!(MEM) };
    let mut b = [0u8; 16];
    let cfg = sys.read_file(CFG_PATH, 0, &mut b).map(|n| Config::decode(&b[..n])).unwrap_or(Config::new());
    let mut app = App {
        sys,
        ui,
        m,
        screen: Screen::Landing,
        source: Source::Test,
        cfg,
        sel: 0,
        last: None,
        have_thumb: false,
        video: false,
        countdown_end: None,
        view: None,
        notice: None,
        quit: false,
    };
    app.run();
    app.save();
    if app.source == Source::Sensor {
        app.sys.camera_close();
    }
    0
}

#[cfg(test)]
mod tests;
