//! The screens. Shapes, headings and fixed bold text go into a picture; names and small text are OS labels on it.
use crate::file::*;
use crate::play::SPEEDS;
use crate::rec::{Fault, BAR_MS};
use crate::{error_text, txt, App, Page, LIMITS};
use app_paint::*;
use sc_sdk::{bt_send, VOLUME_MAX};
use sc_sdk::ui::{align, font, Obj, WallTime};

static TITLE: Font = Font(include_bytes!("../fonts/title.bin"));
static BOLD: Font = Font(include_bytes!("../fonts/text.bin"));
static PLATE: Font = Font(include_bytes!("../fonts/plate.bin"));
static ICONS: Font = Font(include_bytes!("../fonts/icons15.bin"));
static BIG_ICONS: Font = Font(include_bytes!("../fonts/icons26.bin"));

const TEXT: u32 = 0xf2f4f6;
const SUB: u32 = 0x9aa1a9;
const DIM: u32 = 0x656c74;
const LINE: u32 = 0x2f343a;
const RED: u32 = 0xe5342b;
const PINK: u32 = 0xf0796e;
const GREEN: u32 = 0x3ce0b0;
const YELLOW: u32 = 0xf2b824;
const INK: u32 = 0x14171a;

#[derive(Clone, Copy, PartialEq)]
enum Back {
    None,
    Splash,
    Ready,
    Plain,
}

pub struct Screen {
    canvas: Pixels,
    /// What does not move, kept between two pictures.
    still: Pixels,
    kept: Back,
}
impl Screen {
    pub const fn new() -> Self {
        Screen { canvas: [0; SIZE], still: [0; SIZE], kept: Back::None }
    }
}

struct V<'a> {
    c: Canvas<'a>,
    l: Obj,
    /// Under a dialog: no labels, they would be on top of it.
    under: bool,
}

pub fn draw(a: &App, scr: &mut Screen) {
    let back = match a.page {
        Page::Splash => Back::Splash,
        Page::Ready => Back::Ready,
        _ => Back::Plain,
    };
    if scr.kept != back {
        still(&mut Canvas(&mut scr.still), back);
        scr.kept = back;
    }
    scr.canvas.copy_from_slice(&scr.still);
    let root = a.ui.screen();
    root.clear();
    // First, to be under the labels; the OS reads the picture only after everything is drawn.
    // SAFETY: the canvas is a static.
    root.image(0, 0, W, H, unsafe { core::slice::from_raw_parts(scr.canvas.as_ptr(), SIZE) });
    let v = &mut V { c: Canvas(&mut scr.canvas), l: root, under: false };
    match a.page {
        Page::Cancel | Page::Saved | Page::Delete | Page::Options | Page::MarkMenu => {
            v.under = true;
            page(v, a, if a.page == Page::Saved { Page::Ready } else { a.under() });
            v.c.dim();
            v.under = false;
        }
        _ => {}
    }
    page(v, a, a.page);
    if a.page != Page::Splash {
        root.status_bar();
    }
}

fn still(c: &mut Canvas, back: Back) {
    for y in 0..H {
        for x in 0..W {
            c.put(x, y, mix(0x181b1f, 0x08090b, (y * 256 / 200).min(256)));
        }
    }
    match back {
        Back::Splash => {
            for r in [62, 82, 102] {
                ring(c, 120, 118, r);
            }
            for i in 0..14 {
                let h = 6 + sin(i * 700 + 300).abs() * (16 - (i - 5).abs()) / 4096 * 2;
                for x in [68 - i * 5, 170 + i * 5] {
                    c.round(x, 118 - h / 2, 3, h, 1, 256 - i * 15, |_, _| mix(PINK, 0x5a5f66, i * 18));
                }
            }
            button(c, 120, 118, 44);
            c.icon(&BIG_ICONS, 'm', 120, 118, 0xffffff);
            c.text_centered(&PLATE, 120, 212, TEXT, "Диктофон");
            let mut x = 88;
            for s in ["L", "O", "S", "O", "S", "'"] {
                c.text(&BOLD, x, 232, 20, SUB, s);
                x += BOLD.width(s) + 3;
            }
            panel(c, 54, 252, 132, 34);
            dot(c, 68, 269, RED);
            c.text(&BOLD, 76, 274, 40, PINK, "REC");
            digits(c, 114, 260, 12, 18, "00:00", DIM);
        }
        Back::Ready => button(c, 120, 212, 34),
        _ => {}
    }
    if back != Back::Splash {
        c.rect(0, 0, W, 20, 0, 130);
    }
}

fn ring(c: &mut Canvas, cx: i32, cy: i32, r: i32) {
    for a in 0..r * 7 {
        let a = a * 3600 / (r * 7);
        c.blend(cx + cos(a) * r / 4096, cy + sin(a) * r / 4096, 0xffffff, 10);
    }
}
/// The red button in its steel ring.
fn button(c: &mut Canvas, cx: i32, cy: i32, r: i32) {
    c.disc(cx, cy, r, |dx, dy| mix(0xe2dedd, 0x77706f, (dx + dy) * 256 / (r * 40) + 128));
    c.disc(cx, cy, r * 5 / 6, |_, dy| mix(0x1a0c0c, 0x4a2422, dy * 256 / (r * 32) + 128));
    let k = r * 2 / 3;
    c.disc(cx, cy, k, |dx, dy| {
        let (x, y) = (dx + k * 5, dy + k * 6);
        mix(0xff8a7a, 0xc41d18, (x * x + y * y) / (k * k) * 256 / 420)
    });
}
fn dot(c: &mut Canvas, cx: i32, cy: i32, rgb: u32) {
    c.disc(cx, cy, 3, |_, _| rgb);
}
fn panel(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
    c.round(x, y, w, h, 7, 256, |_, _| LINE);
    c.round(x + 1, y + 1, w - 2, h - 2, 6, 256, |_, yy| mix(0x0b0c0e, 0x14171a, yy * 256 / h));
}
fn chosen(c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
    c.round(x, y, w, h, 5, 256, |_, _| 0x565d66);
    c.round(x + 1, y + 1, w - 2, h - 2, 4, 256, |_, yy| mix(0x343940, 0x22262b, yy * 256 / h));
    c.round(x, y + 3, 3, h - 6, 1, 256, |_, _| RED);
}
fn dialog(c: &mut Canvas, y: i32, h: i32, rgb: u32) {
    c.round(13, y, 214, h, 9, 256, |_, _| rgb);
    c.round(14, y + 1, 212, h - 2, 8, 256, |_, yy| mix(0x24282d, 0x15181b, yy * 256 / h));
}

