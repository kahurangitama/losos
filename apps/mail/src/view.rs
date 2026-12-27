//! What is on the screen, and the keys.
use crate::{mailbox, post::{Fault, Item, Post, Wait}, tr, ukrainian, when};
use core::fmt::Write;
use losos_mail::Buf;
use sc_sdk::{key, net, text_entry, ui::{align, font, Obj, Ui}, Sys, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};

// Those of the system, which gives them the colours of the theme.
const INK: u32 = 0xf1f5f9;
const SOFT: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const SEL: u32 = 0x109590;
const CARD: u32 = 0x1a2938;
const GOLD: u32 = 0xffc83d;

/// The app is to end: the End key, or somebody calls.
#[derive(Debug)]
pub struct Quit;

pub enum Pressed {
    Up,
    Down,
    Key(u16),
}

/// The next key; Up and Down repeat while they are held.
pub fn press(sys: &Sys) -> Result<Pressed, Quit> {
    static mut HELD: Option<(u16, u32)> = None;
    // SAFETY: single-threaded.
    let held = unsafe { &mut *(&raw mut HELD) };
    loop {
        let wait = held.map_or(u32::MAX, |h| (h.1.wrapping_sub(sys.millis()) as i32).max(0) as u32);
        let k = match sys.poll_event(wait) {
            Some(e) if e.kind == EV_QUIT => {
                *held = None;
                return Err(Quit);
            }
            Some(e) if e.kind == EV_KEY_DOWN => {
                *held = matches!(e.key, key::UP | key::DOWN).then_some((e.key, sys.millis().wrapping_add(400)));
                e.key
            }
            Some(e) => {
                if e.kind == EV_KEY_UP {
                    *held = held.filter(|h| h.0 != e.key);
                }
                continue;
            }
            None => match held {
                Some(h) => {
                    h.1 = sys.millis().wrapping_add(90);
                    h.0
                }
                None => continue,
            },
        };
        return Ok(match k {
            key::UP => Pressed::Up,
            key::DOWN => Pressed::Down,
            k => Pressed::Key(k),
        });
    }
}

/// A long title is cut to the room beside `right`.
fn page(ui: Ui, title: &str, left: &str, ok: &str, right: &str) -> Obj {
    let root = ui.page(title, left, right);
    if !ok.is_empty() {
        let w = ui.text_size(font::S14, ok).map_or(70, |s| s.0) + 22;
        root.rect(120 - w / 2, 298, w, 20).fill(SEL, 10).label(0, 1, w, font::S14, INK, align::CENTER, ok).ellipsis(18);
    }
    root
}

const ROW: i32 = 42;
const ROWS: usize = 6;
const TOP: i32 = 44;

pub fn list(ui: Ui, p: &Post, sel: usize) {
    let d = &*p.data;
    let ok = if d.count == 0 { tr("Refresh", "Оновити") } else { tr("Open", "Відкрити") };
    let root = page(ui, mailbox(d), tr("Options", "Опції"), ok, if d.folder == 0 { tr("Exit", "Вийти") } else { tr("Back", "Назад") });
    let new = d.items[..d.count].iter().filter(|i| !i.seen).count();
    if new > 0 {
        let mut t = Buf::<24>::new();
        let _ = write!(t, "{} {}", tr("New:", "Нових:"), new);
        root.label(140, 24, 92, font::S12, ACCENT, align::RIGHT, t.text().unwrap_or(""));
    }
    if d.count == 0 {
        root.label(16, 140, 208, font::S14, SOFT, align::CENTER, tr("No letters here", "Листів немає"));
        return;
    }
    let rows = d.count + (d.oldest > 1 && d.count < crate::ITEMS) as usize;
    let first = sel.saturating_sub(ROWS / 2).min(rows.saturating_sub(ROWS));
    let now = p.now();
    for (k, n) in (first..rows).take(ROWS).enumerate() {
        let r = root.rect(4, TOP + k as i32 * ROW, 229, ROW - 2);
        if n == sel {
            r.fill(SEL, 8);
        }
        match d.items[..d.count].get(n) {
            Some(i) => row(r, i, now, n == sel),
            None => _ = r.label(8, 11, 212, font::S14, if n == sel { INK } else { ACCENT }, align::CENTER, tr("Older letters", "Старіші листи")),
        }
    }
    // how far down
    let high = ROWS as i32 * ROW;
    let bar = (high * ROWS as i32 / rows as i32).clamp(12, high);
    if rows > ROWS {
        root.rect(235, TOP + (high - bar) * first as i32 / (rows - ROWS) as i32, 3, bar).fill(SOFT, 1);
    }
}

