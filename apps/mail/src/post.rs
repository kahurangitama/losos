//! The mailbox: the account, the connection, the list, the letter that is open, and what of it is on the card.
use crate::{letter::{self, Text}, tr, when};
use core::cell::Cell;
use losos_mail::{imap::{Head, Imap}, mime, smtp::{Message, Smtp}, Buf, Error, Result, VerifiedTls};
use sc_sdk::{key, net, ui::Obj, Sys, EV_KEY_DOWN, EV_QUIT, SEALED};

pub const ITEMS: usize = 80;
/// Letters asked for at once.
pub const PAGE: u32 = 20;
pub const FOLDERS: usize = 24;
/// Of one letter: as it comes, and to be read.
const RAW: usize = 128 * 1024;
const PLAIN: usize = 48 * 1024;
const CHUNK: u32 = 8 * 1024;
/// The longest letter to write.
pub const WRITE: usize = 3000;
const ACCOUNT: &str = "/MAIL.ACC";
const INBOX: &str = "/MAIL.LST";
const DRAFT: &str = "/MAIL.DRF";
/// The server has this long for a word.
const PATIENCE_MS: u32 = 100_000;

#[derive(Clone)]
pub struct Item {
    pub uid: u32,
    pub seen: bool,
    pub flagged: bool,
    pub answered: bool,
    /// Local time, 0 = not known.
    pub at: i64,
    /// Whom to show and whom to answer.
    pub name: Buf<48>,
    pub from: Buf<80>,
    pub subject: Buf<120>,
}
impl Item {
    const NONE: Item = Item { uid: 0, seen: false, flagged: false, answered: false, at: 0, name: Buf::new(), from: Buf::new(), subject: Buf::new() };
}

/// What a mailbox is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    Inbox,
    Sent,
    Drafts,
    Junk,
    Trash,
    Starred,
    All,
    Other,
}
#[derive(Clone)]
pub struct Folder {
    pub role: Role,
    /// As the server calls it.
    pub raw: Buf<96>,
    pub name: Buf<64>,
}
impl Folder {
    const NONE: Folder = Folder { role: Role::Other, raw: Buf::new(), name: Buf::new() };
}

pub struct Account {
    pub address: Buf<80>,
    pub secret: Buf<64>,
    pub imap: Buf<64>,
    pub smtp: Buf<64>,
}

pub struct Draft {
    pub to: Buf<80>,
    pub subject: Buf<200>,
    pub body: [u8; WRITE],
    pub len: usize,
    /// The letter it answers.
    pub answers: Buf<200>,
}
impl Draft {
    pub fn clear(&mut self) {
        self.to.clear();
        self.subject.clear();
        self.answers.clear();
        self.len = 0;
    }
    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.body[..self.len]).unwrap_or("")
    }
    pub fn is_empty(&self) -> bool {
        self.to.is_empty() && self.subject.is_empty() && self.text().trim().is_empty()
    }
}

/// Why something did not work.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fault {
    /// The user stopped it.
    Stopped,
    Quit,
    /// `net::*`
    Net(i32),
    /// Name or password.
    Login,
    /// The address of the receiver, or the letter itself.
    Refused,
    /// Nobody knows whether the letter went out.
    Unsure,
    /// The server says something we do not understand.
    Strange,
}

/// What goes on while the network is waited for.
pub struct Wait {
    pub line: Cell<Option<Obj>>,
    fault: Cell<Option<Fault>>,
    step: Cell<u32>,
    pub kib: Cell<u32>,
}

/// The connection under the protocols.
struct Wire<'a> {
    sys: Sys<'a>,
    wait: &'a Wait,
}
impl Wire<'_> {
    fn pause(&self) -> Result<()> {
        let w = self.wait;
        let step = self.sys.net_step();
        if step != w.step.replace(step) {
            if let Some(l) = w.line.get() {
                l.set_text(step_text(step));
            }
        }
        if let Some(e) = self.sys.poll_event(15) {
            let why = match e.kind {
                EV_QUIT => Fault::Quit,
                EV_KEY_DOWN if matches!(e.key, key::SOFT_R | key::END) => Fault::Stopped,
                _ => return Ok(()),
            };
            self.sys.net_stop();
            w.fault.set(Some(why));
            return Err(Error::Closed);
        }
        Ok(())
    }
}
impl VerifiedTls for Wire<'_> {
    fn read(&mut self, out: &mut [u8]) -> Result<usize> {
        let from = self.sys.millis();
        loop {
            match self.sys.secure_recv(out) {
                Ok(0) if self.sys.millis().wrapping_sub(from) > PATIENCE_MS => {
                    self.sys.net_stop();
                    self.wait.fault.set(Some(Fault::Net(net::BROKEN)));
                    return Err(Error::Io);
                }
                Ok(0) => self.pause()?,
                Ok(n) => return Ok(n),
                Err(net::END) => return Ok(0),
                Err(e) => {
                    self.wait.fault.set(Some(Fault::Net(e)));
                    return Err(Error::Io);
                }
            }
        }
    }
    fn write_all(&mut self, mut data: &[u8]) -> Result<()> {
        let from = self.sys.millis();
        while !data.is_empty() {
            match self.sys.secure_send(data) {
                Ok(0) if self.sys.millis().wrapping_sub(from) > PATIENCE_MS => {
                    self.wait.fault.set(Some(Fault::Net(net::BROKEN)));
                    return Err(Error::Io);
                }
                Ok(0) => self.pause()?,
                Ok(n) => data = &data[n..],
                Err(e) => {
                    self.wait.fault.set(Some(Fault::Net(e)));
                    return Err(Error::Io);
                }
            }
        }
        Ok(())
    }
}