/// Seven-segment digits `w` x `h`, the unlit parts just visible.
fn digits(c: &mut Canvas, mut x: i32, y: i32, w: i32, h: i32, s: &str, rgb: u32) {
    const LIT: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    let (t, half) = ((w / 5).max(2), h / 2);
    for ch in s.bytes() {
        if !ch.is_ascii_digit() {
            for yy in [h / 3, h * 2 / 3] {
                c.rect(x + 1, y + yy - t / 2, t, t, rgb, 256);
            }
            x += t + 4 + w / 8;
            continue;
        }
        let lit = LIT[(ch - b'0') as usize];
        // a top, b and c right, d bottom, e and f left, g middle
        let parts = [(1, 0, true), (w - t, 1, false), (w - t, half + 1, false), (1, h - t, true), (0, half + 1, false), (0, 1, false), (1, half - t / 2, true)];
        for (i, (px, py, flat)) in parts.into_iter().enumerate() {
            let a = if lit >> i & 1 == 1 { 256 } else { 16 };
            for k in 0..t {
                let cut = (2 * k - t + 1).abs() / 2;
                match flat {
                    true => c.rect(x + px + cut + 1, y + py + k, w - 4 - 2 * cut, 1, rgb, a),
                    false => c.rect(x + px + k, y + py + cut + 1, 1, half - 3 - 2 * cut, rgb, a),
                }
            }
        }
        x += w + 4 + w / 8;
    }
}
fn timer(c: &mut Canvas, y: i32, ms: u32, rgb: u32) {
    let s = ms / 1000;
    digits(c, 24, y, 24, 36, txt!("{:02}:{:02}:{:02}", s / 3600 % 100, s / 60 % 60, s % 60).s(), rgb);
}

const SCALE: [(i32, i32); 6] = [(-40, 0), (-20, 32), (-12, 80), (-6, 128), (-3, 168), (0, 220)];
fn scale_x(db: i32) -> i32 {
    let i = SCALE.iter().position(|p| db <= p.0).unwrap_or(5).max(1);
    let ((d0, x0), (d1, x1)) = (SCALE[i - 1], SCALE[i]);
    x0 + (db.max(-40) - d0) * (x1 - x0) / (d1 - d0)
}

impl V<'_> {
    fn label(&self, x: i32, y: i32, w: i32, f: u32, rgb: u32, al: u32, s: &str) {
        if !self.under {
            self.l.label(x, y, w, f, rgb, al, plain(s).s());
        }
    }
    /// One line, cut with dots.
    fn line(&self, x: i32, y: i32, w: i32, f: u32, rgb: u32, s: &str) {
        if !self.under {
            self.l.label(x, y, w, f, rgb, align::LEFT, plain(s).s()).ellipsis(if f == font::S12 { 16 } else { 20 });
        }
    }
    fn small(&self, x: i32, y: i32, w: i32, rgb: u32, s: &str) {
        self.label(x, y, w, font::S12, rgb, align::LEFT, s);
    }
    fn right(&self, y: i32, rgb: u32, s: &str) {
        self.label(120, y, 110, font::S12, rgb, align::RIGHT, s);
    }
    fn center(&self, y: i32, rgb: u32, s: &str) {
        self.label(16, y, 208, font::S12, rgb, align::CENTER, s);
    }
    fn heading(&mut self, s: &str, remark: &str, rgb: u32) {
        self.c.text(&TITLE, 10, 41, 220, TEXT, s);
        self.right(29, SUB, remark);
        self.c.rect(10, 47, 220, 1, LINE, 256);
        self.c.rect(10, 46, 22, 2, rgb, 256);
    }
    /// The bottom row; `ok` is text, or one of the icons "u" and "r".
    fn keys(&mut self, left: &str, ok: &str, right: &str) {
        let c = &mut self.c;
        for y in 294..H {
            c.rect(0, y, W, 1, mix(0x24282d, 0x101214, (y - 294) * 10), 256);
        }
        c.rect(0, 294, W, 1, 0x3b4148, 256);
        c.text(&BOLD, 9, 312, 100, if left == "Видалити" { PINK } else { TEXT }, left);
        c.text(&BOLD, 231 - BOLD.width(right), 312, 100, TEXT, right);
        match ok {
            "" => {}
            "r" => button(c, 120, 307, 11),
            _ => {
                let w = if ok == "u" { 38 } else { BOLD.width(ok) + 22 };
                c.round(120 - w / 2, 298, w, 18, 9, 256, |_, y| mix(0xf4f5f7, 0x9da3aa, y * 14));
                if ok == "u" { c.icon(&ICONS, 'u', 120, 307, INK) } else { c.text_centered(&BOLD, 120, 312, INK, ok) }
            }
        }
    }
    fn meter(&mut self, y: i32, level: i32, top: i32, on: bool) {
        const CELLS: i32 = 28;
        let (lit, peak) = (scale_x(level), scale_x(top) * CELLS / 221);
        for i in 0..CELLS {
            let x = i * 220 / CELLS;
            let rgb = if x < 128 { GREEN } else if x < 180 { YELLOW } else { RED };
            let bright = on && (x < lit && level > -40 || i == peak && top > -40);
            self.c.round(10 + x, y, 6, 9, 1, if bright { 256 } else { 56 }, |_, _| rgb);
        }
        for (d, x) in SCALE {
            self.c.rect(10 + x.min(219), y + 11, 1, 3, DIM, 256);
            let (w, al) = if d == 0 { (40, align::RIGHT) } else { (40, align::LEFT) };
            let at = if d == 0 { 190 } else if d == -40 { 10 } else { 10 + x - 8 };
            self.label(at, y + 14, w, font::S12, if d >= -3 { PINK } else { DIM }, al, if d == 0 { txt!("0 дБ") } else { txt!("{d}") }.s());
        }
    }
    /// A key and what it does; returns where the next one starts.
    fn hint(&mut self, x: i32, y: i32, k: &str, s: &str) -> i32 {
        let w = BOLD.width(k) + 10;
        self.c.round(x, y, w, 17, 4, 256, |_, _| 0x2b3036);
        self.c.text(&BOLD, x + 5, y + 13, 60, TEXT, k);
        self.c.text(&BOLD, x + w + 5, y + 13, 200, SUB, s);
        x + w + BOLD.width(s) + 15
    }
    fn row(&mut self, y: i32, h: i32, on: bool) {
        if on {
            chosen(&mut self.c, 4, y, 232, h);
        }
    }
    /// A numbered row of a menu dialog.
    fn item(&mut self, y: i32, n: usize, icon: char, s: &str, on: bool) {
        if on {
            chosen(&mut self.c, 18, y, 204, 25);
        }
        let rgb = if icon == 't' { PINK } else { TEXT };
        self.c.text(&BOLD, 27, y + 17, 20, if on { PINK } else { DIM }, txt!("{n}").s());
        self.c.icon(&ICONS, icon, 49, y + 12, if icon == 't' { PINK } else { SUB });
        self.c.text(&BOLD, 64, y + 17, 150, rgb, s);
    }
    /// Upright bars around the middle of a box; `at` gives height (0..=255) and colour for each column.
    fn wave(&mut self, x: i32, y: i32, w: i32, h: i32, at: impl Fn(i32) -> (i32, u32)) {
        for i in 0..w / 3 {
            let (v, rgb) = at(i);
            let k = (v * h / 255).max(2);
            self.c.rect(x + i * 3, y + (h - k) / 2, 2, k, rgb, 256);
        }
    }
    fn mark(&mut self, x: i32, y: i32, h: i32, n: usize) {
        self.c.rect(x, y, 1, h, YELLOW, 256);
        let t = txt!("{n}");
        let w = BOLD.width(t.s()) + 5;
        let left = x.min(228 - w);
        self.c.round(left, y, w, 13, 2, 256, |_, _| YELLOW);
        self.c.text(&BOLD, left + 2, y + 11, 20, INK, t.s());
    }
}