fn row(r: Obj, i: &Item, now: i64, on: bool) {
    // the first letter of the name on its own colour
    const COLORS: [u32; 6] = [0x2f8cf0, 0x8b55e6, 0xe0447e, 0xd9822b, 0x2fa457, 0x2797a8];
    let name = i.name.text().unwrap_or("");
    let sum = i.from.as_slice().iter().fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(*b as u32));
    let a = r.rect(5, 6, 28, 28).fill(COLORS[sum as usize % COLORS.len()], 8);
    let mut one = Buf::<8>::new();
    if let Some(c) = name.chars().find(|c| c.is_alphanumeric()) {
        c.to_uppercase().for_each(|c| _ = one.write_char(c));
    }
    a.label(0, 4, 28, font::S16, 0xffffff, align::CENTER, one.text().unwrap_or("?"));
    if !i.seen {
        r.rect(28, 3, 9, 9).fill(if on { SEL } else { 0x0a1624 }, 5).rect(1, 1, 7, 7).fill(ACCENT, 4);
    }
    let mut t = Buf::new();
    when::short(i.at, now, ukrainian(), &mut t);
    let (ink, soft) = if i.seen && !on { (SOFT, SOFT) } else { (INK, if on { INK } else { SOFT }) };
    r.label(40, 2, 128, font::S14, ink, align::LEFT, name).ellipsis(18);
    r.label(168, 4, 57, font::S12, soft, align::RIGHT, t.text().unwrap_or(""));
    let subject = i.subject.text().unwrap_or("");
    let marks = [(i.answered, "« "), (i.flagged, "* ")];
    let mut x = 40;
    for (yes, sign) in marks {
        if yes {
            r.label(x, 20, 12, font::S14, GOLD, align::LEFT, sign);
            x += 12;
        }
    }
    r.label(x, 21, 224 - x, font::S12, soft, align::LEFT, if subject.is_empty() { tr("(no subject)", "(без теми)") } else { subject }).ellipsis(16);
}

/// The line that tells what the network does, over the page that is there.
pub fn busy(ui: Ui, wait: &Wait) {
    let r = ui.screen().rect(12, 262, 216, 28).fill(0x20242c, 14).border(ACCENT, 1);
    wait.line.set(Some(r.label(8, 5, 198, font::S12, INK, align::CENTER, tr("Connecting", "З'єднуюся"))));
    // the keys: only one is of use now
    ui.screen().rect(0, 296, 240, 24).fill(CARD, 0).label(120, 3, 112, font::S14, INK, align::RIGHT, tr("Stop", "Стоп"));
}

