//! The screens, in the style of an old valve radio. Shapes, titles and big digits go into a picture; plain text is OS labels on it.
use crate::paint::*;
use crate::{stations::*, App, Job, Menu, Page, FIELD_ICON, FIELD_KEY, FIELD_NAME, ROWS};
use core::fmt::Write;
use sc_sdk::ui::{align, font, Obj};
use sc_sdk::RadioStatus;

static TITLE: Font = Font(include_bytes!("../fonts/title.bin"));
static PLATE: Font = Font(include_bytes!("../fonts/plate.bin"));
static SCALE: Font = Font(include_bytes!("../fonts/scale.bin"));
static DIGITS: Font = Font(include_bytes!("../fonts/digits.bin"));
static ICONS16: Font = Font(include_bytes!("../fonts/icons16.bin"));
static ICONS26: Font = Font(include_bytes!("../fonts/icons26.bin"));
static HEADPHONES: Font = Font(include_bytes!("../fonts/headphones.bin"));

const CREAM: u32 = 0xf8ecd4;
const SUB: u32 = 0xb8a282;
const DIM: u32 = 0x85704f;
const AMBER: u32 = 0xffb347;
const INK: u32 = 0x2a1a0a;
const RED: u32 = 0xe8322a;
/// The discs behind the station pictures.
const DISCS: [u32; ICONS as usize] = [0x5a3a86, 0xa03a34, 0x34568e, 0x7a5a30, 0x9a3046, 0x2f7068, 0x6a6440];

pub struct Screen {
    canvas: Pixels,
    /// The wood and what never changes, kept between two pictures.
    wood: Pixels,
    ready: bool,
    live: Option<Live>,
}

/// What changes on the tuner while it plays.
#[derive(Clone, Copy)]
struct Live {
    /// Over the eye and over the panel: moving one, even nowhere, has that part of the picture shown again.
    parts: [Obj; 2],
    note: Obj,
    volume: Obj,
    top: Obj,
    minute: Option<i64>,
}

impl Screen {
    pub const fn new() -> Self {
        Screen { canvas: [0; SIZE], wood: [0; SIZE], ready: false, live: None }
    }
}

struct Txt {
    b: [u8; 96],
    n: usize,
}
impl Write for Txt {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = s.len();
        self.b.get_mut(self.n..self.n + n).ok_or(core::fmt::Error)?.copy_from_slice(s.as_bytes());
        self.n += n;
        Ok(())
    }
}
fn txt(a: core::fmt::Arguments) -> Txt {
    let mut t = Txt { b: [0; 96], n: 0 };
    let _ = t.write_fmt(a);
    t
}
impl Txt {
    fn s(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("")
    }
}
fn mhz(khz: u32) -> Txt {
    txt(format_args!("{},{}", khz / 1000, khz / 100 % 10))
}
/// What to call a station.
fn title(s: &Station) -> Txt {
    match (s.name.as_str(), s.key) {
        ("", 0) => txt(format_args!("{} МГц", mhz(s.khz).s())),
        ("", k) => txt(format_args!("Станція {k}")),
        (n, _) => txt(format_args!("{n}")),
    }
}
fn icon(i: u8) -> char {
    (b'a' + i) as char
}

pub fn draw(a: &App, scr: &mut Screen) {
    let Screen { canvas, wood, ready, live } = scr;
    *live = None;
    if !*ready {
        wood_grain(&mut Canvas(wood));
        *ready = true;
    }
    canvas.copy_from_slice(wood);
    let c = &mut Canvas(canvas);
    c.rect(0, 0, W, 20, 0, 150);

    let root = a.ui.screen();
    root.clear();
    // First, to be under the labels; the OS reads the picture only after everything is drawn.
    // SAFETY: the canvas is a static.
    root.image(0, 0, W, H, unsafe { core::slice::from_raw_parts(c.0.as_ptr(), SIZE) });
    match a.page {
        Page::Splash => splash(c, a.khz),
        Page::Tuner if a.dial => dial(a, c, root),
        Page::Tuner => *live = Some(tuner(a, c, root)),
        Page::List => list(a, c, root),
        Page::Scan => scan(a, c, root),
        Page::Freq => freq(a, c, root),
        Page::Save => save(a, c, root),
        Page::Menu(m) => menu(a, c, root, m),
        Page::Headphones => headphones(c, root),
    }
    match live {
        Some(live) => live.top.status_bar(),
        None if a.page != Page::Splash => root.status_bar(),
        None => {}
    }
}