/// The system font has no such signs.
fn plain(s: &str) -> Txt {
    let mut b = [0; 96];
    let mut n = 0;
    for ch in s.chars() {
        let ch = match ch {
            '−' | '—' | '–' => '-',
            '≈' => '~',
            '›' => '»',
            c => c,
        };
        if n + ch.len_utf8() > b.len() {
            break;
        }
        n += ch.encode_utf8(&mut b[n..]).len();
    }
    txt!("{}", core::str::from_utf8(&b[..n]).unwrap_or(""))
}

/// The waveform of the loaded recording with its marks; up to `at` it is green.
fn whole(v: &mut V, a: &App, y: i32, h: i32, at: u32) {
    let (i, total) = (&a.play.info, a.play.info.ms.max(1) as u64);
    panel(&mut v.c, 10, y, 220, h);
    let x_of = |ms: u32| 15 + (ms as u64 * 209 / total).min(209) as i32;
    let now = x_of(at);
    v.wave(15, y + 14, 210, h - 20, |k| (i.wave.at(k * 3, 210), if 15 + k * 3 < now { GREEN } else { 0x50565d }));
    for (n, m) in i.marks().iter().enumerate() {
        v.mark(x_of(m.ms), y + 3, h - 6, n + 1);
    }
    v.c.rect(now - 1, y + 4, 2, h - 8, 0xffffff, 256);
}

const MONTHS: [&str; 12] = ["січ", "лют", "бер", "квіт", "трав", "черв", "лип", "серп", "вер", "жовт", "лист", "груд"];
fn day(start: i64) -> Txt {
    let t = WallTime::from_seconds(start);
    txt!("{} {}", t.day, MONTHS[(t.month as usize).clamp(1, 12) - 1])
}
fn time(start: i64) -> Txt {
    let t = WallTime::from_seconds(start);
    txt!("{:02}:{:02}", t.hour, t.minute)
}
/// "22 груд · 09:30 · " or nothing if the clock was not set.
fn when(start: i64) -> Txt {
    if start < 0 { Txt::EMPTY } else { txt!("{} · {} · ", day(start).s(), time(start).s()) }
}
/// "2 год 06 хв"
fn long(ms: u64) -> Txt {
    let m = ms / 60_000;
    if m < 60 { txt!("{m} хв") } else { txt!("{} год {:02} хв", m / 60, m % 60) }
}
fn db(v: i32) -> Txt {
    if v <= -60 { txt!("—") } else if v == 0 { txt!("0 дБ") } else { txt!("−{} дБ", -v) }
}
fn gain(g: u8) -> Txt {
    if g == 0 { txt!("Авто") } else { txt!("{g} з 8") }
}

fn page(v: &mut V, a: &App, p: Page) {
    match p {
        Page::Splash => {}
        Page::Ready => ready(v, a),
        Page::Record => record(v, a),
        Page::Cancel => {
            ask(v, "Скасувати запис?", a.rec.name.s(), txt!("{} · {}", clock(a.rec.ms()).s(), size(a.rec.size).s()).s(), "Записане буде видалено.");
            v.keys("Видалити", "", "Назад");
        }
        Page::Saved => saved(v, a),
        Page::List => list(v, a),
        Page::Play => play(v, a),
        Page::Marks => marks(v, a),
        Page::MarkMenu => {
            dialog(&mut v.c, 110, 96, LINE);
            v.c.text(&TITLE, 26, 132, 190, TEXT, "Мітка");
            v.item(142, 1, 'e', "Перейменувати", a.pick == 0);
            v.item(170, 2, 't', "Видалити", a.pick == 1);
            v.keys("Вибрати", "OK", "Закрити");
        }
        Page::Rename | Page::RenameMark => rename(v, a),
        Page::Delete => {
            if let Some(e) = a.entry() {
                let sub = txt!("{} · {} · {}", clock(e.ms).s(), size(e.size).s(), if e.start < 0 { txt!("без дати") } else { day(e.start) }.s());
                ask(v, "Видалити запис?", stem(e.name.s()), sub.s(), if a.note.is_empty() { "Цю дію не можна скасувати." } else { a.note });
            }
            v.keys("Видалити", "", "Скасувати");
        }
        Page::Full => full(v, a),
        Page::Settings => settings(v, a),
        Page::Quality => quality(v, a),
        Page::Options => options(v, a),
        Page::About => about_page(v, a),
        Page::Send => send(v, a),
    }
}

