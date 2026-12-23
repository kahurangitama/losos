//! Connects the shell to a real [`System`]: keys, display, app launching, the benchmark.
use crate::pictures::{self, Pictures};
use crate::sweep::{self, sine, Sweep};
use crate::{contacts::ENCODED_MAX as BOOK_MAX, draw, settings, wallpaper, Wallpaper, Action, Bench, Contacts, Host, Info, Saving, Screen, Shell};
use crate::home::NoticeKind;
use crate::calls::Calls;
use crate::messages::{Messages, State};
use crate::ringer::{self, Ringer, Tune};
use sc_hal::dsp::{CallState, NetState, Sending};
use sc_hal::records as store;
use sc_hal::sim::SimState;
use sc_abi::{key, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};
use sc_appmgr::AppManager;
use sc_hal::{Display, Error, Keypad, Platform, Storage};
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
    fn app_count(&self) -> usize {
        self.apps.apps().len()
    }
    fn app_name(&self, index: usize) -> &str {
        self.apps.apps()[index].name()
    }
    fn app_id(&self, index: usize) -> &str {
        self.apps.apps()[index].id()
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
    fn type_key(&self, k: u16, text: &mut [u8], len: &mut usize, now: u32) -> input::Used {
        match &self.storage {
            Some(st) => input::get().key(&mut **st.borrow_mut(), k, text, len, now),
            None => input::get().key(&mut input::NoCard, k, text, len, now),
        }
    }
    fn app_icon(&self, index: usize, side: usize, out: &mut [u8]) -> bool {
        match &self.storage {
            Some(st) => self.apps.read_icon(&mut **st.borrow_mut(), index, side, out),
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
/// Scratch for reading the vCard files when contacts are imported.
static mut IMPORTED: Contacts = Contacts::new();
/// Stand-ins for the contact-list timings, so that they do not depend on what is on the card.
static mut BENCH_CONTACTS: Contacts = Contacts::new();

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
    let mut mgr = AppManager::new();
    mgr.scan(&mut sys.storage);
    let mut saving = Saving::Ready;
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
    let mut record = [0; settings::ENCODED_MAX];
    match sys.platform.load_record(store::SETTINGS, &mut record) {
        Ok(n) => shell.decode_settings(&record[..n]),
        Err(e) => saving = saving_after(Err(e)),
    }
    sc_nui::set_large_text(shell.font_is_large());
    shell.version = hooks.version;
    input::get().want(shell.input_method);
    load_language(sys, &mut shell);
    restore_wallpaper(sys, &mut shell, pictures);
    shell.restore_clock(sys.platform.rtc_seconds(), sys.platform.millis());
    shell.hardware.saving = saving;
    measure(sys, &mut shell);
    shell.set_power_bank_supported(sys.platform.power_bank_supported());
    let mut measured_at = sys.platform.millis();
    let mut jack_at = measured_at;
    let mut saver = Saver::new(&shell);
    shell.info = Info { card: sys.storage.space("/"), phone: sys.storage.space("/Phone memory") };
    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Home, 0);
    // (key, time of the next auto-repeat)
    let mut held: Option<(u16, u32)> = None;
    #[cfg(feature = "autobench")]
    let mut autobench_done = false;
    let mut applied_mode = sc_hal::ColorMode::Rgb565;
    // `*` is held back until its release so that `*` + another key can be a system shortcut: None = up, Some(used)
    let mut star: Option<bool> = None;
    // Up or Call pressed on Home, and when it counts as a long press; a short press is delivered on release
    let mut long: Option<(u16, u32)> = None;
    // Second of the visibility countdown last drawn on Settings > Bluetooth.
    let mut bt_second = 0;
    // The file coming in over Bluetooth: where it is stored and how much of it.
    let mut bt_path = [0u8; 16];
    let mut bt_len = 0u32;
    let mut bt_send_path = [0u8; pictures::PATH];
    let mut bt_send_len = 0;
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
        sys.set_backlight_policy(hooks.backlight, shell.backlight_percent(), shell.backlight_timeout_ms());
        sys.set_volume(shell.volume());
        sys.platform.audio_speaker(!shell.speaker_off());
        if shell.screen() != Screen::Lock && !shell.call_alive() && shell.lock_after_ms() != 0 && sys.idle_ms() >= shell.lock_after_ms() {
            held = None;
            shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Lock, 0);
        }
        let now = sys.platform.millis();
        shell.tick(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), now);
        let rtc = sys.platform.rtc_seconds();
        shell.note_clock(rtc);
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
                s @ (Screen::Messages | Screen::Message | Screen::Group) => shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, shell.sel),
                _ => {}
            }
        }
        if post.ring(sys, &mut shell, now) {
            held = None;
            let s = if shell.call_alive() { Screen::Call } else { shell.screen() };
            if s == Screen::Call {
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, 0);
            }
        }
        if let Some(t) = post.say.take() {
            shell.toast(&ui, t);
        }
        match post.sound.take() {
            Some(Some((tune, again))) => ringer.start(sys, tune, again),
            Some(None) => ringer.stop(sys),
            None => {}
        }
        ringer.tick(sys);
        if matches!(shell.screen(), Screen::Bluetooth | Screen::BtSettings) && shell.hardware.bt_status.is_none() {
            shell.hardware.bt_status = sys.platform.bt_status();
            if shell.hardware.bt_status.is_some() {
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), shell.screen(), 0);
            }
        }
        if let Some(pair) = sys.platform.bt_pair_poll() {
            if shell.hardware.bt_pair != Some(pair) {
                let was = shell.hardware.bt_pair.replace(pair);
                if matches!(pair, sc_hal::BtPair::Paired | sc_hal::BtPair::Failed(_)) {
                    shell.hardware.bt_visible = None;
                    shell.hardware.bt_status = sys.platform.bt_status();
                }
                let settings = shell.screen() == Screen::BtSettings;
                if matches!(shell.screen(), Screen::Bluetooth | Screen::BtSettings) {
                    let sel = if settings { shell.sel } else { 0 };
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), shell.screen(), sel);
                }
                if settings {
                    let message = match (was, pair) {
                        (_, sc_hal::BtPair::Paired) => {
                            bt_save_bond(sys, &shell);
                            Some("Paired")
                        }
                        (Some(sc_hal::BtPair::Waiting), sc_hal::BtPair::Failed(0xff)) => Some("No longer visible"),
                        (Some(sc_hal::BtPair::Confirm(_)), sc_hal::BtPair::Failed(_)) => Some("Pairing cancelled"),
                        (_, sc_hal::BtPair::Failed(0xff)) => Some("Pairing timed out"),
                        (_, sc_hal::BtPair::Failed(_)) => Some("Pairing failed"),
                        _ => None,
                    };
                    if let Some(m) = message {
                        shell.toast(&ui, m);
                    }
                }
            }
        }
        if shell.bt.sending {
            sys.bt_send_feed(core::str::from_utf8(&bt_send_path[..bt_send_len]).unwrap_or(""));
            let polled = sys.platform.bt_send_poll();
            match polled {
                sc_hal::BtSend::Done => shell.bt.last = Some(0),
                sc_hal::BtSend::Failed(c) => shell.bt.last = Some(c),
                _ => {}
            }
            let result = match polled {
                sc_hal::BtSend::Done => Some("Sent"),
                sc_hal::BtSend::Failed(2) => Some("It cannot receive files"),
                sc_hal::BtSend::Failed(5) => Some("Refused by the device"),
                sc_hal::BtSend::Failed(_) => Some("Could not send"),
                _ => None,
            };
            if let Some(m) = result {
                shell.bt.sending = false;
                shell.toast(&ui, m);
            }
        }
        let offer = sys.platform.bt_file_offer().map(|(n, size)| {
            let mut b = [0u8; 48];
            b[..n.len()].copy_from_slice(n);
            (b, n.len(), size)
        });
        match (offer, shell.screen() == Screen::BtOffer) {
            (Some((name, len, size)), false) => {
                shell.bt.back = Some((shell.screen(), shell.sel));
                shell.bt_set_offer(&name[..len], size);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtOffer, 0);
            }
            (None, true) => {
                let (screen, sel) = shell.bt.back.take().unwrap_or((Screen::Home, 0));
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), screen, sel);
            }
            _ => {}
        }
        if let Some(part) = sys.platform.bt_file() {
            if part.first {
                bt_len = 0;
            }
            let (data, end) = (part.data, part.end);
            let stored = end != Some(false) && if part.first {
                bt_store(&mut sys.storage, part.name, data, &mut bt_path)
            } else {
                bt_append(&mut sys.storage, bt_name(&bt_path), bt_len, data)
            };
            bt_len += data.len() as u32;
            if !stored {
                // Do not leave half a file; `bt_path` is empty when none was created.
                let _ = sys.storage.remove(bt_name(&bt_path));
            }
            sys.platform.bt_file_done(stored);
            if end.is_some() || !stored {
                shell.toast(&ui, match (end, stored) {
                    (Some(false), _) => "Transfer interrupted",
                    (_, true) => "File received",
                    _ => "Could not save file",
                });
                bt_path = [0; 16];
                if stored {
                    unsafe { (*core::ptr::addr_of_mut!(PICTURES)).scan(&mut sys.storage) };
                }
            }
        }
        // A failed pairing powers the controller down: bring it back while the user wants it on.
        if shell.screen() == Screen::BtSettings && shell.bt.want && !shell.bt_on() {
            bt_power_on(sys, &mut ui, &mut shell, &mgr, pictures);
        }
        if shell.screen() == Screen::BtSettings && shell.hardware.bt_visible.is_some_and(|v| v.is_ok()) && shell.toast.is_none() {
            let left = sc_hal::BtPair::Waiting == shell.hardware.bt_pair.unwrap_or(sc_hal::BtPair::Waiting);
            let second = now / 1000;
            if left && second != bt_second {
                bt_second = second;
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, shell.sel);
            }
        }
        if !matches!(shell.screen(), Screen::Bluetooth | Screen::BtSettings) && shell.hardware.bt_visible.is_some_and(|v| v.is_ok()) {
            shell.hardware.bt_visible = sys.platform.bt_visible(false).and_then(Result::err).map(Err);
            shell.hardware.bt_pair = None;
            shell.hardware.bt_status = sys.platform.bt_status();
        }
        let hardware_page = shell.screen() == Screen::Hardware;
        // the chip is only talked to when somebody wants to see the answer, not on every boot
        if !hardware_page {
            shell.hardware.flash = None;
        } else if shell.hardware.flash.is_none() {
            shell.hardware.flash = sys.platform.probe_flash();
            if shell.hardware.flash.is_some() {
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Hardware, 0);
            }
        }
        if now.wrapping_sub(jack_at) >= JACK_MS {
            jack_at = now;
            let was = (shell.headset_plugged(), shell.hardware.bt_sign);
            shell.hardware.jack = sys.platform.jack_raw();
            shell.hardware.bt = sys.platform.bt_probe();
            shell.hardware.bt_sign = sys.platform.bt_indicator();
            let plugged = shell.headset_plugged();
            if was != (plugged, shell.hardware.bt_sign) {
                match shell.screen() {
                    s @ (Screen::Home | Screen::Lock | Screen::Menu) => {
                        shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, shell.redraw_sel())
                    }
                    s @ Screen::BtSettings => shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), s, shell.sel),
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
            if hardware_page || (changed && matches!(shell.screen(), Screen::Home | Screen::Lock | Screen::Menu)) {
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), shell.screen(), shell.redraw_sel());
            }
        }
        if let Some(on) = shell.take_power_bank_request() {
            let verdict = if on { crate::power_bank_may_start(shell.battery_now()) } else { Ok(()) };
            match verdict {
                Ok(()) if sys.platform.power_bank_set(on) => {
                    shell.set_power_bank(on);
                    shell.toast(&ui, if on { "Power bank on" } else { "Power bank off" });
                }
                Ok(()) => shell.toast(&ui, "Power bank failed"),
                Err(why) => shell.toast(&ui, why),
            }
        }
        if shell.power_bank_is_on() {
            if let Some(why) = crate::power_bank_must_stop(shell.battery_now()) {
                // best effort: if the pin does not answer there is nothing else to do
                sys.platform.power_bank_set(false);
                shell.set_power_bank(false);
                shell.toast(&ui, why);
            }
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
                wallpaper::paint(n, colors, next_look, phase, frame, work.bytes());
            } else {
                paint_wallpaper(sys, n, colors, look, phase);
            }
            ui.invalidate();
        }
        ui.run(&mut sys.display, now);
        // `next_event` presents what was just drawn.
        let ev = sys.next_event(if ui.animating() || held.is_some() || shell.bt.sending { 4 } else if moving.is_some() { 10 } else { 30 });
        let now = sys.platform.millis();
        let mut pressed = None;
        // any key silences the phone, and whatever it opens finds the audio output free
        if ev.is_some_and(|e| e.kind != EV_KEY_UP) {
            ringer.stop(sys);
        }
        match ev {
            Some(e) if e.kind == EV_QUIT => {
                held = None;
                long = None;
                if shell.call_alive() {
                    sys.platform.gsm_call(shell.hang_up());
                    continue;
                }
                let host = Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage));
                // End on Home clears the selected notification instead
                if shell.screen() == Screen::Home && shell.clear_selected_notice() {
                    shell.show(&mut ui, &host, Screen::Home, 0);
                } else if shell.screen() != Screen::Lock {
                    shell.show(&mut ui, &host, Screen::Home, 0);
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
                        _ => {}
                    }
                } else if (shell.screen() == Screen::Home && matches!(e.key, key::UP | key::CALL))
                    || (shell.screen() == Screen::Menu && e.key == key::OK && !shell.is_moving())
                {
                    long = Some((e.key, now.wrapping_add(LONG_PRESS_MS)));
                } else {
                    pressed = Some(e.key);
                    // Up/Down repeat everywhere; Left/Right only where they move a selection (the launcher)
                    let repeats = matches!(e.key, key::UP | key::DOWN) || (matches!(e.key, key::LEFT | key::RIGHT) && shell.screen() == Screen::Menu);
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
                        let host = Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage));
                        if k == key::OK {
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
            // SAFETY: single-threaded, only used here and in `Action::Benchmark`.
            let fake = unsafe { &mut *core::ptr::addr_of_mut!(BENCH_CONTACTS) };
            for _ in 0..40 {
                fake.add("Benchmark contact", "5550100");
            }
            benchmark(sys, &mut ui, &mut shell, &mut Board::<S>::new(&mgr, fake, pictures, None), hooks);
            sys.touch();
            continue;
        }
        let Some(k) = pressed else { continue };
        let before = shell.screen();
        // the FM side key opens the radio, except on the lock screen
        let radio = (k == key::EXT_A && before != Screen::Lock).then(|| mgr.apps().iter().position(|a| a.id() == RADIO_ID)).flatten();
        let action = match radio {
            Some(i) => Action::Launch(i),
            None => shell.key(&mut ui, &mut Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), k),
        };
        // No card at boot: look again when the launcher is opened (at most every 20 s, the search takes about a second)
        if shell.screen() == Screen::Menu && before != Screen::Menu && sys.storage.card_missing() && sys.storage.retry_mount() {
            card_appeared(sys, &mut mgr, &mut shell);
            shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Menu, shell.redraw_sel());
        }
        if shell.screen() == Screen::Tests && before != Screen::Tests {
            crate::testrun::refresh_switches(sys, &mut shell);
            let sel = shell.sel;
            shell.show(&mut ui, &Board::<S>::new(&mgr, book_ref(), pictures, None), Screen::Tests, sel);
        }
        let action = if let Action::RunTest(i) = action {
            held = None;
            let (next, table) = crate::testrun::run(sys, &mut shell, i);
            let host = Board::<S>::new(&mgr, book_ref(), pictures, None);
            if table {
                shell.show_table(&mut ui, &host);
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
            Action::None | Action::RunTest(_) => {}
            Action::Launch(i) => {
                held = None;
                saver.flush(sys, &mut shell, false);
                let wanted = mgr.apps().get(i).map_or(0, |a| a.permissions());
                if wanted != 0 {
                    let granted = permission_check(sys, &mut ui, mgr.apps()[i].id(), mgr.apps()[i].name(), wanted);
                    // the question took the place of the shell's page
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), shell.screen(), shell.redraw_sel());
                    sys.grant_next_app(granted);
                }
                shell.zoom_in(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), i);
                play(sys, &mut ui);
                if mgr.launch(sys, i).is_err() {
                    sys.log("launch failed");
                }
                shell.set_volume(sys.volume());
                // the app may have drawn into either frame
                sys.display.flush();
                sys.display.wait_idle();
                shell.zoom_out(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)));
                ui.invalidate();
            }
            Action::Benchmark => {
                held = None;
                // SAFETY: single-threaded, only used here.
                let fake = unsafe { &mut *core::ptr::addr_of_mut!(BENCH_CONTACTS) };
                if fake.is_empty() {
                    for _ in 0..40 {
                        fake.add("Benchmark contact", "5550100");
                    }
                }
                benchmark(sys, &mut ui, &mut shell, &mut Board::<S>::new(&mgr, fake, pictures, None), hooks);
                sys.touch();
            }
            Action::PreviewWallpaper(n) => {
                held = None;
                let host = Board::<S>::new(&mgr, book_ref(), pictures, None);
                let paper = Wallpaper::gradient(n).or_else(|| {
                    let frame = match n.checked_sub(wallpaper::BUILT_IN.len()) {
                        None => {
                            next_look = wallpaper::new_look(next_look, sys.platform.millis() ^ sys.platform.rtc_seconds().unwrap_or(0) << 12);
                            motion.start(next_look);
                            let (frame, work) = scratch(sys);
                            wallpaper::paint(n, colors, next_look, next_look as u16, frame, work.bytes());
                            Some(frame)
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
                (_, look) = wallpaper::parse("");
                motion.start(look);
                built_in_wallpaper(sys, &mut shell, 0, look);
            }
            Action::SetWallpaper(n) => {
                held = None;
                match n.checked_sub(wallpaper::BUILT_IN.len()) {
                    None => {
                        // the preview has painted it
                        let paper = Wallpaper::gradient(n).unwrap_or_else(|| Wallpaper::Picture(copy_to_wallpaper(scratch(sys).0)));
                        shell.set_wallpaper(paper, wallpaper::BUILT_IN[n]);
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
                        shell.query_len = 0;
                        shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Contacts, i + 1);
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
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Contacts, 0);
                shell.toast(&ui, message);
            }
            Action::SendMessage => {
                held = None;
                let message = post.send(sys, &shell);
                if message.is_none() {
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Messages, 1);
                }
                shell.toast(&ui, message.unwrap_or("Sending..."));
            }
            Action::ReadMessage(id) => {
                let all = messages();
                if all.is_new(id) {
                    all.set_state(id, State::Read);
                    post.notice(&mut shell);
                }
            }
            Action::DeleteMessage(id) => {
                held = None;
                messages().delete(id);
                // its number may be given to another message
                post.sending = post.sending.filter(|&s| s != id);
                post.notice(&mut shell);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Messages, 0);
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
            Action::Call(order) => {
                held = None;
                sys.platform.gsm_call(order);
            }
            Action::CallsSeen => {
                held = None;
                calls().seen();
                shell.drop_notice(NoticeKind::Calls);
            }
            Action::Network => {
                held = None;
                post.switch(sys, &shell);
            }
            Action::ImportContacts => {
                held = None;
                // SAFETY: as above; IMPORTED is only used here.
                let added = unsafe {
                    let found = &mut *core::ptr::addr_of_mut!(IMPORTED);
                    found.load(&mut sys.storage);
                    (*core::ptr::addr_of_mut!(CONTACTS)).merge(found)
                };
                let message = if added == 0 { "No new contacts found" } else { save_book(sys, &mut shell).unwrap_or("Contacts imported") };
                shell.toast(&ui, message);
                sys.touch();
            }
            Action::AudioTest => {
                held = None;
                audio_session(sys, &mut ui, &mut shell, &mgr, pictures);
            }
            Action::BtStart => {
                if shell.hardware.bt_pair == Some(sc_hal::BtPair::Paired) {
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Bluetooth, 0);
                    continue;
                }
                shell.hardware.bt_visible = None;
                shell.hardware.bt_pair = None;
                shell.hardware.bt_link = None;
                let from = shell.screen();
                // From stage 12 on a step is a 10 s scan that blocks the loop: say so on screen first.
                if shell.hardware.bt_status.is_some_and(|b| b.stage >= 12 && b.error == 0) {
                    shell.hardware.bt_busy = true;
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Bluetooth, 0);
                    render_fast(sys, &mut ui);
                }
                shell.hardware.bt_run = sys.platform.bt_start();
                shell.hardware.bt_status = sys.platform.bt_status();
                shell.hardware.bt_busy = false;
                let details = from == Screen::Bluetooth || shell.hardware.bt_status.is_some_and(|b| b.stage >= 12);
                let to = if details { Screen::Bluetooth } else { Screen::Hardware };
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), to, 0);
            }
            Action::BtVisible => {
                let on = !shell.hardware.bt_visible.is_some_and(|v| v.is_ok())
                    && shell.hardware.bt_pair != Some(sc_hal::BtPair::Paired);
                shell.hardware.bt_pair = None;
                shell.hardware.bt_visible = sys.platform.bt_visible(on).and_then(|r| match r {
                    Ok(()) => on.then(|| Ok(sys.platform.millis())),
                    Err(op) => Some(Err(op)),
                });
                shell.hardware.bt_status = sys.platform.bt_status();
                if on {
                    shell.bt_set_peer(None);
                }
                let (to, sel) = (shell.screen(), shell.sel);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), to, sel);
                if to == Screen::BtSettings && matches!(shell.hardware.bt_visible, Some(Err(_))) {
                    shell.toast(&ui, "Could not become visible");
                }
            }
            Action::PowerOff => {
                saver.flush(sys, &mut shell, true);
                sys.display.flush();
                (hooks.backlight)(0);
                sys.platform.power_off();
                // still here: this board cannot
                (hooks.backlight)(shell.backlight_percent());
                shell.toast(&ui, "Power off failed");
            }
            Action::BtConfirm(accept) => sys.platform.bt_pair_confirm(accept),
            Action::BtUnpair => {
                let _ = sys.storage.remove(BOND_FILE);
                shell.bt.want = false;
                sys.platform.bt_off();
                shell.hardware.bt_visible = None;
                shell.hardware.bt_pair = None;
                shell.bt_set_peer(None);
                shell.hardware.bt_status = sys.platform.bt_status();
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, 0);
            }
            Action::BtSend(i) => {
                let (path, size) = (pictures.path(i).as_bytes(), pictures.size(i));
                let message = if size == 0 {
                    "Could not send"
                } else if sys.platform.bt_send_start(pictures.name(i).as_bytes(), size as usize) {
                    bt_send_path[..path.len()].copy_from_slice(path);
                    bt_send_len = path.len();
                    shell.bt.sending = true;
                    "Sending..."
                } else {
                    "Bluetooth is busy"
                };
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, 0);
                shell.toast(&ui, message);
            }
            Action::BtOffer(accept) => {
                sys.platform.bt_file_answer(accept);
                let (screen, sel) = shell.bt.back.take().unwrap_or((Screen::Home, 0));
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), screen, sel);
            }
            Action::BtPairLaptop(addr) => {
                shell.hardware.bt_pair = None;
                shell.bt_set_peer(Some(addr));
                shell.hardware.bt_visible = sys.platform.bt_pair_laptop(addr).map(|r| r.map(|()| sys.platform.millis()));
                shell.hardware.bt_status = sys.platform.bt_status();
                if shell.hardware.bt_visible.is_some_and(|v| v.is_ok()) {
                    shell.hardware.bt_pair = Some(sc_hal::BtPair::Connecting);
                }
                let (to, sel) = (shell.screen(), shell.sel);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), to, sel);
                if to == Screen::BtSettings && matches!(shell.hardware.bt_visible, Some(Err(_))) {
                    shell.toast(&ui, "Could not start pairing");
                }
            }
            Action::BtPower(on) => {
                shell.bt.want = on;
                if on {
                    bt_power_on(sys, &mut ui, &mut shell, &mgr, pictures);
                } else {
                    sys.platform.bt_off();
                    shell.hardware.bt_visible = None;
                    shell.hardware.bt_pair = None;
                    shell.bt_set_peer(None);
                    shell.hardware.bt_status = sys.platform.bt_status();
                    shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, 0);
                }
            }
            Action::BtSearch => {
                shell.bt.busy = Some("Searching...");
                let sel = shell.sel;
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, sel);
                render_fast(sys, &mut ui);
                let r = sys.platform.bt_search();
                shell.bt.busy = None;
                shell.hardware.bt_status = sys.platform.bt_status();
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, sel);
                if !r.is_some_and(|r| matches!(r[0], 0x11..=0x13)) {
                    shell.toast(&ui, "Search failed");
                }
            }
            Action::BtLinkTest(addr) => {
                shell.hardware.bt_link_busy = true;
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Bluetooth, 0);
                render_fast(sys, &mut ui);
                shell.hardware.bt_link = sys.platform.bt_link_test(addr);
                shell.hardware.bt_status = sys.platform.bt_status();
                shell.hardware.bt_link_busy = false;
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Bluetooth, 0);
            }
            Action::BtDump => {
                let mut buf = [0u8; 20480];
                let n = sys.platform.bt_dump(&mut buf);
                let ok = n > 0 && sys.storage.write_file("/BTDUMP.BIN", &buf[..n]).is_ok();
                shell.hardware.bt_run = Some([0xf, n as u32, ok as u32, 0]);
                shell.show(&mut ui, &Board::new(&mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::Hardware, 0);
            }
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
            Action::DisplayTest => {
                held = None;
                display_test(sys);
                render_fast(sys, &mut ui);
            }
        }
    }
}