pub fn trouble(f: Fault) -> (&'static str, &'static str) {
    match f {
        Fault::Login => (tr("Name or password is wrong", "Неправильна адреса або пароль"), tr("Most providers want a password made for apps, and IMAP switched on in the settings of the mail.", "Більшість пошт вимагає окремий пароль для програм і ввімкнений IMAP у своїх налаштуваннях.")),
        Fault::Net(net::OFF) => (tr("Mobile internet is off", "Мобільний інтернет вимкнено"), tr("Turn it on in Settings, Mobile network.", "Увімкніть його в Налаштуваннях.")),
        Fault::Net(net::DATE) => (tr("The date is not set", "Не встановлено дату"), tr("Servers cannot be checked without it. Set the clock.", "Без неї не перевірити сервер. Поставте годинник.")),
        Fault::Net(net::UNTRUSTED) => (tr("The server is not proved", "Сервер не підтверджено"), tr("Its certificate is not good, so nothing was sent to it, the password neither.", "Його сертифікат недійсний, тому йому нічого не надіслано, пароль теж.")),
        Fault::Net(net::DENIED) => (tr("The internet is not allowed", "Інтернет не дозволено"), tr("Open Mail again and allow it.", "Відкрийте Пошту знову й дозвольте доступ.")),
        Fault::Net(net::UNSUPPORTED) => (tr("The system is too old", "Система застаріла"), tr("Mail needs LOSOS 0.9.7.", "Пошті потрібна LOSOS 0.9.7.")),
        Fault::Net(net::BAD_ADDRESS) => (tr("No such server", "Неправильна адреса сервера"), tr("Look at IMAP and SMTP in the account.", "Перевірте IMAP і SMTP в акаунті.")),
        Fault::Net(_) => (tr("No connection to the server", "Немає зв'язку із сервером"), tr("Try again. If it never works, look at IMAP and SMTP in the account.", "Спробуйте ще раз. Якщо не вийде, перевірте IMAP і SMTP в акаунті.")),
        Fault::Refused => (tr("The server refuses", "Сервер відмовив"), tr("Perhaps the address is wrong, or the letter is not there any more.", "Можливо, адреса неправильна або листа вже немає.")),
        Fault::Unsure => (tr("It may have been sent", "Можливо, лист надіслано"), tr("The connection broke at the end. Look into Sent before you send it again. It is kept as a draft.", "Зв'язок обірвався наприкінці. Перегляньте «Надіслані», перш ніж надсилати ще раз. Лист є в чернетці.")),
        Fault::Strange => (tr("The server is not understood", "Незрозуміла відповідь сервера"), tr("Try again.", "Спробуйте ще раз.")),
        Fault::Quit | Fault::Stopped => ("", ""),
    }
}

/// Something to be read before it goes on.
pub fn say(sys: &Sys, ui: Ui, title: &str, text: &str) -> Result<(), Quit> {
    question(ui, title, text, "OK", "");
    loop {
        if let Pressed::Key(key::OK | key::SOFT_L | key::SOFT_R) = press(sys)? {
            return Ok(());
        }
    }
}

pub fn confirm(sys: &Sys, ui: Ui, title: &str, text: &str, yes: &str) -> Result<bool, Quit> {
    question(ui, title, text, yes, tr("Back", "Назад"));
    loop {
        match press(sys)? {
            Pressed::Key(key::OK | key::SOFT_L) => return Ok(true),
            Pressed::Key(key::SOFT_R) => return Ok(false),
            _ => {}
        }
    }
}

fn question(ui: Ui, title: &str, text: &str, ok: &str, back: &str) {
    let root = page(ui, "", "", ok, back);
    let c = root.rect(10, 64, 220, 196).fill(CARD, 12);
    let mut b = [0; 400];
    let n = wrap(ui, font::S16, title, 196, &mut b);
    c.label(12, 18, 196, font::S16, INK, align::CENTER, core::str::from_utf8(&b[..n]).unwrap_or(""));
    let high = ui.text_size(font::S16, "Щ").map_or(20, |s| s.1) * (1 + b[..n].iter().filter(|b| **b == b'\n').count() as i32);
    let n = wrap(ui, font::S14, text, 196, &mut b);
    c.label(12, 30 + high, 196, font::S14, SOFT, align::CENTER, core::str::from_utf8(&b[..n]).unwrap_or(""));
}