fn step_text(step: u32) -> &'static str {
    match step {
        net::STEP_ASKED | net::STEP_NETWORK => tr("Entering the mobile internet", "Заходжу в мобільний інтернет"),
        net::STEP_WAY => tr("Opening a connection", "Відкриваю з'єднання"),
        net::STEP_NAME => tr("Looking for the server", "Шукаю сервер"),
        net::STEP_CONNECT => tr("Calling the server", "З'єднуюся із сервером"),
        net::STEP_SECURE => tr("Checking the server", "Перевіряю сервер"),
        net::STEP_ANSWER | net::STEP_DATA => tr("Talking to the server", "Обмін із сервером"),
        _ => tr("Connecting", "З'єднуюся"),
    }
}

struct Session<'a> {
    imap: Imap<Wire<'a>>,
    /// The mailbox that is open.
    open: Option<usize>,
    can_move: bool,
}

pub struct Post<'a> {
    pub sys: Sys<'a>,
    pub wait: &'a Wait,
    session: Option<Session<'a>>,
    pub data: &'a mut Data,
}

/// The large part, which begins as zeroes.
pub struct Data {
    pub account: Account,
    pub items: [Item; ITEMS],
    pub count: usize,
    /// The number of the oldest letter in the list; 1 = there are no older ones.
    pub oldest: u32,
    pub total: u32,
    pub folders: [Folder; FOLDERS],
    pub folder_count: usize,
    pub folder: usize,
    raw: [u8; RAW],
    got: usize,
    pub text: [u8; PLAIN],
    pub len: usize,
    pub files: u16,
    pub names: Buf<160>,
    /// The letter is longer than what is shown.
    pub cut: bool,
    fields: Buf<2048>,
    pub draft: Draft,
}

fn set<const N: usize>(to: &mut Buf<N>, s: &str) {
    to.clear();
    for c in s.chars() {
        if to.extend(c.encode_utf8(&mut [0; 4]).as_bytes()).is_err() {
            return;
        }
    }
}

/// `"Name" <address>` in its two halves; one without a name is shown by its address.
fn person(field: &str, name: &mut Buf<48>, address: &mut Buf<80>) {
    let (n, a) = match field.rsplit_once('<') {
        Some((n, a)) => (n.trim().trim_matches('"').trim(), a.split('>').next().unwrap_or("").trim()),
        None => ("", field.trim()),
    };
    set(address, a);
    set(name, if n.is_empty() { a } else { n });
}

/// The names of mailboxes have their own alphabet: `&BBIEMQ-` (modified UTF-7).
pub fn folder_name(raw: &[u8], out: &mut Buf<64>) {
    out.clear();
    let mut put = |c: char| {
        let _ = out.extend(c.encode_utf8(&mut [0; 4]).as_bytes());
    };
    let mut rest = raw;
    while let Some((&b, tail)) = rest.split_first() {
        rest = tail;
        if b != b'&' {
            put(if (32..127).contains(&b) { b as char } else { '?' });
            continue;
        }
        let n = rest.iter().position(|&b| b == b'-').unwrap_or(rest.len());
        let (code, after) = (&rest[..n], rest.get(n + 1..).unwrap_or(&[]));
        rest = after;
        if code.is_empty() {
            put('&');
        }
        let (mut bits, mut have) = (0u32, 0);
        for &c in code {
            let v = match c {
                b'A'..=b'Z' => c - b'A',
                b'a'..=b'z' => c - b'a' + 26,
                b'0'..=b'9' => c - b'0' + 52,
                b'+' => 62,
                _ => 63,
            };
            (bits, have) = (bits << 6 | v as u32, have + 6);
            if have >= 16 {
                have -= 16;
                put(char::from_u32(bits >> have & 0xffff).unwrap_or('?'));
            }
        }
    }
}

