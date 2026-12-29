//! The screens in the state the design shows them, to compare pixel by pixel:
//! `DESIGN_OUT=dir cargo test -p sc-shell --lib design -- --ignored` writes them as raw RGB565, 240x320.
extern crate std;
use crate::{clock, draw, key, Calls, Contacts, Host, Messages, Screen, Shell};
use sc_appmgr::{AppManager, Tile};
use sc_hal::Display;
use sc_nui::Ui;
use std::{boxed::Box, cell::RefCell, format, string::String, vec, vec::Vec};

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
        Some((&mut self.0[y as usize * sc_nui::W as usize + x as usize], sc_nui::W as usize))
    }
}

/// The built apps, for their names and pictures.
struct Dir(String);

impl sc_hal::Storage for Dir {
    fn list(&mut self, _: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), sc_hal::Error> {
        for e in std::fs::read_dir(&self.0).map_err(|_| sc_hal::Error::Io)?.flatten() {
            f(e.file_name().to_str().unwrap(), e.metadata().unwrap().len() as u32);
        }
        Ok(())
    }
    fn read(&mut self, path: &str, at: u32, buf: &mut [u8]) -> Result<usize, sc_hal::Error> {
        use std::os::unix::fs::FileExt;
        let f = std::fs::File::open(format!("{}/{}", self.0, path.rsplit('/').next().unwrap())).map_err(|_| sc_hal::Error::Io)?;
        f.read_at(buf, at as u64).map_err(|_| sc_hal::Error::Io)
    }
}

struct Phone {
    contacts: Box<Contacts>,
    calls: Box<Calls>,
    messages: Box<Messages>,
    apps: AppManager,
    dir: RefCell<Dir>,
}

impl Host for Phone {
    fn contacts(&self) -> &Contacts {
        &self.contacts
    }
    fn calls(&self) -> Option<&Calls> {
        Some(&self.calls)
    }
    fn messages(&self) -> Option<&Messages> {
        Some(&self.messages)
    }
    fn tile_count(&self) -> usize {
        self.apps.count()
    }
    fn tile(&self, i: usize) -> Option<Tile> {
        self.apps.get(&mut *self.dir.borrow_mut(), i)
    }
    fn each_tile(&self, f: &mut dyn FnMut(usize, &Tile) -> bool) {
        self.apps.each(&mut *self.dir.borrow_mut(), f)
    }
    fn tile_icon(&self, tile: &Tile, side: usize, out: &mut [u8]) -> bool {
        self.apps.read_icon(&mut *self.dir.borrow_mut(), tile, side, out)
    }
}