/// The minute on the clock.
pub fn minute(a: &App) -> Option<i64> {
    a.ui.wall_seconds().map(|s| s / 60)
}

const EYE: [i32; 4] = [187, 133, 38, 38];
const PANEL: [i32; 4] = [10, 190, 220, 22];

/// Show the signal and the volume again and nothing else: a whole picture takes 0.2 s, a gap in the sound for a Bluetooth headset.
/// False if this page needs the whole picture.
pub fn refresh(a: &App, scr: &mut Screen) -> bool {
    let Some(live) = scr.live.as_mut().filter(|_| a.page == Page::Tuner && !a.dial) else { return false };
    for [x, y, w, h] in [EYE, PANEL] {
        for row in y..y + h {
            let at = (row * W + x) as usize..(row * W + x + w) as usize;
            scr.canvas[at.clone()].copy_from_slice(&scr.wood[at]);
        }
    }
    meters(a, &mut Canvas(&mut scr.canvas));
    live.note.set_text(note(a).s());
    live.volume.set_text(txt(format_args!("{}", a.heard())).s());
    for (o, [x, y, ..]) in live.parts.into_iter().zip([EYE, PANEL]) {
        o.set_pos(x, y);
    }
    let now = minute(a);
    if live.minute != now {
        live.minute = now;
        live.top.clear();
        live.top.status_bar();
    }
    true
}

fn meters(a: &App, c: &mut Canvas) {
    eye(c, 206, 152, 19, signal(a));
    let [x, y, w, h] = PANEL;
    panel(c, x, y, w, h, 5);
    volume(c, 174, 207, a.heard());
}

fn bar(c: &mut Canvas, l: Obj, left: &str, ok: &str, right: &str) {
    c.rect(0, 294, W, 26, 0x0c0703, 215);
    c.rect(0, 294, W, 1, 0x7a5526, 256);
    l.label(8, 299, 80, font::S14, CREAM, align::LEFT, left);
    l.label(152, 299, 80, font::S14, CREAM, align::RIGHT, right);
    if !ok.is_empty() {
        pill(c, 120, 298, 76, 18);
        l.label(80, 300, 80, font::S12, INK, align::CENTER, ok);
    }
}

/// The heading with its brass line, and a remark on the right.
fn heading(c: &mut Canvas, l: Obj, text: &str, right: &str) {
    c.text(&TITLE, 10, 41, 220, CREAM, text);
    l.label(120, 29, 110, font::S12, SUB, align::RIGHT, right);
    for x in 10..230 {
        c.blend(x, 48, 0xc08a3c, 256 - (x - 10));
    }
}

fn scale_x(x: i32, w: i32, khz: u32) -> i32 {
    x + 15 + (khz as i32 - MIN_KHZ as i32) * (w - 30) / (MAX_KHZ - MIN_KHZ) as i32
}

/// The lit glass scale. `seen`: the search has come this far, the rest is dark.
fn scale(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, khz: u32, marks: &[Station], seen: Option<u32>) {
    c.round(x, y, w, h, 6, 256, |_, yy| mix(0xd9aa5a, 0x5e3c14, yy * 256 / h));
    c.round(x + 2, y + 2, w - 4, h - 4, 4, 256, |xx, yy| {
        let (dx, dy) = ((xx * 2 - w).abs() * 256 / w, (yy * 2 - h + 4).abs() * 256 / h);
        amber((dx * dx / 256 * 110 + dy * dy / 256 * 170) >> 8)
    });
    let line = y + if h > 45 { 32 } else { h - 11 };
    c.rect(x + 13, line, w - 26, 1, INK, 230);
    for k in (MIN_KHZ..=MAX_KHZ).step_by(500) {
        let n = match (k % 4000, k % 1000) {
            (0, _) => 11,
            (_, 0) => 7,
            _ => 4,
        };
        let at = scale_x(x, w, k);
        c.rect(at, line - n, 1, n, INK, 220);
        if k % 4000 == 0 {
            c.text_centered(&SCALE, at, line - 14, INK, txt(format_args!("{}", k / 1000)).s());
        }
    }
    for s in marks {
        let at = scale_x(x, w, s.khz);
        c.rect(at - 1, line + 2, 3, 3, INK, 256);
    }
    if h > 45 {
        c.text(&SCALE, x + 9, y + h - 7, w, INK, "FM");
        c.text(&SCALE, x + w - 9 - SCALE.width("МГц"), y + h - 7, w, INK, "МГц");
    }
    if let Some(k) = seen {
        let at = scale_x(x, w, k);
        c.rect(at, y + 2, x + w - 3 - at, h - 4, 0x120904, 150);
    }
    let at = scale_x(x, w, khz);
    c.rect(at - 2, y + 2, 5, h - 4, 0xff5030, 50);
    c.rect(at, y + 2, 1, h - 4, RED, 256);
    c.rect(at + 1, y + 2, 1, h - 4, RED, 120);
}

