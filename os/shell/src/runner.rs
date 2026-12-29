//! Connects the shell to a real [`System`]: keys, display, app launching, the benchmark.
use crate::pictures::{Pictures, Tones};
#[cfg(feature = "dev")]
use crate::sweep::{self, sine, Sweep};
use crate::{contacts::ENCODED_MAX as BOOK_MAX, draw, settings, wallpaper, Wallpaper, Action, Contacts, Host, Info, Saving, Screen, Shell};
use crate::home::NoticeKind;
#[cfg(feature = "dev")]
use crate::Bench;
use crate::calls::Calls;
use crate::messages::{Line, Messages, State, TEXT, WHO};
use crate::ringer::{self, Ringer, Tune};
use sc_hal::dsp::{CallState, NetState, Sending};
use sc_hal::records as store;
use sc_hal::sim::SimState;
use sc_abi::{key, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};
use sc_appmgr::{AppManager, Tile};
use sc_hal::{Display, Error, Keypad, Platform, Storage};
use sc_kernel::bluetooth::{Event, NotPaired, Refusal, Wish};
use sc_kernel::{input, System};
use sc_image::{Frame, Mode, Scratch, H, W};
use sc_nui::Ui;

/// Board-specific functions the shell uses.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// Set the backlight, in percent.
    pub backlight: fn(u32),
    /// Run the firmware from RAM (true) or in place from flash (false). Returns whether it now runs from RAM.
    pub ram_exec: fn(bool) -> bool,
    /// Clock select register, CP15 control, CP15 cache type: shown with the benchmark results.
    pub cpu_info: fn() -> [u32; 3],
    /// Version of the operating system for the About page.
    pub version: &'static str,
    /// Apps that are in the firmware itself, as packages.
    pub bundled: &'static [&'static [u8]],
    /// Where the store gets its apps.
    #[cfg(feature = "store")]
    pub store: sc_store::Source,
}

struct Board<'a, S: Storage> {
    apps: &'a AppManager,
    contacts: &'a Contacts,
    pictures: &'a Pictures,
    /// Where app icons are read from when a screen with tiles is built; `None` where no such screen can come up.
    storage: Option<core::cell::RefCell<&'a mut S>>,
}

impl<'a, S: Storage> Board<'a, S> {
    fn new(apps: &'a AppManager, contacts: &'a Contacts, pictures: &'a Pictures, storage: Option<&'a mut S>) -> Self {
        Self { apps, contacts, pictures, storage: storage.map(core::cell::RefCell::new) }
    }
}

impl<S: Storage> Host for Board<'_, S> {
    fn tile_count(&self) -> usize {
        self.apps.count()
    }
    fn tile(&self, index: usize) -> Option<Tile> {
        match &self.storage {
            Some(st) => self.apps.get(&mut **st.borrow_mut(), index),
            None => self.apps.get(&mut input::NoCard, index),
        }
    }
    fn each_tile(&self, f: &mut dyn FnMut(usize, &Tile) -> bool) {
        match &self.storage {
            Some(st) => self.apps.each(&mut **st.borrow_mut(), f),
            None => self.apps.each(&mut input::NoCard, f),
        }
    }
    fn contacts(&self) -> &Contacts {
        self.contacts
    }
    fn calls(&self) -> Option<&Calls> {
        // SAFETY: as below
        Some(unsafe { &*core::ptr::addr_of!(CALLS) })
    }
    fn messages(&self) -> Option<&Messages> {
        // SAFETY: single-threaded; only the shell loop changes them, while no `Board` is in use.
        Some(unsafe { &*core::ptr::addr_of!(MESSAGES) })
    }
    fn picture_count(&self) -> usize {
        self.pictures.len()
    }
    fn picture_name(&self, index: usize) -> &str {
        self.pictures.name(index)
    }
    fn tone_count(&self) -> Option<usize> {
        sc_kernel::ext::installed().of(sc_abi::Kind::Synth).next().map(|_| tones().len())
    }
    fn tone_path(&self, index: usize) -> &str {
        tones().path(index)
    }
    fn type_key(&self, k: u16, text: &mut [u8], len: &mut usize, now: u32) -> input::Used {
        match &self.storage {
            Some(st) => input::get().key(&mut **st.borrow_mut(), k, text, len, now),
            None => input::get().key(&mut input::NoCard, k, text, len, now),
        }
    }
    fn tile_icon(&self, tile: &Tile, side: usize, out: &mut [u8]) -> bool {
        match &self.storage {
            Some(st) => self.apps.read_icon(&mut **st.borrow_mut(), tile, side, out),
            None => false,
        }
    }
}

static mut CONTACTS: Contacts = Contacts::new();
static mut MESSAGES: Messages = Messages::new();
static mut CALLS: Calls = Calls::new();
static mut PICTURES: Pictures = Pictures::new();
/// The wallpaper in use, unless it is the one in flash.
static mut WALLPAPER: Frame = [0; W * H];
/// The app the FM side key opens.
const RADIO_ID: &str = "com.sc6531e.radio";
const REPEAT_DELAY_MS: u32 = 400;
/// Settings are saved once they have stopped changing for this long.
const SAVE_DELAY_MS: u32 = 800;
const BATTERY_MS: u32 = 2000;
const JACK_MS: u32 = 500;
const REPEAT_MS: u32 = 110;
/// How long Up (control panel) or Call (recent apps) is held on Home.
const LONG_PRESS_MS: u32 = 600;

