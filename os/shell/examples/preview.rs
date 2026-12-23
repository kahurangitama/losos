//! Render the shell's screens on the host: `cargo run -p sc-shell --example preview -- <outdir> [pack.lng]` writes PPM files.
use sc_hal::Display;
use sc_nui::Ui;
use sc_shell::{Contacts, Host, Messages, Screen, Shell};
use std::{env, fs};

struct Fb {
    px: Vec<u16>,
    win: (u16, u16, u16, u16),
    at: (u16, u16),
}

impl Display for Fb {
    fn width(&self) -> u16 {
        240
    }
    fn height(&self) -> u16 {
        320
    }
    fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16) {
        self.win = (x0, y0, x1, y1);
        self.at = (x0, y0);
    }
    fn write_pixels(&mut self, px: &[u16]) {
        for &p in px {
            self.px[self.at.1 as usize * 240 + self.at.0 as usize] = p;
            if self.at.0 == self.win.2 {
                self.at = (self.win.0, self.at.1 + 1);
            } else {
                self.at.0 += 1;
            }
        }
    }
    fn set_backlight(&mut self, _: u8) {}
}

/// The apps of `build/apps/*.sexy` with the icons they ship, so that the screens show the real pictures.
struct Fake(Box<Contacts>, Vec<(String, Vec<u8>)>, Option<Box<Messages>>);

impl Fake {
    fn load_apps() -> Vec<(String, Vec<u8>)> {
        use sc_abi::{Header, Meta, HEADER_SIZE};
        let mut apps = vec![];
        let Ok(dir) = fs::read_dir("build/apps") else { return apps };
        for e in dir.flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "sexy") {
                continue;
            }
            let b = fs::read(&p).unwrap();
            let h = Header::parse(&b, b.len() as u32).unwrap();
            let msize = sc_abi::meta_size([b[HEADER_SIZE], b[HEADER_SIZE + 1]]).unwrap();
            let name = Meta::parse(&b[HEADER_SIZE..HEADER_SIZE + msize as usize]).unwrap().name.to_string();
            let res = h.layout(msize).unwrap().res_off as usize;
            apps.push((name, b[res..].to_vec()));
        }
        apps.sort();
        apps
    }
}

impl Host for Fake {
    fn messages(&self) -> Option<&Messages> {
        self.2.as_deref()
    }
    fn app_count(&self) -> usize {
        self.1.len()
    }
    fn app_name(&self, i: usize) -> &str {
        &self.1[i].0
    }
    fn contacts(&self) -> &Contacts {
        &self.0
    }
    fn app_icon(&self, i: usize, side: usize, out: &mut [u8]) -> bool {
        let sect = &self.1[i].1;
        let rd = |o: u32, b: &mut [u8]| match sect.get(o as usize..o as usize + b.len()) {
            Some(s) => {
                b.copy_from_slice(s);
                true
            }
            None => false,
        };
        let Some(id) = sc_abi::icon_res_id(side) else { return false };
        match sc_abi::find_resource(sect.len() as u32, id, rd) {
            Ok(Some((o, n))) if n as usize == out.len() => {
                out.copy_from_slice(&sect[o as usize..(o + n) as usize]);
                true
            }
            _ => false,
        }
    }
}

/// The modules on the computer's disk.
struct Dir(String);

impl sc_hal::Storage for Dir {
    fn list(&mut self, _: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), sc_hal::Error> {
        for e in fs::read_dir(&self.0).unwrap().flatten() {
            f(e.file_name().to_str().unwrap(), 0);
        }
        Ok(())
    }
    fn read(&mut self, path: &str, at: u32, buf: &mut [u8]) -> Result<usize, sc_hal::Error> {
        use std::os::unix::fs::FileExt;
        let f = fs::File::open(format!("{}/{}", self.0, path.rsplit('/').next().unwrap())).unwrap();
        Ok(f.read_at(buf, at as u64).unwrap())
    }
}

struct Typing<'a>(&'a Fake, &'a Dir);

impl Host for Typing<'_> {
    fn app_count(&self) -> usize {
        0
    }
    fn app_name(&self, _: usize) -> &str {
        ""
    }
    fn contacts(&self) -> &Contacts {
        self.0.contacts()
    }
    fn type_key(&self, k: u16, text: &mut [u8], len: &mut usize, now: u32) -> sc_kernel::input::Used {
        sc_kernel::input::get().key(&mut Dir(self.1 .0.clone()), k, text, len, now)
    }
}