fn role(marks: &[u8], raw: &[u8]) -> Role {
    let has = |w: &str| marks.windows(w.len()).any(|m| m.eq_ignore_ascii_case(w.as_bytes()));
    let named = |list: &[&str]| list.iter().any(|n| raw.eq_ignore_ascii_case(n.as_bytes()));
    match () {
        _ if named(&["INBOX"]) => Role::Inbox,
        _ if has("\\Sent") => Role::Sent,
        _ if has("\\Drafts") => Role::Drafts,
        _ if has("\\Junk") || has("\\Spam") => Role::Junk,
        _ if has("\\Trash") => Role::Trash,
        _ if has("\\Flagged") || has("\\Starred") => Role::Starred,
        _ if has("\\All") || has("\\Important") => Role::All,
        _ if named(&["Sent", "Sent Messages", "Sent Items"]) => Role::Sent,
        _ if named(&["Drafts"]) => Role::Drafts,
        _ if named(&["Trash", "Deleted Messages", "Deleted Items"]) => Role::Trash,
        _ if named(&["Junk", "Spam"]) => Role::Junk,
        _ => Role::Other,
    }
}

impl Role {
    pub fn title(self) -> Option<&'static str> {
        Some(match self {
            Role::Inbox => tr("Inbox", "Вхідні"),
            Role::Sent => tr("Sent", "Надіслані"),
            Role::Drafts => tr("Drafts", "Чернетки"),
            Role::Junk => tr("Spam", "Спам"),
            Role::Trash => tr("Trash", "Кошик"),
            Role::Starred => tr("Starred", "Із зірочкою"),
            Role::All => tr("All letters", "Уся пошта"),
            Role::Other => return None,
        })
    }
}

/// The servers of an address, where they are not simply `imap.` and `smtp.` of its domain.
pub fn servers(address: &str, imap: &mut Buf<64>, smtp: &mut Buf<64>) {
    let domain = address.rsplit_once('@').map_or("", |a| a.1);
    let is = |list: &[&str]| list.iter().any(|d| domain.eq_ignore_ascii_case(d));
    let (i, s) = match () {
        _ if is(&["gmail.com", "googlemail.com"]) => ("imap.gmail.com", "smtp.gmail.com"),
        _ if is(&["ukr.net"]) => ("imap.ukr.net", "smtp.ukr.net"),
        _ if is(&["icloud.com", "me.com", "mac.com"]) => ("imap.mail.me.com", "smtp.mail.me.com"),
        _ if domain.starts_with("yahoo.") || is(&["ymail.com"]) => ("imap.mail.yahoo.com", "smtp.mail.yahoo.com"),
        _ if is(&["zoho.com", "zohomail.com"]) => ("imap.zoho.com", "smtp.zoho.com"),
        _ if is(&["zoho.eu", "zohomail.eu"]) => ("imap.zoho.eu", "smtp.zoho.eu"),
        _ if is(&["fastmail.com", "fastmail.fm"]) => ("imap.fastmail.com", "smtp.fastmail.com"),
        _ => {
            for (to, begin) in [(imap, "imap."), (smtp, "smtp.")] {
                to.clear();
                if !domain.is_empty() {
                    let _ = to.extend(begin.as_bytes()).and_then(|_| to.extend(domain.as_bytes()));
                }
            }
            return;
        }
    };
    set(imap, i);
    set(smtp, s);
}

/// What the user of this server has to know before the password.
pub fn advice(address: &str) -> Option<&'static str> {
    let domain = address.rsplit_once('@').map_or("", |a| a.1);
    let is = |list: &[&str]| list.iter().any(|d| domain.eq_ignore_ascii_case(d));
    if is(&["outlook.com", "hotmail.com", "live.com", "msn.com"]) {
        Some(tr("Microsoft lets no program in with a password. This address will not work.", "Microsoft не пускає програми за паролем. Ця адреса не працюватиме."))
    } else if is(&["icloud.com", "me.com", "mac.com"]) {
        Some(tr("Needed is an app password from account.apple.com. Letters come, but cannot be sent: Apple takes them only in a way this phone does not know.", "Потрібен пароль для програм з account.apple.com. Листи приходитимуть, але надіслати не вийде: Apple приймає їх способом, якого телефон не знає."))
    } else if is(&["gmail.com", "googlemail.com", "ukr.net"]) || domain.starts_with("yahoo.") {
        Some(tr("Needed is an app password, made in the settings of the mail on its site, not the usual one.", "Потрібен окремий пароль для програм: його створюють у налаштуваннях пошти на її сайті. Звичайний не підійде."))
    } else {
        None
    }
}