/// Home screen loop. Never returns.
pub fn run<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, hooks: Hooks) -> ! {
    let mut mgr = AppManager::new(&crate::BUILTIN, hooks.bundled);
    let mut saving = Saving::Ready;
    arrange_card(sys);
    // Contacts that were ever edited are the saved book; until then they are whatever the vCard files say.
    // SAFETY: `run` is entered once, single-threaded, and this reference ends before any other is made.
    let book = unsafe { &mut *core::ptr::addr_of_mut!(CONTACTS) };
    let buf = book_buffer(sys);
    match sys.platform.load_record(store::CONTACTS, buf) {
        Ok(n) if n > 0 && book.decode(&buf[..n]) => {}
        Ok(0) => book.load(&mut sys.storage),
        Ok(_) => {
            saving = Saving::Damaged;
            book.load(&mut sys.storage);
        }
        Err(e) => {
            saving = saving_after(Err(e));
            book.load(&mut sys.storage);
        }
    }
    // SAFETY: as above, for PICTURES.
    let pictures = unsafe {
        let p = &mut *core::ptr::addr_of_mut!(PICTURES);
        p.scan(&mut sys.storage);
        &*p
    };
    // SAFETY: `run` is entered once and never returns.
    let mut ui = unsafe { Ui::init() };
    render_fast(sys, &mut ui);
    let mut shell = Shell::new();
    sys.ui = Some(crate::appui::provider());
    let (mut record, mut recorded) = ([0; settings::ENCODED_MAX], 0);
    match sys.platform.load_record(store::SETTINGS, &mut record) {
        Ok(n) => {
            shell.decode_settings(&record[..n]);
            recorded = n;
        }
        Err(e) => saving = saving_after(Err(e)),
    }
    take_over(sys, &mut shell);
    rescan(sys, &mut mgr, &shell);
    find_extensions(sys, &mgr);
    sc_nui::set_text_size(shell.font_size);
    shell.version = hooks.version;
    input::get().want(shell.input_method);
    load_language(sys, &mut shell);
    restore_wallpaper(sys, &mut shell, pictures);
    shell.restore_clock(sys.platform.rtc_seconds(), sys.platform.millis());
    shell.hardware.saving = saving;
    sys.release_charger();
    measure(sys, &mut shell);
    shell.set_power_bank_supported(sys.platform.power_bank_supported());
    let mut measured_at = sys.platform.millis();
    let mut jack_at = measured_at;
    #[cfg(feature = "dev")]
    let mut online_at = measured_at;
    let mut saver = Saver::new(&shell, &record[..recorded]);
    shell.info = Info { card: sys.storage.space("/"), phone: sys.storage.space("/Phone memory") };
    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Home, 0);
    // the page of the menu whose neighbours are in memory
    let mut near: Option<usize> = None;
    // (key, time of the next auto-repeat)
    let mut held: Option<(u16, u32)> = None;
    #[cfg(feature = "autobench")]
    let mut autobench_done = false;
    let mut applied_mode = sc_hal::ColorMode::Rgb565;
    let mut applied_picture = sc_hal::Picture::default();
    // `*` is held back until its release so that `*` + another key can be a system shortcut: None = up, Some(used)
    let mut star: Option<bool> = None;
    // a key pressed before `*` was released, handled in the next pass, after the `*`
    let mut after_star = None;
    // Up or Call pressed on Home, and when it counts as a long press; a short press is delivered on release
    let mut long: Option<(u16, u32)> = None;
    // Second of the visibility countdown last drawn on Settings > Bluetooth.
    let mut bt_second = 0;
    let mut post = Post::default();
    let mut ringer = Ringer::default();
    let mut motion = wallpaper::Motion::default();
    // of the wallpaper in use, and of the one in the preview
    let (_, mut look) = wallpaper::parse(shell.wallpaper_source.as_str());
    let mut next_look = look;
    let mut colors = shell.wallpaper_colors;
    motion.start(look);
    loop {
        if shell.color_mode() != applied_mode {
            applied_mode = shell.color_mode();
            sys.display.set_color_mode(applied_mode);
        }
        if shell.picture != applied_picture {
            applied_picture = shell.picture;
            sys.display.set_picture(applied_picture);
        }
        sys.set_backlight_policy(hooks.backlight, shell.backlight_percent(), shell.backlight_timeout_ms());
        sys.set_volume(shell.volume());
        sys.set_ring_volume(shell.ring_volume());
        if !shell.call_alive() {
            sys.platform.call_volume(shell.call_volume());
        }
        sys.platform.audio_speaker(!shell.speaker_off());
        if shell.screen() != Screen::Lock && !shell.call_alive() && shell.lock_after_ms() != 0 && sys.idle_ms() >= shell.lock_after_ms() {
            held = None;
            shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Lock, 0);
        }
        let now = sys.platform.millis();
        shell.tick(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), now);
        let rtc = sys.platform.rtc_seconds();
        shell.note_clock(rtc);
        if let Some(t) = crate::clock::unix(now) {
            sys.platform.tell_time(t);
        }
        if rtc.is_some() {
            sys.platform.rtc_alarm(shell.alarm_rtc(rtc));
        }
        if shell.take_alarm_ring() {
            sys.wake_screen();
        }
        if let Some(message) = saver.tick(sys, &mut shell, now) {
            shell.toast(&ui, message);
        }
        if post.tick(sys, &mut shell, now) {
            match shell.screen() {
                s @ (Screen::Home | Screen::Lock | Screen::Menu) => shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, shell.redraw_sel()),
                Screen::Message if !shell.is_locked() => {
                    // what comes into the open conversation is read there
                    shell.change_messages(messages(), crate::sms::Edit::Read);
                    post.notice(&mut shell);
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Message, shell.sel)
                }
                s @ (Screen::Messages | Screen::Message | Screen::Folders | Screen::Control) => shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, shell.sel),
                Screen::Group | Screen::Settings => shell.show_again(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage))),
                _ => {}
            }
        }
        if post.pin_pending {
            let net = sys.platform.gsm_net();
            if net.state != NetState::Starting {
                post.pin_pending = false;
                if let Some(message) = Post::pin_prompt(net).filter(|_| shell.on_mobile_network() || shell.screen() == Screen::Control) {
                    (shell.net_line, shell.pin_tries) = (message, net.pin_tries);
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::SimPin, 0);
                }
            }
        }
        if post.ring(sys, &mut shell, now) {
            held = None;
            let s = if shell.call_alive() { Screen::Call } else { shell.screen() };
            if s == Screen::Call {
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, 0);
            }
        }
        if post.code(sys, &mut shell) {
            held = None;
            shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Code, 0);
        }
        if let Some(t) = post.say.take() {
            shell.toast(&ui, t);
        }
        match post.sound.take() {
            Some(Some((tune, again))) => ringer.start(sys, tune, shell.ring_tones[!again as usize].as_str(), again, false),
            Some(None) => ringer.stop(sys),
            None => {}
        }
        if let Some(row) = shell.tone_to_try(now) {
            let file = row.checked_sub(1).map_or("", |i| tones().path(i));
            ringer.start(sys, [ringer::CALL, ringer::MESSAGE][shell.tone_of()], file, false, false);
        }
        if let Some(program) = shell.level_to_try(now) {
            ringer.start(sys, ringer::MESSAGE, "", false, program);
        }
        ringer.tick(sys);
        if let Some(event) = sys.bt_step() {
            shell.bt.state = *sys.bt();
            bt_event(event, sys, &mut ui, &mut shell, &mgr, pictures);
        }
        // A failed pairing powers the controller down: bring it back while the user wants it on.
        if shell.screen() == Screen::BtSettings && shell.bt.state.want && !shell.bt.state.ready() {
            bt_power_on(sys, &mut ui, &mut shell, &mgr, pictures);
        }
        if shell.screen() == Screen::BtSettings && shell.bt.state.is_visible() && shell.toast.is_none() {
            let left = matches!(shell.bt.state.pair, None | Some(sc_hal::BtPair::Waiting));
            let second = now / 1000;
            if left && second != bt_second {
                bt_second = second;
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, shell.sel);
            }
        }
        if shell.screen() != Screen::BtSettings && shell.bt.state.is_visible() {
            let _ = bt_ask(sys, &mut shell, Wish::Visible(false));
        }
        #[cfg(feature = "dev")]
        let hardware_page = shell.screen() == Screen::Hardware;
        #[cfg(not(feature = "dev"))]
        let hardware_page = false;
        #[cfg(feature = "dev")]
        {
            // the chip is only talked to when somebody wants to see the answer, not on every boot
            if !hardware_page {
                shell.hardware.flash = None;
            } else if shell.hardware.flash.is_none() {
                shell.hardware.flash = sys.platform.probe_flash();
                if shell.hardware.flash.is_some() {
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Hardware, 0);
                }
            }
            if shell.screen() == Screen::Online && now.wrapping_sub(online_at) >= crate::online::EVERY_MS {
                online_at = now;
                let before = shell.online;
                shell.set_online(sys.platform.gsm_online(), sys.platform.gsm_net().level);
                if shell.online != before {
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Online, 0);
                }
            }
        }
        if now.wrapping_sub(jack_at) >= JACK_MS {
            jack_at = now;
            let was = (shell.headset_plugged(), shell.hardware.bt_sign);
            shell.hardware.jack = sys.platform.jack_raw();
            shell.torch = sys.platform.torch_on();
            #[cfg(feature = "dev")]
            {
                shell.hardware.bt = sys.platform.bt_probe();
            }
            shell.hardware.bt_sign = sys.platform.bt_indicator();
            let plugged = shell.headset_plugged();
            if was != (plugged, shell.hardware.bt_sign) {
                match shell.screen() {
                    s @ (Screen::Home | Screen::Lock | Screen::Menu) => {
                        shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, shell.redraw_sel())
                    }
                    s @ (Screen::BtSettings | Screen::Control) => shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, shell.sel),
                    _ => {}
                }
            }
            if was.0 != plugged {
                shell.toast(&ui, if plugged { "Headset connected" } else { "Headset removed" });
            }
        }
        if now.wrapping_sub(measured_at) >= if hardware_page { 1000 } else { BATTERY_MS } {
            measured_at = now;
            let changed = measure(sys, &mut shell);
            if changed && shell.screen() == Screen::Battery {
                let sel = shell.sel;
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Battery, sel);
            } else if hardware_page || (changed && matches!(shell.screen(), Screen::Home | Screen::Lock | Screen::Menu)) {
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), shell.screen(), shell.redraw_sel());
            }
        }
        let switched = shell.take_power_bank_request().map(|on| match sys.set_power_bank(on) {
            Ok(()) if on => "Power bank on",
            Ok(()) => "Power bank off",
            Err(why) => why,
        });
        if let Some(message) = switched.or(sys.take_power_bank_stop()) {
            shell.set_power_bank(sys.power_bank_on());
            if shell.screen() == Screen::Group {
                shell.show_again(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)));
            }
            shell.toast(&ui, message);
        }
        if colors != shell.wallpaper_colors {
            colors = shell.wallpaper_colors;
            if let Some(n) = wallpaper::style(shell.wallpaper_name.as_str()) {
                paint_wallpaper(sys, n, colors, look, look as u16);
                motion.start(look);
            }
        }
        let moving = shell.moving_wallpaper().filter(|_| sys.screen_lit() && !ringer.is_ringing());
        if let Some((n, phase)) = moving.and_then(|n| Some((n, motion.next(now, sys.idle_ms(), shell.wallpaper_speed)?))) {
            if shell.screen() == Screen::WallpaperPreview {
                let (frame, work) = scratch(sys);
                wallpaper::paint(sys, n, colors, next_look, phase, frame, work.bytes());
            } else {
                paint_wallpaper(sys, n, colors, look, phase);
            }
            ui.invalidate();
        }
        #[cfg(feature = "store")]
        {
            use crate::caviar::Outcome;
            match crate::caviar::serve(sys, &mgr, &mut shell, hooks.store) {
                Outcome::Nothing => {}
                Outcome::Progress => shell.caviar_progress(),
                Outcome::Show(toast) => shell.caviar_again(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), toast),
                Outcome::Extensions(toast) => {
                    rescan(sys, &mut mgr, &shell);
                    extensions_changed(sys, &mgr, &mut shell);
                    shell.info.card = sys.storage.space("/");
                    shell.caviar_again(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), toast);
                }
                Outcome::Rescan(toast) => {
                    rescan(sys, &mut mgr, &shell);
                    shell.info.card = sys.storage.space("/");
                    shell.caviar_again(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), toast);
                }
            }
        }
        #[cfg(feature = "store")]
        let loading = shell.caviar_busy();
        #[cfg(not(feature = "store"))]
        let loading = false;
        #[cfg(feature = "store")]
        shell.caviar_motion(now);
        ui.run(&mut sys.display, now);
        // `next_event` presents what was just drawn.
        let ev = after_star.take().or_else(|| sys.next_event(if loading || ui.animating() || held.is_some() || shell.bt.state.sending.is_some() { 4 } else if moving.is_some() { 10 } else { 30 }));
        let now = sys.platform.millis();
        let mut pressed = None;
        // the digit held on Home whose favourite is to be called
        let mut speed = None;
        // any key silences the phone, and whatever it opens finds the audio output free
        if ev.is_some_and(|e| e.kind != EV_KEY_UP) {
            ringer.stop(sys);
        }
        match ev {
            Some(e) if e.kind == EV_QUIT => {
                held = None;
                long = None;
                star = None;
                if shell.call_alive() {
                    sys.platform.gsm_call(shell.hang_up());
                    continue;
                }
                let host = Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage));
                if shell.is_writing() {
                    shell.change_messages(messages(), crate::sms::Edit::Keep);
                    post.changed(&mut shell);
                    post.say = Some("Draft saved");
                }
                // End on Home clears the selected notification instead
                if shell.screen() == Screen::Home && shell.clear_selected_notice() {
                    shell.show(&mut ui, &host, Screen::Home, 0);
                } else if shell.screen() != Screen::Lock {
                    let to = if shell.is_locked() { Screen::Lock } else { Screen::Home };
                    shell.show(&mut ui, &host, to, 0);
                }
            }
            Some(e) if e.kind == EV_KEY_DOWN => {
                if e.key == key::STAR && star.is_none() {
                    star = Some(false);
                } else if let Some(used) = star.as_mut() {
                    // a shortcut: `*` + Up/Down = volume, `*` + OK = screenshot
                    match e.key {
                        key::UP | key::DOWN => {
                            *used = true;
                            let v = shell.change_volume(if e.key == key::UP { 1 } else { -1 });
                            let mut t = draw::Text::new();
                            t.say("Volume {}", &[&v]);
                            shell.toast(&ui, t.as_str());
                        }
                        key::OK => {
                            *used = true;
                            let msg = screenshot(sys);
                            shell.toast(&ui, msg);
                        }
                        // not a shortcut but fast typing (`*#06#`): the `*` first, then this key
                        _ if !*used => {
                            star = None;
                            pressed = Some(key::STAR);
                            after_star = Some(e);
                        }
                        _ => {}
                    }
                } else if (shell.screen() == Screen::Home && matches!(e.key, key::UP | key::CALL))
                    || (shell.screen() == Screen::Menu && e.key == key::OK && !shell.is_moving())
                    || (shell.screen() == Screen::Home && favourite_key(e.key).is_some())
                {
                    long = Some((e.key, now.wrapping_add(LONG_PRESS_MS)));
                } else {
                    pressed = Some(e.key);
                    // Up/Down repeat everywhere; Left/Right only where they move a selection (the launcher)
                    let repeats = matches!(e.key, key::UP | key::DOWN) || (matches!(e.key, key::LEFT | key::RIGHT) && matches!(shell.screen(), Screen::Menu | Screen::Mixer));
                    held = repeats.then_some((e.key, now.wrapping_add(REPEAT_DELAY_MS)));
                }
            }
            Some(e) if e.kind == EV_KEY_UP => {
                if held.is_some_and(|h| h.0 == e.key) {
                    held = None;
                }
                if e.key == key::STAR {
                    if star == Some(false) {
                        pressed = Some(key::STAR);
                    }
                    star = None;
                }
                if let Some((k, _)) = long {
                    if k == e.key {
                        long = None;
                        pressed = Some(k);
                    }
                }
            }
            _ => {
                if let Some((k, at)) = long {
                    if now.wrapping_sub(at) < u32::MAX / 2 {
                        long = None;
                        speed = favourite_key(k).filter(|_| shell.screen() == Screen::Home);
                        let host = Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage));
                        if speed.is_some() {
                            pressed = Some(k);
                        } else if k == key::OK {
                            shell.open_options(&mut ui, &host);
                        } else if k == key::UP {
                            shell.open_control(&mut ui, &host);
                        } else {
                            shell.open_recents(&mut ui, &host);
                        }
                    }
                }
                if let Some((k, at)) = held {
                    if now.wrapping_sub(at) < u32::MAX / 2 {
                        pressed = Some(k);
                        held = Some((k, now.wrapping_add(REPEAT_MS)));
                    }
                }
            }
        }
        #[cfg(feature = "autobench")]
        if pressed.is_none() && !autobench_done && now > 3000 {
            // emulator measurements: run the UI benchmark once, a few seconds after boot, without driving the menus by key
            autobench_done = true;
            let fake = spare_book(sys);
            for _ in 0..40 {
                fake.add("Benchmark contact", "5550100");
            }
            benchmark(sys, &mut ui, &mut shell, &mut Board::<S>::new(&mgr, fake, pictures, None), hooks);
            sys.touch();
            continue;
        }
        // the pages of the menu beside the one on show
        if shell.screen() != Screen::Menu {
            near = None;
        } else if pressed.is_none() && near != Some(shell.sel / crate::launcher::PAGE) && !mgr.preload(&mut sys.storage, shell.sel) {
            near = Some(shell.sel / crate::launcher::PAGE);
        }
        let Some(k) = pressed else { continue };
        let before = shell.screen();
        // the FM side key opens the radio, except on the lock screen
        let radio = (k == key::EXT_A && before != Screen::Lock).then(|| mgr.find(&mut sys.storage, RADIO_ID)).flatten();
        let action = match radio {
            Some((i, _)) => Action::Launch(i),
            None if speed.is_some() => shell.speed_dial(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), speed.unwrap_or(0)),
            None => shell.key(&mut ui, &mut Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), k),
        };
        // No card at boot: look again when the launcher is opened (at most every 20 s, the search takes about a second)
        if shell.screen() == Screen::Menu && before != Screen::Menu && sys.storage.card_missing() && sys.storage.retry_mount() {
            card_appeared(sys, &mut mgr, &mut shell);
            shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Menu, shell.redraw_sel());
        }
        #[cfg(feature = "dev")]
        if shell.screen() == Screen::Tests && before != Screen::Tests {
            crate::testrun::refresh_switches(sys, &mut shell);
            let sel = shell.sel;
            shell.show(&mut ui, &Board::<S>::new(&mgr, book_ref(), pictures, None), Screen::Tests, sel);
        }
        #[cfg(feature = "dev")]
        let action = if let Action::RunTest(i) = action {
            held = None;
            let (next, table) = crate::testrun::run(sys, &mut shell, i);
            let host = Board::<S>::new(&mgr, book_ref(), pictures, None);
            if table {
                shell.show_table(&mut ui, &host);
            } else if core::mem::take(&mut shell.online_asked) {
                shell.show_online(&mut ui, &host);
            } else if next == Action::None {
                shell.show_tests(&mut ui, &host, i);
            }
            ui.invalidate();
            render_fast(sys, &mut ui);
            sys.touch();
            next
        } else {
            action
        };
        match action {
            Action::None => {}
            #[cfg(feature = "dev")]
            Action::RunTest(_) => {}
            Action::Launch(i) => {
                held = None;
                after_star = None;
                saver.flush(sys, &mut shell, false);
                let Some(tile) = mgr.get(&mut sys.storage, i) else {
                    shell.toast(&ui, "Card error");
                    continue;
                };
                let wanted = tile.permissions();
                if wanted != 0 {
                    let granted = permission_check(sys, &mut ui, &mut shell, tile.id(), tile.name(), wanted);
                    // the question took the place of the shell's page
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), shell.screen(), shell.redraw_sel());
                    sys.grant_next_app(granted);
                }
                shell.zoom_in(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), i);
                play(sys, &mut ui);
                sys.language = shell.language;
                let started = mgr.launch(sys, &tile);
                if started.is_err() {
                    sys.log("launch failed");
                }
                shell.set_volume(sys.volume());
                if sys.take_installed() {
                    rescan(sys, &mut mgr, &shell);
                    extensions_changed(sys, &mgr, &mut shell);
                    shell.info.card = sys.storage.space("/");
                }
                // the app may have drawn into either frame
                sys.display.flush();
                sys.display.wait_idle();
                // SAFETY: single-threaded, no reference is kept.
                if unsafe { core::mem::take(&mut *core::ptr::addr_of_mut!(SCREEN_KEPT)) } {
                    restore_wallpaper(sys, &mut shell, pictures);
                }
                shell.zoom_out(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)));
                if started == Err(sc_kernel::LoadError::Screen) {
                    shell.toast(&ui, "Needs a larger screen");
                }
                ui.invalidate();
            }
            Action::Uninstall => {
                let Some(tile) = shell.info_tile else { continue };
                let gone = uninstall(sys, &mut shell, tile.id());
                rescan(sys, &mut mgr, &shell);
                shell.info.card = sys.storage.space("/");
                let at = shell.menu_sel.min(mgr.count().saturating_sub(1));
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Menu, at);
                shell.toast(&ui, if gone { "Deleted" } else { "Card error" });
            }
            Action::MoveTile(from, to) => {
                let moved = mgr.swap(&mut sys.storage, from, to);
                shell.tile_moved(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), to, moved);
            }
            #[cfg(feature = "dev")]
            Action::Benchmark => {
                held = None;
                let fake = spare_book(sys);
                for _ in 0..40 {
                    fake.add("Benchmark contact", "5550100");
                }
                benchmark(sys, &mut ui, &mut shell, &mut Board::<S>::new(&mgr, fake, pictures, None), hooks);
                sys.touch();
            }
            Action::Tones(of) => {
                held = None;
                // SAFETY: single-threaded, and no `Board` is in use.
                unsafe { (*core::ptr::addr_of_mut!(TONES)).scan(&mut sys.storage) };
                shell.choose_tone(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), of);
            }
            Action::PreviewWallpaper(n) => {
                held = None;
                let host = Board::<S>::new(&mgr, book_ref(), pictures, None);
                let paper = Wallpaper::gradient(n).or_else(|| {
                    let frame = match n.checked_sub(wallpaper::count()) {
                        None => {
                            next_look = wallpaper::new_look(next_look, sys.platform.millis() ^ sys.platform.rtc_seconds().unwrap_or(0) << 12);
                            motion.start(next_look);
                            let (frame, work) = scratch(sys);
                            wallpaper::paint(sys, n, colors, next_look, next_look as u16, frame, work.bytes()).then_some(frame)
                        }
                        Some(i) => {
                            // decoding takes a moment on the phone
                            shell.wallpaper_loading(&ui);
                            ui.refresh_now(&mut sys.display, sys.platform.millis());
                            sys.display.flush();
                            load_picture(sys, pictures.path(i))
                        }
                    };
                    frame.map(|f| Wallpaper::Picture(bytes(f)))
                });
                match paper {
                    Some(p) => shell.preview_wallpaper(&mut ui, &host, p),
                    None => {
                        shell.show(&mut ui, &host, Screen::Wallpapers, n);
                        shell.wallpaper_failed(&ui);
                    }
                }
                sys.touch();
            }
            Action::DefaultWallpaper => {
                look = wallpaper::parse("").1;
                motion.start(look);
                built_in_wallpaper(sys, &mut shell, wallpaper::default(), look);
                // the settings were reset: the tiles go back to their first places
                mgr.forget(&mut sys.storage);
                rescan(sys, &mut mgr, &shell);
            }
            Action::SetWallpaper(n) => {
                held = None;
                match n.checked_sub(wallpaper::count()) {
                    None => {
                        // the preview has painted it
                        let paper = Wallpaper::gradient(n).unwrap_or_else(|| Wallpaper::Picture(copy_to_wallpaper(scratch(sys).0)));
                        shell.set_wallpaper(paper, wallpaper::name(n).unwrap_or(""));
                        shell.wallpaper_source = settings::Source::new(wallpaper::source(n, next_look).as_str());
                        look = next_look;
                    }
                    Some(i) => {
                        let frame = scratch(sys).0;
                        keep_wallpaper(&mut shell, frame, pictures.name(i));
                        shell.wallpaper_source = settings::Source::new(pictures.path(i));
                    }
                }
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Home, 0);
            }
            Action::SetLanguage(n) => {
                let code = shell.languages.code(n);
                let ok = shell.languages.load(&mut sys.storage, code);
                shell.language = if ok { code } else { crate::lang::ENGLISH };
                shell.renew_notices();
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Language, n);
                if !ok {
                    shell.toast(&ui, "Damaged language file");
                }
            }
            Action::SaveContact => {
                held = None;
                let (at, name, number) = shell.edited_contact();
                // SAFETY: single-threaded; no `book_ref` is alive here.
                let book = unsafe { &mut *core::ptr::addr_of_mut!(CONTACTS) };
                let full = at.is_none() && book.is_full();
                match book.put(at, name, number) {
                    Some(i) => {
                        let message = save_book(sys, &mut shell).unwrap_or("Contact saved");
                        shell.contacts_changed(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), i);
                        shell.toast(&ui, message);
                    }
                    None => shell.toast(&ui, if full { "The contact list is full" } else { "Enter a name or a number" }),
                }
            }
            Action::DeleteContact(i) => {
                held = None;
                // SAFETY: as above.
                unsafe { (*core::ptr::addr_of_mut!(CONTACTS)).remove(i) };
                let message = save_book(sys, &mut shell).unwrap_or("Contact deleted");
                shell.contacts_changed(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), i);
                shell.toast(&ui, message);
            }
            Action::Favourite(i, digit) => {
                held = None;
                // SAFETY: as above.
                unsafe { (*core::ptr::addr_of_mut!(CONTACTS)).set_key(i, digit) };
                let message = save_book(sys, &mut shell).unwrap_or(if digit == 0 { "Removed from favourites" } else { "Added to favourites" });
                shell.favourite_set(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), i, message);
            }
            Action::SendMessage => {
                held = None;
                match post.send(sys, &mut shell, now) {
                    None => shell.message_leaves(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage))),
                    Some(wrong) => shell.toast(&ui, wrong),
                }
            }
            Action::ResendMessage(id) => {
                held = None;
                match post.send_again(sys, id, now) {
                    None => shell.message_sent_again(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage))),
                    Some(wrong) => shell.toast(&ui, wrong),
                }
            }
            Action::ChangeMessages(what) => {
                if what != crate::sms::Edit::Read {
                    held = None;
                }
                let kept = shell.is_writing();
                shell.change_messages(messages(), what);
                post.changed(&mut shell);
                shell.messages_changed(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), what);
                if what == crate::sms::Edit::Keep && kept {
                    shell.toast(&ui, "Draft saved");
                }
            }
            Action::Dial => {
                held = None;
                if sys.platform.gsm_net().state != NetState::Home {
                    shell.toast(&ui, "Not in the network");
                } else if sys.platform.gsm_dial(shell.dialled()) {
                    post.looked_at = None;
                } else {
                    shell.toast(&ui, "This number cannot be called");
                }
            }
            Action::SendCode => {
                held = None;
                if sys.platform.gsm_net().state != NetState::Home {
                    shell.toast(&ui, "Not in the network");
                } else if sys.platform.gsm_ussd(shell.code_to_send()) {
                    let now = sys.platform.gsm_net().ussd;
                    shell.code_sent(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), now);
                } else {
                    shell.toast(&ui, "Wait for the last code to end");
                }
            }
            Action::StopCode => {
                held = None;
                sys.platform.gsm_ussd_stop();
            }
            Action::Call(order) => {
                held = None;
                sys.platform.gsm_call(order);
            }
            Action::ChangeCalls(what) => {
                held = None;
                calls().edit(what, crate::clock::get(now));
                post.missed(&mut shell);
                shell.calls_changed(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), what);
            }
            Action::Network => {
                held = None;
                shell.flight = None;
                let net = sys.platform.gsm_net();
                if let Some(message) = Post::pin_prompt(net) {
                    (shell.net_line, shell.pin_tries) = (message, net.pin_tries);
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::SimPin, 0);
                } else {
                    post.switch(sys);
                }
            }
            Action::Torch => {
                if !sys.platform.set_torch(!shell.torch) {
                    shell.toast(&ui, "This phone has no torch");
                } else {
                    shell.torch = sys.platform.torch_on();
                    shell.show_again(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)));
                }
            }
            Action::Flight => {
                if let Some((network, bluetooth)) = shell.flight.take() {
                    if network {
                        post.switch(sys);
                    }
                    if bluetooth {
                        bt_power_on(sys, &mut ui, &mut shell, &mgr, pictures);
                    }
                } else {
                    let network = !matches!(sys.platform.gsm_net().state, NetState::Off | NetState::NoCard | NetState::Broken | NetState::Refused(_));
                    let bluetooth = shell.bt.state.ready();
                    if network {
                        post.switch(sys);
                    }
                    if bluetooth {
                        let _ = bt_ask(sys, &mut shell, Wish::Off);
                    }
                    shell.flight = Some((network, bluetooth));
                }
                shell.show_again(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)));
            }
            Action::SubmitSimPin => {
                held = None;
                let (mut digits, len) = core::mem::take(&mut shell.sim_pin);
                if Post::pin_prompt(sys.platform.gsm_net()).is_some() {
                    post.pin_pending = sys.platform.gsm_on(0, core::str::from_utf8(&digits[..len]).unwrap_or(""));
                }
                digits.fill(0);
                shell.show_group(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)));
            }
            Action::ImportContacts => {
                held = None;
                let found = spare_book(sys);
                found.load(&mut sys.storage);
                // SAFETY: single-threaded; nothing holds the book here.
                let added = unsafe { (*core::ptr::addr_of_mut!(CONTACTS)).merge(found) };
                let message = if added == 0 { "No new contacts found" } else { save_book(sys, &mut shell).unwrap_or("Contacts imported") };
                shell.toast(&ui, message);
                sys.touch();
            }
            #[cfg(feature = "dev")]
            Action::AudioTest => {
                held = None;
                audio_session(sys, &mut ui, &mut shell, &mgr, pictures);
            }
            Action::BtVisible => {
                let on = !shell.bt.state.is_visible() && !shell.bt.state.paired();
                let done = bt_ask(sys, &mut shell, Wish::Visible(on));
                let (to, sel) = (shell.screen(), shell.sel);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), to, sel);
                if to == Screen::BtSettings && done.is_err() {
                    shell.toast(&ui, "Could not become visible");
                }
            }
            Action::PowerOff => {
                saver.flush(sys, &mut shell, true);
                sys.display.flush();
                (hooks.backlight)(0);
                if sys.power_bank_on() {
                    let _ = sys.set_power_bank(false);
                    shell.set_power_bank(sys.power_bank_on());
                }
                sys.release_charger();
                sys.platform.power_off();
                // still here: this board cannot
                (hooks.backlight)(shell.backlight_percent());
                shell.toast(&ui, "Power off failed");
            }
            Action::BtConfirm(accept) => {
                let _ = bt_ask(sys, &mut shell, Wish::Confirm(accept));
            }
            Action::BtUnpair => {
                let _ = bt_ask(sys, &mut shell, Wish::Unpair);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, 0);
            }
            Action::BtSend(i) => {
                let message = match bt_ask(sys, &mut shell, Wish::Send { path: pictures.path(i), name: pictures.name(i), size: pictures.size(i) }) {
                    Ok(()) => "Sending...",
                    Err(Refusal::Busy) => "Bluetooth is busy",
                    Err(Refusal::Failed) => "Could not send",
                };
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, 0);
                shell.toast(&ui, message);
            }
            Action::BtPairLaptop(addr) => {
                let name = shell.bt_found_name(addr);
                let done = bt_ask(sys, &mut shell, Wish::Pair { addr, name: name.as_str() });
                let (to, sel) = (shell.screen(), shell.sel);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), to, sel);
                if to == Screen::BtSettings && done.is_err() {
                    shell.toast(&ui, "Could not start pairing");
                }
            }
            Action::BtPower(true) => {
                shell.flight = None;
                bt_power_on(sys, &mut ui, &mut shell, &mgr, pictures)
            }
            Action::BtPower(false) => {
                let _ = bt_ask(sys, &mut shell, Wish::Off);
                let (screen, sel) = bt_page(&shell);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), screen, sel);
            }
            Action::BtSearch => {
                shell.bt.busy = Some("Searching...");
                let sel = shell.sel;
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, sel);
                render_fast(sys, &mut ui);
                let done = bt_ask(sys, &mut shell, Wish::Search);
                shell.bt.busy = None;
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, sel);
                if done.is_err() {
                    shell.toast(&ui, "Search failed");
                }
            }
            #[cfg(feature = "dev")]
            Action::ColorTest => {
                held = None;
                color_test(sys, shell.color_mode());
                sys.display.set_color_mode(shell.color_mode());
                ui.invalidate();
                render_fast(sys, &mut ui);
            }
            Action::UsbStorage => {
                held = None;
                usb_session(sys, &mut ui, &mut shell, &mut mgr, pictures);
            }
            #[cfg(feature = "dev")]
            Action::DisplayTest => {
                held = None;
                display_test(sys);
                render_fast(sys, &mut ui);
            }
        }
    }
}