/// Glowing digits on a dark panel; `lit` is false while there is nothing to show.
fn display(c: &mut Canvas, l: Obj, x: i32, y: i32, w: i32, text: &str, lit: bool) {
    panel(c, x, y, w, 52, 7);
    let wide = DIGITS.width(text);
    let at = x + (w - wide - 36) / 2;
    if lit {
        for (dx, dy) in [(-3, 0), (3, 0), (0, -3), (0, 3), (-2, -2), (2, -2), (-2, 2), (2, 2)] {
            halo(c, at + dx, y + 42 + dy, text);
        }
    }
    c.text(&DIGITS, at, y + 42, w, if lit { 0xffd48a } else { 0x5e4522 }, text);
    l.label(at + wide + 5, y + 28, 34, font::S14, if lit { AMBER } else { DIM }, align::LEFT, "МГц");
}
fn halo(c: &mut Canvas, x: i32, base: i32, text: &str) {
    let mut at = x;
    for ch in text.chars() {
        if let Some(g) = DIGITS.glyph(ch) {
            c.glow(&g, at, base, 0xff8a1e, 26);
        }
        at += DIGITS.width(ch.encode_utf8(&mut [0; 4]));
    }
}

fn station_disc(c: &mut Canvas, cx: i32, cy: i32, r: i32, i: u8) {
    bezel(c, cx, cy, r);
    let colour = DISCS[i as usize % DISCS.len()];
    c.disc(cx, cy, r - 1 - r / 14, |dx, dy| mix(mix(colour, 0xffffff, 40), mix(colour, 0, 150), (dy + r * 16) * 8 / r + dx / 8));
    c.icon(if r > 16 { &ICONS26 } else { &ICONS16 }, icon(i), cx, cy, CREAM);
}

fn small_cap(c: &mut Canvas, l: Obj, x: i32, y: i32, key: u8) {
    if key != 0 {
        key_cap(c, x, y, 17, 20, false);
        l.label(x, y + 1, 17, font::S12, INK, align::CENTER, txt(format_args!("{key}")).s());
    }
}

/// 0..=256
fn signal(a: &App) -> i32 {
    // an empty channel reads about 110
    if a.on && a.job == Job::Idle { (a.signal.level as i32 - 110).clamp(0, 128) * 2 } else { 0 }
}

/// One bar per step, the lit ones up to the volume.
fn volume(c: &mut Canvas, x: i32, base: i32, level: u8) {
    for i in 0..sc_sdk::VOLUME_MAX as i32 {
        let h = 3 + i * 5 / 4;
        c.rect(x + i * 6, base - h, 4, h, if i < level as i32 { AMBER } else { 0x4a3820 }, 256);
    }
}

/// What OK does on the tuner.
fn sound_key(a: &App) -> &'static str {
    if a.muted { "Звук" } else { "Без звуку" }
}

/// What the tuner says about itself.
fn note(a: &App) -> Txt {
    match a.job {
        _ if a.raw => txt(format_args!("s{} r{:x} o{:x} f{}", a.signal.level, a.signal.rssi, a.signal.offset, a.signal.flags)),
        Job::Seeking { .. } => txt(format_args!("Шукаю станцію...")),
        _ if !a.note.is_empty() => txt(format_args!("{}", a.note)),
        _ if a.signal.flags & RadioStatus::STATION != 0 || signal(a) >= 128 => txt(format_args!("Є станція")),
        _ => txt(format_args!("Сигнал слабкий")),
    }
}

