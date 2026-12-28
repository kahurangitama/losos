//! What is on the screen: the address bar, the page, the favourites, and the questions.
use crate::layout::{Kind, Measure, State};
use crate::url::Address;
use crate::{html, tr, Browser, Line, Quit, Status, LONGEST};
use core::{fmt::Write, str};
use sc_sdk::ui::{align, font, Obj, Ui};
use sc_sdk::{key, net, text_entry, Event, Sys, EV_KEY_DOWN, EV_QUIT};

/// Where the page is on the screen.
pub const TOP: i32 = 45;
pub const VIEW: i32 = 249;
/// Texts that may be on the screen at once; the system has room for no more.
const MOST_OBJECTS: usize = 190;

const INK: u32 = 0xf1f5f9;
const SOFT: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const SEL: u32 = 0x109590;
const CARD: u32 = 0x1a2938;
const RED: u32 = 0xff6b5e;
const GREEN: u32 = 0x4ccf7e;
const GOLD: u32 = 0xffc83d;

pub fn rgb565(c: u32) -> u16 {
    ((c >> 8 & 0xf800) | (c >> 5 & 0x7e0) | (c >> 3 & 0x1f)) as u16
}

/// The system gives its own meaning to some colours apps use; those of a page are to stay as they are.
fn own(c: u32) -> u32 {
    c ^ (matches!(c, 0x0b1724 | 0x060d16 | 0x2dd4bf | 0x109590 | 0x0b6e70 | 0x1a2938 | 0x1d2d3d | 0x3b4857 | 0xf1f5f9 | 0x93a4b5) as u32)
}

pub struct OfSystem(pub Ui);
impl Measure for OfSystem {
    fn size(&self, font: u8, text: &str) -> (i32, i32) {
        self.0.text_size(font as u32, text).unwrap_or((0, 16))
    }
}

/// A lock, closed or open, 10 pixels wide and 12 high at 1.
fn lock(p: Obj, x: i32, y: i32, scale: i32, closed: bool) {
    let c = if closed { GREEN } else { RED };
    let s = scale;
    p.rect(x + 2 * s + if closed { 0 } else { 4 * s }, y, 6 * s, 9 * s).border(c, s.max(2) - (s == 1) as i32).fill_opa(0, 0, 3 * s);
    p.rect(x, y + 5 * s, 10 * s, 7 * s).fill(c, s + 1);
}

const STAR: [u16; 11] = [0x020, 0x020, 0x070, 0x070, 0x7ff, 0x3fe, 0x1fc, 0x0f8, 0x1fc, 0x18c, 0x104];
static mut STAR_PIXELS: [u16; 121] = [0; 121];

fn star(p: Obj, x: i32, y: i32, ground: u32) {
    // SAFETY: single-threaded; every star has the same pixels.
    let px = unsafe { &mut *(&raw mut STAR_PIXELS) };
    for (i, t) in px.iter_mut().enumerate() {
        *t = rgb565(if STAR[i / 11] >> (10 - i % 11) & 1 == 1 { GOLD } else { ground });
    }
    p.image(x, y, 11, 11, px);
}

fn problem(code: i32) -> (&'static str, &'static str) {
    match code {
        net::BROKEN => (tr("No connection to the site", "Немає зв'язку із сайтом"), tr("It may be busy, or it knows\nonly older encryption.\nOK tries again.", "Можливо, він зайнятий або знає\nлише старе шифрування.\nОК - спробувати ще раз.")),
        net::DATE => (tr("The date is not set", "Не встановлено дату"), tr("Certificates cannot be checked\nwithout it. Set the clock.", "Без неї не перевірити\nсертифікат. Поставте годинник.")),
        net::UNTRUSTED => (tr("The site is not proved", "Сайт не підтверджено"), tr("Its certificate is not good.\nSomebody may pretend\nto be this site.", "Його сертифікат недійсний.\nХтось може видавати себе\nза цей сайт.")),
        net::BAD_ADDRESS => (tr("Not a good address", "Адреса неправильна"), ""),
        net::OFF => (tr("Mobile internet is off", "Мобільний інтернет вимкнено"), tr("Turn it on in Settings,\nMobile network.", "Увімкніть його\nв Налаштуваннях.")),
        net::DENIED => (tr("The internet is not allowed", "Інтернет не дозволено"), tr("Open Browser again\nand allow it.", "Відкрийте Браузер знову\nй дозвольте доступ.")),
        net::UNSUPPORTED => (tr("No internet for apps", "Немає інтернету для програм"), tr("This system is too old.", "Ця система застаріла.")),
        -1404 => (tr("No such page", "Такої сторінки немає"), tr("The site answers 404.", "Сайт відповів: 404.")),
        -1415 => (tr("Not a page", "Це не сторінка"), tr("The browser shows texts\nand pictures in them.", "Браузер показує тексти\nта картинки в них.")),
        c if c < net::ANSWER => (tr("The site refuses", "Сайт відмовив"), tr("It answers with an error.", "Він відповів помилкою.")),
        _ => (tr("Cannot open the page", "Не вдалося відкрити"), ""),
    }
}

