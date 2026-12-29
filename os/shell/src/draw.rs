//! Palette and the shared pieces of the reference design: status bar, title, soft keys, icons.
pub use crate::lang::tr;
use core::fmt::Write;
pub use crate::layout::*;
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

/// The colour of either theme: the first is that of the design, the others are in `palettes.rs`.
pub const HUES: [&str; 5] = ["Violet", "Teal", "Blue", "Amber", "Graphite"];

// UI runs on one thread; the target has no atomics.
static mut THEME: u8 = 0;
static mut HUE: u8 = 0;

pub fn set_hue(index: usize) {
    unsafe { HUE = index.min(HUES.len() - 1) as u8 }
}
/// What `role` is in another colour theme.
pub fn with_hue(index: usize, role: fn() -> u32) -> u32 {
    let now = hue();
    set_hue(index);
    let color = role();
    set_hue(now);
    color
}
pub fn hue() -> usize {
    unsafe { HUE as usize }
}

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
    match (hue().checked_sub(1), is_day()) {
        (Some(i), day) => &crate::palettes::PALETTES[i][day as usize],
        (None, true) => &DAY,
        (None, false) => &NIGHT,
    }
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
static mut SIGNS: Signs = Signs { headset: false, bluetooth: None, alarm: false, silent: false, messages: false, missed: false, saving: false, locked: false, plain: false, time: true, sims: [None; 2] };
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
        fill.resize(battery_clip((percent.unwrap_or(0) / 25 + step as u8).min(4)), 16);
    }
}

/// How much of the battery's four bars shows, in pixels of its canvas.
fn battery_clip(bars: u8) -> i32 {
    [0, 5, 7, 9, 16][bars.min(4) as usize]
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
    /// Messages not read yet, calls not seen yet.
    pub messages: bool,
    pub missed: bool,
    /// Power is being saved: the battery is yellow.
    pub saving: bool,
    /// The keys are locked.
    pub locked: bool,
    /// Messages and calls in the colour of the texts: where the screen itself is about them.
    pub plain: bool,
    /// The clock; not where the screen has a large one.
    pub time: bool,
    /// The network of each SIM; `None` = switched off or no such card.
    pub sims: [Option<Mobile>; 2],
}

/// A mobile network in the status bar.
#[derive(Clone, Copy, PartialEq)]
pub struct Mobile {
    /// 1..=4, 0 = no network.
    pub bars: u8,
    /// The kind of packet data the cell offers us: G.
    pub data: Option<&'static str>,
}

pub fn set_signs(signs: Signs) {
    // SAFETY: UI runs on one thread.
    unsafe { SIGNS = signs };
}

/// What the status bar shows: charge in percent (`None` = no battery in the phone) and whether power is connected. Returns whether it changed.
pub fn set_battery(value: Option<(Option<u8>, bool)>) -> bool {
    unsafe { core::mem::replace(&mut *core::ptr::addr_of_mut!(BATTERY), value) != value }
}