/// The contact book, for reading. Callers must not keep the reference across code that changes the book.
/// Run every start stage of the controller, with "Turning on..." on screen. On failure the switch goes back to off.
fn bt_power_on<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, shell: &mut Shell, mgr: &AppManager, pictures: &Pictures) {
    shell.bt.busy = Some("Turning on...");
    shell.hardware.bt_visible = None;
    shell.hardware.bt_pair = None;
    shell.show(ui, &Board::new(mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, 0);
    render_fast(sys, ui);
    let mut last = 0;
    for _ in 0..16 {
        shell.hardware.bt_run = sys.platform.bt_start();
        shell.hardware.bt_status = sys.platform.bt_status();
        let Some(st) = shell.hardware.bt_status else { break };
        if st.error != 0 || st.stage >= 12 || st.stage <= last {
            break;
        }
        last = st.stage;
    }
    shell.bt.busy = None;
    let ok = shell.bt_on();
    if ok {
        bt_restore_bond(sys, shell);
    }
    if !ok {
        shell.bt.want = false;
        sys.platform.bt_off();
        shell.hardware.bt_status = sys.platform.bt_status();
    }
    shell.show(ui, &Board::new(mgr, book_ref(), pictures, Some(&mut sys.storage)), Screen::BtSettings, 0);
    if !ok {
        shell.toast(ui, "Could not turn on Bluetooth");
    }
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
    fn new(shell: &Shell) -> Self {
        let now = Self::encode(shell);
        Saver { saved: now, seen: now, changed_at: 0, warned: false }
    }

    fn encode(shell: &Shell) -> ([u8; settings::ENCODED_MAX], usize) {
        let mut b = [0; settings::ENCODED_MAX];
        let n = shell.encode_settings(&mut b);
        (b, n)
    }

    fn tick<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &mut Shell, now: u32) -> Option<&'static str> {
        shell.input_method = input::get().code(); // an app may have changed it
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

/// Read the battery and the RTC. Returns whether the status bar has something new to show.
/// A card was inserted after boot: list its apps and pictures and tell the Info screens about it.
fn card_appeared<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, mgr: &mut AppManager, shell: &mut Shell) {
    mgr.scan(&mut sys.storage);
    // SAFETY: single-threaded; nothing holds the list while the shell loop calls this.
    unsafe { (*core::ptr::addr_of_mut!(PICTURES)).scan(&mut sys.storage) };
    load_language(sys, shell);
    shell.info = Info { card: sys.storage.space("/"), phone: sys.storage.space("/Phone memory") };
}

