//! Palette and the shared pieces of the reference design: status bar, title, soft keys, icons.
pub use crate::lang::tr;
use core::fmt::Write;
use sc_nui::{icons, Align, Font, Obj};

/// The colour roles of the design system. Screens name roles, never colours.
pub struct Palette {
    pub bg: u32,
    pub deep: u32,
    pub bar: u32,
    pub surface1: u32,
    pub surface2: u32,
    pub surface3: u32,
    pub line: u32,
    pub ink: u32,
    pub ink2: u32,
    pub ink3: u32,
    pub accent: u32,
    pub fill: u32,
    pub accent2: u32,
    pub info: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    pub focus: u32,
    pub focus_line: u32,
    pub focus_sub: u32,
    pub pressed: u32,
    pub pill: u32,
}

static NIGHT: Palette = Palette {
    bg: 0x080820, deep: 0x201051, bar: 0x100c28, surface1: 0x181438, surface2: 0x201c49, surface3: 0x302461, line: 0x382c69,
    ink: 0xf7f3ff, ink2: 0xaea2d7, ink3: 0x71699e, accent: 0x9e5dff, fill: 0x7941ef, accent2: 0xff51be, info: 0x00d7ff,
    good: 0x38db86, warn: 0xffcb49, bad: 0xff3c30, focus: 0x38288e, focus_line: 0xa679ff, focus_sub: 0xd7cff7, pressed: 0x593cc7, pill: 0x49389e,
};
static DAY: Palette = Palette {
    bg: 0xf7f3f7, deep: 0xdfdbff, bar: 0xe7e3f7, surface1: 0xffffff, surface2: 0xe7e3f7, surface3: 0xdfd3f7, line: 0xc7bee7,
    ink: 0x181030, ink2: 0x514971, ink3: 0x8679a6, accent: 0x6930df, fill: 0x6930df, accent2: 0xc71c86, info: 0x00799e,
    good: 0x107d41, warn: 0x9e6100, bad: 0xcf2018, focus: 0xdfcfff, focus_line: 0x6930df, focus_sub: 0x412c86, pressed: 0xbea6ff, pill: 0xcfbeff,
};

pub const THEMES: [&str; 3] = ["Night", "Day", "Automatic"];

// UI runs on one thread; the target has no atomics.
static mut THEME: u8 = 0;

pub fn set_theme(index: usize) {
    unsafe { THEME = index.min(THEMES.len() - 1) as u8 }
}
pub fn theme_index() -> usize {
    unsafe { THEME as usize }
}
/// Whether the light colours are in use. The automatic theme takes them from 7:00 to 20:00.
pub fn is_day() -> bool {
    match theme_index() {
        0 => false,
        1 => true,
        _ => crate::clock::get(sc_nui::now_ms()).is_some_and(|t| (7..20).contains(&t.hour)),
    }
}
fn palette() -> &'static Palette {
    if is_day() { &DAY } else { &NIGHT }
}