/// The status bar (26:68), 20 px high: networks on the left, the time in the middle, the charge on the right and the signs before it.
pub fn status_bar(root: Obj) {
    let signs = unsafe { SIGNS };
    let mut left = 4;
    for (i, m) in signs.sims.into_iter().enumerate() {
        let Some(m) = m else { continue };
        for b in 0..4 {
            // where a unit is less, the gaps need more of them
            let x = left + if NARROW { 5 } else { 4 } * b;
            // lit, not lit, and the stubs of a phone without a network (157:3404)
            if m.bars == 0 {
                root.rect(x, 16, 3, 2).fill_opa(ink(), 133, 0);
            } else {
                let h = [5, 8, 12, 15][b as usize];
                root.rect(x, 18 - h, 3, h).fill_opa(ink(), if b < m.bars as i32 { 255 } else { 112 }, 0);
            }
        }
        root.label(left + if NARROW { 22 } else { 19 }, 5, 8, Font::Digit, ink2(), Align::Left, ["1", "2"][i]);
        left += if NARROW { 30 } else { 27 };
        if let Some(kind) = m.data.filter(|_| m.bars > 0) {
            root.label(left, 4, 10, Font::Badge, ink2(), Align::Left, kind);
            left += 9;
        }
    }
    let mut time = [0; 5];
    if let Some(t) = crate::clock::get(sc_nui::now_ms()).filter(|_| signs.time) {
        root.label(WIDE / 2 - 30, 4, 60, Font::Time, ink(), Align::Center, t.time(&mut time));
    }
    if let Some((percent, charging)) = unsafe { BATTERY } {
        root.icon(WIDE - 20, 2, &icons::BATTERY_BODY_16, ink());
        let charge = percent.unwrap_or(0);
        let color = match (charging, charge) {
            (true, _) => good(),
            (false, 0..=15) => bad(),
            _ if signs.saving => warn(),
            _ => ink(),
        };
        // A redraw goes on with the animation where it was.
        let step = unsafe { FILL_STEP };
        let bars = if charging { (charge / 25 + step.min(4) as u8).min(4) } else { ((charge as u32 * 4 + 50) / 100).max((charge > 0) as u32) as u8 };
        let bar = root.rect(WIDE - 20, 2, battery_clip(bars), 16);
        bar.icon(0, 0, &icons::BATTERY_BARS_16, color);
        // SAFETY: UI runs on one thread.
        unsafe { FILL = charging.then_some(bar) };
    }
    // From the charge to the middle; what has no room before the time goes after the networks. Some have a second part of another colour.
    let shown = [
        (signs.locked, &icons::LOCK_BODY_16, accent2(), Some(&icons::LOCK_SHACKLE_16)),
        (signs.missed && !signs.plain, &icons::MISSED_PHONE_16, accent2(), Some(&icons::MISSED_ARROW_16)),
        (signs.missed && signs.plain, &icons::MISSED_16, ink(), None),
        (signs.messages, &icons::MESSAGE_16, if signs.plain { ink() } else { bad() }, None),
        (signs.alarm, &icons::ALARM_16, ink2(), None),
        (signs.bluetooth.is_some(), &icons::BLUETOOTH_16, if signs.bluetooth == Some(true) { info() } else { ink2() }, None),
        (signs.silent, &icons::SILENT_16, ink2(), None),
        (signs.headset || signs.bluetooth == Some(true), &icons::HEADPHONES_16, ink2(), None),
    ];
    let mut right = WIDE - 20;
    for (_, sign, c, over) in shown.into_iter().filter(|s| s.0) {
        let x = if right - 19 >= WIDE / 2 + pick(24, 18) {
            right -= 19;
            right
        } else if left + 16 <= WIDE / 2 - pick(22, 17) {
            left += 19;
            left - 19
        } else {
            break;
        };
        root.icon(x, 2, sign, c);
        if let Some(over) = over {
            root.icon(x, 2, over, ink());
        }
    }
}

/// A key of the phone, 16 px: lit, or as a hint. What is on it is up to the caller.
pub fn key_chip(p: Obj, x: i32, y: i32, lit: bool) -> Obj {
    let (edge, face) = if lit { (fill(), accent()) } else { (ink3(), off()) };
    key_face(p, x, y, edge, face)
}

pub fn key_face(p: Obj, x: i32, y: i32, edge: u32, face: u32) -> Obj {
    let key = p.rect(x, y, 16, 16).fill(edge, 4);
    key.rect(1, 1, 14, 13).fill(face, 3);
    key
}

/// The title bar (26:117).
pub fn title(root: Obj, text: &str) -> Obj {
    title_text(root, tr(text))
}

/// As [`title`], for a text that is not the shell's own.
pub fn title_text(root: Obj, text: &str) -> Obj {
    root.label(8, 21, WIDE - 16, Font::Title, ink(), Align::Left, text).ellipsis(18)
}