/// `text` with line ends where it has to be broken.
fn wrap(ui: Ui, font: u32, text: &str, wide: i32, to: &mut [u8]) -> usize {
    let (mut n, mut line) = (0, 0);
    for word in text.split(' ') {
        let mut trial = Buf::<200>::new();
        let _ = trial.extend(&to[line..n]);
        let _ = trial.extend(b" ").and_then(|_| trial.extend(word.as_bytes()));
        let long = ui.text_size(font, trial.text().unwrap_or("").trim()).is_some_and(|s| s.0 > wide);
        if n + word.len() + 1 > to.len() {
            break;
        }
        if n > 0 {
            to[n] = if long { b'\n' } else { b' ' };
            n += 1;
            if long {
                line = n;
            }
        }
        to[n..n + word.len()].copy_from_slice(word.as_bytes());
        n += word.len();
    }
    n
}

pub fn choose<T: Copy>(sys: &Sys, ui: Ui, title: &str, items: &[(T, &'static str)]) -> Result<Option<T>, Quit> {
    let r = pick(sys, ui, title, items.len(), 0, &|i, to| {
        to.clear();
        let _ = to.extend(items[i].1.as_bytes());
    })?;
    Ok(r.map(|i| items[i].0))
}

/// Choose one of `count` rows.
pub fn pick(sys: &Sys, ui: Ui, title: &str, count: usize, now: usize, name: &dyn Fn(usize, &mut Buf<64>)) -> Result<Option<usize>, Quit> {
    const HIGH: i32 = 28;
    const FIT: usize = 9;
    let mut sel = now;
    loop {
        let root = page(ui, title, "", tr("Select", "Вибрати"), tr("Back", "Назад"));
        let first = sel.saturating_sub(FIT / 2).min(count.saturating_sub(FIT));
        for (k, i) in (first..count).take(FIT).enumerate() {
            let r = root.rect(4, TOP + k as i32 * HIGH, 232, HIGH - 2);
            if i == sel {
                r.fill(SEL, 8);
            }
            let mut t = Buf::new();
            name(i, &mut t);
            r.label(10, 4, 212, font::S14, INK, align::LEFT, t.text().unwrap_or("")).ellipsis(18);
        }
        match press(sys)? {
            Pressed::Up => sel = (sel + count - 1) % count,
            Pressed::Down => sel = (sel + 1) % count,
            Pressed::Key(key::OK | key::SOFT_L) => return Ok(Some(sel)),
            Pressed::Key(key::SOFT_R) => return Ok(None),
            _ => {}
        }
    }
}

// ---- reading

const LINES: usize = 2000;
const WIDE: i32 = 222;

/// Where the lines of the letter on the screen begin.
pub struct Lines {
    at: [u32; LINES + 1],
    count: usize,
    /// Width of the letters up to Cyrillic; 0 = not measured yet.
    wide: [u8; 0x530],
    high: i32,
}
impl Lines {
    pub const fn new() -> Self {
        Lines { at: [0; LINES + 1], count: 0, wide: [0; 0x530], high: 18 }
    }

    fn width(&mut self, ui: Ui, c: char) -> i32 {
        let measure = || ui.text_size(font::S14, c.encode_utf8(&mut [0; 4])).map_or(8, |s| s.0);
        match self.wide.get_mut(c as usize) {
            Some(w) => {
                if *w == 0 {
                    *w = measure().clamp(1, 255) as u8;
                }
                *w as i32
            }
            None => measure(),
        }
    }

    pub fn lay(&mut self, ui: Ui, text: &str) {
        self.high = ui.text_size(font::S14, "Щ").map_or(18, |s| s.1).max(12);
        self.wide = [0; 0x530]; // the size of the text may be another one
        (self.count, self.at[0]) = (0, 0);
        // the last place a line may be broken at, and the width up to there
        let (mut x, mut gap, mut gap_x) = (0, 0, 0);
        for (i, c) in text.char_indices() {
            if self.count == LINES {
                return;
            }
            if c == '\n' {
                self.count += 1;
                self.at[self.count] = i as u32 + 1;
                (x, gap) = (0, 0);
                continue;
            }
            x += self.width(ui, c);
            if x > WIDE && c != ' ' {
                self.count += 1;
                // a word longer than a line, such as an address, is cut
                let from = if gap > 0 { gap } else { i };
                self.at[self.count] = from as u32;
                x = if gap > 0 { x - gap_x } else { self.width(ui, c) };
                gap = 0;
            }
            if c == ' ' {
                (gap, gap_x) = (i + 1, x);
            }
        }
        self.count += 1;
        self.at[self.count.min(LINES)] = text.len() as u32;
    }

    fn line<'a>(&self, text: &'a str, n: usize) -> &'a str {
        text.get(self.at[n] as usize..self.at[n + 1] as usize).unwrap_or("").trim_end()
    }
}