/// Ask the Bluetooth session for something and take over what became of it.
fn bt_ask<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell, wish: Wish) -> Result<(), Refusal> {
    let done = sys.bt_ask(wish);
    shell.bt.state = *sys.bt();
    done
}

/// Show what happened in the Bluetooth session.
fn bt_event<D: Display, K: Keypad, S: Storage, P: Platform>(event: Event, sys: &mut System<D, K, S, P>, ui: &mut Ui, shell: &mut Shell, mgr: &AppManager, pictures: &Pictures) {
    let settings = matches!(shell.screen(), Screen::BtSettings | Screen::Control);
    match event {
        Event::Changed | Event::Paired | Event::NotPaired(_) => {
            if settings {
                let sel = shell.sel;
                shell.show(ui, &Board::new(mgr, book_ref(), pictures, Some(&mut sys.storage)), shell.screen(), sel);
            }
        }
        Event::Received => unsafe { (*core::ptr::addr_of_mut!(PICTURES)).scan(&mut sys.storage) },
        _ => {}
    }
    let message = match event {
        Event::Paired if settings => "Paired",
        Event::NotPaired(why) if settings => match why {
            NotPaired::Hidden => "No longer visible",
            NotPaired::Cancelled => "Pairing cancelled",
            NotPaired::TimedOut => "Pairing timed out",
            NotPaired::Failed => "Pairing failed",
        },
        Event::Sent => "Sent",
        Event::NotSent(2) => "It cannot receive files",
        Event::NotSent(5) => "Refused by the device",
        Event::NotSent(_) => "Could not send",
        _ => return,
    };
    shell.toast(ui, message);
}

