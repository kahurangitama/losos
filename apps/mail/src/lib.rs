//! E-mail over IMAP and SMTP: the inbox and the other mailboxes, reading, answering, writing. One account, one connection at a time, and
//! only while the app is open.
//!
//! `losos_mail` (in `core`) speaks the protocols, `post` keeps the mailbox, `letter` makes text of what comes; here are the screens.
#![cfg_attr(not(test), no_std)]

mod letter;
mod post;
mod view;
mod when;

use losos_mail::Buf;
use post::{advice, servers, Data, Fault, Post, Role, Wait, ITEMS, WRITE};
use sc_sdk::{key, ui::Ui, Sys, SysApi};
use view::{ask, choose, confirm, say, Lines, Pressed, Quit, Writing};

static mut UKRAINIAN: bool = false;
static mut DATA: Data = Data::new();
static mut LINES: Lines = Lines::new();

pub(crate) fn tr(en: &'static str, uk: &'static str) -> &'static str {
    // SAFETY: single-threaded, set once at the start.
    if unsafe { UKRAINIAN } { uk } else { en }
}
pub(crate) fn ukrainian() -> bool {
    // SAFETY: as above
    unsafe { UKRAINIAN }
}

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    // SAFETY: the OS passes its table, which outlives the app.
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let Some(ui) = sys.ui() else { return -1 };
    let wait = Wait::new();
    // SAFETY: single-threaded, `app_main` runs once per load: these are the only references.
    let (data, lines) = unsafe {
        UKRAINIAN = &sys.language()[..2] == b"uk";
        (&mut *(&raw mut DATA), &mut *(&raw mut LINES))
    };
    let mut app = App { sys, ui, post: Post::new(sys, &wait, data), lines, sel: 0 };
    let _ = app.run();
    app.post.close();
    app.post.data.account.secret.wipe();
    0
}

struct App<'a> {
    sys: Sys<'a>,
    ui: Ui,
    post: Post<'a>,
    lines: &'a mut Lines,
    /// The letter chosen in the list; the one after the last is "Older letters".
    sel: usize,
}

/// `Err`: the app is to end.
type Go<T> = Result<T, Quit>;

#[derive(Clone, Copy, PartialEq)]
enum Do {
    Refresh,
    Write,
    Folders,
    Seen,
    Star,
    Remove,
    Account,
    Answer,
}