macro_rules! roles {
    ($($(#[$doc:meta])* $name:ident = $field:ident;)*) => {
        $($(#[$doc])* pub fn $name() -> u32 { palette().$field })*
    };
}
roles! {
    /// bg/base
    bg = bg;
    /// bg/deep: the upper end of the gradient of Home and Lock
    deep = deep;
    /// bg/bar: the soft keys
    bar = bar;
    /// surface/1: cards, menus and dialogs
    card = surface1;
    /// surface/2: a focused field, a chip
    raised = surface2;
    /// surface/3: tracks and switched off controls
    off = surface3;
    line = line;
    /// text/primary, text/secondary and text/tertiary (inactive only)
    ink = ink;
    ink2 = ink2;
    ink3 = ink3;
    accent = accent;
    /// accent/fill: under white text
    fill = fill;
    accent2 = accent2;
    info = info;
    good = good;
    warn = warn;
    bad = bad;
    /// focus/fill, focus/border and focus/text-sub: the row or tile the keys act on
    sel = focus;
    sel_line = focus_line;
    sel_sub = focus_sub;
    pressed = pressed;
    pill = pill;
}
/// text/on-accent
pub const WHITE: u32 = 0xffffff;

/// Apps have the colours of an earlier look compiled in. Given one of those, returns the role it stands for today.
pub fn themed(rgb: u32) -> u32 {
    match rgb {
        0x0b1724 | 0x060d16 => bg(),
        0x2dd4bf => accent(),
        0x109590 | 0x0b6e70 => sel(),
        0x1a2938 => card(),
        0x1d2d3d => line(),
        0x3b4857 => off(),
        0xf1f5f9 => ink(),
        0x93a4b5 => ink2(),
        _ => rgb,
    }
}

// UI runs on one thread; the target has no atomics.
static mut BATTERY: Option<(Option<u8>, bool)> = None;
static mut SIGNS: Signs = Signs { headset: false, bluetooth: None, alarm: false, silent: false, signal: None };
/// The battery's fill bar while charging, so that `charge_animation` can grow it without rebuilding the screen.
static mut FILL: Option<Obj> = None;
static mut FILL_STEP: u32 = u32::MAX;

/// Forget the fill bar: its screen is being replaced.
pub fn forget_battery_fill() {
    unsafe { FILL = None };
}

/// Charging animation: the bars climb from the current level to full, then starts again.
pub fn charge_animation(now_ms: u32) {
    // SAFETY: UI runs on one thread.
    unsafe {
        let (Some(fill), Some((percent, true))) = (FILL, BATTERY) else { return };
        let step = now_ms / 450 % 5;
        if step == FILL_STEP {
            return;
        }
        FILL_STEP = step;
        fill.resize(battery_clip((percent.unwrap_or(0) / 25 + step as u8).min(4)), 18);
    }
}

/// How much of the battery's four bars shows, in pixels of the 18 px icon.
fn battery_clip(bars: u8) -> i32 {
    [0, 5, 7, 9, 18][bars.min(4) as usize]
}

/// The small signs next to the charge in the status bar.
#[derive(Clone, Copy, PartialEq)]
pub struct Signs {
    /// A headset is plugged into the jack.
    pub headset: bool,
    /// `None` = off, otherwise whether a Bluetooth headset is connected.
    pub bluetooth: Option<bool>,
    pub alarm: bool,
    pub silent: bool,
    /// Bars of the mobile network, 0..=4; `None` = switched off.
    pub signal: Option<u8>,
}

pub fn set_signs(signs: Signs) {
    // SAFETY: UI runs on one thread.
    unsafe { SIGNS = signs };
}

/// What the status bar shows: charge in percent (`None` = no battery in the phone) and whether power is connected. Returns whether it changed.
pub fn set_battery(value: Option<(Option<u8>, bool)>) -> bool {
    unsafe { core::mem::replace(&mut *core::ptr::addr_of_mut!(BATTERY), value) != value }
}

/// Network on the left, the time in the middle, the charge and up to four signs on the right (26:68).
pub fn status_bar(root: Obj) {
    let signs = unsafe { SIGNS };
    if let Some(bars) = signs.signal {
        root.rect(4, 2, 12, 12).icon(0, 0, &icons::SIGNAL_12, line());
        root.rect(4, 2, [0, 3, 6, 8, 12][bars.min(4) as usize], 12).icon(0, 0, &icons::SIGNAL_12, ink());
    }
    let mut time = [0; 5];
    if let Some(t) = crate::clock::get(sc_nui::now_ms()) {
        root.label(90, 2, 60, Font::Time, ink(), Align::Center, t.time(&mut time));
    }
    // from the charge to the middle
    let shown = [
        (signs.alarm, &icons::ALARM_10, ink2()),
        (signs.bluetooth.is_some(), &icons::BLUETOOTH_10, if signs.bluetooth == Some(true) { info() } else { ink2() }),
        (signs.silent, &icons::SILENT_10, ink2()),
        (signs.headset || signs.bluetooth == Some(true), &icons::HEADPHONES_10, ink2()),
    ];
    for (i, (_, sign, c)) in shown.into_iter().filter(|s| s.0).enumerate() {
        root.icon(205 - 13 * i as i32, 3, sign, c);
    }
    let Some((percent, charging)) = (unsafe { BATTERY }) else { return };
    root.icon(219, -1, &icons::BATTERY_BODY_18, ink());
    let percent = percent.unwrap_or(0);
    let color = match (charging, percent) {
        (true, _) => good(),
        (false, 0..=15) => bad(),
        _ => ink(),
    };
    // A redraw goes on with the animation where it was.
    let step = unsafe { FILL_STEP };
    let bars = if charging { (percent / 25 + step.min(4) as u8).min(4) } else { ((percent as u32 * 4 + 50) / 100).max((percent > 0) as u32) as u8 };
    let bar = root.rect(219, -1, battery_clip(bars), 18);
    bar.icon(0, 0, &icons::BATTERY_BARS_18, color);
    // SAFETY: UI runs on one thread.
    unsafe { FILL = charging.then_some(bar) };
}

/// The title bar (26:117).
pub fn title(root: Obj, text: &str) -> Obj {
    title_text(root, tr(text))
}

/// As [`title`], for a text that is not the shell's own.
pub fn title_text(root: Obj, text: &str) -> Obj {
    root.label(8, 21, 224, Font::Title, ink(), Align::Left, text).ellipsis(18)
}

/// The small text at the right end of the title bar.
pub fn title_note(root: Obj, text: &str) -> Obj {
    root.label(142, 23, 90, Font::Caption, ink2(), Align::Right, text)
}

/// The soft keys of a page whose left key and OK do the same: its name stands in the middle.
pub fn softkeys(root: Obj, action: &str, right: &str) {
    keys(root, "", action, right)
}

/// The soft keys (26:154): the names of the left key, OK and the right key. A key without a name does nothing.
pub fn keys(root: Obj, left: &str, ok: &str, right: &str) {
    keys_text(root, tr(left), tr(ok), tr(right), pill(), ink())
}

/// As [`keys`], where OK finishes the work: send, save.
pub fn keys_action(root: Obj, left: &str, ok: &str, right: &str) {
    keys_text(root, tr(left), tr(ok), tr(right), fill(), WHITE)
}

/// As [`keys`], in the confirmation of something that cannot be undone.
pub fn keys_danger(root: Obj, left: &str, ok: &str, right: &str) {
    keys_text(root, tr(left), tr(ok), tr(right), bad(), if is_day() { WHITE } else { bg() })
}

/// As [`softkeys`], for texts that are not the shell's own.
pub fn softkeys_text(root: Obj, left: &str, right: &str) {
    keys_text(root, left, "", right, pill(), ink())
}

fn keys_text(root: Obj, left: &str, ok: &str, right: &str, under: u32, on: u32) {
    root.rect(0, 294, 240, 26).fill(bar(), 0);
    root.rect(0, 294, 240, 1).fill(line(), 0);
    // the sides give way to a long name in the middle
    let wide = if ok.is_empty() { 0 } else { sc_nui::text_width(Font::Pill, ok.as_bytes()).min(140) + 20 };
    let side = if ok.is_empty() { 110 } else { ((240 - wide) / 2 - 12).max(20) };
    if !left.is_empty() {
        root.label(8, 300, side, Font::SoftKey, ink(), Align::Left, left).ellipsis(16);
    }
    if !ok.is_empty() {
        let p = root.rect((240 - wide) / 2, 299, wide, 18).fill(under, 9);
        p.label(8, 2, wide - 16, Font::Pill, on, Align::Center, ok).ellipsis(14);
    }
    if !right.is_empty() {
        root.label(232 - side, 300, side, Font::SoftKey, ink(), Align::Right, right).ellipsis(16);
    }
}

/// An interface icon, see `sc_nui::icons`.
pub type Icon = &'static sc_nui::Icon;

/// Draw an icon in the middle of a 24x24 box at (x, y).
pub fn icon(p: Obj, i: Icon, x: i32, y: i32, c: u32) {
    let d = (24 - i.side as i32) / 2;
    p.icon(x + d, y + d, i, c);
}

/// Height of a list row of one line (28:60) and of two (28:138).
pub const ROW: i32 = 28;
pub const ROW2: i32 = 36;

/// Row `y` pixels down in `p`, which is as wide as the screen: an optional icon and a name. The focus is drawn by the caller.
pub fn row(p: Obj, y: i32, ic: Option<Icon>, name: &str) -> Obj {
    let r = p.rect(4, y + 1, 232, ROW - 2);
    let mut x = 6;
    if let Some(ic) = ic {
        icon(r, ic, 1, 1, ink2());
        x = 28;
    }
    r.label(x, 5, 211 - x, Font::Body, ink(), Align::Left, name).ellipsis(17);
    r
}

/// The arrow at the end of a row that opens a page.
pub fn row_opens(r: Obj, two_lines: bool) {
    r.icon(217, if two_lines { 13 } else { 9 }, &icons::CHEV_R_9, ink2());
}

/// The value at the end of a row, before its arrow if it has one. Takes the space from the name.
pub fn row_value(r: Obj, text: &str, opens: bool) {
    let end = if opens { 211 } else { 226 };
    let wide = sc_nui::text_width(Font::Small, text.as_bytes()).min(120) + 1;
    r.label(end - wide, 5, wide, Font::Small, ink2(), Align::Right, text).ellipsis(16);
    if opens {
        row_opens(r, false);
    }
}

/// The switches of the screen shown, in the order they are drawn: the knob of one that changed glides.
struct Switches {
    known: bool,
    next: u32,
    on: u32,
}
static mut SWITCHES: Switches = Switches { known: false, next: 0, on: 0 };

/// A screen is about to be drawn; `same`: the one that is shown, again.
pub fn begin_switches(same: bool) {
    // SAFETY: UI runs on one thread.
    unsafe {
        SWITCHES.known = same;
        SWITCHES.next = 0;
    }
}

/// The switch at the end of a row (27:34).
pub fn row_switch(r: Obj, on: bool) {
    let s = r.rect(202, 6, 24, 14).fill(if on { fill() } else { off() }, 7);
    let knob = s.rect(if on { 12 } else { 2 }, 2, 10, 10).fill(if on { WHITE } else { ink2() }, 5);
    // SAFETY: UI runs on one thread.
    let seen = unsafe { &mut *core::ptr::addr_of_mut!(SWITCHES) };
    let bit = 1 << seen.next;
    if seen.known && (seen.on & bit != 0) != on {
        knob.slide_from(if on { -10 } else { 10 }, 0, 140);
    }
    seen.on = if on { seen.on | bit } else { seen.on & !bit };
    seen.next = (seen.next + 1).min(31);
}

/// The mark of the chosen row among several (27:58).
pub fn row_radio(r: Obj, on: bool) {
    let c = r.rect(212, 6, 14, 14).fill_opa(0, 0, 7).border(if on { accent() } else { ink2() }, 1);
    if on {
        c.rect(3, 3, 8, 8).fill(accent(), 4);
    }
}

/// A row of two lines: a tile of 24 px at its left is up to the caller, `x` is where the text starts.
pub fn row2(p: Obj, y: i32, x: i32, name: &str, sub: &str) -> Obj {
    let r = p.rect(4, y + 1, 232, ROW2 - 2);
    r.label(x - 4, 1, 217 - x, Font::Body, ink(), Align::Left, name).ellipsis(17);
    r.label(x - 4, 18, 217 - x, Font::Caption, ink2(), Align::Left, sub).ellipsis(14);
    r
}

/// The heading of a group of rows (27:89).
pub fn heading(p: Obj, y: i32, text: &str) {
    p.label(10, y, 220, Font::Caption, info(), Align::Left, tr(text));
}

/// A tile like that of an app: a white glyph on a gradient.
pub fn tile(p: Obj, x: i32, y: i32, glyph: Icon, colors: (u32, u32)) {
    let t = p.rect(x, y, 24, 24).fill(colors.0, 6).gradient(colors.1);
    icon(t, glyph, 0, 0, WHITE);
}

/// Let block `b` of a bar of blocks jump if the change `d` to `level` has just lit it or put it out.
pub fn hop_changed(block: Obj, b: i32, level: i32, d: i32) {
    if d > 0 && (level - d..level).contains(&b) {
        block.hop(-8, 300, 0);
    } else if d < 0 && (level..level - d).contains(&b) {
        block.hop(5, 240, 0);
    }
}

/// The eight large blocks of a level, under its `icon`.
pub fn level_blocks(root: Obj, icon: Obj, level: i32, d: i32) {
    for b in 0..8 {
        let block = root.rect(21 + b * 25, 160, 22, 22).fill(if b < level { accent() } else { off() }, 5);
        hop_changed(block, b, level, d);
    }
    if d != 0 {
        icon.hop(-6, 300, 0);
    }
}

/// Dots under pages: the current one is lit (67:901). Returns that one.
pub fn page_dots(root: Obj, y: i32, pages: usize, page: usize) -> Obj {
    let mut lit = root;
    let n = pages as i32;
    // 6 px for the current page, 4 px for the others, 5 px between them (67:901)
    let mut x = (245 - (4 * n + 2 + 5 * (n - 1))) / 2;
    for p in 0..pages {
        if p == page {
            lit = root.rect(x, y, 6, 6).fill(accent(), 3);
            x += 11;
        } else {
            root.rect(x, y + 1, 4, 4).fill(line(), 2);
            x += 9;
        }
    }
    lit
}

/// A count on a pink ground (27:80); nothing for zero.
pub fn badge(p: Obj, x: i32, y: i32, count: usize) {
    use core::fmt::Write;
    if count == 0 {
        return;
    }
    let mut t = Text::new();
    let _ = if count > 9 { t.write_str("9+") } else { write!(t, "{count}") };
    let w = (sc_nui::text_width(Font::Badge, t.as_str().as_bytes()) + 6).max(12);
    p.rect(x, y, w, 12).fill(accent2(), 6).label(0, 1, w, Font::Badge, WHITE, Align::Center, t.as_str());
}

/// Round contact picture placeholder.
pub fn avatar(p: Obj, x: i32, y: i32, size: i32, bg: u32) -> Obj {
    let a = p.rect(x, y, size, size).fill(bg, size / 2);
    let head = size * 3 / 10;
    a.rect((size - head) / 2, size / 5, head, head).fill(WHITE, head / 2);
    let bw = size * 11 / 20;
    a.rect((size - bw) / 2, size * 11 / 20, bw, size / 4).fill(WHITE, size / 8);
    a
}

/// The question whether app `name` may do what the bits of `wanted` stand for.
pub fn permission_page(ui: &mut sc_nui::Ui, name: &str, wanted: u32) {
    let root = ui.clear();
    root.fill(bg(), 0);
    title(root, "Permission request");
    let c = root.rect(8, 66, 224, 190).fill_opa(card(), 140, 10);
    c.label(10, 14, 204, Font::S18, ink(), Align::Center, tr(name)).ellipsis(24);
    c.label(10, 46, 204, Font::S12, ink2(), Align::Center, tr("wants to:"));
    let mut y = 76;
    for bit in 0..32 {
        if let Some(t) = sc_abi::perm::describe(wanted & (1 << bit)) {
            c.label(10, y, 204, Font::S14, ink(), Align::Center, tr(t));
            y += 24;
        }
    }
    status_bar(root);
    softkeys(root, "Allow", "Deny");
}

/// The length of the start of `s` that fits into `max` bytes, in whole characters.
pub fn cut(s: &str, max: usize) -> usize {
    let mut n = s.len().min(max);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    n
}

/// The font for a name set in S28: that size has no letters beyond ASCII.
pub fn big_font(s: &str) -> Font {
    if s.is_ascii() { Font::S28 } else { Font::S18 }
}

/// Small stack string for formatted labels.
pub struct Text {
    buf: [u8; 80],
    len: usize,
}

impl Text {
    pub fn new() -> Self {
        Text { buf: [0; 80], len: 0 }
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }

    /// Add `pattern` in the interface language, with each `{}` in it replaced by the next of `args`.
    pub fn say(&mut self, pattern: &str, args: &[&dyn core::fmt::Display]) {
        use core::fmt::Write;
        let mut args = args.iter();
        for (i, part) in tr(pattern).split("{}").enumerate() {
            if i > 0 {
                if let Some(a) = args.next() {
                    let _ = write!(self, "{a}");
                }
            }
            let _ = self.write_str(part);
        }
    }
}

impl core::fmt::Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let n = cut(s, self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}