/// Where a change of Bluetooth is shown: on the control panel if that is open, else on its page.
fn bt_page(shell: &Shell) -> (Screen, usize) {
    if shell.screen() == Screen::Control { (Screen::Control, shell.sel) } else { (Screen::BtSettings, 0) }
}

/// Turn the radio on, with "Turning on..." on screen: it takes seconds.
fn bt_power_on<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, shell: &mut Shell, mgr: &AppManager, pictures: &Pictures) {
    let (screen, sel) = bt_page(shell);
    shell.bt.busy = Some("Turning on...");
    shell.show(ui, &Board::new(mgr, book_ref(), pictures, Some(&mut sys.storage)), screen, sel);
    render_fast(sys, ui);
    let done = bt_ask(sys, shell, Wish::On);
    shell.bt.busy = None;
    shell.show(ui, &Board::new(mgr, book_ref(), pictures, Some(&mut sys.storage)), screen, sel);
    if done.is_err() {
        shell.toast(ui, "Could not turn on Bluetooth");
    }
}

/// The contact book, for reading. Callers must not keep the reference across code that changes the book.
/// The digit of key `k`, if it has a favourite.
fn favourite_key(k: u16) -> Option<u8> {
    let digit = k.checked_sub(key::DIGIT0).filter(|d| (2..=9).contains(d))? as u8;
    book_ref().favourite(digit).map(|_| digit)
}

/// The MIDI files on the card, as they were when the user last chose a tone.
static mut TONES: Tones = Tones::new();

fn tones() -> &'static Tones {
    // SAFETY: single-threaded; only `Action::Tones` changes it, between two screens.
    unsafe { &*core::ptr::addr_of!(TONES) }
}

fn book_ref() -> &'static Contacts {
    // SAFETY: single-threaded; see above.
    unsafe { &*core::ptr::addr_of!(CONTACTS) }
}

/// The idle app arena as a buffer for the serialized contact book.
fn book_buffer<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) -> &'static mut [u8] {
    let (_, arena) = sys.storage_and_scratch();
    assert!(arena.len() * 4 >= BOOK_MAX);
    // SAFETY: large enough, any contents are valid bytes, and no app is running while the OS uses it.
    unsafe { core::slice::from_raw_parts_mut(arena.as_mut_ptr() as *mut u8, BOOK_MAX) }
}

fn saving_after(result: Result<(), Error>) -> Saving {
    match result {
        Ok(()) => Saving::Ready,
        Err(Error::Unsupported | Error::NotFound) => Saving::Unavailable,
        Err(Error::TooLarge) => Saving::Damaged,
        Err(Error::Io | Error::Busy) => Saving::Failed,
    }
}

/// Save now, even if a contact with the network has to end first.
fn save_sure<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, slot: usize, data: &[u8]) -> Result<(), Error> {
    let t = sys.platform.millis();
    loop {
        match sys.platform.save_record(slot, data) {
            Err(Error::Busy) if sys.platform.millis().wrapping_sub(t) < 10_000 => {
                sys.platform.watchdog_feed();
                sys.platform.idle(10);
            }
            r => return r,
        }
    }
}

fn failure_message(saving: Saving) -> Option<&'static str> {
    match saving {
        Saving::Ready => None,
        Saving::Unavailable => Some("Not saved: no storage"),
        Saving::Damaged => Some("Not saved: bad data"),
        Saving::Failed => Some("Settings not saved"),
    }
}

/// Save the contact book. Returns what to tell the user if it could not be saved.
fn save_book<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell) -> Option<&'static str> {
    let buf = book_buffer(sys);
    let n = book_ref().encode(buf);
    shell.hardware.saving = saving_after(save_sure(sys, store::CONTACTS, &buf[..n]));
    failure_message(shell.hardware.saving)
}

/// Writes the settings to flash when they have changed.
struct Saver {
    saved: ([u8; settings::ENCODED_MAX], usize),
    seen: ([u8; settings::ENCODED_MAX], usize),
    changed_at: u32,
    warned: bool,
}

impl Saver {
    /// `was`: what the phone's memory holds. If that lacks what came from the card, it is written soon.
    fn new(shell: &Shell, was: &[u8]) -> Self {
        let now = Self::encode(shell);
        if (shell.bond.is_some() || !shell.grants.is_empty()) && was != &now.0[..now.1] {
            return Saver { saved: ([0; settings::ENCODED_MAX], 0), seen: now, changed_at: 0, warned: false };
        }
        Saver { saved: now, seen: now, changed_at: 0, warned: false }
    }