fn ready(v: &mut V, a: &App) {
    v.heading("Диктофон", a.set.quality.format(), RED);
    panel(&mut v.c, 10, 54, 220, 68);
    let ok = a.note.is_empty();
    dot(&mut v.c, 22, 66, if ok { GREEN } else { YELLOW });
    if ok {
        v.c.text(&BOLD, 29, 71, 90, GREEN, "ГОТОВО");
        if let Some(s) = a.left(a.set.quality) {
            v.label(100, 59, 122, font::S12, SUB, align::RIGHT, txt!("вільно {}", about(s).s()).s());
        }
    } else {
        v.small(30, 59, 194, YELLOW, a.note);
    }
    timer(&mut v.c, 78, 0, TEXT);
    v.small(10, 128, 130, SUB, "Рівень входу");
    v.right(128, TEXT, db(a.level).s());
    v.meter(145, a.level, a.top.0, a.listening);
    v.center(249, SUB, "OK — почати запис");
    let gain = if a.set.gain == 0 { txt!("Авто") } else { txt!("Рівень {}", a.set.gain) };
    let chips = [('m', gain.s()), ('c', "Картка"), ('z', if a.set.cut { "Без шуму" } else { "Усі звуки" })];
    let wide = |s: &str| BOLD.width(s) + 27;
    let mut x = 120 - (chips.iter().map(|c| wide(c.1) + 4).sum::<i32>() - 4) / 2;
    for (i, s) in chips {
        let w = wide(s);
        v.c.round(x, 269, w, 19, 9, 256, |_, _| LINE);
        v.c.round(x + 1, 270, w - 2, 17, 8, 256, |_, _| 0x1b1e22);
        v.c.icon(&ICONS, i, x + 12, 278, SUB);
        v.c.text(&BOLD, x + 21, 283, 90, TEXT, s);
        x += w + 4;
    }
    v.keys("Опції", "r", "Записи");
}

fn badge(v: &mut V, s: &str, rgb: u32, lamp: bool) {
    let w = BOLD.width(s) + if lamp { 23 } else { 14 };
    let x = 230 - w;
    v.c.round(x, 26, w, 17, 8, 256, |_, _| rgb);
    v.c.round(x + 1, 27, w - 2, 15, 7, 256, |_, _| mix(INK, rgb, 60));
    if lamp {
        dot(&mut v.c, x + 10, 34, rgb);
    }
    v.c.text(&BOLD, x + w - 7 - BOLD.width(s), 39, 100, mix(rgb, 0xffffff, 60), s);
}

fn record(v: &mut V, a: &App) {
    let b = unsafe { crate::BENCH };
    v.right(29, YELLOW, txt!("w{} d{} p{} s{} c{}", b[0], b[1], b[2], b[3], b[4]).s());
    let (r, off) = (&a.rec, a.rec.paused);
    let (rgb, wave) = if off { (YELLOW, 0x7b828a) } else { (0xff4a3e, PINK) };
    v.heading(if off { "Пауза" } else { "Запис" }, "", if off { YELLOW } else { RED });
    if off { badge(v, "ПАУЗА", YELLOW, false) } else { badge(v, if r.idle { "ТИША" } else { "REC" }, RED, true) }
    panel(&mut v.c, 10, 52, 220, 60);
    v.line(20, 55, 140, font::S12, TEXT, r.name.s());
    v.label(160, 55, 62, font::S12, SUB, align::RIGHT, size(r.size).s());
    let now = r.ms();
    timer(&mut v.c, 72, now, rgb);

    panel(&mut v.c, 10, 116, 220, 74);
    // the newest bar is at the red line, three pixels for each
    const X: i32 = 176;
    const N: i32 = (X - 16) / 3;
    let newest = (now / BAR_MS) as i32;
    let x_of = |ms: u32| X - (newest - (ms / BAR_MS) as i32) * 3;
    v.wave(16, 136, N * 3, 48, |i| (r.bar((N - 1 - i) as u32), mix(0x3a2624, wave, 90 + i * 166 / N)));
    for x in (X + 4..224).step_by(5) {
        v.c.rect(x, 160, 2, 1, DIM, 200);
    }
    for s in (now.saturating_sub(5500) / 2000 + 1)..=now / 2000 {
        let x = x_of(s * 2000);
        if (24..160).contains(&x) {
            v.c.rect(x, 117, 1, 4, DIM, 256);
            v.label(x - 25, 120, 50, font::S12, DIM, align::CENTER, clock(s * 2000).s());
        }
    }
    for (n, m) in r.info.marks().iter().enumerate() {
        let x = x_of(m.ms);
        if x >= 16 {
            v.c.rect(x, 134, 1, 52, GREEN, 256);
            v.c.icon(&ICONS, 'f', x + 7, 179, GREEN);
            v.c.text(&BOLD, x + 14, 185, 20, GREEN, txt!("{}", n + 1).s());
        }
    }
    v.c.rect(X, 124, 2, 62, rgb, 256);
    dot(&mut v.c, X + 1, 124, rgb);

    v.small(10, 194, 140, SUB, if off { "Мікрофон вимкнено" } else { "Рівень" });
    v.right(194, TEXT, if off { txt!("—") } else { txt!("пік {}", db(a.top.0).s()) }.s());
    v.meter(210, a.level, a.top.0, !off);
    if off {
        panel(&mut v.c, 10, 243, 220, 46);
        v.c.icon(&ICONS, 'i', 23, 255, YELLOW);
        v.c.text(&BOLD, 34, 260, 190, TEXT, "Файл ще не закритий.");
        v.hint(16, 267, "OK", "продовжити запис");
        return v.keys("Скасувати", "r", "Зберегти");
    }
    v.c.icon(&ICONS, 'c', 17, 250, SUB);
    let left = a.left(r.info.quality).map(|s| s.saturating_sub(now / 1000));
    let gain = gain(a.set.gain);
    v.small(28, 242, 200, SUB, match left {
        Some(s) => txt!("залишилось {} · {}", about(s).s(), gain.s()),
        None => txt!("Картка · підсилення {}", gain.s()),
    }.s());
    let x = v.hint(10, 268, "OK", "пауза");
    let x = v.hint(x, 268, "#", "мітка");
    v.c.round(x, 268, 28, 17, 4, 256, |_, _| 0x2b3036);
    for i in 0..5 {
        v.c.rect(x + 9 - i, 274 + i, 1 + 2 * i, 1, TEXT, 256);
        v.c.rect(x + 14 + i, 274 + i, 9 - 2 * i, 1, TEXT, 256);
    }
    v.c.text(&BOLD, x + 33, 281, 60, SUB, "рівень");
    v.keys("Мітка", "u", "Стоп");
}