impl<'a> Post<'a> {
    pub fn new(sys: Sys<'a>, wait: &'a Wait, data: &'a mut Data) -> Self {
        Post { sys, wait, session: None, data }
    }

    /// Local time in seconds since 1970, 0 = the clock is not set.
    pub fn now(&self) -> i64 {
        self.sys.ui().and_then(|u| u.wall_seconds()).map_or(0, |s| s + 946_684_800)
    }

    // ---- the account

    pub fn load_account(&mut self) -> bool {
        let mut b = [0; 1 + 4 * 81 + SEALED];
        let n = self.sys.read_file(ACCOUNT, 0, &mut b).unwrap_or(0);
        let a = &mut self.data.account;
        a.secret.wipe();
        let mut at = 1;
        if n == 0 || b[0] != 1 {
            return false;
        }
        for i in 0..4 {
            let len = b.get(at).copied().unwrap_or(0) as usize;
            let Some(part) = b.get_mut(at + 1..at + 1 + len) else { return false };
            at += 1 + len;
            if i == 3 {
                let Some(n) = self.sys.unseal(part) else { continue };
                let _ = a.secret.extend(&part[..n]);
                part.fill(0);
                continue;
            }
            let s = core::str::from_utf8(part).unwrap_or("");
            match i {
                0 => set(&mut a.address, s),
                1 => set(&mut a.imap, s),
                _ => set(&mut a.smtp, s),
            }
        }
        !a.address.is_empty() && !a.secret.is_empty()
    }

    /// False: the card does not take it, or the system cannot keep a secret; the password is asked for again next time then.
    pub fn save_account(&mut self) -> bool {
        let a = &self.data.account;
        let mut secret = [0; 64 + SEALED];
        let n = a.secret.len();
        secret[..n].copy_from_slice(a.secret.as_slice());
        let sealed = self.sys.seal(&mut secret, n);
        if sealed.is_none() {
            secret.fill(0);
        }
        let mut b = [0; 1 + 4 * 81 + SEALED];
        b[0] = 1;
        let mut at = 1;
        for part in [a.address.as_slice(), a.imap.as_slice(), a.smtp.as_slice(), &secret[..sealed.unwrap_or(0)]] {
            b[at] = part.len() as u8;
            b[at + 1..at + 1 + part.len()].copy_from_slice(part);
            at += 1 + part.len();
        }
        self.sys.write_file(ACCOUNT, &b[..at]) && sealed.is_some()
    }

    pub fn forget_account(&mut self) {
        self.close();
        for f in [ACCOUNT, INBOX, DRAFT] {
            self.sys.remove_file(f);
        }
        let d = &mut *self.data;
        d.account.secret.wipe();
        d.account.address.clear();
        (d.count, d.folder_count, d.folder) = (0, 0, 0);
        d.draft.clear();
    }

    // ---- the connection

    pub fn close(&mut self) {
        self.session = None;
        self.sys.net_stop();
    }

    fn fault(&self, e: Error) -> Fault {
        match (self.wait.fault.take(), e) {
            (Some(f), _) => f,
            (_, Error::Closed | Error::Io) => Fault::Net(net::BROKEN),
            (_, Error::UncertainDelivery) => Fault::Unsure,
            (_, Error::Rejected | Error::Missing) => Fault::Refused,
            _ => Fault::Strange,
        }
    }