fn main() {
    let dir = env::args().nth(1).expect("usage: preview <outdir>");
    let mut ui = unsafe { Ui::init() };
    let mut fb = Fb { px: vec![0; 240 * 320], win: (0, 0, 239, 319), at: (0, 0) };
    let mut fake = Fake(Box::new(Contacts::new()), Fake::load_apps(), None);
    for (name, number) in [("Alex Chen", "5550101"), ("Anna Li", "5550102"), ("Daniel Wu", "5550103"), ("Maria Gomez", "5550104"), ("Support", "5550105")] {
        fake.0.add(name, number);
    }
    if let Some(pack) = env::args().nth(2) {
        assert!(sc_shell::lang::set(fs::read(pack).unwrap().leak()));
    }
    let mut sh = Shell::new();
    let mut now = 0u32;
    let shots = [
        ("home", Screen::Home, 0),
        ("menu", Screen::Menu, 0),
        ("contacts", Screen::Contacts, 1),
        ("contact", Screen::Contact, 0),
        ("dial", Screen::Dial, 0),
        ("lock", Screen::Lock, 0),
        ("volume", Screen::Volume, 0),
        ("settings", Screen::Settings, 0),
        ("brightness", Screen::Brightness, 0),
        ("about", Screen::About, 0),
        ("control", Screen::Control, 0),
        ("recents", Screen::Recents, 0),
        ("wallpapers", Screen::Wallpapers, 0),
        ("date_time", Screen::DateTime, 0),
        ("edit_contact", Screen::EditContact, 0),
        ("menu_options", Screen::MenuOptions, 0),
        ("app_info", Screen::AppInfo, 0),
        ("widgets", Screen::Widgets, 0),
        ("profiles", Screen::Profiles, 0),
        ("theme", Screen::Theme, 0),
        ("font_size", Screen::FontSize, 0),
        ("reset", Screen::Reset, 0),
        ("language", Screen::Language, 0),
        ("tests", Screen::Tests, 0),
        ("bluetooth", Screen::BtSettings, 0),
        ("usb", Screen::Usb, 0),
    ];
    let mut snap = |sh: &mut Shell, ui: &mut Ui, fb: &mut Fb, name: &str| {
        // let animations (the selection box glide) finish, except in the shot that wants to catch one
        if !name.ends_with("glide") {
            for _ in 0..4 {
                now += 100;
                ui.refresh_now(fb, now);
            }
        }
        ui.invalidate();
        now += 100;
        ui.refresh_now(fb, now);
        let mut out = b"P6 240 320 255\n".to_vec();
        for p in &fb.px {
            let (r, g, b) = ((p >> 11) as u8, (p >> 5 & 63) as u8, (p & 31) as u8);
            out.extend([r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]);
        }
        fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
        let _ = sh;
    };
    // typing a name with the modules in the directory of the third argument
    if let Some(dir) = env::args().nth(3) {
        let mut card = Dir(dir);
        let input = sc_kernel::input::get();
        input.scan(&mut card);
        let n = input.count() - 1;
        sh.show(&mut ui, &fake, Screen::EditContact, 0);
        input.open(true);
        snap(&mut sh, &mut ui, &mut fb, "type_0");
        input.select(&mut card, n);
        for (i, d) in [5u16, 6, 4, 2, 4, 6].into_iter().enumerate() {
            sh.key(&mut ui, &mut Typing(&fake, &card), sc_abi::key::DIGIT0 + d);
            snap(&mut sh, &mut ui, &mut fb, &format!("type_{}", i + 1));
        }
    }
    // the launcher: opened from Home (centre tile selected), next page, 4x4 grid, list, large icon
    use sc_abi::key;
    for i in 0..9 {
        sh.show(&mut ui, &fake, Screen::Settings, i);
        sh.key(&mut ui, &mut fake, key::OK);
        // once more without the slide-in
        let page = sh.screen();
        sh.show(&mut ui, &fake, page, 0);
        snap(&mut sh, &mut ui, &mut fb, &format!("settings_{i}"));
    }
    sh.show(&mut ui, &fake, Screen::Home, 0);
    sh.key(&mut ui, &mut fake, key::RIGHT);
    snap(&mut sh, &mut ui, &mut fb, "menu_open");
    for _ in 0..3 {
        sh.key(&mut ui, &mut fake, key::DOWN);
    }
    snap(&mut sh, &mut ui, &mut fb, "menu_page2");
    sh.set_menu_layout(3);
    sh.show(&mut ui, &fake, Screen::Home, 0);
    sh.key(&mut ui, &mut fake, key::RIGHT);
    snap(&mut sh, &mut ui, &mut fb, "menu4_open");
    for _ in 0..9 {
        sh.key(&mut ui, &mut fake, key::RIGHT);
    }
    snap(&mut sh, &mut ui, &mut fb, "menu4_page2");
    sh.key(&mut ui, &mut fake, key::DOWN);
    snap(&mut sh, &mut ui, &mut fb, "menu4_glide");
    sh.set_menu_layout(1);
    sh.show(&mut ui, &fake, Screen::Menu, 6);
    snap(&mut sh, &mut ui, &mut fb, "menu_list");
    sh.key(&mut ui, &mut fake, key::DOWN);
    snap(&mut sh, &mut ui, &mut fb, "menu_list_glide");
    snap(&mut sh, &mut ui, &mut fb, "menu_list_next");
    sh.set_menu_layout(2);
    sh.show(&mut ui, &fake, Screen::Menu, 9);
    snap(&mut sh, &mut ui, &mut fb, "menu_big");
    // messages: the empty list, a list, one of them, its menu, writing
    fake.2 = Some(Box::new(Messages::new()));
    sh.show(&mut ui, &fake, Screen::Messages, 0);
    snap(&mut sh, &mut ui, &mut fb, "messages_none");
    let all = fake.2.as_mut().unwrap();
    let mut from = |text: &str| {
        let ucs: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let head = [0x04, 12, 0x91, 0x83, 0x50, 0x10, 0x32, 0x54, 0x76, 0, 8, 0x62, 0x21, 0x22, 0x02, 0x50, 0, 0x80, ucs.len() as u8];
        all.receive(&[&head[..], &ucs].concat()).unwrap()
    };
    from("Привіт! Ти вдома?");
    let long = from("Вхідне повідомлення на всі сімдесят знаків, які вміщає одна SMS-ка!");
    all.sending("5550101", "Вже їду, буду за двадцять хвилин", None);
    all.sending("+380501234567", &"A message as long as it can be, with words of every length. ".repeat(3)[..160], None);
    assert!(all.is_new(long));
    sh.show(&mut ui, &fake, Screen::Messages, 1);
    snap(&mut sh, &mut ui, &mut fb, "messages");
    for (name, k) in [("message", key::OK), ("message_menu", key::SOFT_L), ("message_write", key::OK), ("message_to", key::OK)] {
        sh.key(&mut ui, &mut fake, k);
        let s = sh.screen();
        sh.show(&mut ui, &fake, s, 0);
        snap(&mut sh, &mut ui, &mut fb, name);
    }
    // a phone call
    use sc_hal::dsp::{CallState, PhoneCall};
    let mut call = PhoneCall { incoming: true, len: 13, seconds: 83, cause: 17, ..Default::default() };
    call.number[..13].copy_from_slice(b"+380501234567");
    for (name, state) in [("call_in", CallState::Incoming), ("call_active", CallState::Active), ("call_over", CallState::Over)] {
        sh.follow_call(PhoneCall { state, ..call });
        sh.show(&mut ui, &fake, Screen::Call, 0);
        snap(&mut sh, &mut ui, &mut fb, name);
    }
    sh.hardware.bt_sign = Some(true);
    sh.hardware.jack = Some([0, 0x20, 0, 0]);
    sh.show(&mut ui, &fake, Screen::Settings, 0);
    snap(&mut sh, &mut ui, &mut fb, "signs");
    sh.hardware.pa_reading = Some(3412);
    sh.hardware.dma_full = Some(0xf000_0000);
    sh.show(&mut ui, &fake, Screen::Hardware, 0);
    snap(&mut sh, &mut ui, &mut fb, "hardware");
    sh.set_tune_rows(&[
        ("Mixed", 2, 0),
        ("Level", 8, 4),
        ("Backlight", 2, 0),
        ("Loop spins", 1, 0),
        ("PA amp", 2, 0),
        ("Gain L/R", 15, 4),
        ("Gain H", 15, 4),
        ("DAC mode", 2, 0),
        ("Digital", 3, 0),
        ("Collect 64 ms", 3, 2),
        ("DMA prio", 3, 0),
        ("Keypad scan", 3, 0),
    ]);
    sh.show(&mut ui, &fake, Screen::AudioTune, 11);
    snap(&mut sh, &mut ui, &mut fb, "audio_test");
    for (name, screen, sel) in shots {
        sh.show(&mut ui, &fake, screen, sel);
        snap(&mut sh, &mut ui, &mut fb, name);
    }
}