    fn encode(shell: &Shell) -> ([u8; settings::ENCODED_MAX], usize) {
        let mut b = [0; settings::ENCODED_MAX];
        let n = shell.encode_settings(&mut b);
        (b, n)
    }

    fn tick<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &mut Shell, now: u32) -> Option<&'static str> {
        shell.input_method = input::get().code(); // an app may have changed it
        shell.bond = sys.bt_bond();
        if core::mem::take(&mut shell.vault_gone) {
            sys.vault = None;
        }
        shell.vault = sys.vault;
        let current = Self::encode(shell);
        if current != self.seen {
            (self.seen, self.changed_at) = (current, now);
        }
        if self.seen != self.saved && now.wrapping_sub(self.changed_at) >= SAVE_DELAY_MS {
            self.flush(sys, shell, false);
            let message = failure_message(shell.hardware.saving);
            // once is enough: every further change would fail the same way
            if message.is_some() && !core::mem::replace(&mut self.warned, true) {
                return message;
            }
        }
        None
    }

    fn flush<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &mut Shell, sure: bool) {
        let current = Self::encode(shell);
        if current == self.saved {
            return;
        }
        let data = &current.0[..current.1];
        let result = match sure {
            true => save_sure(sys, store::SETTINGS, data),
            false => sys.platform.save_record(store::SETTINGS, data),
        };
        if !sure && matches!(result, Err(Error::Busy)) {
            return; // the next tick tries again
        }
        shell.hardware.saving = saving_after(result);
        // a failed save is not retried until something changes again
        (self.saved, self.seen) = (current, current);
    }
}

/// Remove an app or extension with everything the phone knows about it, and its files if the user marked that.
pub(crate) fn uninstall<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell, id: &str) -> bool {
    let gone = sys.uninstall(id);
    if gone {
        shell.grants.forget(id_hash(id));
    }
    gone && (!shell.removal.data || sc_hal::card::remove_data(&mut sys.storage, id))
}

/// Look for the apps again, in the firmware and on the card. No app may be running: its memory is used.
fn rescan<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, mgr: &mut AppManager, shell: &Shell) {
    let (st, scratch) = sys.storage_and_scratch();
    mgr.scan(st, scratch, &|name| shell.rank(name));
}

/// A card was inserted after boot: list its apps and pictures and tell the Info screens about it.
fn card_appeared<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, mgr: &mut AppManager, shell: &mut Shell) {
    arrange_card(sys);
    rescan(sys, mgr, shell);
    // SAFETY: single-threaded; nothing holds the list while the shell loop calls this.
    unsafe { (*core::ptr::addr_of_mut!(PICTURES)).scan(&mut sys.storage) };
    extensions_changed(sys, mgr, shell);
    shell.info = Info { card: sys.storage.space("/"), phone: sys.storage.space("/Phone memory") };
}

/// Bring the card into the order of this system.
fn arrange_card<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) {
    let platform = &mut sys.platform;
    sc_hal::card::arrange(&mut sys.storage, &mut || platform.watchdog_feed());
}

/// What older systems kept on the card and this one keeps with the settings: the paired device and the permissions of the apps. The
/// files go at the first start that finds them in the phone's own memory.
fn take_over<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell) {
    const BOND: &str = "/BTBOND.BIN";
    const PERMS: &str = "/saves/PERMS.DAT";
    let (mut bond, mut perms) = ([0; core::mem::size_of::<sc_kernel::bluetooth::Bond>()], [0; settings::Grants::MOST * 8]);
    if let Ok(n) = sys.storage.read(BOND, 0, &mut bond) {
        if shell.bond.is_some() {
            let _ = sys.storage.remove(BOND);
        } else if n == bond.len() {
            shell.bond = Some(bond);
        }
    }
    if let Ok(n) = sys.storage.read(PERMS, 0, &mut perms) {
        if !shell.grants.is_empty() {
            let _ = sys.storage.remove(PERMS);
            let _ = sys.storage.remove("/saves"); // if nothing else is in it
        } else {
            shell.grants = settings::Grants::read(&perms[..n]);
        }
    }
    sys.set_bt_bond(shell.bond);
    sys.vault = shell.vault;
}

/// Look for extensions on the card and load the wallpaper engine. Overwrites the arena.
fn find_extensions<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, mgr: &AppManager) {
    use sc_kernel::ext::{installed, Place, DIR, MAX};
    // the index knows which packages are extensions
    let (mut files, mut n) = ([Place::NONE; 2 * MAX], 0);
    let known = mgr.extensions(&mut sys.storage, &mut |name, size| {
        if let Some((to, p)) = files.get_mut(n).zip(Place::new(DIR, name, 0, size)) {
            (*to, n) = (p, n + 1);
        }
    });
    if known {
        installed().clear();
        files[..n].iter().for_each(|f| installed().add(&mut sys.storage, *f));
    } else {
        installed().scan(&mut sys.storage);
    }
    sys.load_engine();
    wallpaper::set_styles(sys.engine().names());
}

/// The extensions on the card may be other ones: use what is there now.
fn extensions_changed<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, mgr: &AppManager, shell: &mut Shell) {
    find_extensions(sys, mgr);
    load_language(sys, shell);
    if shell.wallpaper_source.as_str().starts_with('#') {
        // SAFETY: single-threaded, and `PICTURES` changes only between two screens.
        restore_wallpaper(sys, shell, unsafe { &*core::ptr::addr_of!(PICTURES) });
    }
}

/// Find the language packs and text entry modules on the card and load the chosen ones.
fn load_language<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell) {
    shell.languages.scan(&mut sys.storage);
    shell.languages.load(&mut sys.storage, shell.language);
    input::get().scan(&mut sys.storage);
}

/// Read the battery and the RTC. Returns whether the status bar has something new to show.
fn measure<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell) -> bool {
    sys.set_charge_limit(shell.charge_limit);
    let reading = sys.battery();
    let other = shell.battery_read(sys.platform.millis(), reading, sys.power());
    shell.hardware.battery_registers = if shell.hardware.battery.is_none() { sys.platform.battery_registers() } else { None };
    shell.hardware.rtc = sys.platform.rtc_seconds();
    #[cfg(feature = "dev")]
    if shell.hardware.pa_reading.is_none() {
        shell.hardware.pa_reading = sys.platform.speaker_select_reading();
    }
    #[cfg(feature = "dev")]
    if shell.hardware.dma_full.is_none() {
        shell.hardware.dma_full = sys.platform.dma_full_channels();
    }
    draw::set_battery(shell.hardware.battery.map(|_| (shell.hardware.charge.percent(), shell.power == sc_kernel::Power::Charging))) || other
}

/// The wallpaper to start with: the saved choice, or else a `/wallpaper.*` picture on the card.
fn restore_wallpaper<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell, pictures: &Pictures) {
    let source = shell.wallpaper_source;
    let path = source.as_str();
    if path.starts_with('#') {
        // while its extension is away the choice is kept, and the first wallpaper shown
        let (n, look) = wallpaper::parse(path);
        built_in_wallpaper(sys, shell, n.unwrap_or(wallpaper::default()), look);
        return;
    }
    if !path.is_empty() {
        if let Some(frame) = load_picture(sys, path) {
            let name = (0..pictures.len()).find(|&i| pictures.path(i) == path).map_or(path, |i| pictures.name(i));
            keep_wallpaper(shell, frame, name);
            return;
        }
    }
    for path in ["/wallpaper.jpg", "/wallpaper.png", "/wallpaper.bmp"] {
        if let Some(frame) = load_picture(sys, path) {
            keep_wallpaper(shell, frame, &path[1..]);
            return;
        }
    }
    built_in_wallpaper(sys, shell, wallpaper::default(), wallpaper::parse("").1);
}

fn built_in_wallpaper<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell, n: usize, look: u32) {
    let paper = Wallpaper::gradient(n).unwrap_or_else(|| Wallpaper::Picture(paint_wallpaper(sys, n, shell.wallpaper_colors, look, look as u16)));
    shell.set_wallpaper(paper, wallpaper::name(n).unwrap_or(""));
}

/// Paint one of the styles into the frame of the wallpaper in use. No app may be running.
fn paint_wallpaper<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, n: usize, colors: usize, look: u32, phase: u16) -> &'static [u8] {
    // SAFETY: single-threaded, and no UI image is drawn meanwhile.
    let frame = unsafe { &mut *core::ptr::addr_of_mut!(WALLPAPER) };
    let work = scratch(sys).1.bytes();
    wallpaper::paint(sys, n, colors, look, phase, frame, work);
    bytes(frame)
}

/// The idle app arena, split into a frame for a wallpaper candidate and the decoder's working memory.
fn scratch<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) -> (&'static mut Frame, &'static mut Scratch) {
    let (_, arena) = sys.storage_and_scratch();
    let need = core::mem::size_of::<Frame>() + core::mem::size_of::<Scratch>();
    assert!(arena.len() * 4 >= need);
    let base = arena.as_mut_ptr() as *mut u8;
    // SAFETY: the arena is large enough and word aligned, both types are plain arrays valid for any contents, and no
    // app is running. The references are only used until the next launch: the preview screen cannot launch apps.
    unsafe { (&mut *(base as *mut Frame), &mut *(base.add(core::mem::size_of::<Frame>()) as *mut Scratch)) }
}

/// An empty book at the end of the idle arena, for the moment: contacts that are imported, and stand-ins for the contact-list timings, so
/// that they do not depend on what is on the card. Good until something else is done at the end of the arena.
fn spare_book<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) -> &'static mut Contacts {
    let (_, arena) = sys.storage_and_scratch();
    // a word more than it takes, for its alignment
    let words = core::mem::size_of::<Contacts>().div_ceil(4) + core::mem::align_of::<Contacts>().div_ceil(4);
    let from = arena.len() - words;
    let start = arena[from..].as_mut_ptr() as *mut u8;
    let book = start.wrapping_add(start.align_offset(core::mem::align_of::<Contacts>())) as *mut Contacts;
    // SAFETY: inside the arena, aligned, and written before it is used; no app is running, and what the shell does meanwhile (reading vCards,
    // drawing) does not touch the end of the arena.
    unsafe {
        book.write(Contacts::new());
        &mut *book
    }
}

struct File<'a, S> {
    storage: &'a mut S,
    path: &'a str,
}

impl<S: Storage> sc_image::Src for File<'_, S> {
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize {
        self.storage.read(self.path, off, buf).unwrap_or(0)
    }
}

/// Decode a picture file as a wallpaper, into the scratch frame.
fn load_picture<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, path: &str) -> Option<&'static mut Frame> {
    let (frame, work) = scratch(sys);
    if !sys.picture_load(path, Mode::Cover, W, H, frame, work.bytes()) && !sc_image::decode(&mut File { storage: &mut sys.storage, path }, Mode::Cover, frame, work) {
        return None;
    }
    wallpaper::darken(frame);
    Some(frame)
}

fn bytes(frame: &'static Frame) -> &'static [u8] {
    // SAFETY: any u16 array is a valid byte array of twice the length (and the target is little-endian).
    unsafe { core::slice::from_raw_parts(frame.as_ptr() as *const u8, core::mem::size_of::<Frame>()) }
}

fn copy_to_wallpaper(frame: &Frame) -> &'static [u8] {
    // SAFETY: single-threaded. The only other users are UI images, which are not drawn during this copy.
    unsafe {
        let dst = &mut *core::ptr::addr_of_mut!(WALLPAPER);
        dst.copy_from_slice(frame);
        bytes(dst)
    }
}