/// With `DESIGN_EN` the people and their texts are English, for pictures without the Ukrainian pack.
fn w(s: &'static str) -> &'static str {
    const EN: [(&str, &str); 34] = [
        ("Мама", "Mum"),
        ("Оля", "Olivia"),
        ("Будеш о 7?", "There at 7?"),
        ("Катерина Шевчук", "Kate Sherwood"),
        ("Кирило Мельник", "Kyle Miller"),
        ("Леся Романюк", "Lucy Rowe"),
        ("Максим Ткач", "Max Turner"),
        ("Мирослава Онищенко", "Miranda Oakes"),
        ("Назар Олійник", "Nathan Oliver"),
        ("Галина Мороз", "Grace Moore"),
        ("Петро Захарчук", "Peter Zane"),
        ("Роман Морозюк", "Roman Morris"),
        ("Ірина Бондар", "Irene Bond"),
        ("Олег Лисенко", "Oliver Lee"),
        ("Софія Гр", "Sophie Gr"),
        ("Олег Савчук", "Owen Savage"),
        ("Андрій", "Andrew"),
        ("Ірина, робота", "Irene, work"),
        ("Світлана", "Sylvia"),
        ("Оператор", "Operator"),
        ("Так, приїду в суботу зранку", "Yes, I will come on Saturday morning"),
        ("Рахунок поповнено на 100 грн", "10 euros were added to your account"),
        ("Біля головного входу", "At the main entrance"),
        ("Я вже тут, у синій куртці", "I am here, in a blue jacket"),
        ("Нарада завтра о 10:00 у малій залі", "Meeting tomorrow at 10:00, small room"),
        ("Буду о сьомій, візьму торт", "I will be there at seven with a cake"),
        ("Скинув файли, глянь", "I sent the files, have a look"),
        ("Вечеря о 18:00?", "Dinner at 18:00?"),
        ("Купи, будь ласка, хліб і молоко", "Please buy bread and milk"),
        ("Добре, куплю. Буду о ", "OK, I will. Home at "),
        ("Привіт! Як спра", "Hi! How are y"),
        ("Тато", "Dad"),
        ("Дмитро Савчук", "Daniel Savage"),
        ("Богдана Ліс", "Bella Wood"),
    ];
    if std::env::var_os("DESIGN_EN").is_none() { s } else { EN.iter().find(|e| e.0 == s).map_or(s, |e| e.1) }
}

#[test]
#[ignore = "takes the global widget tree"]
fn design() {
    let out = std::env::var("DESIGN_OUT").expect("DESIGN_OUT=directory");
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let mut ui = unsafe { Ui::init() };
    let mut fb = Fb(vec![0; sc_nui::W as usize * sc_nui::H as usize]);
    assert!(std::env::var_os("DESIGN_EN").is_some() || crate::lang::set(std::fs::read(format!("{out}/uk.lng")).expect("mkapp lang lang/uk.txt -o $DESIGN_OUT/uk.lng").leak()));
    // Tuesday
    let now = clock::DateTime { year: 2026, month: 12, day: 22, hour: 20, minute: 36, ..clock::DEFAULT };
    clock::set(now, 0);
    let mut apps = AppManager::new(&crate::BUILTIN, &[]);
    let mut dir = Dir(format!("{root}build/apps"));
    apps.scan(&mut dir, &mut vec![0; 256 * 1024], &|name| Shell::new().rank(name));
    let mut phone = Phone { contacts: Box::new(Contacts::new()), calls: Box::new(Calls::new()), messages: Box::new(Messages::new()), apps, dir: RefCell::new(dir) };
    for (name, number) in [(w("Мама"), "0501112233"), (w("Оля"), "0671234567")] {
        phone.contacts.add(name, number);
    }
    for (number, minute) in [("0671234567", 2), ("0501112233", 14)] {
        let mut call = sc_hal::dsp::PhoneCall { incoming: true, len: number.len() as u8, ..Default::default() };
        call.number[..number.len()].copy_from_slice(number.as_bytes());
        phone.calls.add(crate::calls::Kind::New, &call, Some(clock::DateTime { minute, ..now }));
    }
    let ucs: Vec<u8> = w("Будеш о 7?").encode_utf16().flat_map(u16::to_be_bytes).collect();
    let head = [0x04, 10, 0x81, 0x60, 0x17, 0x32, 0x54, 0x76, 0, 8, 0x62, 0x21, 0x22, 0x02, 0x50, 0, 0x80, ucs.len() as u8];
    phone.messages.receive(&[&head[..], &ucs].concat()).unwrap();
    let mut sh = Shell::new();
    if let Some(px) = std::env::var("DESIGN_PT").ok().and_then(|v| v.parse().ok()) {
        sh.font_size = px;
        sc_nui::set_text_size(px);
    }
    sh.signal = Some(4);
    sh.packets = true;
    (sh.alarm_on, sh.alarm_h, sh.alarm_m) = (true, 7, 30);
    draw::set_battery(Some((Some(75), false)));
    sh.post_notice(crate::home::NoticeKind::Messages, "");
    sh.post_notice(crate::home::NoticeKind::Calls, "");
    sh.update_notices(&mut ui, &phone);
    let mut at = 0;
    let mut snap = |ui: &mut Ui, name: &str| {
        at += 2000;
        ui.invalidate();
        ui.refresh_now(&mut fb, at);
        std::fs::write(format!("{out}/{name}.raw"), fb.0.iter().flat_map(|p| p.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    };
    sh.show(&mut ui, &phone, Screen::Home, 0);
    snap(&mut ui, "home");
    sh.key(&mut ui, &mut phone, key::DOWN);
    snap(&mut ui, "home_first");
    sh.show(&mut ui, &phone, Screen::Menu, 1);
    snap(&mut ui, "menu");
    sh.lock_notices = false;
    sh.show(&mut ui, &phone, Screen::Lock, 0);
    snap(&mut ui, "lock");
    sh.unlocking = true;
    sh.show(&mut ui, &phone, Screen::Lock, 0);
    snap(&mut ui, "unlock");
    sh.unlocking = false;
    // the state of the pictures: brightness 70 %, volume 50 %, data and a headset on
    (sh.brightness, sh.mixer[0], sh.net_line) = (12, 8, "On");
    let controller = sc_hal::BtController { address_ok: true, ..Default::default() };
    sh.bt.state.status = Some(sc_hal::BtStatus { stage: 13, controller: Some(controller), ..Default::default() });
    sh.bt.state.pair = Some(sc_hal::BtPair::Paired);
    sh.show(&mut ui, &phone, Screen::Control, 1);
    snap(&mut ui, "control");
    sh.show(&mut ui, &phone, Screen::Control, 7);
    snap(&mut ui, "control_volume");
    sh.show(&mut ui, &phone, Screen::Widgets, 0);
    snap(&mut ui, "widgets");
    sh.show(&mut ui, &phone, Screen::Settings, 1);
    snap(&mut ui, "settings");
    sh.settings_sel = 1;
    sh.show(&mut ui, &phone, Screen::Group, 1);
    snap(&mut ui, "display");
    sh.show(&mut ui, &phone, Screen::Group, 11);
    snap(&mut ui, "display_end");
    sh.show(&mut ui, &phone, Screen::FontSize, 2);
    snap(&mut ui, "fontsize");
    sh.show(&mut ui, &phone, Screen::Control, 8);
    snap(&mut ui, "control_power");
    battery(&mut ui, &mut sh, &phone, &mut snap);
    sh.show(&mut ui, &phone, Screen::Hue, 0);
    snap(&mut ui, "hues");
    for i in 1..draw::HUES.len() {
        draw::set_hue(i);
        for (theme, name) in ["night", "day"].into_iter().enumerate() {
            draw::set_theme(theme);
            sh.show(&mut ui, &phone, Screen::Control, 6);
            snap(&mut ui, &format!("hue{i}_{name}"));
        }
        draw::set_theme(0);
        sh.show(&mut ui, &phone, Screen::Settings, 2);
        snap(&mut ui, &format!("hue{i}_settings"));
    }
    draw::set_hue(0);
    (sh.net_line, sh.pin_tries, sh.sim_pin) = ("PIN needed", 3, (*b"12\0\0\0\0\0\0", 2));
    sh.show(&mut ui, &phone, Screen::SimPin, 0);
    snap(&mut ui, "pin");
    (sh.net_line, sh.pin_tries, sh.sim_pin) = ("Wrong PIN", 2, ([0; 8], 0));
    sh.show(&mut ui, &phone, Screen::SimPin, 0);
    snap(&mut ui, "pinerr");
    sh.lock_notices = true;
    sh.show(&mut ui, &phone, Screen::Lock, 0);
    snap(&mut ui, "locksms");
    // the book of the contact pictures
    let mut book = Contacts::new();
    for (name, number) in [
        (w("Катерина Шевчук"), "+380632874612"),
        (w("Кирило Мельник"), "+380996140857"),
        (w("Леся Романюк"), "+380957723106"),
        (w("Мама"), "+380674011792"),
        (w("Максим Ткач"), "+380731106428"),
        (w("Мирослава Онищенко"), "+380505664012"),
        (w("Назар Олійник"), "+380631125409"),
        (w("Галина Мороз"), "+380661529044"),
        (w("Петро Захарчук"), "+380983705661"),
        (w("Роман Морозюк"), "+380639051288"),
        (w("Ірина Бондар"), "+380685903371"),
        (w("Олег Лисенко"), "+380503179264"),
    ] {
        book.put(None, name, number);
    }
    let at = |book: &Contacts, name: &str| (0..book.len()).find(|&i| book.name(i) == name).unwrap();
    for (name, digit) in [(w("Мама"), 2), (w("Назар Олійник"), 3), (w("Леся Романюк"), 4)] {
        book.set_key(at(&book, name), digit);
    }
    let (lesia, mama, oleh) = (at(&book, w("Леся Романюк")), at(&book, w("Мама")), at(&book, w("Олег Лисенко")));
    *phone.contacts = book;
    let digit = |d: u16| key::DIGIT0 + d;
    sh.lock_notices = false;
    sh.open_contacts(&mut ui, &phone);
    snap(&mut ui, "contacts_top");
    sh.contacts_changed(&mut ui, &phone, lesia);
    snap(&mut ui, "contacts");
    sh.key(&mut ui, &mut phone, key::OK);
    snap(&mut ui, "contacts_card");
    sh.key(&mut ui, &mut phone, key::SOFT_R);
    for _ in 0..3 {
        sh.key(&mut ui, &mut phone, key::DOWN);
    }
    snap(&mut ui, "contacts_moved");
    sh.key(&mut ui, &mut phone, key::RIGHT);
    snap(&mut ui, "jump");
    sh.key(&mut ui, &mut phone, key::OK);
    for _ in 0..3 {
        sh.key(&mut ui, &mut phone, digit(if sh.query_len == 0 { 5 } else { 6 }));
    }
    snap(&mut ui, "find");
    sh.contacts_changed(&mut ui, &phone, mama);
    sh.key(&mut ui, &mut phone, key::LEFT);
    snap(&mut ui, "speed");
    sh.key(&mut ui, &mut phone, key::SOFT_R);
    sh.open_contacts(&mut ui, &phone);
    sh.contacts_changed(&mut ui, &phone, mama);
    sh.key(&mut ui, &mut phone, key::OK);
    snap(&mut ui, "card");
    sh.key(&mut ui, &mut phone, key::UP);
    snap(&mut ui, "card_tiles");
    sh.key(&mut ui, &mut phone, key::SOFT_R);
    sh.key(&mut ui, &mut phone, key::SOFT_L);
    snap(&mut ui, "options");
    sh.contacts_changed(&mut ui, &phone, oleh);
    sh.key(&mut ui, &mut phone, key::OK);
    sh.key(&mut ui, &mut phone, key::SOFT_L);
    sh.key(&mut ui, &mut phone, digit(6));
    snap(&mut ui, "remove");
    sh.key(&mut ui, &mut phone, key::SOFT_R);
    sh.key(&mut ui, &mut phone, key::SOFT_L);
    sh.key(&mut ui, &mut phone, digit(4));
    snap(&mut ui, "newcontact_empty");
    sh.editor.open(None, w("Софія Гр"), "+380503179264");
    sh.key(&mut ui, &mut phone, key::DOWN);
    sh.key(&mut ui, &mut phone, digit(4));
    snap(&mut ui, "newcontact");
    messages(&mut ui, &mut sh, &mut phone, &mut snap);
    journal(&mut ui, &mut sh, &mut phone, &mut snap);
}

/// A day of the battery: used, charged, used again.
fn battery(ui: &mut Ui, sh: &mut Shell, phone: &Phone, snap: &mut dyn FnMut(&mut Ui, &str)) {
    let min = |m: u32| m * 60_000;
    for (at, percent, charging, name) in [(290, 62, false, "battery"), (430, 88, true, "battery_cable")] {
        for m in (0..at).step_by(10) {
            let (p, cable) = match m {
                0..=149 => (45 - m / 5, false),
                150..=219 => (15 + (m - 150), true),
                220..=299 => (85 - (m - 220) * 23 / 70, false),
                _ => (60 + (m - 300) * 28 / 130, true),
            };
            sh.history.update(min(m), Some(p as u8), cable);
        }
        sh.power = if charging { sc_kernel::Power::Charging } else { sc_kernel::Power::Battery };
        sh.hardware.battery = Some(sc_hal::Battery { percent, millivolts: 3874, raw: 0, calibration: (0, 0), charging, charger: 0, detect: 0, present: true });
        sh.hardware.charge = Default::default();
        sh.hardware.charge.update(sh.hardware.battery);
        sh.now = min(at - 10);
        sh.show(ui, phone, Screen::Battery, !charging as usize);
        snap(ui, name);
        sh.history = crate::battery::History::new();
    }
    for (power, name) in [(sc_kernel::Power::Charged, "battery_full"), (sc_kernel::Power::Held, "battery_held")] {
        sh.power = power;
        sh.charge_limit = power == sc_kernel::Power::Held;
        sh.show(ui, phone, Screen::Battery, 2);
        snap(ui, name);
    }
    (sh.power, sh.charge_limit) = (sc_kernel::Power::Battery, false);
    (sh.hardware.battery, sh.now, sh.history) = (None, 0, crate::battery::History::new());
}

/// The message pictures.
fn messages(ui: &mut Ui, sh: &mut Shell, phone: &mut Phone, snap: &mut dyn FnMut(&mut Ui, &str)) {
    use crate::messages::State;
    use sc_gsm::tpdu::Concat;
    let digit = |d: u16| key::DIGIT0 + d;
    let one = Concat { reference: 0, part: 1, parts: 1 };
    *phone.contacts = Contacts::new();
    *phone.messages = Messages::new();
    sh.open_messages(ui, phone);
    snap(ui, "notalks");
    const MUM: &str = "+380674011792";
    const OLEH: &str = "+380670002548";
    const ANDRII: &str = "+380501112233";
    const WORK: &str = "+380441234567";
    const SVITLANA: &str = "+380930006412";
    for (name, number) in [(w("Мама"), MUM), (w("Олег Савчук"), OLEH), (w("Андрій"), ANDRII), (w("Ірина, робота"), WORK), (w("Світлана"), SVITLANA), (w("Оператор"), "466")] {
        phone.contacts.put(None, name, number);
    }
    for (state, day, hour, minute, who, text) in [
        (State::Sent, 21, 18, 52, MUM, w("Так, приїду в суботу зранку")),
        (State::Read, 22, 12, 11, "466", w("Рахунок поповнено на 100 грн")),
        (State::Sent, 22, 14, 35, SVITLANA, w("Біля головного входу")),
        (State::Failed, 22, 14, 40, SVITLANA, w("Я вже тут, у синій куртці")),
        (State::Read, 22, 16, 3, WORK, w("Нарада завтра о 10:00 у малій залі")),
        (State::Draft, 22, 18, 15, ANDRII, w("Буду о сьомій, візьму торт")),
        (State::Sent, 22, 19, 47, OLEH, w("Скинув файли, глянь")),
        (State::New, 22, 20, 21, MUM, w("Вечеря о 18:00?")),
        (State::New, 22, 20, 24, MUM, w("Купи, будь ласка, хліб і молоко")),
    ] {
        phone.messages.add(state, [26, 12, day, hour, minute], one, who, text).unwrap();
    }
    sh.open_messages(ui, phone);
    snap(ui, "talks");
    sh.key(ui, phone, key::OK);
    snap(ui, "conv");
    sh.key(ui, phone, key::SOFT_L);
    snap(ui, "smsmenu");
    sh.key(ui, phone, digit(6));
    snap(ui, "smsdel");
    sh.key(ui, phone, key::SOFT_R);
    sh.key(ui, phone, key::OK);
    sh.written().text.set(w("Добре, куплю. Буду о "));
    sh.show(ui, phone, Screen::WriteMessage, 0);
    snap(ui, "reply_plain");
    for d in [6, 9, 6, 5, 4, 4] {
        sh.key(ui, phone, digit(d));
    }
    snap(ui, "reply");
    sh.write_message(ui, phone, MUM, w("Привіт! Як спра"), false);
    sh.key(ui, phone, digit(2));
    snap(ui, "newsms");
    sh.key(ui, phone, key::STAR);
    for _ in 0..3 {
        sh.key(ui, phone, key::DOWN);
    }
    sh.key(ui, phone, key::RIGHT);
    sh.key(ui, phone, key::RIGHT);
    snap(ui, "symbols");
    sh.key(ui, phone, key::SOFT_R);
    sh.key(ui, phone, key::UP);
    snap(ui, "newsms_to");
    sh.key(ui, phone, key::OK);
    sh.key(ui, phone, key::DOWN);
    sh.key(ui, phone, key::DOWN);
    sh.key(ui, phone, key::OK);
    snap(ui, "whom");
    sh.open_talk(ui, phone, SVITLANA);
    snap(ui, "unsent");
    let mum = {
        let mut ids = [0; crate::messages::MAX];
        let n = phone.messages.talk(MUM, &mut ids);
        ids[..n][0]
    };
    sh.open_message(ui, phone, mum);
    sh.show(ui, phone, Screen::MessageInfo, 0);
    snap(ui, "smsinfo");
    // a text of three parts that came for itself
    let long = "Шановний абоненте! Ваш тариф «Вільний» буде подовжено 28.12.2026. З рахунку буде списано 220 грн. Щоб змінити тариф, наберіть *111# або зайдіть у застосунок. Докладніше про послуги та знижки: 0 800 300 466, цілодобово й безкоштовно.";
    let chars: Vec<char> = long.chars().collect();
    for (i, part) in chars.chunks(67).enumerate() {
        let concat = Concat { reference: 9, part: i as u8 + 1, parts: chars.chunks(67).count() as u8 };
        phone.messages.add(State::Read, [26, 12, 22, 20, 30], concat, "466", &part.iter().collect::<String>()).unwrap();
    }
    sh.open_talk(ui, phone, "466");
    snap(ui, "long");
    sh.open_messages(ui, phone);
    sh.key(ui, phone, key::RIGHT);
    snap(ui, "inbox");
    sh.key(ui, phone, key::LEFT);
    sh.show(ui, phone, Screen::Folders, 0);
    snap(ui, "folders");
    sh.open_templates(ui, phone, Screen::Folders);
    sh.key(ui, phone, key::SOFT_L);
    snap(ui, "templates_menu");
    sh.key(ui, phone, digit(2));
    snap(ui, "template_edit");
    sh.show(ui, phone, Screen::Templates, 0);
    sh.key(ui, phone, key::DOWN);
    snap(ui, "templates");
    sh.show(ui, phone, Screen::Drafts, 0);
    snap(ui, "drafts");
    sh.show(ui, phone, Screen::Marks, 0);
    sh.key(ui, phone, key::DOWN);
    sh.key(ui, phone, key::OK);
    sh.key(ui, phone, key::DOWN);
    sh.key(ui, phone, key::DOWN);
    sh.key(ui, phone, key::OK);
    snap(ui, "marks");
}

/// The call log.
fn journal(ui: &mut Ui, sh: &mut Shell, phone: &mut Phone, snap: &mut dyn FnMut(&mut Ui, &str)) {
    use crate::calls::Kind::*;
    let digit = |d: u16| key::DIGIT0 + d;
    const MUM: &str = "+380674011792";
    const NEW: &str = "+380674821059";
    const DAD: &str = "+380501112233";
    const IRYNA: &str = "+380671234567";
    *phone.contacts = Contacts::new();
    *phone.calls = Calls::new();
    sh.open_calls(ui, phone, 1);
    snap(ui, "jnone");
    for (name, number) in [
        (w("Мама"), MUM),
        (w("Тато"), DAD),
        (w("Ірина Бондар"), IRYNA),
        (w("Назар Олійник"), "+380631112244"),
        (w("Катерина Шевчук"), "+380631112255"),
        (w("Дмитро Савчук"), "+380631112266"),
        (w("Олег Лисенко"), "+380631112277"),
        (w("Богдана Ліс"), "+380631112288"),
    ] {
        phone.contacts.put(None, name, number);
    }
    for (digit, name) in [(2, w("Мама")), (3, w("Тато")), (4, w("Ірина Бондар")), (5, w("Назар Олійник"))] {
        let who = (0..phone.contacts.len()).find(|&i| phone.contacts.name(i) == name);
        phone.contacts.set_key(who.unwrap(), digit);
    }
    for (kind, day, hour, minute, number, seconds) in [
        (Missed, 20, 9, 31, IRYNA, 0),
        (Ours, 20, 11, 58, MUM, 418),
        (Answered, 20, 16, 44, "+380631112288", 134),
        (Ours, 21, 10, 2, "+380631112277", 90),
        (Answered, 21, 19, 15, "+380631112266", 1967),
        (Missed, 21, 21, 40, "+380631112255", 0),
        (Ours, 22, 11, 58, DAD, 0),
        (Ours, 22, 12, 1, DAD, 0),
        (Ours, 22, 12, 10, DAD, 0),
        (Answered, 22, 15, 20, "+380443901207", 48),
        (Answered, 22, 17, 30, "+380631112244", 725),
        (Ours, 22, 18, 47, IRYNA, 252),
        (New, 22, 19, 2, NEW, 0),
        (New, 22, 20, 12, MUM, 0),
        (New, 22, 20, 14, MUM, 0),
    ] {
        let mut call = sc_hal::dsp::PhoneCall { incoming: kind != Ours, len: number.len() as u8, seconds, ..Default::default() };
        call.number[..number.len()].copy_from_slice(number.as_bytes());
        phone.calls.add(kind, &call, Some(clock::DateTime { year: 2026, month: 12, day, hour, minute, ..clock::DEFAULT }));
    }
    sh.open_calls(ui, phone, 0);
    snap(ui, "jall");
    sh.key(ui, phone, key::SOFT_L);
    snap(ui, "jmenu");
    sh.key(ui, phone, digit(2));
    snap(ui, "quick");
    sh.key(ui, phone, key::SOFT_R);
    sh.show(ui, phone, Screen::Calls, 0);
    sh.key(ui, phone, key::SOFT_L);
    sh.key(ui, phone, digit(5));
    snap(ui, "jdel");
    sh.key(ui, phone, key::SOFT_R);
    sh.key(ui, phone, key::SOFT_L);
    sh.key(ui, phone, digit(7));
    sh.key(ui, phone, key::DOWN);
    snap(ui, "jclear");
    sh.key(ui, phone, key::SOFT_R);
    sh.key(ui, phone, key::SOFT_L);
    sh.key(ui, phone, digit(6));
    for k in [key::SOFT_L, key::DOWN, key::SOFT_L, key::DOWN, key::DOWN, key::SOFT_L] {
        sh.key(ui, phone, k);
    }
    snap(ui, "jmarks");
    sh.key(ui, phone, key::SOFT_R);
    sh.key(ui, phone, key::SOFT_L);
    sh.key(ui, phone, digit(4));
    snap(ui, "jcard");
    sh.key(ui, phone, key::SOFT_R);
    for (tab, name, down) in [(1, "jmissed", 1), (2, "jin", 2), (3, "jout", 1)] {
        sh.open_calls(ui, phone, tab);
        for _ in 0..down {
            sh.key(ui, phone, key::DOWN);
        }
        snap(ui, name);
    }
    sh.open_calls(ui, phone, 1);
    sh.key(ui, phone, key::DOWN);
    sh.key(ui, phone, key::SOFT_L);
    sh.key(ui, phone, digit(4));
    snap(ui, "jcardno");
    sh.open_calls(ui, phone, 0);
    for d in [0, 6, 7] {
        sh.key(ui, phone, digit(d));
    }
    snap(ui, "jfind");
    sh.show(ui, phone, Screen::CallTimes, 0);
    snap(ui, "jtime");
    sh.number_len = 0;
    sh.show(ui, phone, Screen::Dial, 0);
    for d in [0, 6, 7, 4, 0, 1, 1] {
        sh.key(ui, phone, digit(d));
    }
    snap(ui, "dial");
    sh.post_notice(crate::home::NoticeKind::Calls, "");
    sh.update_notices(ui, phone);
    sh.show(ui, phone, Screen::Home, 0);
    snap(ui, "homemissed0");
    sh.key(ui, phone, key::UP);
    snap(ui, "homefind");
    sh.key(ui, phone, key::DOWN);
    sh.key(ui, phone, key::DOWN);
    snap(ui, "homemissed");
    let mut call = sc_hal::dsp::PhoneCall { state: sc_hal::dsp::CallState::Active, len: MUM.len() as u8, seconds: 207, volume: 4, ..Default::default() };
    call.number[..MUM.len()].copy_from_slice(MUM.as_bytes());
    sh.call = call;
    sh.show(ui, phone, Screen::Call, 0);
    snap(ui, "talk");
}