fn saved(v: &mut V, a: &App) {
    dialog(&mut v.c, 52, 234, LINE);
    v.c.disc(120, 80, 18, |_, _| GREEN);
    v.c.icon(&BIG_ICONS, 'k', 120, 80, INK);
    v.c.text_centered(&TITLE, 120, 121, TEXT, "Збережено");
    if let Some(e) = a.entry() {
        v.label(20, 127, 200, font::S14, TEXT, align::CENTER, stem(e.name.s()));
        v.center(147, SUB, txt!("{} · {} · {}", clock(e.ms).s(), size(e.size).s(), e.quality.short()).s());
    }
    v.center(164, if a.note.is_empty() { DIM } else { YELLOW }, if a.note.is_empty() { "Картка › Recordings" } else { a.note });
    v.c.rect(24, 186, 192, 1, LINE, 256);
    for (i, (icon, s)) in [('p', "Прослухати"), ('e', "Перейменувати"), ('n', "Надіслати…")].into_iter().enumerate() {
        v.item(194 + i as i32 * 29, i + 1, icon, s, a.pick == i);
    }
    v.keys("Записи", "Вибрати", "Новий");
}

fn list(v: &mut V, a: &App) {
    const TOP: i32 = 51;
    const END: i32 = 266;
    const ROW: i32 = 34;
    const GROUP: i32 = 16;
    let files = a.list.files();
    let total: u64 = files.iter().map(|e| e.ms as u64).sum();
    v.heading("Записи", if files.is_empty() { Txt::EMPTY } else { txt!("{} · {}", files.len(), long(total).s()) }.s(), RED);
    if files.is_empty() {
        v.c.icon(&BIG_ICONS, 'w', 120, 130, DIM);
        v.center(156, SUB, "Записів ще немає");
    }
    let of_day = |i: usize| files[i].start.div_euclid(86_400);
    let grouped = |i: usize, top: usize| i == top || of_day(i) != of_day(i - 1);
    // the selected row with two below it, and as many above as fit
    let last = (a.sel + 2).min(files.len().saturating_sub(1));
    let height = |top: usize| (top..=last).map(|i| ROW + if grouped(i, top) { GROUP } else { 0 }).sum::<i32>();
    let mut top = a.sel;
    while top > 0 && height(top - 1) <= END - TOP {
        top -= 1;
    }
    let (today, mut y) = (a.ui.wall_seconds().map_or(-9, |s| s.div_euclid(86_400)), TOP);
    for (i, e) in files.iter().enumerate().skip(top) {
        let head = grouped(i, top);
        if y + ROW + if head { GROUP } else { 0 } > END {
            break;
        }
        if head {
            let s = match (e.start, today - of_day(i)) {
                (..0, _) => txt!("БЕЗ ДАТИ"),
                (_, 0) => txt!("СЬОГОДНІ"),
                (_, 1) => txt!("ВЧОРА"),
                _ => day(e.start),
            };
            v.c.text(&BOLD, 12, y + 13, 200, DIM, s.s());
            y += GROUP;
        }
        let on = i == a.sel;
        v.row(y, ROW - 1, on);
        v.c.round(12, y + 4, 25, 25, 5, 256, |_, _| if on { RED } else { LINE });
        v.c.round(13, y + 5, 23, 23, 4, 256, |_, _| if on { 0x451815 } else { 0x1b1e22 });
        v.c.icon(&ICONS, 'w', 24, y + 16, if on { PINK } else { SUB });
        v.line(44, y + 1, 128, font::S14, TEXT, stem(e.name.s()));
        let at = if e.start < 0 { txt!("{}", e.quality.short()) } else { time(e.start) };
        let sub = if e.marks > 0 { txt!("{} · {} {}", at.s(), e.marks, marks_word(e.marks as u32)) } else { at };
        v.small(44, y + 17, 130, SUB, sub.s());
        v.label(164, y + 8, 60, font::S14, if on { TEXT } else { SUB }, align::RIGHT, clock(e.ms).s());
        y += ROW;
    }
    if files.len() > 6 {
        let h = END - TOP;
        v.c.round(237, TOP, 3, h, 1, 256, |_, _| LINE);
        v.c.round(237, TOP + (h - 30) * a.sel as i32 / (files.len() as i32 - 1), 3, 30, 1, 256, |_, _| 0xc8cdd2);
    }
    match a.card {
        _ if !a.note.is_empty() => v.small(12, 270, 216, YELLOW, a.note),
        Some((total, Some(free))) => {
            v.small(12, 269, 216, SUB, txt!("Картка: вільно {} з {}", amount(free).s(), amount(total).s()).s());
            v.c.rect(12, 287, 216, 3, LINE, 256);
            let used = 216 - (free as u64 * 216 / total.max(1) as u64) as i32;
            v.c.rect(12, 287, used.clamp(2, 216), 3, GREEN, 256);
        }
        Some(_) => {}
        None => v.small(12, 270, 216, YELLOW, "Немає картки"),
    }
    if files.is_empty() { v.keys("", "", "Назад") } else { v.keys("Опції", "Слухати", "Назад") }
}