fn tuner(a: &App, c: &mut Canvas, l: Obj) -> Live {
    let here = a.saved.get(a.khz);
    let shown = here.copied().unwrap_or(a.saved.draft(a.khz));
    station_disc(c, 30, 45, 20, shown.icon);
    match here {
        Some(s) => {
            c.text(&TITLE, 58, 43, 146, CREAM, title(s).s());
            let sub = if s.key == 0 { txt(format_args!("збережена")) } else { txt(format_args!("збережена • кнопка {}", s.key)) };
            l.label(58, 50, 150, font::S12, SUB, align::LEFT, sub.s());
            c.icon(&ICONS16, 's', 220, 38, AMBER);
        }
        None => {
            c.text(&TITLE, 58, 43, 146, CREAM, "Радіо");
            l.label(58, 50, 150, font::S12, SUB, align::LEFT, "не збережена");
            c.icon(&ICONS16, 's', 220, 38, 0x4a3820);
        }
    }
    scale(c, 8, 70, 224, 56, a.khz, a.saved.list(), None);
    display(c, l, 10, 132, 164, mhz(a.khz).s(), a.on);
    meters(a, c);
    l.label(178, 172, 56, font::S12, SUB, align::CENTER, "сигнал");
    let note = l.label(18, 193, 148, font::S12, if a.raw { SUB } else { AMBER }, align::LEFT, note(a).s());
    let mut volume = note;
    let seeking = |dir: bool| matches!(a.job, Job::Seeking { up, .. } if up == dir);
    let keys = [('<', "трим. 4", seeking(false)), ('(', "-0,1", false), (' ', "гучність", false), (')', "+0,1", false), ('>', "трим. 6", seeking(true))];
    for (i, (pic, name, pressed)) in keys.into_iter().enumerate() {
        let x = 10 + i as i32 * 45;
        key_cap(c, x, 218, 40, 46, pressed);
        if pic == ' ' {
            volume = l.label(x, 231, 40, font::S16, INK, align::CENTER, txt(format_args!("{}", a.heard())).s());
        } else {
            c.icon(&ICONS16, pic, x + 20, 239 + 2 * pressed as i32, INK);
        }
        l.label(x - 5, 269, 50, font::S12, SUB, align::CENTER, name);
    }
    bar(c, l, "Опції", sound_key(a), "Назад");
    Live { parts: [EYE, PANEL].map(|[x, y, w, h]| l.rect(x, y, w, h)), note, volume, top: l.rect(0, 0, W, 20), minute: minute(a) }
}

fn dial(a: &App, c: &mut Canvas, l: Obj) {
    const CX: i32 = 120;
    const CY: i32 = 122;
    const R: i32 = 92;
    let angle = |khz: u32| (khz as i32 - MIN_KHZ as i32) * 2600 / (MAX_KHZ - MIN_KHZ) as i32 - 1300;
    let at = |deg: i32, r: i32| (CX * 16 + sin(deg) * r / 4096, CY * 16 - cos(deg) * r / 4096);
    bezel(c, CX, CY, R);
    c.disc(CX, CY, R - 5, |_, _| 0x3a2410);
    c.disc(CX, CY, R - 6, |dx, dy| {
        let d2 = (dx * dx + dy * dy) / 256;
        amber(d2 * 200 / ((R - 6) * (R - 6)))
    });
    for k in (MIN_KHZ..=MAX_KHZ).step_by(500) {
        let (n, w) = match (k % 4000, k % 1000) {
            (0, _) => (12, 24),
            (_, 0) => (8, 18),
            _ => (5, 12),
        };
        let deg = angle(k);
        c.line(at(deg, (R - 10) * 16), at(deg, (R - 10 - n) * 16), w, INK);
        if k % 4000 == 0 {
            let (x, y) = at(deg, (R - 33) * 16);
            c.text_centered(&SCALE, x / 16, y / 16 + 4, INK, txt(format_args!("{}", k / 1000)).s());
        }
    }
    for s in a.saved.list() {
        let (x, y) = at(angle(s.khz), (R - 9) * 16);
        c.disc(x / 16, y / 16, 2, |_, _| RED);
    }
    c.text_centered(&SCALE, CX, CY + 46, INK, "FM · МГц");
    c.line(at(angle(a.khz) + 1800, 14 * 16), at(angle(a.khz), (R - 14) * 16), 34, RED);
    knob(c, CX, CY, 13, angle(a.khz));
    let here = a.saved.get(a.khz);
    let name = here.map_or(txt(format_args!("{} МГц", mhz(a.khz).s())), title);
    c.text_centered(&TITLE, CX, 235, CREAM, name.s());
    let sub = if here.is_some() && !a.raw && a.job == Job::Idle && a.note.is_empty() { txt(format_args!("{} МГц", mhz(a.khz).s())) } else { note(a) };
    l.label(10, 241, 220, font::S12, SUB, align::CENTER, sub.s());
    eye(c, 120, 275, 13, signal(a));
    knob(c, 216, 274, 13, angle(a.khz) * 3);
    l.label(134, 260, 64, font::S12, SUB, align::RIGHT, "частота");
    c.icon(&ICONS16, '(', 174, 283, DIM);
    c.icon(&ICONS16, ')', 190, 283, DIM);
    knob(c, 24, 274, 13, a.heard() as i32 * 325 - 1300);
    l.label(42, 260, 60, font::S12, SUB, align::LEFT, "гучність");
    volume(c, 43, 290, a.heard());
    bar(c, l, "Опції", sound_key(a), "Назад");
}