fn step_text(step: u32) -> &'static str {
    match step {
        net::STEP_ASKED | net::STEP_NETWORK => tr("Entering the mobile internet", "Заходжу в мобільний інтернет"),
        net::STEP_WAY => tr("Opening a connection", "Відкриваю з'єднання"),
        net::STEP_NAME => tr("Looking for the site", "Шукаю сайт"),
        net::STEP_CONNECT => tr("Calling the site", "З'єднуюся із сайтом"),
        net::STEP_SECURE => tr("Checking the site", "Перевіряю сайт"),
        net::STEP_ANSWER => tr("Waiting for the page", "Чекаю на сторінку"),
        net::STEP_DATA => tr("Loading", "Завантажую"),
        _ => tr("Connecting", "З'єднуюся"),
    }
}

pub struct Screen {
    /// Where the page was when it was drawn last: it glides from there.
    last: Option<(u32, i32)>,
    toast: Option<(&'static str, u32)>,
    /// A key that came while the page glided.
    pub event: Option<Event>,
}

impl Screen {
    pub fn new() -> Self {
        Self { last: None, toast: None, event: None }
    }

    /// Say something for a moment.
    pub fn toast(&mut self, text: &'static str) {
        self.toast = Some((text, 0));
    }

    pub fn toast_left(&self, sys: &Sys) -> u32 {
        self.toast.map_or(u32::MAX, |t| 1800u32.saturating_sub(sys.millis().wrapping_sub(t.1)).max(1))
    }

    /// True once when it has been read.
    pub fn toast_over(&mut self, sys: &Sys) -> bool {
        self.toast.is_some_and(|t| sys.millis().wrapping_sub(t.1) >= 1800) && self.toast.take().is_some()
    }

    pub fn draw(&mut self, sys: &Sys, ui: Ui, b: &Browser, step: u32) {
        if let Some(t) = self.toast.as_mut().filter(|t| t.1 == 0) {
            t.1 = sys.millis().max(1);
        }
        let home = b.here.home();
        let left = if b.loading() { tr("Stop", "Стоп") } else { tr("Options", "Опції") };
        let root = ui.page("", left, if home { tr("Exit", "Вийти") } else { tr("Back", "Назад") });
        if home {
            self.last = None;
            self.home(root, b);
        } else {
            self.bar(ui, root, b, step);
            self.page(sys, root, b, step);
        }
        if let Some((text, _)) = self.toast {
            let r = root.rect(20, 262, 200, 24).fill(0x20242c, 12).border(ACCENT, 1);
            r.label(6, 4, 186, font::S12, INK, align::CENTER, text).ellipsis(16);
        }
    }