fn play(v: &mut V, a: &App) {
    let b = unsafe { crate::BENCH };
    v.right(29, YELLOW, txt!("w{} d{} p{} s{} c{}", b[0], b[1], b[2], b[3], b[4]).s());
    let (p, now) = (&a.play, a.play.position(&a.sys));
    v.heading("Від", "", GREEN);
    if let Some(e) = a.entry() {
        v.line(10, 50, 220, font::S16, TEXT, stem(e.name.s()));
    }
    if a.note.is_empty() {
        v.small(10, 71, 220, SUB, txt!("{}{}", when(p.info.start).s(), p.info.quality.short()).s());
    } else {
        v.small(10, 71, 220, YELLOW, a.note);
    }
    whole(v, a, 89, 80, now);
    v.c.text(&BOLD, 10, 185, 80, GREEN, clock(now).s());
    v.c.text_centered(&BOLD, 120, 185, DIM, txt!("−{}", clock(p.info.ms.saturating_sub(now)).s()).s());
    let total = clock(p.info.ms);
    v.c.text(&BOLD, 230 - BOLD.width(total.s()), 185, 80, SUB, total.s());
    for (x, n, s) in [(10, "1", "мітка"), (56, "4", "−10 с"), (148, "6", "+10 с"), (194, "3", "мітка")] {
        v.c.round(x, 194, 36, 34, 5, 256, |_, _| LINE);
        v.c.round(x + 1, 195, 34, 32, 4, 256, |_, yy| mix(0x2a2e34, 0x1a1d21, yy * 8));
        v.small(x + 27, 194, 10, SUB, n);
        match n {
            "1" => {
                v.c.icon(&ICONS, '<', x + 9, 212, TEXT);
                v.c.icon(&ICONS, 'f', x + 21, 212, YELLOW);
            }
            "3" => {
                v.c.icon(&ICONS, 'f', x + 13, 212, YELLOW);
                v.c.icon(&ICONS, '>', x + 25, 212, TEXT);
            }
            "4" => v.c.icon(&ICONS, '[', x + 17, 212, TEXT),
            _ => v.c.icon(&ICONS, ']', x + 17, 212, TEXT),
        }
        v.label(x - 5, 229, 46, font::S12, SUB, align::CENTER, s);
    }
    v.c.disc(120, 211, 21, |_, dy| mix(0x5cf0c4, 0x27c496, dy / 3 + 128));
    v.c.icon(&BIG_ICONS, if p.playing { 'u' } else { 'p' }, 120, 211, INK);

    v.c.round(10, 256, 128, 24, 12, 256, |_, _| LINE);
    v.c.round(11, 257, 126, 22, 11, 256, |_, _| 0x1b1e22);
    v.c.text(&BOLD, 20, 275, 20, TEXT, "*");
    v.small(30, 261, 66, SUB, "швидкість");
    let s = SPEEDS[p.speed].1;
    v.c.text(&BOLD, 131 - BOLD.width(s), 273, 60, TEXT, s);
    v.c.icon(&ICONS, 'v', 150, 268, SUB);
    let (steps, volume) = (VOLUME_MAX as i32, a.sys.system_volume(0).unwrap_or(VOLUME_MAX) as i32);
    for i in 0..steps {
        let on = i < volume;
        v.c.rect(161 + i * 70 / steps, 262, 6, 12, if on { TEXT } else { 0x33383e }, 256);
    }
    v.keys("Опції", if p.playing { "u" } else { "Слухати" }, "Назад");
}

fn marks(v: &mut V, a: &App) {
    let all = a.play.info.marks();
    v.heading("Мітки", "", GREEN);
    if let Some(e) = a.entry() {
        v.label(90, 29, 140, font::S12, SUB, align::RIGHT, stem(e.name.s()));
    }
    whole(v, a, 53, 54, a.play.position(&a.sys));
    if all.is_empty() {
        v.center(160, SUB, "Міток немає");
    }
    const SHOWN: usize = 4;
    let top = (a.pick + 2).min(all.len()).saturating_sub(SHOWN);
    for (i, m) in all.iter().enumerate().skip(top).take(SHOWN) {
        let (y, on) = (112 + (i - top) as i32 * 38, i == a.pick);
        v.row(y, 37, on);
        v.c.round(13, y + 8, 21, 21, 4, 256, |_, _| if on { YELLOW } else { 0x57451a });
        v.c.text_centered(&BOLD, 23, y + 23, if on { INK } else { YELLOW }, txt!("{}", i + 1).s());
        v.c.text(&BOLD, 44, y + 16, 100, if on { YELLOW } else { TEXT }, clock(m.ms).s());
        let name = if m.name.s().is_empty() { txt!("Мітка {}", i + 1) } else { txt!("{}", m.name.s()) };
        v.line(44, y + 19, 166, font::S12, SUB, name.s());
        v.c.icon(&ICONS, 'p', 220, y + 18, if on { TEXT } else { DIM });
    }
    if a.note.is_empty() { v.hint(10, 270, "#", "ставить мітку"); } else { v.small(12, 271, 216, YELLOW, a.note) }
    if all.is_empty() { v.keys("", "", "Назад") } else { v.keys("Опції", "Перейти", "Назад") }
}