/// Find the language packs and text entry modules on the card and load the chosen ones.
fn load_language<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell) {
    shell.languages.scan(&mut sys.storage);
    shell.languages.load(&mut sys.storage, shell.language);
    input::get().scan(&mut sys.storage);
}

fn measure<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell) -> bool {
    shell.hardware.battery = sys.platform.battery();
    shell.hardware.charge.update(shell.hardware.battery);
    shell.hardware.battery_registers = if shell.hardware.battery.is_none() { sys.platform.battery_registers() } else { None };
    shell.hardware.rtc = sys.platform.rtc_seconds();
    if shell.hardware.pa_reading.is_none() {
        shell.hardware.pa_reading = sys.platform.speaker_select_reading();
    }
    if shell.hardware.dma_full.is_none() {
        shell.hardware.dma_full = sys.platform.dma_full_channels();
    }
    draw::set_battery(shell.hardware.battery.map(|b| (shell.hardware.charge.percent(), b.charging)))
}

/// The wallpaper to start with: the saved choice, or else a `/wallpaper.*` picture on the card.
fn restore_wallpaper<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell, pictures: &Pictures) {
    let source = shell.wallpaper_source;
    let path = source.as_str();
    if path.starts_with('#') {
        let (n, look) = wallpaper::parse(path);
        built_in_wallpaper(sys, shell, n, look);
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
    let (n, look) = wallpaper::parse("");
    built_in_wallpaper(sys, shell, n, look);
}

fn built_in_wallpaper<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell, n: usize, look: u32) {
    let paper = Wallpaper::gradient(n).unwrap_or_else(|| Wallpaper::Picture(paint_wallpaper(sys, n, shell.wallpaper_colors, look, look as u16)));
    shell.set_wallpaper(paper, wallpaper::BUILT_IN[n]);
}