/// `WALLPAPER` holds the screen of the running app instead, see `keep_screen`.
static mut SCREEN_KEPT: bool = false;

/// Copy what the running app has on the screen to where the wallpaper was: nothing shows it while an app runs.
/// Does nothing if the display has no frame to read.
pub(crate) fn keep_screen(d: &mut dyn Display) {
    let Some((p, stride)) = d.direct(0, 0, W as u16, H as u16).filter(|f| f.1 == W) else { return };
    // SAFETY: `direct` gives H rows of `stride` pixels; `WALLPAPER` as in `copy_to_wallpaper`.
    unsafe {
        core::ptr::copy_nonoverlapping(p, core::ptr::addr_of_mut!(WALLPAPER) as *mut u16, stride * H);
        SCREEN_KEPT = true;
    }
    d.direct_end(0, 0, W as u16, H as u16);
}

pub(crate) fn kept_screen() -> Option<&'static [u8]> {
    // SAFETY: single-threaded; written by `keep_screen` only while no image shows it.
    unsafe { SCREEN_KEPT.then(|| bytes(&*core::ptr::addr_of!(WALLPAPER))) }
}

pub(crate) fn put_screen_back(d: &mut dyn Display) {
    let (Some(px), Some((p, _))) = (kept_screen(), d.direct(0, 0, W as u16, H as u16).filter(|f| f.1 == W)) else { return };
    // SAFETY: as in `keep_screen`.
    unsafe { core::ptr::copy_nonoverlapping(px.as_ptr() as *const u16, p, W * H) };
    d.direct_end(0, 0, W as u16, H as u16);
}

fn keep_wallpaper(shell: &mut Shell, frame: &Frame, name: &str) {
    shell.set_wallpaper(Wallpaper::Picture(copy_to_wallpaper(frame)), name);
}

/// Let the animations just started run to their end. Keys wait.
fn play<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui) {
    let start = sys.platform.millis();
    while ui.animating() && sys.platform.millis().wrapping_sub(start) < 400 {
        ui.run(&mut sys.display, sys.platform.millis());
        sys.display.flush();
        sys.platform.idle(4);
    }
    ui.refresh_now(&mut sys.display, sys.platform.millis());
    sys.display.flush();
}

/// How the shell normally renders: straight into framebuffers when the display has one, else through a full buffer.
fn render_fast<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui) {
    sys.display.set_partial_updates(true);
    sys.display.wait_idle();
    match sys.display.framebuffer() {
        // SAFETY: it is the display's framebuffer, and nothing is being transferred.
        Some(fb) => unsafe { ui.render_direct(fb) },
        None => ui.set_buffer_lines(sc_nui::MAX_LINES),
    }
}

#[cfg(feature = "dev")]
const BENCH_PASSES: usize = 5;

#[cfg(feature = "dev")]
/// Each row is timed in `BENCH_PASSES` passes and the median is shown.
/// Times real interactions the way the shell normally renders (straight into the framebuffer, changed rows only). All rows but "per frame" are latency: from the key
/// press until the panel has the last pixel. "Scroll: per frame" is throughput: frames back to back, where drawing may
/// overlap with the transfer of the previous frame.
fn benchmark<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, shell: &mut Shell, host: &mut Board<S>, hooks: Hooks) {
    fn present<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui) {
        ui.refresh_now(&mut sys.display, sys.platform.millis());
        sys.display.flush();
        sys.display.wait_idle();
    }
    // (label, screen to start from, key to time, repetitions, wait for the panel after each); key 0 = redraw everything
    let tests: [(&'static str, Screen, u16, u32, bool); crate::BENCH_ROWS] = [
        ("Menu: move", Screen::Menu, key::RIGHT, 18, true),
        ("Open menu", Screen::Home, key::SOFT_L, 6, true),
        ("Open contacts", Screen::Home, key::SOFT_R, 6, true),
        ("List: scroll", Screen::Contacts, key::DOWN, 25, true),
        ("Scroll: per frame", Screen::Contacts, key::DOWN, 30, false),
        ("Home redraw", Screen::Home, 0, 8, true),
    ];
    let mut b = Bench { ram_ok: (hooks.ram_exec)(true), ..Bench::default() };
    shell.animate = false;
    for (row, &(name, screen, k, reps, wait)) in tests.iter().enumerate() {
        render_fast(sys, ui);
        let mut avg = [0u32; BENCH_PASSES];
        for slot in avg.iter_mut() {
            // for scrolling, start where every Down moves the list
            let sel = if screen == Screen::Contacts { 4 } else { 0 };
            let mut total = 0;
            shell.show(ui, host, screen, sel);
            present(sys, ui);
            let start = sys.platform.millis();
            for _ in 0..reps {
                if screen == Screen::Home && k != 0 {
                    shell.show(ui, host, screen, 0);
                    present(sys, ui);
                }
                let t0 = sys.platform.millis();
                if k == 0 {
                    ui.invalidate();
                } else {
                    shell.key(ui, host, k);
                }
                if wait {
                    present(sys, ui);
                    total += sys.platform.millis().wrapping_sub(t0);
                } else {
                    ui.refresh_now(&mut sys.display, sys.platform.millis());
                    sys.display.flush();
                }
            }
            if !wait {
                sys.display.wait_idle();
                total = sys.platform.millis().wrapping_sub(start);
            }
            *slot = (total + reps / 2) / reps;
        }
        // the median of the passes: one slow pass (a refresh of the card, a timer) does not show
        avg.sort_unstable();
        b.rows[row].0 = name;
        b.rows[row].1 = avg[BENCH_PASSES / 2];
    }
    render_fast(sys, ui);
    b.cpu = (hooks.cpu_info)();
    shell.animate = true;
    shell.bench = b;
    shell.show(ui, host, Screen::Results, 0);
}

#[cfg(feature = "dev")]
/// Provokes partial-transfer glitches: many bands sent back to back, each one a separate transfer. A healthy display
/// shows clean stripes; lost or garbled transfer tails show up as dots or notches at the right end of the stripes.
/// Left toggles the driver's workarounds, OK runs again, right soft key leaves.
fn display_test<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) {
    use sc_gfx::{draw_text, fill_rect, rgb};
    let (bg, fg) = (rgb(8, 16, 28), rgb(240, 240, 240));
    let mut guard = true;
    loop {
        let d = &mut sys.display;
        d.set_transfer_guard(guard);
        fill_rect(d, 0, 0, sc_nui::W, sc_nui::H, bg);
        draw_text(d, 8, 8, b"Display test", fg, bg);
        if guard {
            draw_text(d, 8, 28, b"Fix: ON", rgb(60, 230, 120), bg);
        } else {
            draw_text(d, 8, 28, b"Fix: OFF", rgb(255, 90, 90), bg);
        }
        draw_text(d, 8, 290, b"Left: fix on/off", fg, bg);
        draw_text(d, 8, 304, b"OK: again   Back: exit", fg, bg);
        d.flush();
        d.wait_idle();
        for pass in 0..12u16 {
            let color = if pass % 2 == 0 { rgb(20, 150, 144) } else { rgb(70, 80, 190) };
            // bands are far enough apart that the driver does not merge them
            for band in 0..6u16 {
                fill_rect(d, 0, 52 + band * 39, sc_nui::W, 8, color);
                d.flush();
            }
        }
        d.wait_idle();
        loop {
            let Some(e) = sys.next_event(u32::MAX) else { continue };
            match (e.kind, e.key) {
                (EV_QUIT, _) | (EV_KEY_DOWN, key::SOFT_R) => {
                    sys.display.set_transfer_guard(true);
                    return;
                }
                (EV_KEY_DOWN, key::LEFT) => guard = !guard,
                (EV_KEY_DOWN, key::OK) => {}
                _ => continue,
            }
            break;
        }
    }
}

#[cfg(feature = "dev")]
/// Gradients for comparing the two pixel formats. Four ramps (grey, red, green, blue), each drawn twice straight to the
/// panel: the upper strip as RGB565, the lower as RGB666. On a 666 panel the lower strip has twice the steps in grey, red
/// and blue (64 against 32), so its bands are half as wide; green is 6 bits in both and must look the same (the control).
/// Any key leaves. Afterwards the panel format is set back to what the Display setting says.
fn color_test<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, setting: sc_hal::ColorMode) {
    use sc_gfx::{draw_text, fill_rect, rgb};
    use sc_hal::{ColorMode, RAMP_BLUE, RAMP_GREEN, RAMP_GREY, RAMP_RED};
    let (bg, fg) = (rgb(8, 16, 28), rgb(240, 240, 240));
    let d = &mut sys.display;
    // frames are drawn in 565 either way; the strips override the panel format themselves
    d.set_color_mode(ColorMode::Rgb565);
    fill_rect(d, 0, 0, sc_nui::W, sc_nui::H, bg);
    draw_text(d, 8, 6, b"Colour test", fg, bg);
    draw_text(d, 8, 20, if setting == ColorMode::Rgb666 { b"Setting: RGB666" } else { b"Setting: RGB565" }, rgb(60, 230, 120), bg);
    let ramps: [(&[u8], u8); 4] = [(b"Grey", RAMP_GREY), (b"Red", RAMP_RED), (b"Green (same)", RAMP_GREEN), (b"Blue", RAMP_BLUE)];
    for (i, (name, _)) in ramps.iter().enumerate() {
        draw_text(d, 8, 38 + i as u16 * 60, name, fg, bg);
        draw_text(d, 150, 38 + i as u16 * 60, b"565 / 666", fg, bg);
    }
    draw_text(d, 8, 290, b"Upper strip 565, lower 666", fg, bg);
    draw_text(d, 8, 304, b"Any key: exit", fg, bg);
    d.flush();
    d.wait_idle();
    for (i, (_, ch)) in ramps.iter().enumerate() {
        let y = 52 + i as u16 * 60;
        d.color_ramp(y, 22, *ch, ColorMode::Rgb565);
        d.color_ramp(y + 24, 22, *ch, ColorMode::Rgb666);
    }
    loop {
        let Some(e) = sys.next_event(u32::MAX) else { continue };
        if e.kind == EV_QUIT || e.kind == EV_KEY_DOWN {
            return;
        }
    }
}