    fn connect(&self, host: &str, port: u16) -> core::result::Result<Wire<'a>, Fault> {
        self.wait.fault.set(None);
        self.wait.step.set(u32::MAX);
        self.sys.secure_open(host, port).map_err(Fault::Net)?;
        Ok(Wire { sys: self.sys, wait: self.wait })
    }

    fn log_in(&mut self) -> core::result::Result<(), Fault> {
        self.close();
        let mut host = Buf::<64>::new();
        set(&mut host, self.data.account.imap.text().unwrap_or(""));
        let wire = self.connect(host.text().unwrap_or(""), 993)?;
        let mut imap = Imap::connect(wire).map_err(|e| self.fault(e))?;
        let a = &self.data.account;
        if let Err(e) = imap.login(a.address.text().unwrap_or(""), a.secret.text().unwrap_or("")) {
            return Err(if e == Error::Rejected { Fault::Login } else { self.fault(e) });
        }
        let mut caps = Buf::<900>::new();
        imap.capability(&mut caps).map_err(|e| self.fault(e))?;
        let can_move = caps.as_slice().split(|b| *b == b' ').any(|w| w.eq_ignore_ascii_case(b"MOVE"));
        self.session = Some(Session { imap, open: None, can_move });
        Ok(())
    }

    /// Do `what` in the mailbox that is open. A connection the server has given up meanwhile is made anew, once.
    fn with<T>(&mut self, mut what: impl FnMut(&mut Imap<Wire<'a>>, &mut Data, bool) -> Result<T>) -> core::result::Result<T, Fault> {
        let mut fresh = self.session.is_none();
        loop {
            if self.session.is_none() {
                self.log_in()?;
            }
            self.wait.fault.set(None);
            let d = &mut *self.data;
            let Some(s) = &mut self.session else { return Err(Fault::Strange) };
            let r = (|| {
                if s.open != Some(d.folder) {
                    s.open = None;
                    let raw = if d.folder_count == 0 { "INBOX" } else { d.folders[d.folder].raw.text()? };
                    d.total = s.imap.select(raw)?.exists;
                    s.open = Some(d.folder);
                }
                what(&mut s.imap, d, s.can_move)
            })();
            let e = match r {
                Ok(v) => return Ok(v),
                Err(e) => e,
            };
            let f = self.fault(e);
            if matches!(e, Error::Rejected | Error::Missing) {
                return Err(f);
            }
            self.close();
            if fresh || !matches!(f, Fault::Net(net::BROKEN)) {
                return Err(f);
            }
            fresh = true;
        }
    }

    // ---- mailboxes

    pub fn folders(&mut self) -> core::result::Result<(), Fault> {
        self.with(|imap, d, _| {
            let (mut n, list) = (0, &mut d.folders);
            imap.list(&mut |marks: &[u8], raw: &[u8]| {
                let has = |w: &str| marks.windows(w.len()).any(|m| m.eq_ignore_ascii_case(w.as_bytes()));
                if has("\\Noselect") || n == FOLDERS {
                    return;
                }
                let f = &mut list[n];
                f.raw.clear();
                if f.raw.extend(raw).is_ok() {
                    f.role = role(marks, raw);
                    folder_name(raw, &mut f.name);
                    n += 1;
                }
            })?;
            // the usual ones first
            list[..n].sort_unstable_by_key(|f| f.role as u8);
            d.folder_count = n;
            d.folder = 0;
            Ok(())
        })?;
        if let Some(s) = &mut self.session {
            s.open = None;
        }
        Ok(())
    }

    /// The newest letters. `older`: those before the ones in the list, behind them.
    pub fn list(&mut self, older: bool) -> core::result::Result<(), Fault> {
        if !older {
            if let Some(s) = &mut self.session {
                s.open = None; // asked again: how many letters are there now?
            }
        }
        self.with(|imap, d, _| {
            if !older {
                (d.count, d.oldest) = (0, d.total + 1);
            }
            if d.oldest <= 1 || d.count == ITEMS {
                return Ok(());
            }
            let last = d.oldest - 1;
            let first = last.saturating_sub(PAGE - 1).max(1);
            let from = d.count;
            let Data { items, count, .. } = d;
            imap.heads(first, last, &mut |h: &Head, fields: &[u8]| {
                if h.deleted || h.uid == 0 || *count == ITEMS {
                    return;
                }
                read_item(h, fields, &mut items[*count]);
                *count += 1;
            })?;
            // they come with the oldest first
            items[from..*count].sort_unstable_by_key(|i| core::cmp::Reverse(i.uid));
            d.oldest = first;
            Ok(())
        })?;
        if self.data.folder == 0 && !older {
            self.save_list();
        }
        Ok(())
    }

    /// The first letters of the inbox are there before the network is.
    fn save_list(&mut self) {
        let d = &mut *self.data;
        let mut at = 8;
        d.raw[..4].copy_from_slice(b"LML1");
        d.raw[4..8].copy_from_slice(&d.oldest.to_le_bytes());
        for i in &d.items[..d.count.min(PAGE as usize)] {
            d.raw[at..at + 4].copy_from_slice(&i.uid.to_le_bytes());
            d.raw[at + 4..at + 8].copy_from_slice(&(i.seen as u32 | (i.flagged as u32) << 1 | (i.answered as u32) << 2).to_le_bytes());
            d.raw[at + 8..at + 16].copy_from_slice(&i.at.to_le_bytes());
            at += 16;
            for s in [i.name.as_slice(), i.from.as_slice(), i.subject.as_slice()] {
                d.raw[at] = s.len() as u8;
                d.raw[at + 1..at + 1 + s.len()].copy_from_slice(s);
                at += 1 + s.len();
            }
        }
        self.sys.write_file(INBOX, &d.raw[..at]);
    }

    pub fn load_list(&mut self) {
        let d = &mut *self.data;
        d.count = 0;
        let n = self.sys.read_file(INBOX, 0, &mut d.raw[..16 * 1024]).unwrap_or(0);
        let Some(mut b) = d.raw[..n].strip_prefix(b"LML1").and_then(|b| b.split_at_checked(4)) else { return };
        d.oldest = u32::from_le_bytes(b.0.try_into().unwrap_or([0; 4]));
        while let (Some((head, mut rest)), true) = (b.1.split_at_checked(16), d.count < PAGE as usize) {
            let i = &mut d.items[d.count];
            let flags = head[4];
            i.uid = u32::from_le_bytes(head[..4].try_into().unwrap_or([0; 4]));
            (i.seen, i.flagged, i.answered) = (flags & 1 != 0, flags & 2 != 0, flags & 4 != 0);
            i.at = i64::from_le_bytes(head[8..16].try_into().unwrap_or([0; 8]));
            for k in 0..3 {
                let Some((s, left)) = rest.split_first().and_then(|(&n, r)| r.split_at_checked(n as usize)) else { return };
                rest = left;
                let s = core::str::from_utf8(s).unwrap_or("");
                match k {
                    0 => set(&mut i.name, s),
                    1 => set(&mut i.from, s),
                    _ => set(&mut i.subject, s),
                }
            }
            d.count += 1;
            b.1 = rest;
        }
    }

    // ---- a letter

    /// Fetch what is to be read of letter `n` of the list.
    pub fn open(&mut self, n: usize) -> core::result::Result<(), Fault> {
        let uid = self.data.items[n].uid;
        (self.data.len, self.data.got, self.data.files, self.data.cut) = (0, 0, 0, false);
        self.data.names.clear();
        self.wait.kib.set(0);
        let seen = self.data.items[n].seen;
        let wait = self.wait;
        self.with(|imap, d, _| {
            d.got = 0;
            loop {
                let (from, room) = (d.got, (RAW - d.got) as u32);
                let want = CHUNK.min(room);
                let Data { raw, got, fields, .. } = d;
                let came = imap.text(uid, from as u32, want, fields, &mut |b| {
                    let n = b.len().min(RAW - *got);
                    raw[*got..*got + n].copy_from_slice(&b[..n]);
                    *got += n;
                    wait.kib.set(*got as u32 / 1024);
                    Ok(())
                })?;
                let whole = came < want;
                let mut out = Text::new(&mut d.text);
                d.names.clear();
                let f = letter::read(d.fields.as_slice(), &d.raw[..d.got], whole || d.got == RAW, &mut out, &mut d.names);
                d.cut = out.full || d.got == RAW && !whole;
                d.len = out.len;
                d.files = f.files;
                if f.done || whole || d.got == RAW {
                    break;
                }
            }
            if !seen {
                imap.flag(uid, "\\Seen", true)?;
            }
            Ok(())
        })?;
        if !seen {
            self.data.items[n].seen = true;
            self.keep();
        }
        Ok(())
    }

    /// The list on the card as it is now.
    fn keep(&mut self) {
        if self.data.folder == 0 {
            self.save_list();
        }
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.data.text[..self.data.len]).unwrap_or("")
    }

    /// A field of the letter that is open.
    fn field<const N: usize>(&self, name: &[u8], to: &mut Buf<N>) -> bool {
        mime::header(self.data.fields.as_slice(), name, to) == Ok(true)
    }

    pub fn mark(&mut self, n: usize, flag: &'static str, on: bool) -> core::result::Result<(), Fault> {
        let uid = self.data.items[n].uid;
        self.with(|imap, _, _| imap.flag(uid, flag, on))?;
        let i = &mut self.data.items[n];
        match flag {
            "\\Seen" => i.seen = on,
            "\\Flagged" => i.flagged = on,
            _ => i.answered = on,
        }
        self.keep();
        Ok(())
    }

    /// To the trash. `Err(Refused)`: the server has none, or does not take it.
    pub fn remove(&mut self, n: usize) -> core::result::Result<(), Fault> {
        if self.data.folder_count == 0 {
            self.folders()?;
        }
        let d = &*self.data;
        let trash = d.folders[..d.folder_count].iter().position(|f| f.role == Role::Trash).ok_or(Fault::Refused)?;
        if trash == d.folder {
            return Err(Fault::Refused);
        }
        let uid = d.items[n].uid;
        self.with(|imap, d, can_move| {
            let to = d.folders[trash].raw.clone();
            imap.move_to(uid, to.text()?, can_move)
        })?;
        let d = &mut *self.data;
        d.items[n..d.count].rotate_left(1);
        d.count -= 1;
        self.keep();
        Ok(())
    }

    // ---- writing

    /// Begin an answer to letter `n`, which is open.
    pub fn answer(&mut self, n: usize) {
        let mut id = Buf::<200>::new();
        if !self.field(b"Message-ID", &mut id) {
            id.clear();
        }
        let mut reply = Buf::<200>::new();
        let other = self.field(b"Reply-To", &mut reply);
        let d = &mut *self.data;
        d.draft.clear();
        d.draft.answers = id;
        let i = &d.items[n];
        let mut to = i.from.clone();
        if other {
            person(reply.text().unwrap_or(""), &mut Buf::new(), &mut to);
        }
        d.draft.to = to;
        let s = i.subject.text().unwrap_or("");
        let again = s.get(..3).is_some_and(|b| b.eq_ignore_ascii_case("re:"));
        let _ = if again { Ok(()) } else { d.draft.subject.extend(b"Re: ") }.and_then(|_| d.draft.subject.extend(s.as_bytes()));
    }

    pub fn load_draft(&mut self) -> bool {
        let d = &mut *self.data;
        d.draft.clear();
        let n = self.sys.read_file(DRAFT, 0, &mut d.raw[..WRITE + 1000]).unwrap_or(0);
        let mut rest = &d.raw[..n];
        for k in 0..3 {
            let Some((s, left)) = rest.split_first().and_then(|(&n, r)| r.split_at_checked(n as usize)) else { return false };
            rest = left;
            let s = core::str::from_utf8(s).unwrap_or("");
            match k {
                0 => set(&mut d.draft.to, s),
                1 => set(&mut d.draft.subject, s),
                _ => set(&mut d.draft.answers, s),
            }
        }
        let n = rest.len().min(WRITE);
        d.draft.body[..n].copy_from_slice(&rest[..n]);
        d.draft.len = core::str::from_utf8(&rest[..n]).map_or_else(|e| e.valid_up_to(), |_| n);
        !d.draft.is_empty()
    }

    /// True if it is on the card.
    pub fn save_draft(&mut self) -> bool {
        let d = &mut *self.data;
        let mut at = 0;
        for s in [d.draft.to.as_slice(), d.draft.subject.as_slice(), d.draft.answers.as_slice()] {
            d.raw[at] = s.len() as u8;
            d.raw[at + 1..at + 1 + s.len()].copy_from_slice(s);
            at += 1 + s.len();
        }
        d.raw[at..at + d.draft.len].copy_from_slice(&d.draft.body[..d.draft.len]);
        self.sys.write_file(DRAFT, &d.raw[..at + d.draft.len])
    }

    pub fn drop_draft(&mut self) {
        self.data.draft.clear();
        self.sys.remove_file(DRAFT);
    }

    /// Send the draft. Only one that surely went out is dropped.
    pub fn send(&mut self) -> core::result::Result<(), Fault> {
        use core::fmt::Write;
        let now = self.now();
        if now == 0 {
            return Err(Fault::Net(net::DATE));
        }
        self.close();
        let mut date = Buf::<40>::new();
        when::header(now, &mut date);
        // nobody else has made this number
        let mut chance = [0; SEALED];
        let _ = self.sys.seal(&mut chance, 0);
        let a = &self.data.account;
        let (address, secret) = (a.address.text().unwrap_or(""), a.secret.text().unwrap_or(""));
        let mut id = Buf::<120>::new();
        let _ = write!(id, "<{:x}.{:x}.", now, self.sys.millis());
        chance[..8].iter().for_each(|b| _ = write!(id, "{b:02x}"));
        let _ = write!(id, "@{}>", address.rsplit_once('@').map_or("phone", |a| a.1));

        let wire = self.connect(a.smtp.text().unwrap_or(""), 465)?;
        let mut smtp = Smtp::connect(wire, "phone.local").map_err(|e| self.fault(e))?;
        smtp.auth_plain(address, secret).map_err(|e| if e == Error::Rejected { Fault::Login } else { self.fault(e) })?;
        let d = &self.data.draft;
        let r = smtp.send(&Message {
            from: address,
            to: d.to.text().unwrap_or(""),
            subject: d.subject.text().unwrap_or(""),
            date: date.text().unwrap_or(""),
            message_id: id.text().unwrap_or(""),
            body: d.text(),
            answers: d.answers.text().unwrap_or(""),
        });
        let r = r.map_err(|e| self.fault(e).or_unsure(e));
        self.close();
        r?;
        self.drop_draft();
        Ok(())
    }
}