fn list(a: &App, c: &mut Canvas, l: Obj) {
    let all = a.saved.list();
    heading(c, l, "Станції", txt(format_args!("{} збережено", all.len())).s());
    if all.is_empty() {
        l.label(20, 130, 200, font::S14, CREAM, align::CENTER, "Тут ще порожньо");
        l.label(20, 154, 200, font::S12, SUB, align::CENTER, "Автопошук знайде станції");
        bar(c, l, "", "Автопошук", "Назад");
        return;
    }
    let top = a.sel / ROWS * ROWS;
    for (i, s) in all.iter().enumerate().skip(top).take(ROWS) {
        let y = 52 + (i - top) as i32 * 40;
        let playing = s.khz == a.khz;
        if i == a.sel {
            selection(c, 4, y, 226, 39);
        }
        small_cap(c, l, 10, y + 9, s.key);
        station_disc(c, 48, y + 20, 14, s.icon);
        l.label(70, y + 3, 134, font::S14, if playing { AMBER } else { CREAM }, align::LEFT, title(s).s()).ellipsis(18);
        l.label(70, y + 21, 134, font::S12, SUB, align::LEFT, txt(format_args!("{} МГц", mhz(s.khz).s())).s());
        if playing {
            for (k, h) in [7, 12, 9].into_iter().enumerate() {
                c.rect(210 + k as i32 * 5, y + 26 - h, 4, h, AMBER, 256);
            }
        }
    }
    if all.len() > ROWS {
        let h = 238 * ROWS as i32 / all.len() as i32;
        c.rect(234, 52 + 238 * top as i32 / all.len() as i32, 2, h.min(238), 0xc08a3c, 256);
    }
    bar(c, l, "Опції", "Слухати", "Назад");
}

fn scan(a: &App, c: &mut Canvas, l: Obj) {
    let at = match a.job {
        Job::Scanning { from } => from,
        _ => MAX_KHZ,
    };
    heading(c, l, "Автопошук", "87,5–108 МГц");
    scale(c, 8, 54, 224, 56, at, a.saved.list(), Some(at));
    display(c, l, 10, 116, 158, mhz(at).s(), true);
    l.label(170, 120, 66, font::S12, SUB, align::CENTER, "знайдено");
    l.label(170, 136, 66, font::S28, AMBER, align::CENTER, txt(format_args!("{}", a.found_n)).s());
    let done = (at - MIN_KHZ) * 100 / (MAX_KHZ - MIN_KHZ);
    c.round(10, 176, 220, 7, 3, 256, |_, _| 0x120a05);
    if done > 2 {
        c.round(10, 176, 220 * done as i32 / 100, 7, 3, 256, |_, yy| mix(0xffc062, 0xb86414, yy * 36));
    }
    l.label(10, 185, 220, font::S12, SUB, align::LEFT, txt(format_args!("{done}%")).s());
    if a.found_n > 0 {
        l.label(10, 202, 220, font::S12, CREAM, align::LEFT, "Щойно знайдені");
    }
    for (i, &(khz, new)) in a.found.iter().take(a.found_n).enumerate() {
        let y = 219 + i as i32 * 25;
        let s = a.saved.get(khz).copied().unwrap_or(a.saved.draft(khz));
        station_disc(c, 22, y + 12, 11, s.icon);
        l.label(40, y + 3, 96, font::S14, CREAM, align::LEFT, title(&s).s()).ellipsis(18);
        l.label(136, y + 4, 40, font::S14, SUB, align::RIGHT, mhz(khz).s());
        if new {
            pill(c, 207, y + 4, 44, 17);
            l.label(185, y + 5, 44, font::S12, INK, align::CENTER, "нова");
        } else {
            l.label(182, y + 5, 50, font::S12, DIM, align::CENTER, "була");
        }
    }
    bar(c, l, "", "Зупинити", "");
}