/// Draw the letter from line `top` on; returns where it really begins.
pub fn letter(ui: Ui, p: &Post, lines: &Lines, n: usize, top: usize) -> usize {
    let i = &p.data.items[n];
    let root = page(ui, i.name.text().unwrap_or(""), tr("Options", "Опції"), tr("Answer", "Відповісти"), tr("Back", "Назад"));
    let (high, room) = (lines.high, 250);
    // the subject, whole if it is not too long, and the date scroll away with the text
    let subject = i.subject.text().unwrap_or("");
    let tall = (ui.text_size(font::S14, subject).map_or(0, |s| s.0) / (WIDE - 12)).clamp(0, 2) as usize;
    let head = tall + 4;
    let fit = (room / high) as usize;
    let extra = 1 + (p.data.files > 0) as usize + p.data.cut as usize;
    let all = head + lines.count + extra;
    let top = top.min(all.saturating_sub(fit));
    let mut date = Buf::new();
    when::long(i.at, &mut date);
    for k in 0..fit {
        let y = 44 + k as i32 * high;
        let at = top + k;
        let put = |font, color, text: &str| _ = root.label(9, y, WIDE + 6, font, color, align::LEFT, text).ellipsis(high);
        match at {
            0 => _ = root.label(9, y, WIDE + 4, font::S14, ACCENT, align::LEFT, subject).ellipsis(high * (tall as i32 + 1)),
            _ if at <= tall => {}
            _ if at == tall + 1 => put(font::S12, SOFT, i.from.text().unwrap_or("")),
            _ if at == tall + 2 => put(font::S12, SOFT, date.text().unwrap_or("")),
            _ if at == tall + 3 => _ = root.rect(9, y + high / 2, WIDE, 1).fill(SOFT, 0),
            _ if at - head < lines.count => {
                let t = lines.line(p.text(), at - head);
                if !t.is_empty() {
                    put(font::S14, if t.starts_with('>') { SOFT } else { INK }, t);
                }
            }
            _ if at - head == lines.count && lines.count <= 1 && p.text().is_empty() => put(font::S14, SOFT, tr("There is no text in it.", "У листі немає тексту.")),
            _ if at - head == lines.count + 1 && p.data.files > 0 => {
                let mut t = Buf::<240>::new();
                let _ = write!(t, "{} {}", tr("Files:", "Файли:"), p.data.names.text().ok().filter(|n| !n.is_empty()).unwrap_or("?"));
                put(font::S12, GOLD, t.text().unwrap_or(""));
            }
            _ if at + 1 == all && p.data.cut => put(font::S12, GOLD, tr("The rest is too long to show", "Решта задовга, щоб показати")),
            _ => {}
        }
    }
    if all > fit {
        let bar = (room * fit as i32 / all as i32).max(12);
        root.rect(236, 44 + (room - bar) * top as i32 / (all - fit) as i32, 3, bar).fill(SOFT, 1);
    }
    top
}

// ---- writing