impl Fault {
    /// Whatever broke the connection: once the letter was handed over, that it may have gone out is what counts.
    fn or_unsure(self, e: Error) -> Self {
        if e == Error::UncertainDelivery { Fault::Unsure } else { self }
    }
}

fn read_item(h: &Head, fields: &[u8], to: &mut Item) {
    *to = Item { uid: h.uid, seen: h.seen, flagged: h.flagged, answered: h.answered, ..Item::NONE };
    let (mut raw, mut plain) = (Buf::<1024>::new(), Buf::<300>::new());
    // a field that is too long keeps its beginning
    let _ = mime::header(fields, b"From", &mut raw);
    mime::decode_words(raw.as_slice(), &mut plain);
    person(plain.text().unwrap_or(""), &mut to.name, &mut to.from);
    let _ = mime::header(fields, b"Subject", &mut raw);
    mime::decode_words(raw.as_slice(), &mut to.subject);
    let _ = mime::header(fields, b"Date", &mut raw);
    let at = when::parse(raw.text().unwrap_or(""));
    to.at = if at == 0 { 0 } else { when::local(at) };
}

impl Data {
    pub const fn new() -> Self {
        Data {
            account: Account { address: Buf::new(), secret: Buf::new(), imap: Buf::new(), smtp: Buf::new() },
            items: [Item::NONE; ITEMS],
            count: 0,
            oldest: 0,
            total: 0,
            folders: [Folder::NONE; FOLDERS],
            folder_count: 0,
            folder: 0,
            raw: [0; RAW],
            got: 0,
            text: [0; PLAIN],
            len: 0,
            files: 0,
            names: Buf::new(),
            cut: false,
            fields: Buf::new(),
            draft: Draft { to: Buf::new(), subject: Buf::new(), body: [0; WRITE], len: 0, answers: Buf::new() },
        }
    }
}
impl Wait {
    pub const fn new() -> Self {
        Wait { line: Cell::new(None), fault: Cell::new(None), step: Cell::new(0), kib: Cell::new(0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_and_servers() {
        let (mut n, mut a) = (Buf::new(), Buf::new());
        for (field, name, address) in [("\"Іван П.\" <i@p.ua>", "Іван П.", "i@p.ua"), ("i@p.ua", "i@p.ua", "i@p.ua"), ("<i@p.ua>", "i@p.ua", "i@p.ua"), ("", "", "")] {
            person(field, &mut n, &mut a);
            assert_eq!((n.text(), a.text()), (Ok(name), Ok(address)));
        }
        let (mut i, mut s) = (Buf::new(), Buf::new());
        servers("me@gmail.com", &mut i, &mut s);
        assert_eq!((i.text(), s.text()), (Ok("imap.gmail.com"), Ok("smtp.gmail.com")));
        servers("me@firm.ua", &mut i, &mut s);
        assert_eq!((i.text(), s.text()), (Ok("imap.firm.ua"), Ok("smtp.firm.ua")));
        assert!(advice("a@outlook.com").is_some() && advice("a@firm.ua").is_none());
    }

    #[test]
    fn mailboxes() {
        let mut n = Buf::new();
        folder_name(b"[Gmail]/&BBoEPgRIBDgEOg-", &mut n);
        assert_eq!(n.text(), Ok("[Gmail]/Кошик"));
        folder_name(b"A &- B", &mut n);
        assert_eq!(n.text(), Ok("A & B"));
        assert_eq!((role(b"\\HasNoChildren \\Trash", b"x"), role(b"", b"inbox"), role(b"", b"Sent"), role(b"", b"Work")), (Role::Trash, Role::Inbox, Role::Sent, Role::Other));
    }

    #[test]
    fn an_item_of_the_list() {
        let mut i = Item::NONE;
        let h = Head { uid: 7, seen: true, ..Default::default() };
        read_item(&h, "From: =?utf-8?B?0ITQstCw?= <eva@x.ua>\r\nSubject: Re: =?utf-8?Q?=D0=AF?=\r\nDate: Mon, 28 Dec 2026 00:01:02 +0200\r\n\r\n".as_bytes(), &mut i);
        assert_eq!((i.name.text(), i.from.text(), i.subject.text(), i.uid, i.seen), (Ok("Єва"), Ok("eva@x.ua"), Ok("Re: Я"), 7, true));
        assert_eq!(i.at, 1_798_408_862 + 7200);
    }
}