fn rename(v: &mut V, a: &App) {
    let mark = a.page == Page::RenameMark;
    v.heading(if mark { "Назва мітки" } else { "Назва запису" }, "", RED);
    let mut b = [0; 32];
    let (layout, case, fresh) = a.sys.input_state();
    let layout = a.sys.input_name(layout, &mut b).unwrap_or("");
    v.small(10, 51, 220, SUB, layout);
    v.c.round(10, 68, 220, 32, 6, 256, |_, _| RED);
    v.c.round(12, 70, 216, 28, 5, 256, |_, _| 0x0b0c0e);
    let ukrainian = layout.starts_with("Укр");
    let badge = match (case, ukrainian) {
        (0, true) => "абв",
        (1, true) => "Абв",
        (2, true) => "АБВ",
        (0, _) => "abc",
        (1, _) => "Abc",
        (2, _) => "ABC",
        _ => "123",
    };
    let w = BOLD.width(badge) + 10;
    v.c.round(224 - w, 75, w, 18, 4, 256, |_, _| 0x2b3036);
    v.c.text(&BOLD, 229 - w, 88, 60, TEXT, badge);
    // the end of the text, as much as fits
    let (text, room) = (a.text(), 198 - w);
    let mut from = 0;
    while TITLE.width(&text[from..]) > room {
        from += text[from..].chars().next().map_or(1, char::len_utf8);
    }
    let split = text.len().saturating_sub(fresh).max(from);
    let (old, new) = text[from..].split_at(split - from);
    let x = 19 + TITLE.width(old);
    let end = x + TITLE.width(new);
    if !new.is_empty() {
        v.c.round(x - 1, 74, end - x + 2, 21, 2, 256, |_, _| RED);
    }
    v.c.text(&TITLE, 19, 91, 200, TEXT, old);
    v.c.text(&TITLE, x, 91, 200, 0xffffff, new);
    v.c.rect(end + 1, 74, 1, 20, TEXT, 256);
    let n = text.chars().count();
    if a.note.is_empty() {
        v.small(10, 102, 170, DIM, if mark { "" } else if a.entry().is_some_and(|e| e.quality.wav()) { ".wav додасться сама" } else { ".mp3 додасться сама" });
        if !mark {
            v.right(102, DIM, txt!("{n} / {NAME_CHARS}").s());
        }
    } else {
        v.small(10, 102, 224, YELLOW, a.note);
    }
    const UK: [&str; 9] = [".,?!", "абвгґ", "деєжз", "иіїйк", "лмноп", "рсту", "фхцч", "шщ", "ьюя'"];
    const EN: [&str; 9] = [".,?!", "abc", "def", "ghi", "jkl", "mno", "pqrs", "tuv", "wxyz"];
    for i in 0..12usize {
        let (x, y) = (10 + (i % 3) as i32 * 75, 121 + (i / 3) as i32 * 42);
        v.c.round(x, y, 70, 37, 5, 256, |_, _| LINE);
        v.c.round(x + 1, y + 1, 68, 35, 4, 256, |_, yy| mix(0x2a2e34, 0x1a1d21, yy * 7));
        let (k, s) = match i {
            0..=8 => (txt!("{}", i + 1), if ukrainian { UK[i] } else { EN[i] }),
            9 => (txt!("*"), "символ"),
            10 => (txt!("0"), "пробіл"),
            _ => (txt!("#"), if ukrainian { "Абв" } else { "Abc" }),
        };
        v.c.text(&TITLE, x + 7, y + 25, 20, TEXT, k.s());
        v.small(x + 23, y + 11, 47, SUB, s);
    }
    v.keys("Мова", "Зберегти", if n == 0 { "Назад" } else { "Стерти" });
}

fn ask(v: &mut V, title: &str, name: &str, sub: &str, warning: &str) {
    dialog(&mut v.c, 84, 168, 0x6a2622);
    v.c.disc(120, 115, 20, |_, _| RED);
    v.c.disc(120, 115, 19, |_, _| 0x3a1614);
    v.c.icon(&BIG_ICONS, 't', 120, 115, 0xff5a4e);
    v.c.text_centered(&TITLE, 120, 158, TEXT, title);
    if !v.under {
        v.l.label(20, 164, 200, font::S14, TEXT, align::CENTER, txt!("«{name}»").s()).ellipsis(20);
    }
    v.center(184, SUB, sub);
    v.c.rect(28, 207, 184, 1, LINE, 256);
    v.center(218, PINK, warning);
}

fn full(v: &mut V, a: &App) {
    let (title, why) = match a.fault {
        Fault::Full => ("Немає місця", "Місце на картці скінчилося"),
        Fault::Card => ("Картка", if a.card.is_none() { "Немає картки пам'яті" } else { "Картка не записує" }),
        Fault::Mic => ("Мікрофон", "Мікрофон перестав працювати"),
    };
    v.heading(title, "", YELLOW);
    v.c.round(12, 58, 46, 50, 7, 256, |_, _| YELLOW);
    v.c.round(13, 59, 44, 48, 6, 256, |_, _| 0x4a3a10);
    v.c.icon(&BIG_ICONS, 'c', 35, 83, YELLOW);
    v.c.text(&TITLE, 68, 74, 165, TEXT, "Запис зупинено");
    // the length is set once something was recorded
    let kept = a.rec.info.ms > 0;
    v.small(68, 80, 168, SUB, if kept { txt!("Збережено: {}", clock(a.rec.info.ms).s()) } else { txt!("Нічого не записано") }.s());
    v.small(68, 95, 168, SUB, why);
    panel(&mut v.c, 10, 118, 220, 46);
    v.c.icon(&ICONS, 'c', 24, 134, SUB);
    v.c.text(&BOLD, 37, 139, 120, TEXT, "Картка пам'яті");
    let free = a.card.and_then(|c| c.1);
    let s = match (a.card, free) {
        (None, _) => txt!("немає"),
        (_, Some(f)) => amount(f),
        _ => txt!("—"),
    };
    v.label(140, 127, 80, font::S12, YELLOW, align::RIGHT, s.s());
    if let (Some((total, _)), Some(f)) = (a.card, free) {
        let used = 196 - (f as u64 * 196 / total.max(1) as u64) as i32;
        v.c.rect(22, 150, 196, 4, LINE, 256);
        v.c.rect(22, 150, used, 4, YELLOW, 256);
    }
    v.c.text(&BOLD, 12, 185, 220, DIM, "ЩО МОЖНА ЗРОБИТИ");
    let more = free.map_or(Txt::EMPTY, |f| about(Quality::Speech.seconds(f)));
    for (i, (icon, s, r)) in [('t', "Видалити старі", ""), ('w', "Якість «Мова»", more.s())].into_iter().enumerate() {
        let y = 192 + i as i32 * 32;
        v.row(y, 29, a.pick == i);
        v.c.icon(&ICONS, icon, 22, y + 14, TEXT);
        v.c.text(&BOLD, 36, y + 19, 180, TEXT, s);
        v.right(y + 7, GREEN, r);
    }
    v.keys("", "Вибрати", "Назад");
}

fn switch(c: &mut Canvas, y: i32, on: bool) {
    c.round(200, y, 28, 15, 7, 256, |_, _| if on { 0x25b98c } else { 0x33383e });
    c.disc(if on { 220 } else { 208 }, y + 7, 6, |_, _| if on { 0xffffff } else { 0x8a9199 });
}