/// The small text at the right end of the title bar.
pub fn title_note(root: Obj, text: &str) -> Obj {
    if COMPACT {
        // the title gives way
        root.texts_until(WIDE - 14 - sc_nui::text_width(Font::Caption, text.as_bytes()));
    }
    root.label(WIDE - 98, 23, 90, Font::Caption, ink2(), Align::Right, text)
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
    keys_text(root, tr(left), tr(ok), tr(right), bad(), WHITE)
}

/// As [`softkeys`], for texts that are not the shell's own.
pub fn softkeys_text(root: Obj, left: &str, right: &str) {
    keys_text(root, left, "", right, pill(), ink())
}

/// As the name of OK: the sign of the menu.
pub const GRID: &str = "\u{1}";

fn keys_text(root: Obj, left: &str, ok: &str, right: &str, under: u32, on: u32) {
    root.rect(0, BAR, WIDE, HIGH - BAR).fill(bar(), 0);
    root.rect(0, BAR, WIDE, 1).fill(line(), 0);
    #[cfg(feature = "compact")]
    if !ok.is_empty() && ok != GRID {
        return crate::compact::soft_keys(root, left, ok, right, under, on);
    }
    // the sides give way to a long name in the middle
    let wide = if ok.is_empty() { 0 } else if ok == GRID { 30 } else { sc_nui::text_width(Font::Pill, ok.as_bytes()).min(pick(140, 100)) + pick(20, 16) };
    let side = if ok.is_empty() { WIDE / 2 - pick(10, 6) } else { ((WIDE - wide) / 2 - pick(12, 6)).max(20) };
    if !left.is_empty() {
        root.label(pick(8, 4), BAR + pick(6, 3), side, Font::SoftKey, ink(), Align::Left, left).ellipsis(16);
    }
    if !ok.is_empty() {
        let p = root.rect((WIDE - wide) / 2, BAR + pick(5, 3), wide, pick(18, 17)).fill(under, 9);
        if ok == GRID {
            p.icon(10, 4, &icons::GRID_10, on);
        } else {
            p.label(pick(8, 6), 2, wide - pick(16, 12), Font::Pill, on, Align::Center, ok).ellipsis(14);
        }
    }
    if !right.is_empty() {
        root.label(WIDE - pick(8, 4) - side, BAR + pick(6, 3), side, Font::SoftKey, ink(), Align::Right, right).ellipsis(16);
    }
}

/// An interface icon, see `sc_nui::icons`.
pub type Icon = &'static sc_nui::Icon;

/// The size of an icon that is `side` px beside a text of the size `text`, when that text is a list's: it grows with it.
pub fn beside(side: u8, text: u8) -> u8 {
    let larger = sc_nui::text_size().saturating_sub(sc_nui::TEXT_SIZE);
    ((side as u32 * (text + larger) as u32 + text as u32 / 2) / text as u32) as u8
}

/// An icon at the start of a list row whose text is `Font::Row`: in the middle of a box 24 px wide.
pub fn row_icon(r: Obj, i: Icon, c: u32) {
    let side = beside(i.side, 13);
    r.icon_of(1 + (24 - side as i32) / 2, (row_h() - 2 - side as i32) / 2, i, side, c);
}

/// A sign of 10 px before the second line of a row. Returns where the text after it begins.
pub fn sub_sign(r: Obj, x: i32, i: Icon, c: u32) -> i32 {
    let side = beside(i.side, 11);
    r.icon_of(x, sub_y() + (sc_nui::line_height(Font::RowSub) - side as i32) / 2, i, side, c);
    x + side as i32 + 3
}

/// Draw an icon in the middle of a 24x24 box at (x, y).
pub fn icon(p: Obj, i: Icon, x: i32, y: i32, c: u32) {
    let d = (24 - i.side as i32) / 2;
    p.icon(x + d, y + d, i, c);
}

/// How much higher a line of list text is than in the design.
fn grown(f: Font, design: i32) -> i32 {
    (sc_nui::line_height(f) - design).max(0)
}