/// Save the frame on screen as `/Screenshots/SHOTnnnn.BMP` (16-bit, top-down). Returns the text for the toast.
fn screenshot<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) -> &'static str {
    let Some(fb) = sc_nui::last_frame() else { return "No screenshot here" };
    let (w, h) = (sys.display.width() as usize, sys.display.height() as usize);
    let mut name = *b"/Screenshots/SHOT0000.BMP";
    let digits = name.len() - 8;
    let _ = sys.storage.mkdir(sc_hal::card::SCREENSHOTS);
    let mut n = 0u32;
    loop {
        for i in 0..4 {
            name[digits + i] = b'0' + (n / 10u32.pow(3 - i as u32) % 10) as u8;
        }
        let path = core::str::from_utf8(&name).unwrap_or("");
        let mut one = [0u8; 1];
        if sys.storage.read(path, 0, &mut one).is_err() {
            break;
        }
        n += 1;
        if n > 9999 {
            return "Too many screenshots";
        }
    }
    let path = core::str::from_utf8(&name).unwrap_or("");
    let mut hd = [0u8; 70];
    let size = 70 + w * h * 2;
    hd[0..2].copy_from_slice(b"BM");
    hd[2..6].copy_from_slice(&(size as u32).to_le_bytes());
    hd[10..14].copy_from_slice(&70u32.to_le_bytes());
    hd[14..18].copy_from_slice(&56u32.to_le_bytes()); // BITMAPV3INFOHEADER: includes the masks
    hd[18..22].copy_from_slice(&(w as i32).to_le_bytes());
    hd[22..26].copy_from_slice(&(-(h as i32)).to_le_bytes()); // top-down
    hd[26..28].copy_from_slice(&1u16.to_le_bytes());
    hd[28..30].copy_from_slice(&16u16.to_le_bytes());
    hd[30..34].copy_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
    hd[34..38].copy_from_slice(&((w * h * 2) as u32).to_le_bytes());
    hd[54..58].copy_from_slice(&0xF800u32.to_le_bytes());
    hd[58..62].copy_from_slice(&0x07E0u32.to_le_bytes());
    hd[62..66].copy_from_slice(&0x001Fu32.to_le_bytes());
    // SAFETY: the display's current frame, `w * h` pixels; pixels are little-endian u16 in memory already.
    let body = unsafe { core::slice::from_raw_parts(fb as *const u8, w * h * 2) };
    match sys.storage.write_file_parts(path, &hd, body) {
        Ok(()) => "Screenshot saved",
        Err(_) => "Cannot write to card",
    }
}

/// Serve the SD card to a USB host until the user stops (Stop / End). The filesystem is not touched meanwhile.
fn usb_session<D: Display, K: Keypad, S: Storage, P: Platform>(
    sys: &mut System<D, K, S, P>,
    ui: &mut Ui,
    shell: &mut Shell,
    mgr: &mut AppManager,
    pictures: &Pictures,
) {
    if !sys.platform.usb_open() {
        shell.toast(ui, sys.display.debug_status().unwrap_or("No USB on this phone"));
        return;
    }
    let mut state = None;
    loop {
        let st = match sys.storage.raw_device() {
            Some(d) => sys.platform.usb_poll(d),
            None => sc_hal::UsbState::Unavailable,
        };
        if state != Some(st) {
            state = Some(st);
            shell.set_usb_line(match st {
                sc_hal::UsbState::Unavailable => "No card",
                sc_hal::UsbState::Idle => "Waiting for a computer",
                sc_hal::UsbState::Enumerating => "Connecting...",
                sc_hal::UsbState::Ready => "Connected",
            });
            shell.show(ui, &Board::<S>::new(mgr, book_ref(), pictures, None), Screen::Usb, 0);
        }
        let now = sys.platform.millis();
        ui.run(&mut sys.display, now);
        match sys.next_event(0) {
            Some(e) if e.kind == EV_QUIT || (e.kind == EV_KEY_DOWN && e.key == key::SOFT_R) => break,
            _ => {}
        }
        if st == sc_hal::UsbState::Unavailable {
            break;
        }
    }
    sys.platform.usb_close();
    // the host may have changed anything: start over with the card
    sys.storage.remount();
    arrange_card(sys);
    rescan(sys, mgr, shell);
    extensions_changed(sys, mgr, shell);
    shell.info = Info { card: sys.storage.space("/"), phone: sys.storage.space("/Phone memory") };
    shell.show_group(ui, &Board::<S>::new(mgr, book_ref(), pictures, None));
}

#[cfg(feature = "dev")]
/// Audio test page: play a looping test signal and let the user change the output settings while it plays.
/// Rows 0 to 3 are the signal, its level and two lab switches (backlight, loop); the rest are the platform's knobs.
fn audio_session<D: Display, K: Keypad, S: Storage, P: Platform>(
    sys: &mut System<D, K, S, P>,
    ui: &mut Ui,
    shell: &mut Shell,
    mgr: &AppManager,
    pictures: &Pictures,
) {
    const RATE: u32 = 16000;
    if !sys.platform.audio_open(RATE) {
        shell.toast(ui, "No audio on this phone");
        return;
    }
    sys.platform.audio_set_volume(255);
    // 0 = bass and a tone, 1 = bass only (55 Hz bursts), 2 = tone only (440 Hz)
    let (mut signal, mut level) = (0u8, 4u8);
    // lab switches: backlight (0 normal, 1 dim, 2 off) and the screen (0 live, 1 frozen: no redraw while keys change the
    // settings; OK brings it back), plus the longest time between two rounds of the loop
    let (mut light, mut frozen) = (0u8, 0u8);
    let (mut gap_max, mut last_round) = (0u32, sys.platform.millis());
    let full_light = (shell.backlight_percent() * 255 / 100) as u8;
    let mut sel = 0usize;
    let mut t = 0u32; // sample counter
    let mut dirty = true;
    let mut skip_gap = false;
    // the sweep (OK): steps through a fixed list of settings with a beep before each; see sweep.rs
    let mut sweeping: Option<Sweep> = None;
    let mut saved = [0u8; 3];
    loop {
        if dirty && frozen == 0 {
            dirty = false;
            let mut rows = [("", 0u8, 0u8); 12];
            rows[0] = (["Mixed", "Bass", "Tone"][signal as usize], 2, signal);
            rows[1] = ("Level", 8, level);
            rows[2] = (["Backlight", "Backlight dim", "Backlight off"][light as usize], 2, light);
            rows[3] = (["Screen live", "Screen frozen"][frozen as usize], 1, frozen);
            let n = sys.platform.audio_tune_count().min(7);
            for i in 0..n {
                if let Some(r) = sys.platform.audio_tune_info(i) {
                    rows[4 + i] = r;
                }
            }
            // dry = times the queue ran empty, gap = longest loop round in ms (both capped at 255); left/right resets
            rows[4 + n] = ("Dry / worst gap ms", gap_max.min(255) as u8, sys.platform.audio_dry().min(255) as u8);
            shell.set_tune_rows(&rows[..5 + n]);
            shell.show(ui, &Board::<S>::new(mgr, book_ref(), pictures, None), Screen::AudioTune, sel);
        }
        // keep the queue full: bursts of 55 Hz bass (0.4 s on, 0.2 s off) and a steady 440 Hz tone
        let mut buf = [0i16; 1024];
        let chunk = sweep::CHUNK;
        while sys.platform.audio_space() >= chunk {
            if let Some(sw) = sweeping.as_mut() {
                if sw.done() {
                    sweeping = None;
                    for (k, i) in [1usize, 3, 4].into_iter().enumerate() {
                        sys.platform.audio_tune_set(i, saved[k]);
                    }
                    dirty = true;
                    break;
                }
                if sw.at_step_start() {
                    let (_, gain, digital, dac) = sweep::STEPS[sw.step];
                    sys.platform.audio_tune_set(1, gain);
                    sys.platform.audio_tune_set(3, dac);
                    sys.platform.audio_tune_set(4, digital);
                }
                sw.fill(&mut buf[..chunk]);
                sys.platform.audio_write(&buf[..chunk]);
                continue;
            }
            for s in buf[..chunk].iter_mut() {
                let on = (t % (RATE * 6 / 10)) < RATE * 4 / 10;
                let bass = if on { sine(t.wrapping_mul(55 * (u32::MAX / RATE))) } else { 0 };
                let tone = sine(t.wrapping_mul(440 * (u32::MAX / RATE)));
                let v = match signal {
                    0 => (bass * 6 + tone * 3) / 10,
                    1 => bass,
                    _ => tone * 8 / 10,
                };
                *s = (v * level as i32 / 5).clamp(-32768, 32767) as i16;
                t = t.wrapping_add(1);
            }
            sys.platform.audio_write(&buf[..chunk]);
        }
        let now = sys.platform.millis();
        if !core::mem::take(&mut skip_gap) {
            gap_max = gap_max.max(now.wrapping_sub(last_round));
        }
        last_round = now;
        if frozen == 0 {
            ui.run(&mut sys.display, now);
        }
        let Some(e) = sys.next_event(0) else { continue };
        if e.kind == EV_QUIT {
            break;
        }
        if e.kind != EV_KEY_DOWN {
            continue;
        }
        if sweeping.take().is_some() {
            // any key stops the sweep and puts the settings back
            for (k, i) in [1usize, 3, 4].into_iter().enumerate() {
                sys.platform.audio_tune_set(i, saved[k]);
            }
            dirty = true;
            continue;
        }
        let rows = 5 + sys.platform.audio_tune_count().min(7);
        match e.key {
            key::SOFT_R => break,
            key::OK | key::SOFT_L if frozen == 0 => {
                for (k, i) in [1usize, 3, 4].into_iter().enumerate() {
                    saved[k] = sys.platform.audio_tune_info(i).map_or(0, |r| r.2);
                }
                sweeping = Some(Sweep::new());
                continue;
            }
            key::OK if frozen == 1 => {
                frozen = 0;
                dirty = true;
                skip_gap = true; // the redraw that follows is not a keypress
                continue;
            }
            key::UP => sel = (sel + rows - 1) % rows,
            key::DOWN => sel = (sel + 1) % rows,
            key::LEFT | key::RIGHT => {
                let up = e.key == key::RIGHT;
                match sel {
                    0 => signal = (signal + if up { 1 } else { 2 }) % 3,
                    1 => level = (level as i32 + if up { 1 } else { -1 }).clamp(0, 8) as u8,
                    2 => {
                        light = (light as i32 + if up { 1 } else { -1 }).clamp(0, 2) as u8;
                        sys.display.set_backlight([full_light, full_light / 4, 0][light as usize]);
                    }
                    3 => frozen = (frozen as i32 + if up { 1 } else { -1 }).clamp(0, 1) as u8,
                    i if i == rows - 1 => gap_max = 0,
                    i => {
                        if let Some((_, max, v)) = sys.platform.audio_tune_info(i - 4) {
                            let nv = (v as i32 + if up { 1 } else { -1 }).clamp(0, max as i32) as u8;
                            sys.platform.audio_tune_set(i - 4, nv);
                        }
                    }
                }
            }
            _ => continue,
        }
        dirty = true;
    }
    sys.display.set_backlight(full_light);
    sys.platform.audio_tune_set(7, 0); // keypad scan back to normal
    sys.platform.audio_close();
    shell.show_tests(ui, &Board::<S>::new(mgr, book_ref(), pictures, None), 8);
}

fn id_hash(id: &str) -> u32 {
    id.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// What the app may use out of `wanted`: the answer given before, else the user is asked (Allow is remembered; Deny is not, so the
/// next launch asks again).
fn permission_check<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, shell: &mut Shell, id: &str, name: &str, wanted: u32) -> u32 {
    let h = id_hash(id);
    if shell.grants.of(h) & wanted != wanted {
        if !permission_prompt(sys, ui, name, wanted) {
            return 0;
        }
        shell.grants.allow(h, wanted);
    }
    wanted
}

/// Full-screen question; true = Allow (OK / left soft key), false = Deny (right soft key / end).
fn permission_prompt<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, name: &str, wanted: u32) -> bool {
    draw::permission_page(ui, name, wanted);
    ui.refresh_now(&mut sys.display, sys.platform.millis());
    sys.display.flush();
    sys.display.wait_idle();
    loop {
        let Some(e) = sys.next_event(u32::MAX) else { continue };
        match (e.kind, e.key) {
            (EV_QUIT, _) | (EV_KEY_DOWN, key::SOFT_R) | (EV_KEY_DOWN, key::END) => return false,
            (EV_KEY_DOWN, key::OK) | (EV_KEY_DOWN, key::SOFT_L) => return true,
            _ => {}
        }
    }
}