fn settings(v: &mut V, a: &App) {
    let s = &a.set;
    v.heading("Налаштування", "", RED);
    let limit = if s.limit == 0 { txt!("Немає") } else { txt!("{} хв", LIMITS[s.limit as usize]) };
    let rows = [
        ('w', "Якість запису", Ok(txt!("{}", s.quality.short()))),
        ('m', "Підсилення", Ok(gain(s.gain))),
        ('z', "Шумозаглушення", Err(s.cut)),
        ('q', "Пауза в тиші", Err(s.skip)),
        ('l', "Назва файлу", Ok(txt!("{}", if s.dates { "Дата" } else { "Номер" }))),
        ('o', "Обмеження часу", Ok(limit)),
        ('b', "Сигнал на старті", Err(s.signal)),
    ];
    for (i, (icon, name, value)) in rows.into_iter().enumerate() {
        let (y, on) = (52 + i as i32 * 31, i == a.pick);
        v.row(y, 29, on);
        v.c.icon(&ICONS, icon, 21, y + 14, SUB);
        v.c.text(&BOLD, 34, y + 19, 150, TEXT, name);
        match value {
            Err(on) => switch(&mut v.c, y + 7, on),
            Ok(t) => {
                let w = BOLD.width(t.s());
                v.c.text(&BOLD, 216 - w, y + 19, 100, if on { TEXT } else { SUB }, t.s());
                if on && i > 0 {
                    v.c.icon(&ICONS, '<', 207 - w, y + 14, RED);
                }
                v.c.icon(&ICONS, '>', 224, y + 14, if on { RED } else { DIM });
            }
        }
    }
    v.small(12, 272, 220, YELLOW, a.note);
    v.keys("", "Змінити", "Назад");
}

fn quality(v: &mut V, a: &App) {
    v.heading("Якість запису", a.card.and_then(|c| c.1).map_or(Txt::EMPTY, |f| txt!("вільно {}", amount(f).s())).s(), RED);
    for (i, q) in Quality::ALL.into_iter().enumerate() {
        let (y, on, now) = (53 + i as i32 * 45, i == a.pick, q == a.set.quality);
        v.row(y, 43, on);
        v.c.disc(22, y + 21, 8, |_, _| if now { RED } else { DIM });
        v.c.disc(22, y + 21, 7, |_, _| 0x16191c);
        if now {
            v.c.disc(22, y + 21, 4, |_, _| 0xff5a4e);
        }
        v.c.text(&TITLE, 38, y + 19, 100, TEXT, q.name());
        let x = 46 + TITLE.width(q.name());
        for k in 0..4 {
            let lit = k <= i as i32;
            v.c.rect(x + k * 5, y + 17 - k * 2, 3, 3 + k * 2, if !lit { 0x3a3f45 } else if now { RED } else { SUB }, 256);
        }
        v.small(38, y + 25, 190, SUB, txt!("{} · {} кГц", q.format(), q.rate() / 1000).s());
        if let Some(s) = a.left(q) {
            v.right(y + 6, if now { GREEN } else { SUB }, about(s).s());
        }
    }
    v.center(252, DIM, "Час — на вільне місце на картці");
    v.keys("", "Вибрати", "Назад");
}

fn options(v: &mut V, a: &App) {
    dialog(&mut v.c, 52, 236, LINE);
    v.c.text(&TITLE, 26, 74, 80, TEXT, "Опції");
    if let Some(e) = a.entry() {
        v.l.label(100, 61, 114, font::S12, SUB, align::RIGHT, stem(e.name.s())).ellipsis(16);
    }
    v.c.rect(26, 81, 188, 1, LINE, 256);
    v.c.rect(26, 80, 22, 2, RED, 256);
    let rows = [('p', "Прослухати"), ('e', "Перейменувати"), ('n', "Надіслати"), ('f', "Мітки"), ('i', "Про запис"), ('t', "Видалити"), ('g', "Налаштування")];
    for (i, (icon, s)) in rows.into_iter().enumerate() {
        v.item(87 + i as i32 * 28, i + 1, icon, s, i == a.pick);
    }
    v.center(270, YELLOW, a.note);
    v.keys("Вибрати", "OK", "Закрити");
}

fn about_page(v: &mut V, a: &App) {
    v.heading("Про запис", "", RED);
    let Some(e) = a.entry() else { return };
    v.l.label(10, 54, 220, font::S16, TEXT, align::LEFT, e.name.s()).ellipsis(40);
    panel(&mut v.c, 10, 98, 220, 160);
    let date = if e.start < 0 {
        txt!("невідома")
    } else {
        txt!("{} {}, {}", day(e.start).s(), WallTime::from_seconds(e.start).year, time(e.start).s())
    };
    let rows = [
        ("Тривалість", clock(e.ms)),
        ("Розмір", size(e.size)),
        ("Дата", date),
        ("Формат", txt!("{}", e.quality.format())),
        ("Частота", txt!("{} кГц, моно", e.quality.rate() / 1000)),
        ("Мітки", txt!("{}", e.marks)),
        ("Папка", txt!("Recordings")),
    ];
    for (i, (name, value)) in rows.into_iter().enumerate() {
        let y = 104 + i as i32 * 22;
        v.small(20, y, 80, SUB, name);
        v.label(90, y, 130, font::S12, TEXT, align::RIGHT, value.s());
    }
    v.keys("", "", "Назад");
}

fn send(v: &mut V, a: &App) {
    v.heading("Надіслати", "Bluetooth", RED);
    if let Some(e) = a.entry() {
        v.l.label(16, 90, 208, font::S16, TEXT, align::CENTER, e.name.s()).ellipsis(40);
    }
    let sending = (0..=100).contains(&a.sent);
    if sending {
        v.c.round(20, 150, 200, 8, 4, 256, |_, _| LINE);
        v.c.round(20, 150, (a.sent * 2).max(8), 8, 4, 256, |_, _| GREEN);
        v.center(166, SUB, if a.sent == 0 { txt!("З'єднання…") } else { txt!("{}%", a.sent) }.s());
    } else {
        let done = a.sent == bt_send::DONE;
        v.center(160, if done { GREEN } else { YELLOW }, if done { "Надіслано" } else { error_text(a.sent) });
    }
    v.keys("", "", if sending { "Скасувати" } else { "Назад" });
}