/// Height of a list row of one line, 28 px in the design (28:60): it grows with the text.
pub fn row_h() -> i32 {
    ROW + grown(Font::Row, 17)
}

/// Height of a list row of two lines, 36 px in the design.
pub fn row2_h() -> i32 {
    ROW2 + grown(Font::Row, 17) + grown(Font::RowSub, 14)
}

/// Where the second line of such a row begins.
pub fn sub_y() -> i32 {
    1 + sc_nui::line_height(Font::Row).max(17)
}

/// The upper edge of something `h` px high in the middle of a row of two lines.
pub fn mid2(h: i32) -> i32 {
    (row2_h() - 2 - h) / 2
}

/// Row `y` pixels down in `p`, which is as wide as the screen: an optional icon and a name. The focus is drawn by the caller.
pub fn row(p: Obj, y: i32, ic: Option<Icon>, name: &str) -> Obj {
    let r = p.rect(4, y + 1, WIDE - 8, row_h() - 2);
    let mut x = 6;
    if let Some(ic) = ic {
        row_icon(r, ic, ink2());
        x = 28;
    }
    r.label(x, pick(5, 4), WIDE - 29 - x, Font::Row, ink(), Align::Left, name).ellipsis(17);
    r
}

/// The arrow at the end of a row that opens a page.
pub fn row_opens(r: Obj, two_lines: bool) {
    r.icon(WIDE - 23, if two_lines { mid2(10) + 1 } else { (row_h() - 12) / 2 }, &icons::CHEV_R_9, if two_lines { ink2() } else { ink3() });
}

/// The sixteen steps of the mixer over the width of a row.
pub fn segments16(p: Obj, x: i32, y: i32, h: i32, level: i32, d: i32) {
    for b in 0..16 {
        segment_of(p.rect(x + b * fit(27, 18, 23) / 2, y, fit(11, 8, 10), h), b, b / 2, level, d);
    }
}

/// Block `b` of a level in colour `color` of eight: violet on the left, pink on the right.
pub fn segment_of(block: Obj, b: i32, color: i32, level: i32, d: i32) {
    const LIT: [u32; 8] = [0x9e5dff, 0xa65df7, 0xb259ef, 0xbe59eb, 0xc759e3, 0xd355db, 0xdf55d3, 0xeb55cb];
    let lit = if is_day() || hue() != 0 { accent() } else { LIT[color as usize & 7] };
    block.fill(if b < level { lit } else { raised() }, 1);
    hop_changed(block, b, level, d);
}

/// The value at the end of a row, before its arrow if it has one. Takes the space from the name.
pub fn row_value(r: Obj, text: &str, opens: bool) {
    let end = WIDE - if opens { 29 } else { 14 };
    // a long name leaves it at least this much
    const LEAST: i32 = pick(90, 30);
    let wide = sc_nui::text_width(Font::RowValue, text.as_bytes()) + 1;
    // on a small screen a value that would say next to nothing stays away
    if wide > 1 && (!COMPACT || end - 6 - r.texts_end() >= wide.min(44)) {
        let wide = wide.min((end - 6 - r.texts_end()).max(LEAST));
        r.texts_until(end - wide - 6);
        r.label(end - wide, pick(5, 6), wide, Font::RowValue, ink2(), Align::Right, text).ellipsis(16);
    }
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
    r.texts_until(WIDE - 43);
    let s = r.rect(WIDE - 38, (row_h() - 16) / 2, 24, 14).fill(if on { fill() } else { off() }, 7);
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
    r.texts_until(WIDE - 33);
    let c = r.rect(WIDE - 28, (row_h() - 16) / 2, 14, 14).fill_opa(0, 0, 7).border(if on { accent() } else { ink2() }, 1);
    if on {
        c.rect(3, 3, 8, 8).fill(accent(), 4);
    }
}