    /// The lock, the icon and the address.
    fn bar(&self, ui: Ui, root: Obj, b: &Browser, step: u32) {
        let a = &b.here;
        let bar = root.rect(4, 20, 232, 22).fill(CARD, 11);
        let mut x = 9;
        if a.web() {
            lock(bar, x, 5, 1, a.secure());
            x += 18;
        }
        if let Some(px) = &b.small {
            // the image is read while it is on the screen; `Browser` stays where it is
            bar.image(x, 3, 16, 16, px);
            x += 20;
        }
        let kept = b.sites.find(a.text()).is_some();
        let room = 222 - x - if kept { 16 } else { 0 };
        let mut plain = [0; crate::url::MAX];
        let short = match a.plain(&mut plain) {
            "" => a.short(),
            p => p,
        };
        let host = a.host();
        let host_end = if a.web() { host.len().min(short.len()) } else { short.len() };
        let shown = short.strip_prefix("www.").unwrap_or(short);
        let host_end = host_end.saturating_sub(short.len() - shown.len());
        if !a.web() || a.secure() {
            bar.label(x, 4, room, font::S12, INK, align::LEFT, shown).ellipsis(16);
        } else {
            // where nothing is proved, that is said first
            let word = tr("Not secure", "Незахищено");
            let w = ui.text_size(font::S12, word).map_or(80, |s| s.0) + 7;
            bar.label(x, 4, w, font::S12, RED, align::LEFT, word);
            bar.label(x + w, 4, room - w, font::S12, INK, align::LEFT, &shown[..host_end]).ellipsis(16);
        }
        if kept {
            star(bar, 213, 5, 0x1a2938);
        }
        if b.loading() {
            let far = match step {
                0 => 8,
                s if s < net::STEP_DATA => 14 * s as i32,
                _ => 112 + (b.kib() as i32).min(110),
            };
            root.rect(0, 43, far.clamp(4, 236), 2).fill(ACCENT, 0);
        }
    }

    fn page(&mut self, sys: &Sys, root: Obj, b: &Browser, step: u32) {
        let top = b.here.row as i32;
        if b.page.is_empty() {
            self.last = None;
            let v = root.rect(0, TOP, 240, VIEW).fill(own(0xf7f8fa), 0);
            let (title, text) = match b.status {
                _ if b.loading() => (step_text(step), ""),
                Status::Problem(c) => problem(c),
                Status::Say(en, uk) => (tr(en, uk), ""),
                _ => ("", ""),
            };
            v.label(12, 84, 216, font::S16, 0x1c1c1e, align::CENTER, title);
            v.label(12, 128, 216, font::S14, 0x5f6368, align::CENTER, text);
            if b.loading() && b.kib() > 0 {
                v.label(12, 112, 216, font::S14, 0x5f6368, align::CENTER, Line::new(format_args!("{} {}", b.kib(), tr("KB", "КБ"))).text());
            }
            return;
        }
        // the same page as before, moved by no more than two screens: it glides
        let id = crate::css::hash(b.here.text());
        let from = self.last.filter(|l| l.0 == id && (l.1 - top).abs() <= VIEW).map_or(top, |l| l.1);
        self.last = Some((id, top));
        let view = root.rect(0, TOP, 240, VIEW).fill(own(b.page.ground), 0);
        let (first, end) = (from.min(top), from.max(top) + VIEW);
        let sheet = view.rect(0, first - from, 240, end - first);
        content(sheet, b, first, end);
        if b.page.high > VIEW {
            let long = (VIEW * VIEW / b.page.high).max(16);
            view.rect(236, (VIEW - long) * top / (b.page.high - VIEW), 3, long).fill(0x9aa0a6, 1);
        }
        let note = match b.status {
            _ if b.loading() => Some(Line::new(format_args!("{}, {} {}", step_text(net::STEP_DATA), b.kib(), tr("KB", "КБ")))),
            Status::Part => Some(Line::new(format_args!("{}", tr("Only a part of the page", "Лише частина сторінки")))),
            _ => None,
        };
        if let Some(n) = note.filter(|_| b.loading() || top + VIEW >= b.page.high) {
            view.rect(0, VIEW - 18, 240, 18).fill(CARD, 0).label(8, 2, 224, font::S12, SOFT, align::LEFT, n.text());
        }
        if from != top {
            for part in [45, 80, 100] {
                sheet.set_pos(0, first - (from + (top - from) * part / 100));
                let e = sys.poll_event(if part < 100 { 15 } else { 0 });
                if e.is_some() && self.event.is_none() {
                    sheet.set_pos(0, first - top);
                    self.event = e;
                    break;
                }
            }
        }
    }