fn freq(a: &App, c: &mut Canvas, l: Obj) {
    heading(c, l, "Частота", "87,5–108 МГц");
    let t = &a.typed;
    let mut s = Txt { b: [0; 96], n: 0 };
    for (i, d) in t.digits().iter().enumerate() {
        let _ = write!(s, "{}{d}", if i == t.whole() { "," } else { "" });
    }
    if !t.full() {
        let _ = s.write_str(if t.digits().len() == t.whole() { ",_" } else { "_" });
    }
    display(c, l, 10, 56, 220, s.s(), true);
    let at = t.khz().unwrap_or(a.khz);
    scale(c, 8, 114, 224, 42, at, a.saved.list(), None);
    let near = match a.saved.nearest(at) {
        _ if !a.note.is_empty() => txt(format_args!("{}", a.note)),
        Some(s) => txt(format_args!("Поруч: {}, {} МГц", title(s).s(), mhz(s.khz).s())),
        None => txt(format_args!("Введіть частоту кнопками")),
    };
    l.label(10, 160, 220, font::S12, SUB, align::CENTER, near.s());
    for i in 0..10 {
        let (x, y) = if i == 9 { (1, 3) } else { (i % 3, i / 3) };
        let (x, y) = (46 + x * 50, 180 + y * 28);
        key_cap(c, x, y, 46, 25, false);
        l.label(x, y + 2, 46, font::S14, INK, align::CENTER, txt(format_args!("{}", (i + 1) % 10)).s());
    }
    bar(c, l, "", "Слухати", if t.digits().is_empty() { "Назад" } else { "Стерти" });
}

fn save(a: &App, c: &mut Canvas, l: Obj) {
    let d = &a.draft;
    let old = a.saved.position(d.khz).is_some();
    heading(c, l, if old { "Змінити станцію" } else { "Зберегти станцію" }, "");
    l.label(10, 53, 100, font::S12, SUB, align::LEFT, "Назва");
    field(c, 8, 70, 224, 34, a.field == FIELD_NAME);
    let name = txt(format_args!("{}{}", d.name.as_str(), if a.field == FIELD_NAME { "|" } else { "" }));
    l.label(18, 78, 166, font::S16, CREAM, align::LEFT, name.s());
    if d.name.as_str().is_empty() {
        let hint = title(d);
        l.label(28, 78, 150, font::S16, 0x6e5a3c, align::LEFT, hint.s());
    }
    c.round(188, 77, 38, 20, 5, 256, |_, _| 0x120a05);
    l.label(188, 79, 38, font::S12, AMBER, align::CENTER, a.entry.mode_name());

    l.label(10, 110, 100, font::S12, SUB, align::LEFT, "Частота");
    field(c, 8, 127, 108, 36, false);
    l.label(18, 136, 96, font::S14, CREAM, align::LEFT, txt(format_args!("{} МГц", mhz(d.khz).s())).s());
    l.label(126, 110, 100, font::S12, SUB, align::LEFT, "Кнопка");
    field(c, 124, 127, 108, 36, a.field == FIELD_KEY);
    c.icon(&ICONS16, '(', 140, 145, AMBER);
    c.icon(&ICONS16, ')', 217, 145, AMBER);
    if d.key == 0 {
        l.label(150, 136, 56, font::S14, SUB, align::CENTER, "немає");
    } else {
        small_cap(c, l, 170, 135, d.key);
    }

    l.label(10, 169, 100, font::S12, SUB, align::LEFT, "Значок");
    for i in 0..ICONS {
        let x = 24 + i as i32 * 32;
        if i == d.icon {
            c.disc(x, 204, 16, |_, _| if a.field == FIELD_ICON { 0xffc25a } else { 0x9a7032 });
            c.disc(x, 204, 15, |_, _| 0x120a05);
        }
        station_disc(c, x, 204, 13, i);
    }
    panel(c, 8, 230, 224, 50, 7);
    let taken = a.saved.by_key(d.key).filter(|s| s.khz != d.khz);
    let (one, two) = match (d.key, taken) {
        (0, _) => (txt(format_args!("Без кнопки: станція буде")), txt(format_args!("лише у списку."))),
        (k, Some(s)) => (txt(format_args!("Кнопка {k} зараз:")), txt(format_args!("{}", title(s).s()))),
        (k, None) => (txt(format_args!("Станція стане на кнопку {k}.")), txt(format_args!("Натисніть {k}, щоб увімкнути."))),
    };
    l.label(18, 238, 206, font::S12, CREAM, align::LEFT, one.s());
    l.label(18, 256, 206, font::S12, CREAM, align::LEFT, two.s()).ellipsis(16);
    let erase = a.field == FIELD_NAME && !d.name.as_str().is_empty();
    bar(c, l, if a.field == FIELD_NAME { a.entry.mode_name() } else { "" }, "Зберегти", if erase { "Стерти" } else { "Назад" });
}