/// A row of two lines: a tile of 24 px at its left is up to the caller, `x` is where the text starts.
pub fn row2(p: Obj, y: i32, x: i32, name: &str, sub: &str) -> Obj {
    let r = p.rect(4, y + 1, WIDE - 8, row2_h() - 2);
    r.label(x - 4, 1, WIDE - 23 - x, Font::Row, ink(), Align::Left, name).ellipsis(17);
    r.label(x - 4, sub_y(), WIDE - 23 - x, Font::RowSub, ink2(), Align::Left, sub).ellipsis(14);
    r
}

/// The heading of a group of rows (27:89).
pub fn heading(p: Obj, y: i32, text: &str) {
    p.label(10, y, WIDE - 20, Font::Caption, info(), Align::Left, tr(text));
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

/// The steps of the brightness on its page, in two rows.
pub fn level_blocks16(root: Obj, icon: Obj, level: i32, d: i32) {
    for b in 0..16 {
        let block = root.rect(fit(21, 13, 36) + b % 8 * pick(25, 18), fit(148, 94, 88) + b / 8 * pick(25, 20), pick(22, 16), pick(22, 16)).fill(if b < level { accent() } else { off() }, 5);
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
    // 6 px for the current page, 4 px for the others, 6 px between them (67:901)
    let mut x = (WIDE + 6 - (4 * n + 2 + 6 * (n - 1))) / 2;
    for p in 0..pages {
        if p == page {
            lit = root.rect(x, y, 6, 6).fill(accent(), 3);
            x += 12;
        } else {
            root.rect(x, y + 1, 4, 4).fill(line(), 2);
            x += 10;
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

/// The colours of a contact picture, from its top to its bottom.
const FACES: [(u32, u32); 8] = [
    (0x9e5dff, 0x4924a6),
    (0xff8a38, 0xae3820),
    (0x30c39e, 0x107561),
    (0x5179ff, 0x283cae),
    (0x00b6e7, 0x105d9e),
    (0xff51be, 0x8e28a6),
    (0x38db86, 0x108a51),
    (0xffcb49, 0xbe7110),
];

/// The round picture of a contact, `size` px wide: the initials on a colour that goes with the name. Without a name, a
/// person.
pub fn avatar(p: Obj, x: i32, y: i32, size: i32, name: Option<&str>) -> Obj {
    let (font, top) = match size {
        ..=24 => (Font::Micro, 6),
        25..=28 => (Font::Caption, 7),
        29..=40 => (Font::Headline, 10),
        _ => (Font::DisplayTitle, size / 2 - 13),
    };
    let Some(name) = name else {
        let a = p.rect(x, y, size, size).fill(off(), size / 2);
        let (icon, side) = match size {
            ..=28 => (&icons::PERSON_14, 14),
            29..=40 => (&icons::PERSON_24, 24),
            _ => (&icons::PERSON_32, 32),
        };
        a.icon((size - side) / 2, (size - side) / 2, icon, ink2());
        return a;
    };
    let mut t = Text::new();
    let hash = name.bytes().fold(5u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    let colors = FACES[(hash >> 3) as usize % FACES.len()];
    // what follows a comma says who it is, and is not a part of the name
    for c in name.split(',').next().unwrap_or("").split(' ').filter_map(|w| w.chars().next()).take(2) {
        let _ = t.write_char(crate::contacts::upper(c));
    }
    let a = p.rect(x, y, size, size).fill(colors.0, size / 2).gradient(colors.1);
    a.label(0, top, size, font, WHITE, Align::Center, t.as_str());
    a
}

/// After which characters of `number`, whole or still being typed, a space is shown.
fn breaks(number: &str) -> &'static [usize] {
    if number.len() <= 13 && number.starts_with("+380") {
        &[4, 6, 9, 11]
    } else if number.len() <= 10 && number.starts_with('0') {
        &[3, 6, 8]
    } else {
        &[]
    }
}

/// A phone number in groups: "+380 95 772 31 06".
pub fn phone_number(number: &str) -> Text {
    let mut t = Text::new();
    for (i, c) in number.chars().enumerate() {
        if breaks(number).contains(&i) {
            let _ = t.write_char(' ');
        }
        let _ = t.write_char(c);
    }
    t
}

/// Where the part (first, count) of `number` lies in its groups.
pub fn part_in_groups(number: &str, (first, count): (usize, usize)) -> (usize, usize) {
    let at = |i: usize| i + breaks(number).iter().filter(|&&b| b <= i).count();
    let start = at(first);
    (start, at(first + count - 1) + 1 - start)
}

/// One line with a part of it, (first byte, bytes), on a pink block.
#[allow(clippy::too_many_arguments)]
pub fn marked(p: Obj, x: i32, y: i32, w: i32, font: Font, color: u32, text: &str, part: Option<(usize, usize)>) {
    let h = sc_nui::line_height(font);
    let Some((at, n)) = part.filter(|p| text.is_char_boundary(p.0) && text.is_char_boundary(p.0 + p.1)) else {
        p.label(x, y, w, font, color, Align::Left, text).ellipsis(h);
        return;
    };
    let wide = |s: &str| sc_nui::text_width(font, s.as_bytes());
    let (before, rest) = text.split_at(at);
    let (part, after) = rest.split_at(n);
    let (a, b) = (wide(before), wide(part));
    if !before.is_empty() {
        p.label(x, y, a + 1, font, color, Align::Left, before);
    }
    p.rect(x + a, y, b, h).fill(accent2(), 2).label(0, 0, b + 1, font, WHITE, Align::Left, part);
    if !after.is_empty() && a + b < w {
        p.label(x + a + b, y, w - a - b, font, color, Align::Left, after).ellipsis(h);
    }
}

/// The tabs under a title (30:60), the chosen one lit, and the arrows that say Left and Right change them.
pub fn tabs(root: Obj, names: &[&str], chosen: usize) {
    chips(root, names, chosen);
    root.icon(WIDE - 26, pick(50, 43), &icons::TRI_L_7, ink3());
    root.icon(WIDE - 16, pick(50, 43), &icons::TRI_R_7, ink3());
}

/// The tabs alone. Returns where each of the first four ends.
pub fn chips(root: Obj, names: &[&str], chosen: usize) -> [i32; 4] {
    let mut x = 8;
    let mut ends = [0; 4];
    // on a small screen those before the chosen one leave if it would not fit
    let long = |i: usize| sc_nui::text_width(Font::Caption, names[i].as_bytes()) + 11;
    let mut from = 0;
    while COMPACT && from < chosen && (from..=chosen).map(long).sum::<i32>() > WIDE - 40 {
        from += 1;
    }
    // closer together if they would not fit
    let all: i32 = names.iter().map(|n| sc_nui::text_width(Font::Caption, n.as_bytes()) + 20).sum();
    let (pad, gap) = if all > WIDE - 2 { (4, 3) } else { (7, 6) };
    for (i, name) in names.iter().enumerate().skip(from) {
        let w = sc_nui::text_width(Font::Caption, name.as_bytes()) + 2 * pad;
        let (under, on) = if i == chosen { (fill(), WHITE) } else { (raised(), ink2()) };
        root.rect(x, pick(46, 39), w, 16).fill(under, 8).label(pad, 1, w - 2 * pad + 1, Font::Caption, on, Align::Left, name);
        if let Some(end) = ends.get_mut(i) {
            *end = x + w;
        }
        x += w + gap;
    }
    ends
}

/// The state of the text entry at the right end of (`right`, `y`): "T9", "Abc".
pub fn mode_chip(root: Obj, right: i32, y: i32, name: &str) {
    let w = sc_nui::text_width(Font::Micro, name.as_bytes()) + 10;
    root.rect(right - w, y, w, 14).fill(off(), 3).label(5, 1, w - 9, Font::Micro, info(), Align::Left, name);
}

/// Darken all that was drawn, for what stands above it.
pub fn dim(root: Obj) {
    root.rect(0, 0, WIDE, HIGH).fill_opa(0, 128, 0);
}

/// The question whether app `name` may do what the bits of `wanted` stand for.
pub fn permission_page(ui: &mut sc_nui::Ui, name: &str, wanted: u32) {
    let root = ui.clear();
    root.fill(bg(), 0);
    title(root, "Permission request");
    let c = root.rect(8, pick(66, 42), WIDE - 16, fit(190, 145, 104)).fill_opa(card(), 140, 10);
    c.label(10, pick(14, 5), WIDE - 36, Font::S18, ink(), Align::Center, tr(name)).ellipsis(24);
    c.label(10, pick(46, 27), WIDE - 36, Font::S12, ink2(), Align::Center, tr("wants to:"));
    let mut y = pick(76, 46);
    for bit in 0..32 {
        if let Some(t) = sc_abi::perm::describe(wanted & (1 << bit)) {
            c.label(10, y, WIDE - 36, Font::S14, ink(), Align::Center, tr(t));
            y += fit(24, 18, 17);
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

/// Small stack string for formatted labels.
#[derive(Clone, Copy)]
pub struct Text {
    buf: [u8; 120],
    len: usize,
}

impl Text {
    pub const fn new() -> Self {
        Text { buf: [0; 120], len: 0 }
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

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use sc_hal::Display;
    use std::vec::Vec;

    struct Fb(Vec<u16>);
    impl Display for Fb {
        fn width(&self) -> u16 {
            sc_nui::W
        }
        fn height(&self) -> u16 {
            sc_nui::H
        }
        fn set_window(&mut self, _: u16, _: u16, _: u16, _: u16) {}
        fn write_pixels(&mut self, _: &[u16]) {}
        fn set_backlight(&mut self, _: u8) {}
        fn direct(&mut self, x: u16, y: u16, _: u16, _: u16) -> Option<(*mut u16, usize)> {
            Some((unsafe { self.0.as_mut_ptr().add(y as usize * 240 + x as usize) }, 240))
        }
    }

    /// The states of the design one under another, 20 px each. `STATUS_OUT=file` keeps them as raw RGB565 to compare with Figma.
    #[test]
    #[ignore = "takes the global widget tree"]
    fn status_bar_states() {
        let mut ui = unsafe { sc_nui::Ui::init() };
        let mut fb = Fb(std::vec![0; 240 * 320]);
        crate::clock::set(crate::clock::DateTime { hour: 20, minute: 36, ..crate::clock::DEFAULT }, 0);
        set_battery(Some((Some(75), false)));
        let mut all = Vec::new();
        let none = Signs { headset: false, bluetooth: None, alarm: false, silent: false, messages: false, missed: false, saving: false, locked: false, plain: false, time: true, sims: [Some(Mobile { bars: 4, data: Some("E") }), None] };
        let both = Signs { messages: true, missed: true, ..none };
        let states = [
            none,
            Signs { messages: true, plain: true, ..none },
            Signs { time: false, ..both },
            Signs { locked: true, plain: true, time: false, ..both },
            Signs { sims: [Some(Mobile { bars: 1, data: Some("G") }), None], ..none },
            Signs { sims: [Some(Mobile { bars: 0, data: None }), None], ..none },
        ];
        for signs in states {
            set_signs(signs);
            let root = ui.clear();
            root.fill(bg(), 0);
            status_bar(root);
            ui.refresh_now(&mut fb, 0);
            all.extend_from_slice(&fb.0[..240 * 20]);
        }
        // four bars lit, then the first only, then stubs
        assert_eq!(all[17 * 240 + 16], 0xf79f);
        assert_eq!(all[(4 * 20 + 17) * 240 + 4], 0xf79f);
        assert_ne!(all[(4 * 20 + 17) * 240 + 8], 0xf79f);
        assert_ne!(all[(5 * 20 + 16) * 240 + 12], all[(5 * 20 + 15) * 240 + 12]);
        if let Ok(path) = std::env::var("STATUS_OUT") {
            std::fs::write(path, all.iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        }
    }
}