/// Paint one of the styles into the frame of the wallpaper in use. No app may be running.
fn paint_wallpaper<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, n: usize, colors: usize, look: u32, phase: u16) -> &'static [u8] {
    // SAFETY: single-threaded, and no UI image is drawn meanwhile.
    let frame = unsafe { &mut *core::ptr::addr_of_mut!(WALLPAPER) };
    wallpaper::paint(n, colors, look, phase, frame, scratch(sys).1.bytes());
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

const BENCH_PASSES: usize = 5;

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

/// Save the frame on screen as `/SHOTnnnn.BMP` (16-bit, top-down). Returns the text for the toast.
fn screenshot<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) -> &'static str {
    let Some(fb) = sc_nui::last_frame() else { return "No screenshot here" };
    let (w, h) = (sys.display.width() as usize, sys.display.height() as usize);
    let mut name = *b"/SHOT0000.BMP";
    let mut n = 0u32;
    loop {
        for i in 0..4 {
            name[5 + i] = b'0' + (n / 10u32.pow(3 - i as u32) % 10) as u8;
        }
        let path = core::str::from_utf8(&name).unwrap_or("/SHOT0000.BMP");
        let mut one = [0u8; 1];
        if sys.storage.read(path, 0, &mut one).is_err() {
            break;
        }
        n += 1;
        if n > 9999 {
            return "Too many screenshots";
        }
    }
    let path = core::str::from_utf8(&name).unwrap_or("/SHOT0000.BMP");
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
    mgr.scan(&mut sys.storage);
    load_language(sys, shell);
    shell.info = Info { card: sys.storage.space("/"), phone: sys.storage.space("/Phone memory") };
    shell.show_group(ui, &Board::<S>::new(mgr, book_ref(), pictures, None));
}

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