/// The last calls, in the same way.
fn calls() -> &'static mut Calls {
    // SAFETY: as below
    unsafe { &mut *core::ptr::addr_of_mut!(CALLS) }
}

/// The short messages. The reference must not outlive the statement it is used in.
fn messages() -> &'static mut Messages {
    // SAFETY: single-threaded; no `Board` is alive where the shell loop calls this.
    unsafe { &mut *core::ptr::addr_of_mut!(MESSAGES) }
}

/// Takes short messages from the network to the card and follows the one being sent.
#[derive(Default)]
struct Post {
    looked_at: Option<u32>,
    pin_pending: bool,
    tried_at: Option<u32>,
    warned: bool,
    sending: Option<u16>,
    call_at: u32,
    buzz_at: u32,
    ussd: sc_hal::dsp::Ussd,
    /// For the user, after the screen is drawn.
    say: Option<&'static str>,
    /// For the loudspeaker: a tune and whether it repeats, or silence.
    sound: Option<Option<(Tune, bool)>>,
}

const POST_MS: u32 = 500;
/// Bytes of messages the phone's own memory holds while there is no card.
const KEPT: usize = store::capacity(store::MESSAGES);
const CALL_MS: u32 = 100;
/// From one pulse of the motor to the next while somebody calls.
const BUZZ_MS: u32 = 2000;
/// Between two tries to write the messages when the card refuses.
const POST_AGAIN_MS: u32 = 30_000;

impl Post {
    /// True if a screen that shows messages or the network needs to be drawn again.
    fn tick<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &mut Shell, now: u32) -> bool {
        if self.looked_at.is_some_and(|t| now.wrapping_sub(t) < POST_MS) {
            return false;
        }
        let first = self.looked_at.replace(now).is_none();
        let (_, arena) = sys.storage_and_scratch();
        assert!(arena.len() * 4 >= Messages::FILE);
        // SAFETY: large enough, any contents are valid bytes, and no app is running while the OS uses it.
        let buf = unsafe { core::slice::from_raw_parts_mut(arena.as_mut_ptr() as *mut u8, Messages::FILE) };
        if first {
            let n = sys.platform.load_record(store::MESSAGES, &mut buf[..KEPT]).unwrap_or(0);
            messages().restore(&buf[..n]);
        }
        messages().load(&mut sys.storage, buf);
        calls().load(&mut sys.storage);
        if calls().needs_saving() && !shell.call_alive() && calls().save(&mut sys.storage).is_err() {
            sys.log("calls not saved");
        }
        let mut redraw = first;
        let mut came = false;
        // what finds no room stays with the network
        while messages().has_room() {
            let Some(m) = sys.platform.gsm_message() else { break };
            messages().receive(&m.bytes[..(m.len as usize).min(m.bytes.len())]);
            came = true;
        }
        if came || first {
            self.notice(shell);
            self.missed(shell);
            redraw = true;
        }
        if came {
            shell.message_came();
            self.say = Some("New message");
        }
        if came || shell.take_reminder() {
            sys.wake_screen();
            if !shell.call_alive() {
                self.sound = Some(Some((ringer::MESSAGE, false)));
            }
        }
        let n = sys.platform.gsm_net();
        if let Some(id) = self.sending {
            let end = match n.sending {
                Sending::Sent => Some((State::Sent, "Message sent")),
                Sending::Unsure => Some((State::Unsure, "Not known if it arrived")),
                Sending::Refused(_) => Some((State::Failed, "The network refused the message")),
                Sending::Failed | Sending::None => Some((State::Failed, "Message not sent")),
                // it was still waiting when the network was switched off
                Sending::Waiting if matches!(n.state, NetState::Off | NetState::Broken | NetState::Refused(_)) => Some((State::Failed, "Message not sent")),
                Sending::Waiting => None,
            };
            if let Some((state, message)) = end {
                self.sending = None;
                messages().set_state(id, state);
                self.say = Some(message);
                redraw = true;
            }
        }
        if self.sending.is_none() {
            self.hand_over(sys);
            redraw |= self.sending.is_some();
        }
        let line = Self::pin_prompt(n).unwrap_or(match n.state {
            NetState::Off => "Off",
            NetState::Starting => "Starting",
            NetState::NoCard if n.card == SimState::Blocked => "PIN blocked",
            NetState::NoCard => "No SIM card",
            NetState::Home => "On",
            NetState::NoNetwork => "No network",
            NetState::Refused(_) => "Refused",
            NetState::Broken => "Failed",
            NetState::Leaving => "Switching off",
            _ => "Searching",
        });
        let signal = match n.state {
            NetState::Off | NetState::Broken | NetState::NoCard => None,
            NetState::Home => Some((n.level / 10).clamp(1, 4)),
            // the short stays in between do not count as a loss
            NetState::Registering => shell.signal.or(Some(0)),
            _ => Some(0),
        };
        let packets = n.packet[1] != 0;
        if (line, signal, packets) != (shell.net_line, shell.signal, shell.packets) {
            (shell.net_line, shell.signal, shell.packets) = (line, signal, packets);
            redraw = true;
        }
        if messages().needs_saving() && self.tried_at.is_none_or(|t| now.wrapping_sub(t) >= POST_AGAIN_MS) {
            match messages().save(&mut sys.storage) {
                Ok(()) => (self.tried_at, self.warned) = (None, false),
                Err(_) => {
                    let kept = messages().to_keep(KEPT).map(|m| sys.platform.save_record(store::MESSAGES, m));
                    // the next tick tries again
                    self.tried_at = (!matches!(kept, Some(Err(Error::Busy)))).then_some(now);
                    let kept = kept.filter(|r| !matches!(r, Err(Error::Busy))).map(|r| r.is_ok());
                    if kept == Some(true) {
                        messages().kept();
                    }
                    if kept.is_some() && !core::mem::replace(&mut self.warned, true) {
                        self.say = Some(if kept == Some(true) { "Messages are kept in the phone" } else { "Messages are not on the card" });
                    }
                }
            }
        }
        if messages().is_kept_twice() {
            // a copy that stays does no harm, it is only read again
            if !matches!(sys.platform.save_record(store::MESSAGES, &[]), Err(Error::Busy)) {
                messages().forgotten();
            }
        }
        redraw
    }

    /// Follow the phone call. True if its screen needs to be drawn.
    fn ring<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &mut Shell, now: u32) -> bool {
        if now.wrapping_sub(self.call_at) < CALL_MS {
            return false;
        }
        self.call_at = now;
        let call = sys.platform.gsm_net().call;
        if call.state == CallState::Incoming && now.wrapping_sub(self.buzz_at) >= BUZZ_MS {
            self.buzz_at = now;
            sys.wake_screen();
            sys.platform.vibrate(700);
        }
        let state = shell.call_state();
        if (call.state == CallState::Incoming) != (state == CallState::Incoming) {
            self.sound = Some((call.state == CallState::Incoming).then_some((ringer::CALL, true)));
        }
        let changed = shell.follow_call(call);
        if let Some((kind, call)) = shell.ended.take() {
            calls().add(kind, &call, crate::clock::get(now));
            self.missed(shell);
        }
        // no dark screen in a call: the first key would only light it
        if call.alive() || call.state != state && call.state != CallState::None {
            sys.wake_screen();
        }
        changed
    }

    /// Follow the dialogue about a code. True if its screen needs to be drawn.
    fn code<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &mut Shell) -> bool {
        let now = sys.platform.gsm_net().ussd;
        if now == self.ussd {
            return false;
        }
        self.ussd = now;
        let mut text = [0; sc_hal::dsp::Ussd::TEXT];
        let n = sys.platform.gsm_ussd_text(&mut text);
        let show = shell.follow_code(now, &text[..n]);
        if show {
            sys.wake_screen();
        }
        show
    }

    fn missed(&self, shell: &mut Shell) {
        match crate::calls::missed_calls(calls()) {
            Some(t) => shell.post_notice(NoticeKind::Calls, t.as_str()),
            None => shell.drop_notice(NoticeKind::Calls),
        }
    }

    fn notice(&self, shell: &mut Shell) {
        match crate::sms::new_messages(messages()) {
            Some(t) => shell.post_notice(NoticeKind::Messages, t.as_str()),
            None => shell.drop_notice(NoticeKind::Messages),
        }
    }

    /// Put the written message on its way to everyone it is for. Returns why not.
    fn send<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &mut Shell, now: u32) -> Option<&'static str> {
        if sys.platform.gsm_net().state != NetState::Home {
            return Some("Not in the network");
        }
        let time = crate::clock::get(now);
        let mut ids = [0; crate::sms::PEOPLE];
        let message = shell.written();
        for (i, who) in message.to().iter().enumerate() {
            let Some(id) = messages().sending(who.as_str(), message.text.as_str(), time) else {
                ids[..i].iter().for_each(|id| messages().delete(*id));
                return Some("No room for messages");
            };
            ids[i] = id;
        }
        message.forget(messages());
        self.hand_over(sys);
        None
    }

    /// Send message `id`, which did not leave, once more. Returns why not.
    fn send_again<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, id: u16, now: u32) -> Option<&'static str> {
        if sys.platform.gsm_net().state != NetState::Home {
            return Some("Not in the network");
        }
        let m = messages().first(id)?;
        let (mut who, mut text) = (Line::<WHO>::new(), Line::<TEXT>::new());
        who.set(m.who);
        text.set(m.text);
        messages().delete(id);
        messages().sending(who.as_str(), text.as_str(), crate::clock::get(now));
        self.hand_over(sys);
        None
    }

    /// Give the network the next message that waits; it takes one at a time.
    fn hand_over<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>) {
        if self.sending.is_some() {
            return;
        }
        let mut ids = [0; crate::messages::MAX];
        let n = messages().only(&mut ids, |m| m.state == State::Leaving);
        let Some(&id) = ids[..n].last() else { return };
        let Some(m) = messages().first(id) else { return };
        if sys.platform.gsm_send(m.who, m.text) {
            self.sending = Some(id);
        } else {
            messages().set_state(id, State::Failed);
            self.say = Some("Message not sent");
        }
        self.tried_at = None;
    }

    /// Messages were read or deleted.
    fn changed(&mut self, shell: &mut Shell) {
        // the number of a deleted one may be given to another message
        self.sending = self.sending.filter(|id| messages().first(*id).is_some_and(|m| m.state == State::Leaving));
        self.notice(shell);
    }

    fn pin_prompt(net: sc_hal::dsp::Net) -> Option<&'static str> {
        match (net.state, net.card) {
            (NetState::NoCard, SimState::PinNeeded) => Some("PIN needed"),
            (NetState::NoCard, SimState::PinWrong) => Some("Wrong PIN"),
            _ => None,
        }
    }

    fn switch<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>) {
        match sys.platform.gsm_net().state {
            NetState::Off | NetState::NoCard | NetState::Broken | NetState::Refused(_) => {
                self.pin_pending = sys.platform.gsm_on(0, "");
            }
            _ => {
                self.pin_pending = false;
                sys.platform.gsm_off();
            }
        }
        self.looked_at = None;
    }
}