impl App<'_> {
    fn run(&mut self) -> Go<()> {
        if self.post.load_account() {
            self.post.load_list();
            self.fetch(false)?;
        } else if !self.account(true)? {
            return Ok(());
        }
        loop {
            view::list(self.ui, &self.post, self.sel);
            match view::press(&self.sys)? {
                Pressed::Up => self.sel = self.sel.checked_sub(1).unwrap_or(self.rows().max(1) - 1),
                Pressed::Down => self.sel = if self.sel + 1 >= self.rows() { 0 } else { self.sel + 1 },
                Pressed::Key(key::OK) if self.sel < self.post.data.count => self.read()?,
                Pressed::Key(key::OK) if self.more() => self.fetch(true)?,
                Pressed::Key(key::OK) => self.fetch(false)?,
                Pressed::Key(key::SOFT_L) => self.options()?,
                Pressed::Key(key::CALL) => self.write()?,
                Pressed::Key(key::SOFT_R) if self.post.data.folder != 0 => {
                    self.post.data.folder = 0;
                    self.sel = 0;
                    self.post.load_list();
                    self.fetch(false)?;
                }
                Pressed::Key(key::SOFT_R) => return Ok(()),
                _ => {}
            }
        }
    }

    fn more(&self) -> bool {
        self.post.data.oldest > 1 && self.post.data.count > 0 && self.post.data.count < ITEMS
    }
    fn rows(&self) -> usize {
        self.post.data.count + self.more() as usize
    }

    /// Do something that needs the network, with a line at the bottom that tells how far it is. True if it was done.
    fn net(&mut self, what: impl FnOnce(&mut Post) -> Result<(), Fault>) -> Go<bool> {
        view::busy(self.ui, self.post.wait);
        let r = what(&mut self.post);
        self.post.wait.line.set(None);
        match r {
            Ok(()) => Ok(true),
            Err(Fault::Quit) => Err(Quit),
            Err(Fault::Stopped) => Ok(false),
            Err(f) => {
                let (title, text) = view::trouble(f);
                if f == Fault::Login {
                    if confirm(&self.sys, self.ui, title, text, tr("Account", "Акаунт"))? {
                        self.account(false)?;
                    }
                } else {
                    say(&self.sys, self.ui, title, text)?;
                }
                Ok(false)
            }
        }
    }

    fn fetch(&mut self, older: bool) -> Go<()> {
        view::list(self.ui, &self.post, self.sel);
        self.net(|p| p.list(older))?;
        self.sel = self.sel.min(self.rows().max(1) - 1);
        Ok(())
    }

    fn options(&mut self) -> Go<()> {
        let mut all = [(Do::Refresh, tr("Refresh", "Оновити")); 7];
        let mut n = 1;
        let mut add = |what, text| {
            all[n] = (what, text);
            n += 1;
        };
        add(Do::Write, tr("New letter", "Новий лист"));
        add(Do::Folders, tr("Mailboxes", "Папки"));
        if let Some(i) = self.post.data.items[..self.post.data.count].get(self.sel) {
            add(Do::Seen, if i.seen { tr("Mark as new", "Позначити новим") } else { tr("Mark as read", "Позначити прочитаним") });
            add(Do::Star, if i.flagged { tr("Remove the star", "Зняти зірочку") } else { tr("Star", "Додати зірочку") });
            add(Do::Remove, tr("Delete", "Видалити"));
        }
        add(Do::Account, tr("Account", "Акаунт"));
        let Some(what) = choose(&self.sys, self.ui, tr("Options", "Опції"), &all[..n])? else { return Ok(()) };
        view::list(self.ui, &self.post, self.sel);
        self.act(what, self.sel).map(|_| ())
    }

    /// True if the letter is not in the list any more.
    fn act(&mut self, what: Do, n: usize) -> Go<bool> {
        match what {
            Do::Refresh => self.fetch(false)?,
            Do::Write => self.write()?,
            Do::Folders => self.folders()?,
            Do::Seen => {
                let on = !self.post.data.items[n].seen;
                self.net(|p| p.mark(n, "\\Seen", on))?;
            }
            Do::Star => {
                let on = !self.post.data.items[n].flagged;
                self.net(|p| p.mark(n, "\\Flagged", on))?;
            }
            Do::Remove => {
                if confirm(&self.sys, self.ui, tr("Delete the letter?", "Видалити лист?"), tr("It goes to the trash.", "Він перейде в кошик."), tr("Delete", "Видалити"))? {
                    view::list(self.ui, &self.post, self.sel);
                    let done = self.net(|p| p.remove(n))?;
                    self.sel = self.sel.min(self.rows().max(1) - 1);
                    return Ok(done);
                }
            }
            Do::Account => {
                self.account(false)?;
            }
            Do::Answer => {
                self.post.answer(n);
                self.compose(Some(n))?;
            }
        }
        Ok(false)
    }

    fn folders(&mut self) -> Go<()> {
        if self.post.data.folder_count == 0 && !self.net(|p| p.folders())? {
            return Ok(());
        }
        let d = &*self.post.data;
        let Some(n) = view::pick(&self.sys, self.ui, tr("Mailboxes", "Папки"), d.folder_count, d.folder, &|i, to: &mut Buf<64>| {
            let f = &d.folders[i];
            to.clear();
            let _ = to.extend(f.role.title().unwrap_or(f.name.text().unwrap_or("")).as_bytes());
        })?
        else {
            return Ok(());
        };
        if n != self.post.data.folder {
            (self.post.data.folder, self.post.data.count, self.post.data.oldest, self.sel) = (n, 0, 0, 0);
            self.fetch(false)?;
        }
        Ok(())
    }

    // ---- reading

    fn read(&mut self) -> Go<()> {
        loop {
            let n = self.sel;
            view::list(self.ui, &self.post, n);
            if !self.net(|p| p.open(n))? {
                return Ok(());
            }
            self.lines.lay(self.ui, self.post.text());
            let mut top = 0;
            let other = loop {
                top = view::letter(self.ui, &self.post, self.lines, n, top);
                match view::press(&self.sys)? {
                    Pressed::Up => top = top.saturating_sub(4),
                    Pressed::Down => top += 4,
                    Pressed::Key(key::LEFT) if n > 0 => break n - 1,
                    Pressed::Key(key::RIGHT) if n + 1 < self.post.data.count => break n + 1,
                    Pressed::Key(key::OK | key::CALL) => {
                        self.act(Do::Answer, n)?;
                    }
                    Pressed::Key(key::SOFT_R) => return Ok(()),
                    Pressed::Key(key::SOFT_L) => {
                        let i = &self.post.data.items[n];
                        let all = [
                            (Do::Answer, tr("Answer", "Відповісти")),
                            (Do::Seen, tr("Mark as new", "Позначити новим")),
                            (Do::Star, if i.flagged { tr("Remove the star", "Зняти зірочку") } else { tr("Star", "Додати зірочку") }),
                            (Do::Remove, tr("Delete", "Видалити")),
                        ];
                        if let Some(what) = choose(&self.sys, self.ui, tr("Letter", "Лист"), &all)? {
                            view::letter(self.ui, &self.post, self.lines, n, top);
                            if self.act(what, n)? || what == Do::Seen {
                                return Ok(());
                            }
                        }
                    }
                    _ => {}
                }
            };
            self.sel = other;
        }
    }

    // ---- writing

    fn write(&mut self) -> Go<()> {
        if self.post.load_draft() && !confirm(&self.sys, self.ui, tr("There is a draft", "Є чернетка"), tr("Go on with it? Back begins a new letter.", "Продовжити її? «Назад» почне новий лист."), tr("Go on", "Продовжити"))? {
            self.post.drop_draft();
        }
        self.compose(None)
    }

    fn compose(&mut self, answered: Option<usize>) -> Go<()> {
        // of an answer only the text is missing
        let mut sel = if answered.is_some() { 2 } else { 0 };
        if sel == 2 {
            self.field(2)?;
        }
        loop {
            view::compose(self.ui, &self.post, sel);
            match view::press(&self.sys) {
                Err(q) => {
                    // a call, or the End key: the letter is kept
                    if !self.post.data.draft.is_empty() {
                        self.post.save_draft();
                    }
                    return Err(q);
                }
                Ok(Pressed::Up) => sel = (sel + 2) % 3,
                Ok(Pressed::Down) => sel = (sel + 1) % 3,
                Ok(Pressed::Key(key::OK)) => self.field(sel)?,
                Ok(Pressed::Key(key::SOFT_R)) => {
                    if self.post.data.draft.is_empty() {
                        self.post.drop_draft();
                    } else if self.post.save_draft() {
                        say(&self.sys, self.ui, tr("Kept as a draft", "Збережено як чернетку"), tr("New letter goes on with it.", "«Новий лист» продовжить її."))?;
                    }
                    return Ok(());
                }
                Ok(Pressed::Key(key::SOFT_L | key::CALL)) => {
                    if !address(self.post.data.draft.to.text().unwrap_or("")) {
                        say(&self.sys, self.ui, tr("To whom?", "Кому?"), tr("The address is missing or not right.", "Адреси немає або вона неправильна."))?;
                        sel = 0;
                        continue;
                    }
                    if self.post.data.draft.text().trim().is_empty() && !confirm(&self.sys, self.ui, tr("The letter is empty", "Лист порожній"), tr("Send it all the same?", "Усе одно надіслати?"), tr("Send", "Надіслати"))? {
                        continue;
                    }
                    view::compose(self.ui, &self.post, sel);
                    // whatever happens now, it is not lost
                    self.post.save_draft();
                    if self.net(|p| p.send())? {
                        if let Some(n) = answered {
                            // a mark on the server; without it the letter went out all the same
                            let _ = self.post.mark(n, "\\Answered", true);
                        }
                        say(&self.sys, self.ui, tr("Sent", "Надіслано"), "")?;
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
    }

    /// Write one field of the letter.
    fn field(&mut self, which: usize) -> Go<()> {
        let title = [tr("To", "Кому"), tr("Subject", "Тема"), tr("Letter", "Лист")][which];
        let d = &mut self.post.data.draft;
        let mut b = [0; WRITE];
        let old = match which {
            0 => d.to.as_slice(),
            1 => d.subject.as_slice(),
            _ => &d.body[..d.len],
        };
        b[..old.len()].copy_from_slice(old);
        let (len, room, how) = (old.len(), [80, 200, WRITE][which], [Writing::Address, Writing::Line, Writing::Letter][which]);
        let r = ask(&self.sys, self.ui, title, &mut b[..room], len, how);
        // what was written before a call came is kept too
        let (n, quit) = match r {
            Ok(Some(n)) => (n, false),
            Ok(None) => return Ok(()),
            Err((q, n)) => {
                let _: Quit = q;
                (n, true)
            }
        };
        let text = core::str::from_utf8(&b[..n]).unwrap_or("");
        match which {
            0 | 1 => {
                let t = text.trim().as_bytes();
                let _ = if which == 0 { d.to.clear(); d.to.extend(t) } else { d.subject.clear(); d.subject.extend(t) };
            }
            _ => {
                d.body[..n].copy_from_slice(text.as_bytes());
                d.len = n;
            }
        }
        if quit {
            self.post.save_draft();
            return Err(Quit);
        }
        Ok(())
    }

    // ---- the account

    /// True if there is one that works. `first`: there is none yet.
    fn account(&mut self, first: bool) -> Go<bool> {
        let mut sel = 0;
        let mut told = false;
        loop {
            view::account(self.ui, &self.post, sel, first);
            match view::press(&self.sys)? {
                Pressed::Up => sel = (sel + 3) % 4,
                Pressed::Down => sel = (sel + 1) % 4,
                Pressed::Key(key::SOFT_R) => return Ok(false),
                Pressed::Key(key::OK) => {
                    let a = &mut self.post.data.account;
                    let mut b = [0; 80];
                    let field = [a.address.as_slice(), a.secret.as_slice(), a.imap.as_slice(), a.smtp.as_slice()][sel];
                    let len = field.len();
                    b[..len].copy_from_slice(field);
                    let title = [tr("Your address", "Ваша адреса"), tr("Password", "Пароль"), "IMAP", "SMTP"][sel];
                    let r = ask(&self.sys, self.ui, title, &mut b[..if sel == 0 { 80 } else { 64 }], len, Writing::Address);
                    let n = match r {
                        Ok(Some(n)) => n,
                        Ok(None) => continue,
                        Err((q, _)) => {
                            b.fill(0);
                            return Err(q);
                        }
                    };
                    // passwords for apps are shown in groups, but have no spaces
                    let mut plain = Buf::<80>::new();
                    b[..n].iter().filter(|c| **c != b' ').for_each(|c| _ = plain.push(*c));
                    b.fill(0);
                    let a = &mut self.post.data.account;
                    let t = plain.as_slice();
                    match sel {
                        0 => {
                            a.address.clear();
                            let _ = a.address.extend(t);
                            servers(plain.text().unwrap_or(""), &mut a.imap, &mut a.smtp);
                        }
                        1 => {
                            a.secret.wipe();
                            let _ = a.secret.extend(t);
                        }
                        _ => {
                            let to = if sel == 2 { &mut a.imap } else { &mut a.smtp };
                            to.clear();
                            let _ = to.extend(t);
                        }
                    }
                    if let Some(text) = advice(self.post.data.account.address.text().unwrap_or("")).filter(|_| sel == 0 && !core::mem::replace(&mut told, true)) {
                        say(&self.sys, self.ui, tr("The password", "Пароль"), text)?;
                    }
                    plain.wipe();
                    sel = (sel + 1).min(1);
                }
                Pressed::Key(key::SOFT_L) => {
                    let a = &self.post.data.account;
                    if !address(a.address.text().unwrap_or("")) || a.secret.is_empty() || a.imap.is_empty() || a.smtp.is_empty() {
                        say(&self.sys, self.ui, tr("Something is missing", "Чогось бракує"), tr("Fill in the address and the password.", "Заповніть адресу й пароль."))?;
                        continue;
                    }
                    let d = &mut *self.post.data;
                    (d.folder, d.folder_count, d.count, self.sel) = (0, 0, 0, 0);
                    self.post.close();
                    // the list shows that name and password are right
                    view::busy(self.ui, self.post.wait);
                    let r = self.post.list(false);
                    self.post.wait.line.set(None);
                    match r {
                        Ok(()) => {
                            if !self.post.save_account() {
                                say(&self.sys, self.ui, tr("The password is not kept", "Пароль не збережено"), tr("It is asked for again next time.", "Наступного разу його треба буде ввести знову."))?;
                            }
                            return Ok(true);
                        }
                        Err(Fault::Quit) => return Err(Quit),
                        Err(Fault::Stopped) => {}
                        Err(f) => {
                            let (title, text) = view::trouble(f);
                            say(&self.sys, self.ui, title, text)?;
                        }
                    }
                }
                Pressed::Key(key::POUND) if !first => {
                    if confirm(&self.sys, self.ui, tr("Forget the account?", "Забути акаунт?"), tr("Address, password, list and draft are deleted from the phone. The letters stay on the server.", "Адресу, пароль, список і чернетку буде видалено з телефона. Листи лишаться на сервері."), tr("Forget", "Забути"))? {
                        self.post.forget_account();
                        return Err(Quit);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Good enough to be tried; the server knows better.
fn address(s: &str) -> bool {
    s.split_once('@').is_some_and(|(name, domain)| !name.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')) && s.bytes().all(|b| (33..127).contains(&b) && !b"<>()[],;:\\\"".contains(&b))
}

/// The title of the mailbox that is open.
pub(crate) fn mailbox<'a>(d: &'a Data) -> &'a str {
    if d.folder_count == 0 {
        return Role::Inbox.title().unwrap_or("");
    }
    let f = &d.folders[d.folder];
    f.role.title().unwrap_or(f.name.text().unwrap_or(""))
}