fn field(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, selected: bool) {
    if selected { selection(c, x, y, w, h) } else { panel(c, x, y, w, h, 6) }
}

fn menu(a: &App, c: &mut Canvas, l: Obj, m: Menu) {
    let items = m.items();
    c.dim();
    let h = 42 + items.len() as i32 * 28;
    let y = 290 - h;
    c.round(8, y, 224, h, 10, 256, |_, _| 0xffc062);
    c.round(9, y + 1, 222, h - 2, 9, 256, |_, yy| mix(0x3a2411, 0x1c1108, yy * 256 / h));
    c.text(&TITLE, 20, y + 25, 200, CREAM, "Опції");
    for (i, &it) in items.iter().enumerate() {
        let yy = y + 35 + i as i32 * 28;
        if i == a.pick {
            selection(c, 13, yy, 214, 27);
        }
        l.label(20, yy + 6, 14, font::S12, DIM, align::CENTER, txt(format_args!("{}", i + 1)).s());
        l.label(44, yy + 5, 176, font::S14, CREAM, align::LEFT, a.action_name(it));
    }
    bar(c, l, "", "Вибрати", "Закрити");
}

fn headphones(c: &mut Canvas, l: Obj) {
    cloth(c, 0, 20, W, 160);
    for (part, top, bottom) in [('c', 0xe8d4a8, 0x8a6a3a), ('a', 0xffe2a0, 0x9a6a28), ('b', 0xb07038, 0x4a2a12)] {
        if let Some(g) = HEADPHONES.glyph(part) {
            c.glyph(&g, 65, 152, |y| mix(top, bottom, y * 256 / g.h));
        }
    }
    c.text_centered(&TITLE, 120, 206, CREAM, "Під'єднайте навушники");
    for (i, s) in ["Станцій не чутно.", "Кабель навушників працює", "як антена радіо."].into_iter().enumerate() {
        l.label(10, 218 + i as i32 * 18, 220, font::S14, SUB, align::CENTER, s);
    }
    bar(c, l, "", "Шукати", "Назад");
}

fn splash(c: &mut Canvas, khz: u32) {
    c.round(14, 14, 212, 158, 10, 256, |_, _| 0x080402);
    cloth(c, 22, 22, 196, 142);
    for x in [50, 85, 120, 155, 190] {
        c.rect(x, 22, 1, 142, 0xc8a468, 200);
        c.rect(x + 1, 22, 1, 142, 0x000000, 120);
    }
    // an oval plate: three rounded bars inside each other
    c.round(46, 66, 148, 56, 28, 256, |x, y| mix(0xffe6a8, 0x6a4516, x + y));
    c.round(50, 70, 140, 48, 24, 256, |_, y| mix(0x3a200c, 0x120904, y * 5));
    c.round(52, 72, 136, 44, 22, 90, |_, y| mix(0xc88a3a, 0x2a1608, y * 5));
    c.text_centered(&PLATE, 120, 106, 0xffd48a, "Радіо");
    scale(c, 14, 184, 212, 56, khz, &[], None);
    knob(c, 54, 270, 17, -500);
    knob(c, 186, 270, 17, 700);
    c.disc(120, 262, 3, |_, _| 0xffb347);
    c.text_centered(&SCALE, 120, 288, 0xd8b878, "LOSOS'");
}