fn fields(root: Obj, rows: &[(&str, &str)], sel: usize) {
    for (k, (name, value)) in rows.iter().enumerate() {
        let r = root.rect(4, TOP + k as i32 * 44, 232, 42);
        if k == sel {
            r.fill(SEL, 8);
        }
        r.label(10, 2, 212, font::S12, if k == sel { INK } else { SOFT }, align::LEFT, name);
        r.label(10, 18, 212, font::S14, INK, align::LEFT, if value.is_empty() { "—" } else { value }).ellipsis(18);
    }
}

pub fn compose(ui: Ui, p: &Post, sel: usize) {
    let d = &p.data.draft;
    let root = page(ui, tr("New letter", "Новий лист"), tr("Send", "Надіслати"), tr("Write", "Писати"), tr("Back", "Назад"));
    fields(root, &[(tr("To", "Кому"), d.to.text().unwrap_or("")), (tr("Subject", "Тема"), d.subject.text().unwrap_or(""))], sel);
    let r = root.rect(4, TOP + 88, 232, 160);
    if sel == 2 {
        r.fill(SEL, 8);
    }
    r.label(10, 2, 212, font::S12, if sel == 2 { INK } else { SOFT }, align::LEFT, tr("Letter", "Лист"));
    let mut b = [0; 400];
    let start = d.text().char_indices().nth(180).map_or(d.text(), |c| &d.text()[..c.0]);
    let n = wrap(ui, font::S14, start, 210, &mut b);
    r.label(10, 20, 214, font::S14, INK, align::LEFT, core::str::from_utf8(&b[..n]).unwrap_or("")).ellipsis(134);
}

pub fn account(ui: Ui, p: &Post, sel: usize, first: bool) {
    let a = &p.data.account;
    let root = page(ui, tr("Mail account", "Поштовий акаунт"), tr("Log in", "Увійти"), tr("Change", "Змінити"), if first { tr("Exit", "Вийти") } else { tr("Back", "Назад") });
    let dots = "****************";
    fields(
        root,
        &[
            (tr("Address", "Адреса"), a.address.text().unwrap_or("")),
            (tr("Password for apps", "Пароль для програм"), &dots[..a.secret.len().min(16)]),
            (tr("Letters come from (IMAP)", "Отримання (IMAP)"), a.imap.text().unwrap_or("")),
            (tr("Letters go to (SMTP)", "Надсилання (SMTP)"), a.smtp.text().unwrap_or("")),
        ],
        sel,
    );
    let note = if first { tr("Password: only in this phone, sealed", "Пароль зберігається зашифрованим") } else { tr("#: forget the account", "#: забути акаунт") };
    root.label(8, 232, 224, font::S12, SOFT, align::CENTER, note);
}

#[derive(Clone, Copy, PartialEq)]
pub enum Writing {
    /// English letters one by one, no capitals.
    Address,
    Line,
    /// Of several lines; the Call key begins a new one.
    Letter,
}

/// Let the user write into `to`, which has `len` bytes already. The new length; `Ok(None)` = back. With `Err` the length until then.
pub fn ask(sys: &Sys, ui: Ui, title: &str, to: &mut [u8], mut len: usize, how: Writing) -> Result<Option<usize>, (Quit, usize)> {
    let before = sys.input_state().0;
    if how == Writing::Address {
        // no dictionary knows addresses and passwords
        let english = (0..12).find(|&i| sys.input_name(i, &mut [0; 32]).is_some_and(|n| n.starts_with("English") && !n.ends_with("T9")));
        english.map(|i| sys.input_select(i));
    }
    sys.input_open(false);
    if how == Writing::Address {
        lower(sys, to, &mut len);
    }
    let r = write(sys, ui, title, to, &mut len, how);
    sys.input_open(false);
    if how == Writing::Address {
        sys.input_select(before);
    }
    match r {
        Ok(yes) => Ok(yes.then_some(len)),
        Err(q) => Err((q, len)),
    }
}