const PERMS_FILE: &str = "/saves/PERMS.DAT";
const PERMS_MAX: usize = 32;

fn id_hash(id: &str) -> u32 {
    id.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

/// Records of `(id hash, granted bits)`, 8 bytes each, little endian.
fn perms_load<S: Storage>(st: &mut S, buf: &mut [u8; PERMS_MAX * 8]) -> usize {
    st.read(PERMS_FILE, 0, buf).map_or(0, |n| n / 8 * 8)
}

/// What the app may use out of `wanted`: the answer remembered on the card, else the user is asked (Allow is remembered when
/// the card can be written; Deny is not, so the next launch asks again).
fn permission_check<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, id: &str, name: &str, wanted: u32) -> u32 {
    let h = id_hash(id);
    let mut buf = [0u8; PERMS_MAX * 8];
    let n = perms_load(&mut sys.storage, &mut buf);
    let mut at = None;
    for (k, r) in buf[..n].chunks_exact(8).enumerate() {
        if u32::from_le_bytes([r[0], r[1], r[2], r[3]]) == h {
            at = Some(k);
            let have = u32::from_le_bytes([r[4], r[5], r[6], r[7]]);
            if have & wanted == wanted {
                return wanted;
            }
        }
    }
    if !permission_prompt(sys, ui, name, wanted) {
        return 0;
    }
    let (k, len) = match at {
        Some(k) => (k, n),
        None if n / 8 < PERMS_MAX => (n / 8, n + 8),
        None => return wanted, // table full: allowed for this launch only
    };
    buf[k * 8..k * 8 + 4].copy_from_slice(&h.to_le_bytes());
    buf[k * 8 + 4..k * 8 + 8].copy_from_slice(&wanted.to_le_bytes());
    let _ = sys.storage.write_file(PERMS_FILE, &buf[..len]);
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

/// Store a received file as `/BTnnnn.EXT` (8.3 names only); the first free number wins.
fn bt_store<S: Storage>(st: &mut S, name: &[u8], data: &[u8], path: &mut [u8; 16]) -> bool {
    let ext = name.iter().rposition(|&b| b == b'.').map(|i| &name[i + 1..]).unwrap_or(&[]);
    let mut e = [b'D', b'A', b'T'];
    let clean: [u8; 3] = core::array::from_fn(|i| ext.get(i).copied().filter(u8::is_ascii_alphanumeric).map_or(0, |c| c.to_ascii_uppercase()));
    if !ext.is_empty() && clean.iter().take(ext.len().min(3)).all(|&c| c != 0) {
        e = [clean[0], if ext.len() > 1 { clean[1] } else { b' ' }, if ext.len() > 2 { clean[2] } else { b' ' }];
    }
    let elen = e.iter().rposition(|&c| c != b' ').map_or(3, |i| i + 1);
    for n in 1..10000u32 {
        let mut b = [0u8; 16];
        b[0] = b'/';
        b[1] = b'B';
        b[2] = b'T';
        for (i, d) in [1000, 100, 10, 1].into_iter().enumerate() {
            b[3 + i] = b'0' + (n / d % 10) as u8;
        }
        b[7] = b'.';
        b[8..8 + elen].copy_from_slice(&e[..elen]);
        let Ok(p) = core::str::from_utf8(&b[..8 + elen]) else { return false };
        if st.read(p, 0, &mut [0u8; 1]).is_ok() {
            continue;
        }
        *path = b;
        if st.write_file(p, data).is_err() {
            return false;
        }
        return bt_verify(st, p, 0, data);
    }
    false
}

fn bt_name(path: &[u8; 16]) -> &str {
    let n = path.iter().position(|&b| b == 0).unwrap_or(16);
    core::str::from_utf8(&path[..n]).unwrap_or("")
}

fn bt_append<S: Storage>(st: &mut S, p: &str, at: u32, data: &[u8]) -> bool {
    data.is_empty() || (st.append(p, data).is_ok() && bt_verify(st, p, at, data))
}

/// Read it back: the toast only says "received" when the card holds exactly these bytes, up to the end of the file.
fn bt_verify<S: Storage>(st: &mut S, p: &str, at: u32, data: &[u8]) -> bool {
    let mut chunk = [0u8; 512];
    let mut off = 0;
    while off < data.len() {
        let want = chunk.len().min(data.len() - off);
        match st.read(p, at + off as u32, &mut chunk[..want]) {
            Ok(n) if n > 0 && chunk[..n] == data[off..off + n] => off += n,
            _ => return false,
        }
    }
    st.read(p, at + off as u32, &mut chunk[..1]).is_ok_and(|n| n == 0)
}

const BOND_FILE: &str = "/BTBOND.BIN";

/// Keep the link key of the device just paired: address, key, name length (bit 7: a headset) and name.
fn bt_save_bond<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &Shell) {
    let Some((addr, key, audio)) = sys.platform.bt_bond() else { return };
    let mut b = [0u8; 47];
    b[..6].copy_from_slice(&addr);
    b[6..22].copy_from_slice(&key);
    let n = (shell.bt.peer_len as usize).min(24);
    b[22] = n as u8 | (audio as u8) << 7;
    b[23..23 + n].copy_from_slice(&shell.bt.peer_name[..n]);
    let _ = sys.storage.write_file(BOND_FILE, &b);
}