    /// The line for an address and the favourite sites.
    fn home(&self, root: Obj, b: &Browser) {
        let field = root.rect(8, 24, 224, 30).fill(CARD, 15).border(if b.tile == 0 { ACCENT } else { 0x3b4857 }, if b.tile == 0 { 2 } else { 1 });
        let glass = field.rect(11, 7, 11, 11).fill_opa(0, 0, 5);
        glass.border(SOFT, 2);
        field.rect(19, 16, 3, 3).fill(SOFT, 1);
        field.rect(21, 18, 3, 3).fill(SOFT, 1);
        field.label(32, 7, 180, font::S14, SOFT, align::LEFT, tr("Address or search", "Адреса або пошук"));

        let sites = b.sites.all();
        let n = sites.len() + 1;
        let row = b.tile.saturating_sub(1) / 3;
        let rows = n.div_ceil(3);
        let first = row.saturating_sub(1).min(rows.saturating_sub(3));
        for i in first * 3..n.min((first + 3) * 3) {
            let (x, y) = (6 + (i % 3) as i32 * 77, 62 + (i / 3 - first) as i32 * 77);
            let on = b.tile == i + 1;
            let cell = root.rect(x, y, 74, 75).fill_opa(SEL, if on { 255 } else { 0 }, 10);
            let site = sites.get(i);
            let name = site.map_or(tr("Card", "З картки"), |s| s.name());
            match site {
                Some(s) if s.has_icon => {
                    cell.rect(15, 5, 44, 44).fill(own(0xffffff), 12).image(6, 6, 32, 32, &s.icon);
                }
                Some(s) => {
                    const COLORS: [(u32, u32); 6] = [(0x4f7cff, 0x2b46b8), (0xff7a45, 0xb83a1c), (0x2fc08a, 0x137a55), (0xb45cff, 0x6a2bb0), (0xff5f8f, 0xa52457), (0x28b4d8, 0x136a8c)];
                    let (top, bottom) = COLORS[crate::css::hash(Address::new(s.address()).as_ref().map_or("", |a| a.host())) as usize / 2 % COLORS.len()];
                    let t = cell.rect(15, 5, 44, 44).fill(top, 12).gradient(bottom);
                    let mut one = [0; 4];
                    let c = name.chars().next().unwrap_or('?');
                    t.label(0, 5, 44, font::S28, own(0xffffff), align::CENTER, c.to_uppercase().next().unwrap_or(c).encode_utf8(&mut one));
                }
                None => {
                    let t = cell.rect(15, 5, 44, 44).fill(0x66717e, 12).gradient(0x3d4650);
                    t.label(0, 12, 44, font::S16, own(0xffffff), align::CENTER, "\u{f7c2}");
                }
            }
            cell.label(2, 53, 70, font::S12, if on { INK } else { SOFT }, align::CENTER, name).ellipsis(16);
        }
        if rows > 3 {
            let long = 231 * 3 / rows as i32;
            root.rect(236, 62 + (231 - long) * first as i32 / (rows as i32 - 3), 3, long).fill(ACCENT, 1);
        }
    }
}

/// The things of the page between two lines.
fn content(sheet: Obj, b: &Browser, first: i32, end: i32) {
    let inside = |y: i32, h: i32| y + h > first && y < end;
    let mut left = MOST_OBJECTS;
    let mut take = |n: usize| {
        let ok = left >= n;
        left -= if ok { n } else { 0 };
        ok
    };
    let page = &b.page;
    for s in page.shapes().iter().filter(|s| inside(s.y, s.h)) {
        let (x, y, w, h) = (s.x as i32, s.y - first, s.w as i32, s.h);
        let on = s.act != 0 && s.act == b.focus;
        match s.kind {
            Kind::Fill if take(1) => {
                // long areas: coordinates have 16 bits
                let (a, z) = (y.max(-20), (y + h).min(end - first + 20));
                sheet.rect(x, a, w, z - a).fill(own(s.color), 0);
            }
            Kind::Dot if take(1) => {
                sheet.rect(x, y, w, h).fill(own(s.color), 2);
            }
            Kind::Picture(n) if take(2) => {
                match b.picture(n) {
                    Some(px) => {
                        sheet.image(x, y, w, h, px);
                    }
                    None => {
                        let waits = page.pictures[n as usize].state != State::Failed && b.sites.pictures;
                        sheet.rect(x, y, w, h).fill(own(if waits { 0xe3e5e8 } else { 0xeceef0 }), 3);
                    }
                }
                if on {
                    sheet.rect(x - 2, y - 2, w + 4, h + 4).border(0x0b57d0, 2);
                }
            }
            Kind::Field(n) if take(2) => {
                let r = sheet.rect(x, y, w, h).fill(own(0xffffff), 4).border(if on { 0x0b57d0 } else { 0x9aa0a6 }, if on { 2 } else { 1 });
                let mut plain = [0; LONGEST];
                r.label(5, 2, w - 12, font::S14, 0x1c1c1e, align::LEFT, b.answer(n, &mut plain)).ellipsis(20);
            }
            Kind::Tick(ticked, round) if take(2) => {
                let r = sheet.rect(x, y, w, h).fill(own(0xffffff), if round { 5 } else { 2 }).border(0x5f6368, 1);
                if ticked {
                    r.rect(2, 2, w - 6, h - 6).fill(0x0b57d0, if round { 3 } else { 1 });
                }
            }
            _ => {}
        }
    }
    let runs = || page.runs().iter().filter(|r| inside(r.y, 26));
    let count = runs().count();
    for r in runs() {
        let (x, y, w) = (r.x as i32, r.y - first, r.w as i32);
        let h = b.line_high(r.font());
        let on = r.act != 0 && r.act == b.focus;
        // for all to have their line there must be room for all the texts
        let extra = count * 3 < MOST_OBJECTS;
        if on && take(1) {
            sheet.rect(x - 2, y, w + 4, h).fill(0x0b57d0, 3);
        }
        let color = if on { own(0xffffff) } else { own(r.color()) };
        if r.underlined() && !on && extra && take(1) {
            sheet.rect(x, y + h - 3, w, 1).fill_opa(color, 120, 0);
        }
        if take(1) {
            sheet.label(x, y, w + 12, r.font() as u32, color, align::LEFT, page.text(r));
        }
        // there is no bold font: each letter once more, a pixel to the right
        if r.bold() && extra && take(1) {
            sheet.label(x + 1, y, w + 12, r.font() as u32, color, align::LEFT, page.text(r));
        }
    }
}

impl Browser {
    fn line_high(&self, font: u8) -> i32 {
        self.widths.high[font as usize & 3].max(10) as i32
    }
}

pub enum Bare {
    Back,
    /// Try it with encryption.
    Secure,
    Open,
}

/// Before a page without encryption.
pub fn warn(sys: &Sys, ui: Ui, to: &Address) -> Result<Bare, Quit> {
    let mut sel = 0;
    loop {
        let root = ui.page(tr("Connection is not secure", "З'єднання не захищене"), tr("Select", "Вибрати"), tr("Back", "Назад"));
        lock(root, 105, 54, 3, false);
        root.label(8, 98, 224, font::S16, INK, align::CENTER, to.host()).ellipsis(20);
        let text = tr(
            "This page is not encrypted.\nOthers on the way can read\nand change it. Do not type\npasswords or card numbers.",
            "Сторінка йде без шифрування.\nДорогою її можуть прочитати\nабо змінити. Не вводьте тут\nпаролів і номерів карток.",
        );
        root.label(12, 124, 216, font::S14, SOFT, align::CENTER, text);
        for (i, t) in [tr("Try the secure way", "Спробувати захищене"), tr("Open anyway", "Усе одно відкрити")].into_iter().enumerate() {
            let on = i == sel;
            let r = root.rect(14, 226 + i as i32 * 32, 212, 28).fill(if on { SEL } else { CARD }, 14);
            r.label(6, 5, 200, font::S14, if i == 1 && !on { RED } else { INK }, align::CENTER, t);
        }
        let Some(e) = sys.poll_event(u32::MAX) else { continue };
        match (e.kind, e.key) {
            (EV_QUIT, _) => return Err(Quit),
            (EV_KEY_DOWN, key::UP | key::DOWN) => sel ^= 1,
            (EV_KEY_DOWN, key::OK | key::SOFT_L) => return Ok(if sel == 0 { Bare::Secure } else { Bare::Open }),
            (EV_KEY_DOWN, key::SOFT_R | key::LEFT) => return Ok(Bare::Back),
            _ => {}
        }
    }
}

/// Choose one of `items`. `None` = back.
pub fn choose<T: Copy>(sys: &Sys, ui: Ui, title: &str, items: &[(T, &'static str)]) -> Result<Option<T>, Quit> {
    const HIGH: i32 = 26;
    let root = ui.page(title, tr("Select", "Вибрати"), tr("Back", "Назад"));
    let mut rows = [root; 10];
    let n = items.len().min(rows.len());
    for (i, (_, text)) in items[..n].iter().enumerate() {
        rows[i] = root.rect(8, 46 + i as i32 * HIGH, 224, HIGH - 2);
        rows[i].label(12, 3, 204, font::S14, INK, align::LEFT, text);
    }
    let mut sel = 0;
    loop {
        for (i, row) in rows[..n].iter().enumerate() {
            row.fill_opa(SEL, if i == sel { 255 } else { 0 }, 8);
        }
        let Some(e) = sys.poll_event(u32::MAX) else { continue };
        match (e.kind, e.key) {
            (EV_QUIT, _) => return Err(Quit),
            (EV_KEY_DOWN, key::UP) => sel = (sel + n - 1) % n,
            (EV_KEY_DOWN, key::DOWN) => sel = (sel + 1) % n,
            (EV_KEY_DOWN, key::SOFT_L | key::OK) => return Ok(Some(items[sel].0)),
            (EV_KEY_DOWN, key::SOFT_R | key::LEFT) => return Ok(None),
            _ => {}
        }
    }
}

/// Let the user write something into `to`, beginning with `old`. `wrong` says what is not right with it. `None` = back.
pub fn ask<'a>(sys: &Sys, ui: Ui, title: &str, old: &str, to: &'a mut [u8; LONGEST], wrong: &mut dyn FnMut(&str) -> Option<&'static str>) -> Result<Option<&'a str>, Quit> {
    let old = html::beginning(old, to);
    let mut len = old.len();
    sys.input_open(false);
    let root = ui.page(title, tr("Language", "Мова"), tr("Delete", "Стерти"));
    let layout = root.label(10, 48, 150, font::S12, SOFT, align::LEFT, "");
    let case = root.label(170, 48, 60, font::S12, ACCENT, align::RIGHT, "");
    let field = root.rect(8, 66, 224, 122).fill(CARD, 8).border(ACCENT, 1);
    let text = field.label(8, 7, 206, font::S16, INK, align::LEFT, "");
    let note = root.label(10, 196, 220, font::S14, GOLD, align::CENTER, "");
    root.label(10, 246, 220, font::S12, SOFT, align::CENTER, tr("OK: done. Right key: delete,\nagain when empty: back", "ОК - готово. Права клавіша стирає,\nу порожньому рядку - назад"));
    loop {
        let (now, letters, _) = sys.input_state();
        let mut b = [0; 32];
        let name = sys.input_name(now, &mut b).unwrap_or("");
        layout.set_text(name);
        let of = |en, uk| if name.starts_with("Укр") { uk } else { en };
        case.set_text(match letters {
            text_entry::CASE_LOWER => of("abc", "абв"),
            text_entry::CASE_UPPER => of("ABC", "АБВ"),
            text_entry::CASE_DIGITS => "123",
            _ => of("Abc", "Абв"),
        });
        // the end of a long text is what is being written
        let all = str::from_utf8(&to[..len]).unwrap_or("");
        let from = all.char_indices().rev().nth(110).map_or(0, |c| c.0);
        // an address has no spaces to break it at
        let mut shown = Line::new(format_args!("{}", if from > 0 { "..." } else { "" }));
        let mut row = shown.text().len();
        for c in all[from..].chars().chain(['_']) {
            let _ = write!(shown, "{c}");
            let long = ui.text_size(font::S16, &shown.text()[row..]).is_some_and(|s| s.0 > 200);
            if long || shown.text()[row..].contains(' ') && ui.text_size(font::S16, &shown.text()[row..]).is_some_and(|s| s.0 > 180) && c == ' ' {
                let _ = write!(shown, "\n");
                row = shown.text().len();
            }
        }
        text.set_text(shown.text());
        let k = loop {
            match sys.poll_event(u32::MAX) {
                Some(e) if e.kind == EV_QUIT => {
                    sys.input_open(false);
                    return Err(Quit);
                }
                Some(e) if e.kind == EV_KEY_DOWN => break e.key,
                _ => {}
            }
        };
        note.set_text("");
        if k == key::OK {
            if let Some(w) = wrong(all.trim()) {
                note.set_text(w);
                continue;
            }
            sys.input_open(false);
            return Ok(Some(str::from_utf8(&to[..len]).unwrap_or("").trim()));
        }
        let used = sys.input_key(if k == key::SOFT_L { key::LEFT } else { k }, to, &mut len);
        if used == text_entry::UNUSED && k == key::SOFT_R {
            return Ok(None);
        }
    }
}