/// Small letters until the user wants others.
fn lower(sys: &Sys, to: &mut [u8], len: &mut usize) {
    for _ in 0..4 {
        if sys.input_state().1 != text_entry::CASE_LOWER {
            sys.input_key(key::POUND, to, len);
        }
    }
}

fn write(sys: &Sys, ui: Ui, title: &str, to: &mut [u8], len: &mut usize, how: Writing) -> Result<bool, Quit> {
    let root = page(ui, title, tr("Language", "Мова"), "OK", tr("Delete", "Стерти"));
    let layout = root.label(10, 44, 150, font::S12, SOFT, align::LEFT, "");
    let case = root.label(170, 44, 60, font::S12, ACCENT, align::RIGHT, "");
    let field = root.rect(8, 62, 224, 170).fill(CARD, 8).border(ACCENT, 1);
    let text = field.label(8, 6, 208, font::S16, INK, align::LEFT, "");
    let hint = match how {
        Writing::Address => tr("* is @, other signs are on key 1", "* - це @, інші знаки на клавіші 1"),
        Writing::Letter => tr("Call key: new line", "Клавіша виклику - новий рядок"),
        Writing::Line => "",
    };
    root.label(8, 240, 224, font::S12, SOFT, align::CENTER, hint);
    root.label(8, 258, 224, font::S12, SOFT, align::CENTER, tr("Right key deletes, when empty: back", "Права клавіша стирає або назад"));
    let high = ui.text_size(font::S16, "Щ").map_or(20, |s| s.1).max(12);
    let fit = (158 / high) as usize;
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
        let all = core::str::from_utf8(&to[..*len]).unwrap_or("");
        let from = all.char_indices().rev().nth(260).map_or(0, |c| c.0);
        let mut shown = [0; 700];
        let mut n = 0;
        // where the line began, and the last space in it
        let (mut line, mut gap) = (0, 0);
        for c in all[from..].chars().chain(['_']) {
            n += c.encode_utf8(&mut shown[n..]).len();
            if c == '\n' {
                (line, gap) = (n, 0);
                continue;
            }
            let row = core::str::from_utf8(&shown[line..n]).unwrap_or("");
            if ui.text_size(font::S16, row).is_some_and(|s| s.0 > 204) {
                if gap > line {
                    shown[gap - 1] = b'\n';
                    line = gap;
                } else {
                    let k = n - c.len_utf8();
                    shown.copy_within(k..n, k + 1);
                    shown[k] = b'\n';
                    (n, line) = (n + 1, k + 1);
                }
            }
            if c == ' ' {
                gap = n;
            }
        }
        let shown = core::str::from_utf8(&shown[..n]).unwrap_or("");
        // the last lines that fit
        let start = shown.rmatch_indices('\n').nth(fit - 1).map_or(0, |m| m.0 + 1);
        text.set_text(&shown[start..]);
        let k = loop {
            match sys.poll_event(u32::MAX) {
                Some(e) if e.kind == EV_QUIT => return Err(Quit),
                Some(e) if e.kind == EV_KEY_DOWN => break e.key,
                _ => {}
            }
        };
        match k {
            key::OK => return Ok(true),
            // the sign every address needs is the twelfth on its key
            key::STAR if how == Writing::Address && *len < to.len() => {
                sys.input_open(false);
                to[*len] = b'@';
                *len += 1;
                lower(sys, to, len);
                continue;
            }
            key::CALL if how == Writing::Letter && *len < to.len() => {
                // the word before it is done
                sys.input_open(false);
                to[*len] = b'\n';
                *len += 1;
                continue;
            }
            _ => {}
        }
        let used = sys.input_key(if k == key::SOFT_L { key::LEFT } else { k }, to, len);
        if used == text_entry::UNUSED && k == key::SOFT_R {
            return Ok(false);
        }
    }
}