/// Wait for the device paired earlier, without a code.
fn bt_restore_bond<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell) {
    let mut b = [0u8; 47];
    if !matches!(sys.storage.read(BOND_FILE, 0, &mut b), Ok(47)) || b[22] & 0x7f > 24 {
        return;
    }
    let audio = b[22] & 0x80 != 0;
    b[22] &= 0x7f;
    let (addr, key): ([u8; 6], [u8; 16]) = (b[..6].try_into().unwrap(), b[6..22].try_into().unwrap());
    if sys.platform.bt_restore(addr, key, audio) {
        shell.bt.peer = Some(addr);
        shell.bt.peer_name = [0; 24];
        shell.bt.peer_name[..b[22] as usize].copy_from_slice(&b[23..23 + b[22] as usize]);
        shell.bt.peer_len = b[22];
        shell.hardware.bt_pair = Some(sc_hal::BtPair::Paired);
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
    tried_at: Option<u32>,
    warned: bool,
    sending: Option<u16>,
    call_at: u32,
    buzz_at: u32,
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
            sys.wake_screen();
            self.say = Some("New message");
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
        let line = match n.state {
            NetState::Off => "Off",
            NetState::NoCard if matches!(n.card, SimState::PinNeeded | SimState::PinWrong) => "PIN needed",
            NetState::NoCard => "No SIM card",
            NetState::Home => "On",
            NetState::NoNetwork => "No network",
            NetState::Refused(_) => "Refused",
            NetState::Broken => "Failed",
            NetState::Leaving => "Switching off",
            _ => "Searching",
        };
        let signal = match n.state {
            NetState::Off | NetState::Broken | NetState::NoCard => None,
            NetState::Home => Some((n.level / 10).clamp(1, 4)),
            // the short stays in between do not count as a loss
            NetState::Registering => shell.signal.or(Some(0)),
            _ => Some(0),
        };
        if (line, signal) != (shell.net_line, shell.signal) {
            (shell.net_line, shell.signal) = (line, signal);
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

    /// Hand the written message to the network. Returns why not.
    fn send<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &Shell) -> Option<&'static str> {
        let (to, text) = shell.written();
        if sys.platform.gsm_net().state != NetState::Home {
            return Some("Not in the network");
        }
        if self.sending.is_some() {
            return Some("Another message is on its way");
        }
        if !messages().has_room() {
            return Some("No room for messages");
        }
        if !sys.platform.gsm_send(to, text) {
            return Some("Message not sent");
        }
        self.sending = messages().sending(to, text, crate::clock::get(sys.platform.millis()));
        self.tried_at = None;
        None
    }

    fn switch<D: Display, K: Keypad, S: Storage, P: Platform>(&mut self, sys: &mut System<D, K, S, P>, shell: &Shell) {
        match sys.platform.gsm_net().state {
            NetState::Off | NetState::NoCard | NetState::Broken | NetState::Refused(_) => {
                let (pin, n) = &shell.pin;
                sys.platform.gsm_on(0, core::str::from_utf8(&pin[..*n]).unwrap_or(""));
            }
            _ => sys.platform.gsm_off(),
        }
        self.looked_at = None;
    }
}
