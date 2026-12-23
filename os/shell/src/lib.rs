//! Home screen and launcher. [`Shell`] holds the screens and reacts to keys; [`run`] connects it to a [`System`].
#![no_std]

mod appui;
mod call;
mod bluetooth;
mod clock;
mod contacts;
mod cpuinfo;
mod draw;
mod editor;
mod home;
pub mod lang;
mod menus;
mod motion;
mod launcher;
mod personal;
mod charge;
mod powerbank;
pub use powerbank::{may_start as power_bank_may_start, must_stop as power_bank_must_stop};
mod pictures;
mod ringer;
mod runner;
mod settings;
mod sweep;
mod calls;
mod messages;
mod sms;
pub mod tests;
mod testrun;
mod wallpaper;
pub use wallpaper::Wallpaper;

pub use contacts::Contacts;
pub use calls::Calls;
pub use messages::Messages;

pub use runner::{run, Hooks};

use core::fmt::Write;
use draw::*;
use sc_abi::key;
use sc_kernel::input::{self, Used};
use sc_nui::{icons, sym, Align, Font, Obj, Ui};

/// What the shell needs from the outside world.
pub trait Host {
    fn app_count(&self) -> usize;
    fn app_name(&self, index: usize) -> &str;
    /// The app's unique id, shown on its info page.
    fn app_id(&self, _index: usize) -> &str {
        ""
    }
    fn contacts(&self) -> &Contacts;
    fn messages(&self) -> Option<&Messages> {
        None
    }
    fn calls(&self) -> Option<&Calls> {
        None
    }
    /// Pictures that can be used as a wallpaper.
    fn picture_count(&self) -> usize {
        0
    }
    fn picture_name(&self, _index: usize) -> &str {
        ""
    }
    /// Give a key to the text entry of the OS, which reads its dictionaries from the card.
    fn type_key(&self, k: u16, text: &mut [u8], len: &mut usize, now: u32) -> Used {
        input::get().key(&mut input::NoCard, k, text, len, now)
    }
    /// Read the icon of app `index` whose side is `side` (24 or 48) into `out`, which is exactly
    /// `sc_abi::icon_bytes(side)` bytes: `side * side` RGB565 pixels (little-endian), then `side * side` alpha bytes. False if the app ships no icons; its tile is then a letter.
    fn app_icon(&self, _index: usize, _side: usize, _out: &mut [u8]) -> bool {
        false
    }
}

/// What About phone shows about storage, as `(total, free)` in KiB.
#[derive(Clone, Copy, Default)]
pub struct Info {
    pub card: Option<(u32, Option<u32>)>,
    pub phone: Option<(u32, Option<u32>)>,
}

const BACKLIGHT_TIMES: [(u32, &str); 5] = [(15, "15 seconds"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes"), (0, "Never")];
const LOCK_TIMES: [(u32, &str); 4] = [(0, "Off"), (30, "30 seconds"), (60, "1 minute"), (300, "5 minutes")];
/// Name and initial number of volume bars.
const PROFILES: [(&str, usize); 3] = [("General", 4), ("Quiet", 3), ("Silent", 0)];
const FONT_SIZES: [&str; 2] = ["Normal", "Large"];
const MENU_LAYOUTS: [&str; 2] = ["Grid 3x4", "List"];

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    None,
    Launch(usize),
    Benchmark,
    PowerOff,
    DisplayTest,
    /// Load wallpaper choice `n` and show it with [`Shell::preview_wallpaper`].
    PreviewWallpaper(usize),
    /// Paint the built-in wallpaper a reset goes back to.
    DefaultWallpaper,
    /// Keep the previewed wallpaper, which is choice `n`.
    SetWallpaper(usize),
    /// Switch the interface to language `n` of [`Shell::languages`].
    SetLanguage(usize),
    /// Store what [`Shell::edited_contact`] returns.
    SaveContact,
    DeleteContact(usize),
    /// Send what [`Shell::written`] returns.
    SendMessage,
    /// Message `id` was opened.
    ReadMessage(u16),
    DeleteMessage(u16),
    /// Call the number [`Shell::dialled`] returns.
    Dial,
    Call(sc_hal::dsp::Order),
    /// The list of calls was opened.
    CallsSeen,
    /// Switch the mobile network on or off.
    Network,
    /// Add the contacts from the vCard files that are not in the book yet.
    ImportContacts,
    /// Give the SD card to a computer over USB until the user stops it; the host shows progress with
    /// [`Shell::set_usb_line`].
    UsbStorage,
    /// Play a test signal and tune the output chain live; the host runs it (see `Shell::set_tune_rows`).
    AudioTest,
    /// Colour test page: gradients in RGB565 and RGB666 on the panel, for comparing; the host runs it.
    ColorTest,
    /// Run `Platform::bt_start` (Bluetooth controller start test) and show the result on the Hardware page.
    BtStart,
    /// Start or stop the laptop-side Bluetooth discovery test.
    BtVisible,
    BtConfirm(bool),
    /// Accept or decline the offered file.
    BtOffer(bool),
    /// Send picture `n` of the picture list to the paired device.
    BtSend(usize),
    /// Forget the paired device and switch Bluetooth off.
    BtUnpair,
    BtPairLaptop([u8; 6]),
    BtLinkTest([u8; 6]),
    /// Settings > Bluetooth: switch the controller on (all start stages) or off.
    BtPower(bool),
    /// Settings > Bluetooth: extended inquiry, names included.
    BtSearch,
    /// Write the Bluetooth controller's memory to `/BTDUMP.BIN` on the SD card (`Platform::bt_dump`).
    BtDump,
    /// Run entry `n` of [`tests::TESTS`]; the host does it and shows the result with `show_table` or goes back with `show_tests`.
    RunTest(usize),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Screen {
    Home,
    Menu,
    Widgets,
    Control,
    Recents,
    Contacts,
    Contact,
    EditContact,
    DeleteContact,
    Calls,
    Messages,
    Message,
    MessageMenu,
    DeleteMessage,
    WriteMessage,
    Hardware,
    Settings,
    /// A page of rows: entry `settings_sel` of `menus::GROUPS`.
    Group,
    Brightness,
    Volume,
    Dial,
    /// The phone call there is, or how the last one ended.
    Call,
    Lock,
    Wallpapers,
    WallpaperPreview,
    WallpaperColors,
    Theme,
    FontSize,
    Profiles,
    DateTime,
    Reset,
    Language,
    About,
    Results,
    /// Hold OK on a launcher entry: Move / Info.
    MenuOptions,
    AppInfo,
    Usb,
    AudioTune,
    /// The service menu (`tests::CODE`)
    Tests,
    /// The result of one test
    Table,
    /// Bluetooth test details (from the Hardware page).
    Bluetooth,
    /// Settings > Bluetooth.
    BtSettings,
    /// A file offered over Bluetooth: accept or decline.
    BtOffer,
    /// Choose a picture to send over Bluetooth.
    BtSend,
}

/// Outcome of the last attempt to load or save settings and contacts.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Saving {
    #[default]
    Ready,
    /// The platform has nowhere to save to.
    Unavailable,
    Damaged,
    Failed,
}

/// What the Hardware page shows.
#[derive(Clone, Copy, Default)]
pub struct Hardware {
    pub battery: Option<sc_hal::Battery>,
    /// The steady charge for the status bar; the rules that guard the battery use `battery` itself.
    pub charge: charge::Charge,
    /// Shown in place of the ADC reading when there is none.
    pub battery_registers: Option<[u16; 4]>,
    pub rtc: Option<u32>,
    /// See `Platform::jack_raw`.
    pub jack: Option<[u8; 4]>,
    /// See `Platform::bt_probe`.
    pub bt: Option<[u32; 4]>,
    /// Result of `Platform::bt_start`, once run.
    pub bt_run: Option<[u32; 4]>,
    /// See `Platform::bt_indicator`.
    pub bt_sign: Option<bool>,
    /// See `Platform::bt_status`, refreshed after each step.
    pub bt_status: Option<sc_hal::BtStatus>,
    /// A scan is about to run (the page is drawn once before the 10 s wait).
    pub bt_busy: bool,
    /// Start time of the visibility window or the opcode that failed.
    pub bt_visible: Option<Result<u32, u16>>,
    pub bt_pair: Option<sc_hal::BtPair>,
    pub bt_link: Option<Result<(), u8>>,
    pub bt_link_busy: bool,
    /// Speaker amplifier selector reading (shown on the Hardware page).
    pub pa_reading: Option<u16>,
    /// DMA channels that have link lists (bit n-1 = channel n), see `Platform::dma_full_channels`.
    pub dma_full: Option<u32>,
    pub saving: Saving,
    pub flash: Option<sc_hal::FlashProbe>,
}

pub const BENCH_ROWS: usize = 6;

#[derive(Clone, Copy, Default)]
pub struct Bench {
    /// (what was timed, average milliseconds)
    pub rows: [(&'static str, u32); BENCH_ROWS],
    /// clock select register, CP15 control, CP15 cache type
    pub cpu: [u32; 3],
    /// the firmware is executing from RAM
    pub ram_ok: bool,
}

const MAX_ROWS: usize = 48;
/// Entry of `Shell::found` that stands for the "New contact" row.
const NEW_CONTACT: u16 = u16::MAX;
/// Row widgets kept for a long list. They are recycled as the selection moves: enough for the visible rows plus the
/// distance a scroll animation covers.
const POOL: usize = 12;

pub struct Shell {
    screen: Screen,
    sel: usize,
    /// Selection to restore when going back to a parent screen.
    menu_sel: usize,
    contact: usize,
    /// Digits typed into the contact search.
    query: [u8; 16],
    query_len: usize,
    /// Contacts matching the query: list position -> index in [`Contacts`].
    found: [u16; contacts::MAX + 1],
    editor: editor::Editor,
    pub hardware: Hardware,
    /// Of the operating system, with the build number.
    pub version: &'static str,
    /// Settings > Bluetooth state.
    pub bt: bluetooth::BtUi,
    /// Where the wallpaper came from: `#2` or `#1:` and its look for a built-in one, a path for a picture, empty if none was chosen.
    wallpaper_source: settings::Source,
    /// Wall-clock seconds minus RTC seconds, and the RTC reading when that was established.
    clock_offset: Option<(i64, u32)>,
    /// OK was pressed once on Power off.
    power_off_armed: bool,
    number: [u8; 32],
    number_len: usize,
    dial_from_home: bool,
    /// The first key of the unlock sequence has been pressed.
    unlocking: bool,
    settings_sel: usize,
    group_sel: usize,
    brightness: u32,
    /// Volume bars of each profile.
    volumes: [usize; PROFILES.len()],
    profile: usize,
    backlight_time: usize,
    /// The loudspeaker amplifier stays off (a broken speaker; headset only)
    speaker_off: bool,
    /// Panel pixel format. Not saved: it starts as RGB565 at every boot, so a bad 666 path can never lock the user out.
    color_mode: sc_hal::ColorMode,
    /// The languages on the card, and the chosen one. The choice is kept while its pack is missing.
    pub languages: lang::Languages,
    pub(crate) language: lang::Code,
    /// The chosen text entry layout (`sc_kernel::input`), for the saved settings.
    pub(crate) input_method: input::Code,
    lock_time: usize,
    font_size: usize,
    /// Index into `MENU_LAYOUTS`: 0 = grid 3x4, 1 = list
    menu_layout: usize,
    /// Launcher tiles in display order. An id below `BUILTIN.len()` is a built-in entry, above it an app of the host's list.
    tiles: [u8; MAX_TILES],
    tile_count: usize,
    /// The saved launcher order as name hashes (`tile_hash`); tiles that are not in it follow in the default order.
    saved_order: [u16; MAX_TILES],
    saved_len: usize,
    /// Arrow keys move the selected launcher entry.
    moving: bool,
    usb_line: &'static str,
    tune_rows: [(&'static str, u8, u8); 12],
    tune_len: usize,
    /// The power bank output is on (the runner switches the pin and turns this off again when the battery is low).
    power_bank: bool,
    /// A switch request for the runner: Some(on).
    power_bank_request: Option<bool>,
    power_bank_supported: bool,
    /// The Date & time editor is editing the alarm (hour and minute only).
    alarm_edit: bool,
    alarm_on: bool,
    alarm_h: u8,
    alarm_m: u8,
    /// Minute (since 2000) the alarm last rang in, so that it rings once.
    alarm_last: Option<u32>,
    /// Set when the alarm goes off; the runner lights the screen and clears it.
    alarm_ring: bool,
    /// What Info shows: a `BUILTIN` entry, or an app (index into the host's list).
    info_entry: Option<usize>,
    info_app: Option<usize>,
    wallpaper: Wallpaper,
    wallpaper_name: Text,
    wallpaper_moves: bool,
    /// Index into [`wallpaper::SPEEDS`].
    wallpaper_speed: usize,
    /// Index into [`wallpaper::COLORS`].
    wallpaper_colors: usize,
    wallpaper_sel: usize,
    preview: Wallpaper,
    /// The date and time being edited, and whether the next digit starts the selected field over.
    edit: clock::DateTime,
    field_fresh: bool,
    shown_minute: Option<u8>,
    pub info: Info,
    rows: [Option<Obj>; MAX_ROWS],
    count: usize,
    /// Item `i` is drawn by `rows[i % pool]`, when `shown[i % pool] == i`.
    pool: usize,
    shown: [usize; MAX_ROWS],
    row_text: [Option<Obj>; POOL],
    /// Create only `POOL` rows for long lists (off only to benchmark the difference).
    pub recycle: bool,
    list: Option<Obj>,
    /// Menu title, which shows the name of the selected tile.
    menu_title: Option<Obj>,
    /// The key of the selected tile, at the right end of the title bar.
    menu_note: Option<Obj>,
    /// The focus of the launcher grid, under the tiles.
    menu_box: Option<Obj>,
    /// The icons of the page shown.
    tile_icons: [Option<Obj>; launcher::PAGE],
    /// The keys on the tiles of the page shown.
    key_labels: [Option<Obj>; launcher::PAGE],
    row_h: i32,
    list_h: i32,
    scroll: i32,
    toast: Option<Obj>,
    /// The toast is on its way out.
    toast_leaves: bool,
    /// The mark of the focus, under the rows.
    mark: Option<Obj>,
    /// The way to the next screen leads back.
    back: bool,
    /// 1: the next page of the launcher is shown, -1: the one before.
    page_turn: i32,
    /// The bars on the screen as last drawn, see `level_change`.
    levels: [Option<usize>; 2],
    /// Digits of the dialled number as last drawn.
    dial_shown: usize,
    /// The next clock face, notice or lock card drawn moves.
    minute_new: bool,
    notice_new: bool,
    shake: bool,
    /// The dots of a call that is not answered yet, and the picture above them.
    call_dots: Option<([Obj; 3], Obj)>,
    dots_at: u32,
    toast_until: u32,
    notices: [Option<home::Notice>; home::NOTICES],
    notice_sel: Option<usize>,
    /// launched apps, most recent first
    recent: [usize; home::RECENT],
    recent_len: usize,
    /// the low-battery notice was posted and the battery has not recovered since
    low_battery_posted: bool,
    clock_notice_posted: bool,
    now: u32,
    /// Motion of all kinds. The benchmark turns it off to time complete frames.
    pub animate: bool,
    pub bench: Bench,
    pub(crate) table: tests::Table,
    /// PIN typed on a SIM test's table, kept until the phone is switched off or the card refuses it.
    pub(crate) pin: ([u8; 8], usize),
    /// Digits of a phone number typed for a test, without the +; forgotten when used.
    pub(crate) sms_to: ([u8; 15], usize),
    sms: sms::Sms,
    call: sc_hal::dsp::PhoneCall,
    talked: bool,
    declined: bool,
    /// The call that is over, for the list.
    ended: Option<(calls::Kind, sc_hal::dsp::PhoneCall)>,
    /// Where its screen leads back to.
    call_back: (Screen, usize),
    /// When `*` was last typed: twice in a row is a `+`.
    star_at: u32,
    /// State of the mobile network for Settings, and its bars in the status bar.
    pub(crate) net_line: &'static str,
    pub(crate) signal: Option<u8>,
    tests_sel: usize,
    last_test: usize,
    test_values: [Text; tests::TESTS.len()],
}

/// Entries every phone has. Anything that depends on hardware (a camera, a radio) is an app.
/// The launcher entries that are part of the OS; every app on the SD card gets a tile of its own after them.
const BUILTIN: [&str; 4] = ["Phone", "Contacts", "Messages", "Settings"];
const MAX_TILES: usize = MAX_ROWS;
/// The character a keypad key types, if it is one that can be dialled.
fn dial_char(k: u16) -> Option<u8> {
    match k {
        key::STAR => Some(b'*'),
        key::POUND => Some(b'#'),
        _ if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) => Some(b'0' + (k - key::DIGIT0) as u8),
        _ => None,
    }
}

impl Shell {
    pub fn new() -> Self {
        Shell {
            screen: Screen::Home,
            sel: 0,
            menu_sel: 0,
            contact: 0,
            query: [0; 16],
            query_len: 0,
            found: [0; contacts::MAX + 1],
            editor: editor::Editor::new(),
            hardware: Hardware::default(),
            version: env!("CARGO_PKG_VERSION"),
            bt: bluetooth::BtUi::default(),
            wallpaper_source: settings::Source::NONE,
            clock_offset: None,
            power_off_armed: false,
            number: [0; 32],
            number_len: 0,
            dial_from_home: false,
            unlocking: false,
            settings_sel: 0,
            group_sel: 0,
            brightness: 8,
            volumes: PROFILES.map(|p| p.1),
            profile: 0,
            backlight_time: 1,
            speaker_off: false,
            color_mode: sc_hal::ColorMode::Rgb565,
            languages: lang::Languages::new(),
            language: lang::ENGLISH,
            input_method: [0; 4],
            lock_time: 2,
            font_size: 0,
            menu_layout: 0,
            tiles: [0; MAX_TILES],
            tile_count: 0,
            saved_order: [0; MAX_TILES],
            saved_len: 0,
            moving: false,
            usb_line: "",
            tune_rows: [("", 0, 0); 12],
            tune_len: 0,
            power_bank: false,
            power_bank_request: None,
            power_bank_supported: false,
            alarm_edit: false,
            alarm_on: false,
            alarm_h: 7,
            alarm_m: 0,
            alarm_last: None,
            alarm_ring: false,
            info_entry: None,
            info_app: None,
            wallpaper: Wallpaper::PLAIN,
            wallpaper_name: {
                let mut t = Text::new();
                let _ = t.write_str(wallpaper::BUILT_IN[0]);
                t
            },
            wallpaper_moves: false,
            wallpaper_speed: 0,
            wallpaper_colors: 0,
            wallpaper_sel: 0,
            preview: Wallpaper::PLAIN,
            edit: clock::DEFAULT,
            field_fresh: true,
            shown_minute: None,
            info: Info::default(),
            rows: [None; MAX_ROWS],
            count: 0,
            pool: MAX_ROWS,
            shown: [0; MAX_ROWS],
            row_text: [None; POOL],
            recycle: true,
            list: None,
            menu_title: None,
            menu_note: None,
            tile_icons: [None; launcher::PAGE],
            key_labels: [None; launcher::PAGE],
            menu_box: None,
            row_h: 0,
            list_h: 0,
            scroll: 0,
            toast: None,
            toast_leaves: false,
            mark: None,
            back: false,
            page_turn: 0,
            levels: [None; 2],
            dial_shown: 0,
            minute_new: false,
            notice_new: false,
            shake: false,
            call_dots: None,
            dots_at: 0,
            toast_until: 0,
            notices: [None; home::NOTICES],
            notice_sel: None,
            recent: [0; home::RECENT],
            recent_len: 0,
            low_battery_posted: false,
            clock_notice_posted: false,
            now: 0,
            animate: true,
            bench: Bench::default(),
            table: tests::Table::new(),
            pin: ([0; 8], 0),
            sms_to: ([0; 15], 0),
            sms: sms::Sms::new(),
            call: Default::default(),
            talked: false,
            declined: false,
            ended: None,
            call_back: (Screen::Home, 0),
            star_at: 0,
            net_line: "Off",
            signal: None,
            tests_sel: 0,
            last_test: 0,
            test_values: core::array::from_fn(|i| {
                let mut t = Text::new();
                let _ = t.write_str(if i == 7 { "1-bit (old)" } else { "Off" });
                t
            }),
        }
    }

    /// Choose the launcher layout (index into `MENU_LAYOUTS`). For previews and tests.
    #[doc(hidden)]
    pub fn set_menu_layout(&mut self, layout: usize) {
        self.menu_layout = layout.min(MENU_LAYOUTS.len() - 1);
    }

    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// The selection to keep when the screen on show is drawn again only to refresh the status bar: the launcher stays on
    /// its tile, the other screens (Home, Lock) have none.
    pub fn redraw_sel(&self) -> usize {
        if self.screen == Screen::Menu {
            self.sel
        } else {
            0
        }
    }

    pub fn backlight_percent(&self) -> u32 {
        self.brightness * 100 / 8
    }

    /// 0 = never.
    pub fn backlight_timeout_ms(&self) -> u32 {
        BACKLIGHT_TIMES[self.backlight_time].0 * 1000
    }

    /// 0 = never.
    pub fn lock_after_ms(&self) -> u32 {
        LOCK_TIMES[self.lock_time].0 * 1000
    }

    pub fn color_mode(&self) -> sc_hal::ColorMode {
        self.color_mode
    }

    pub fn speaker_off(&self) -> bool {
        self.speaker_off
    }

    /// Whether the headset detector reads "plugged" (analog-die EIC input 21, high = plugged: to be confirmed on a phone).
    pub fn headset_plugged(&self) -> bool {
        self.hardware.jack.is_some_and(|j| (j[1] | j[3]) & 0x20 != 0)
    }

    fn signs(&self) -> draw::Signs {
        draw::Signs { headset: self.headset_plugged(), bluetooth: self.hardware.bt_sign, alarm: self.alarm_on, silent: self.volume() == 0, signal: self.signal }
    }

    /// 0..=`VOLUME_MAX`, of the profile in use.
    pub fn volume(&self) -> u8 {
        self.volumes[self.profile] as u8
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.volumes[self.profile] = volume as usize;
    }

    pub fn show<H: Host>(&mut self, ui: &mut Ui, host: &H, screen: Screen, sel: usize) {
        let from = core::mem::replace(&mut self.screen, screen);
        self.sel = sel;
        self.rows = [None; MAX_ROWS];
        self.count = 0;
        self.pool = MAX_ROWS;
        self.shown = core::array::from_fn(|i| i);
        self.row_text = [None; POOL];
        self.list = None;
        self.menu_title = None;
        self.menu_box = None;
        self.menu_note = None;
        self.key_labels = [None; launcher::PAGE];
        self.tile_icons = [None; launcher::PAGE];
        self.scroll = 0;
        self.toast = None;
        self.toast_leaves = false;
        self.mark = None;
        self.call_dots = None;
        if from != screen {
            self.levels = [None; 2];
            self.dial_shown = 0;
        }
        draw::begin_switches(from == screen && self.animate);
        draw::forget_battery_fill();
        let root = ui.clear();
        root.fill(bg(), 0);
        match screen {
            Screen::Home => self.home(root),
            Screen::Menu => self.menu(root, host),
            Screen::Widgets => self.widgets_screen(root),
            Screen::Control => self.control_screen(root),
            Screen::Recents => self.recents_screen(root, host),
            Screen::Contacts => self.contacts(root, host),
            Screen::Contact => self.contact_screen(root, host),
            Screen::EditContact => self.edit_contact_screen(root),
            Screen::DeleteContact => self.delete_contact_screen(root, host),
            Screen::Calls => self.calls_screen(root, host),
            Screen::Messages => self.messages_screen(root, host),
            Screen::Message => self.message_screen(root, host),
            Screen::MessageMenu => self.message_menu_screen(root, host),
            Screen::DeleteMessage => self.delete_message_screen(root),
            Screen::WriteMessage => self.write_screen(root, host),
            Screen::Hardware => self.hardware_screen(root),
            Screen::Bluetooth => self.bluetooth_screen(root),
            Screen::BtSettings => self.bt_settings_screen(root),
            Screen::BtOffer => self.bt_offer_screen(root),
            Screen::BtSend => self.bt_send_screen(root, host),
            Screen::Volume => self.volume_screen(root),
            Screen::Dial => self.dial(root, host),
            Screen::Call => self.call_screen(root, host),
            Screen::Lock => self.lock(root),
            Screen::Wallpapers => self.wallpapers(root, host),
            Screen::WallpaperPreview => self.wallpaper_preview(root, host),
            Screen::WallpaperColors => self.wallpaper_colors_screen(root),
            Screen::Theme => self.theme_screen(root),
            Screen::FontSize => self.font_screen(root),
            Screen::Profiles => self.profiles_screen(root),
            Screen::DateTime => self.date_time(root),
            Screen::Reset => self.reset_screen(root),
            Screen::Language => self.language_screen(root),
            Screen::Settings => self.settings(root),
            Screen::Group => self.group_screen(root),
            Screen::Brightness => self.brightness_screen(root),
            Screen::About => self.about(root, host),
            Screen::Results => self.results(root),
            Screen::MenuOptions => self.menu_options_screen(root),
            Screen::AppInfo => self.app_info_screen(root, host),
            Screen::Usb => self.usb_screen(root),
            Screen::AudioTune => self.tune_screen(root),
            Screen::Tests => self.tests_screen(root),
            Screen::Table => self.table_screen(root),
        }
        draw::set_signs(self.signs());
        self.mark = self.row_obj(self.sel).filter(|_| self.count > 0).map(|r| r.under().fill(draw::sel(), 6).border(draw::sel_line(), 1));
        let content = root.child_count();
        status_bar(root);
        for i in 0..self.count.min(MAX_ROWS) {
            self.style_row(i);
        }
        self.reveal(false);
        self.enter(root, content, from);
    }

    /// The widget showing item `i`, if it is on screen.
    fn row_obj(&self, i: usize) -> Option<Obj> {
        let slot = i % self.pool;
        if self.shown[slot] == i { self.rows[slot] } else { None }
    }

    fn style_row(&self, i: usize) {
        let slot = i % self.pool;
        if self.shown[slot] != i {
            return;
        }
        let Some(r) = self.rows[slot] else { return };
        let on = i == self.sel;
        // the mark is under the row; what is in the row is placed inside its border
        r.inset(1);
        // the value of the row
        let (from, to) = if on { (ink2(), sel_sub()) } else { (sel_sub(), ink2()) };
        r.recolor(from, to);
    }

    /// Scroll the list so that the selected row is fully visible.
    fn reveal(&mut self, animated: bool) {
        let Some(list) = self.list else { return };
        let top = self.sel as i32 * self.row_h;
        let mut y = self.scroll;
        if top < y {
            y = top;
        } else if top + self.row_h > y + self.list_h {
            y = top + self.row_h - self.list_h;
        }
        if y != self.scroll {
            // the recycled rows between two far places are not there to be seen
            let far = (y - self.scroll).abs();
            self.scroll = y;
            list.scroll_to(y, animated && far <= self.list_h);
        }
    }

    fn select<H: Host>(&mut self, host: &H, i: usize) {
        let old = core::mem::replace(&mut self.sel, i);
        self.style_row(old);
        self.populate(host);
        self.style_row(i);
        self.move_mark();
        if self.screen == Screen::Menu {
            self.focus_tile(host, old, i);
        }
        self.reveal(self.animate);
    }

    /// Point the recycled rows of a long list at the items around the selection.
    fn populate<H: Host>(&mut self, host: &H) {
        if self.pool >= self.count {
            return;
        }
        let first = self.sel.saturating_sub(self.pool / 2).min(self.count - self.pool);
        for i in first..first + self.pool {
            let slot = i % self.pool;
            if self.shown[slot] == i {
                continue;
            }
            self.shown[slot] = i;
            if let (Some(r), Some(t)) = (self.rows[slot], self.row_text[slot]) {
                r.set_y(i as i32 * self.row_h + 1);
                t.set_text(contact_label(host, self.found[i]));
            }
            self.style_row(i);
        }
    }

    fn step<H: Host>(&mut self, host: &H, delta: i32) {
        if self.count > 0 {
            self.select(host, (self.sel as i32 + delta).rem_euclid(self.count as i32) as usize);
        }
    }

    fn toast(&mut self, ui: &Ui, text: &str) {
        let t = match self.toast {
            Some(t) if !self.toast_leaves => {
                if self.animate {
                    t.hop(-5, 260, 0);
                }
                t
            }
            Some(t) => t,
            None => {
                // above the soft keys, as wide as its text (29:199)
                let w = (sc_nui::text_width(Font::Small, tr(text).as_bytes()) + 24).min(224);
                let b = ui.screen().rect((240 - w) / 2, 264, w, 22).fill(raised(), 11).border(line(), 1);
                if self.animate {
                    b.spring_from(0, 56, 260, 0);
                }
                self.toast = Some(b);
                b
            }
        };
        if core::mem::take(&mut self.toast_leaves) {
            t.spring_from(0, 56, 260, 0);
        }
        t.clear();
        let w = (sc_nui::text_width(Font::Small, tr(text).as_bytes()) + 24).min(224);
        t.set_pos((240 - w) / 2, 264);
        t.resize(w, 22);
        t.label(4, 3, w - 8, Font::Small, ink(), Align::Center, tr(text)).ellipsis(16);
        self.toast_until = self.now.wrapping_add(2000);
    }

    /// Call regularly: expires the toast and keeps the clock current.
    pub fn tick<H: Host>(&mut self, ui: &mut Ui, host: &H, now_ms: u32) {
        self.now = now_ms;
        draw::charge_animation(now_ms);
        self.update_notices(ui, host);
        self.check_alarm(ui, host);
        let minute = clock::get(now_ms).map(|t| t.minute);
        if minute != self.shown_minute {
            self.shown_minute = minute;
            if matches!(self.screen, Screen::Home | Screen::Lock) && self.toast.is_none() {
                self.minute_new = self.animate;
                self.show(ui, host, self.screen, self.sel);
                self.minute_new = false;
            }
        }
        self.call_waits();
        let over = self.toast.filter(|_| now_ms.wrapping_sub(self.toast_until) < u32::MAX / 2);
        if let Some(t) = over.filter(|_| self.animate && !self.toast_leaves) {
            self.toast_leaves = true;
            self.toast_until = now_ms.wrapping_add(160);
            t.slide_away(0, 60, 150);
        } else if over.is_some() {
            let (s, sel, scroll) = (self.screen, self.sel, self.scroll);
            self.show(ui, host, s, sel);
            if let Some(l) = self.list {
                self.scroll = scroll;
                l.scroll_to(scroll, false);
            }
        }
    }

    pub fn key<H: Host>(&mut self, ui: &mut Ui, host: &mut H, k: u16) -> Action {
        let action = self.key_inner(ui, host, k);
        if let Action::Launch(i) = action {
            self.push_recent(i);
        }
        action
    }

    /// Open what the selected tile of the launcher stands for.
    fn open_tile<H: Host>(&mut self, ui: &mut Ui, host: &H) -> Action {
        self.menu_sel = self.sel;
        let id = self.tiles[self.sel.min(self.tile_count.saturating_sub(1))] as usize;
        if id >= BUILTIN.len() {
            return Action::Launch(id - BUILTIN.len());
        }
        match BUILTIN[id] {
            "Phone" => {
                self.number_len = 0;
                self.dial_from_home = false;
                self.show(ui, host, Screen::Dial, 0)
            }
            "Contacts" => self.open_contacts(ui, host),
            "Messages" => self.show(ui, host, Screen::Messages, 0),
            _ => self.show(ui, host, Screen::Settings, 0),
        }
        Action::None
    }

    /// Open the control panel: it is above Home.
    pub fn open_control<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, Screen::Control, 0);
    }

    /// Open the recent apps.
    pub fn open_recents<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.show(ui, host, Screen::Recents, 0);
    }

    fn key_inner<H: Host>(&mut self, ui: &mut Ui, host: &mut H, k: u16) -> Action {
        use Screen::*;
        let ok = k == key::OK || k == key::SOFT_L || k == key::CALL;
        let power_off_armed = core::mem::take(&mut self.power_off_armed);
        let back = k == key::SOFT_R;
        self.back = back || k == key::END;
        match self.screen {
            Home => match k {
                key::LEFT => {
                    self.show(ui, host, Widgets, 0)
                }
                key::RIGHT => {
                    self.show(ui, host, Menu, self.menu_start(host))
                }
                key::UP => {
                    self.move_notice(-1);
                    self.show(ui, host, Home, 0)
                }
                key::DOWN => {
                    self.move_notice(1);
                    self.show(ui, host, Home, 0)
                }
                key::OK if self.notice_target().is_some() => match self.notice_target() {
                    Some(home::NoticeKind::LowBattery) => {
                        self.show(ui, host, Control, 0)
                    }
                    Some(home::NoticeKind::Messages) => self.show(ui, host, Messages, 1),
                    Some(home::NoticeKind::Calls) => {
                        (self.number_len, self.dial_from_home) = (0, true);
                        return self.open_calls(ui, host);
                    }
                    Some(home::NoticeKind::Alarm) => {
                        self.drop_notice(home::NoticeKind::Alarm);
                        self.show(ui, host, Home, 0)
                    }
                    _ => {
                        self.enter_group(menus::TIME, 0);
                        self.edit = clock::get(self.now).unwrap_or(clock::DEFAULT);
                        self.field_fresh = true;
                        self.show(ui, host, DateTime, 0)
                    }
                },
                key::SOFT_L | key::OK => self.show(ui, host, Menu, self.menu_start(host)),
                key::SOFT_R => self.open_contacts(ui, host),
                _ if k == key::CALL || dial_char(k).is_some() => {
                    self.number_len = 0;
                    if let Some(c) = dial_char(k) {
                        self.star_at = self.now;
                        self.number[0] = c;
                        self.number_len = 1;
                    }
                    self.dial_from_home = true;
                    self.show(ui, host, Dial, 0)
                }
                _ => {}
            },
            Widgets => match k {
                key::RIGHT | key::SOFT_R | key::OK => {
                    self.show(ui, host, Home, 0)
                }
                _ => {}
            },
            Control => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                key::LEFT | key::RIGHT => {
                    self.control_adjust(if k == key::LEFT { -1 } else { 1 });
                    self.show(ui, host, Control, self.sel)
                }
                _ if ok && self.sel == home::POWER_OFF_ROW => {
                    if power_off_armed {
                        return Action::PowerOff;
                    }
                    self.power_off_armed = true;
                    self.toast(ui, "Press OK again")
                }
                _ if back => {
                    self.show(ui, host, Home, 0)
                }
                _ => {}
            },
            Recents => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => {
                    self.show(ui, host, Home, 0)
                }
                _ if ok && self.count > 0 => return Action::Launch(self.recent[self.sel]),
                _ => {}
            },
            Lock => match k {
                key::SOFT_L => {
                    self.unlocking = true;
                    self.show(ui, host, Lock, 0)
                }
                key::STAR if self.unlocking => self.show(ui, host, Home, 0),
                _ => {
                    self.unlocking = false;
                    self.shake = self.animate;
                    self.show(ui, host, Lock, 0)
                }
            },
            Call => return self.call_key(ui, host, k),
            Dial => match dial_char(k) {
                Some(b'*') if self.number_len == 1 && self.number[0] == b'*' && self.now.wrapping_sub(self.star_at) < 1500 => {
                    self.number[0] = b'+';
                    self.show(ui, host, Dial, 0)
                }
                Some(c) if self.number_len < self.number.len() => {
                    self.star_at = self.now;
                    self.number[self.number_len] = c;
                    self.number_len += 1;
                    if self.dialled() == tests::CODE {
                        self.number_len = 0;
                        self.show(ui, host, Tests, 0)
                    } else {
                        self.show(ui, host, Dial, 0)
                    }
                }
                Some(_) => {}
                None if back && self.number_len > 0 => {
                    self.number_len -= 1;
                    self.show(ui, host, Dial, 0)
                }
                None if back && self.dial_from_home => self.show(ui, host, Home, 0),
                None if back => self.show(ui, host, Menu, self.menu_sel),
                None if ok && self.number_len == 0 => return self.open_calls(ui, host),
                None if ok => return self.place_call(ui),
                None => {}
            },
            Menu if self.moving => {
                // the grid moves a whole row at a time with Up/Down, the list one place
                let step = self.grid_cols().max(1);
                let to = match k {
                    key::LEFT => self.sel.checked_sub(1),
                    key::RIGHT => Some(self.sel + 1),
                    key::UP => self.sel.checked_sub(step),
                    key::DOWN => Some(self.sel + step),
                    _ => None,
                };
                match to {
                    Some(t) if t < self.tile_count => {
                        self.tiles.swap(self.sel, t);
                        self.remember_order(host);
                        self.menu_sel = t;
                        self.show(ui, host, Menu, t);
                    }
                    Some(_) => {}
                    None if ok || back => {
                        self.moving = false;
                        self.show(ui, host, Menu, self.sel);
                        self.toast(ui, "Order saved");
                    }
                    None => {}
                }
            }
            Menu => match k {
                key::LEFT | key::RIGHT | key::UP | key::DOWN => self.menu_move(ui, host, k),
                _ if back => self.show(ui, host, Home, 0),
                key::SOFT_L => self.open_options(ui, host),
                _ if ok => return self.open_tile(ui, host),
                _ => {
                    if let Some(i) = self.menu_key(k) {
                        self.sel = i;
                        return self.open_tile(ui, host);
                    }
                }
            },
            Contacts => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back && self.query_len > 0 => {
                    self.query_len -= 1;
                    self.show(ui, host, Contacts, 0)
                }
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok && self.count > 0 && self.found[self.sel] == NEW_CONTACT => {
                    self.editor.open(None, "", "");
                    self.show(ui, host, EditContact, 0)
                }
                _ if ok && self.count > 0 => {
                    self.contact = self.sel;
                    self.show(ui, host, Contact, 0)
                }
                _ => {
                    if let Some(c @ b'0'..=b'9') = dial_char(k) {
                        if self.query_len < self.query.len() {
                            self.query[self.query_len] = c;
                            self.query_len += 1;
                            self.show(ui, host, Contacts, 0)
                        }
                    }
                }
            },
            Contact => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => {
                    self.show(ui, host, Contacts, self.contact);
                }
                _ if ok => match self.sel {
                    0 => {
                        let number = host.contacts().number(self.found[self.contact] as usize);
                        self.number_len = 0;
                        for b in number.bytes().filter(|b| b.is_ascii_digit() || b"+*#".contains(b)).take(self.number.len()) {
                            self.number[self.number_len] = b;
                            self.number_len += 1;
                        }
                        return self.place_call(ui);
                    }
                    1 => {
                        let number = host.contacts().number(self.found[self.contact] as usize);
                        self.write_message(ui, host, number, "", true)
                    }
                    2 => {
                        let i = self.found[self.contact] as usize;
                        let all = host.contacts();
                        self.editor.open(Some(i), all.name(i), all.number(i));
                        self.show(ui, host, EditContact, 0)
                    }
                    _ => self.show(ui, host, DeleteContact, 0),
                },
                _ => {}
            },
            DeleteContact => {
                if back {
                    self.show(ui, host, Contact, 3)
                } else if ok {
                    return Action::DeleteContact(self.found[self.contact] as usize);
                }
            }
            EditContact => match self.editor.key(k, |text, len| host.type_key(k, text, len, self.now)) {
                editor::Outcome::Editing => self.show(ui, host, EditContact, 0),
                editor::Outcome::Save => return Action::SaveContact,
                editor::Outcome::Cancel if self.editor.contact().is_some() => self.show(ui, host, Contact, 2),
                editor::Outcome::Cancel => self.show(ui, host, Contacts, 0),
            },
            Calls => return self.calls_key(ui, host, k),
            Messages | Message | MessageMenu | DeleteMessage | WriteMessage => return self.messages_key(ui, host, k),
            MenuOptions => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok => {
                    if self.sel == 0 {
                        self.moving = true;
                        self.show(ui, host, Menu, self.menu_sel);
                        self.toast(ui, "Arrows move it, OK drops it");
                    } else {
                        self.show(ui, host, AppInfo, 0)
                    }
                }
                _ => {}
            },
            Usb | AudioTune => {}
            Tests | Table => return self.tests_key(ui, host, k),
            AppInfo => match k {
                _ if back || ok => self.show(ui, host, Menu, self.menu_sel),
                _ => {}
            },
            Settings => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok => {
                    self.settings_sel = self.sel;
                    match menus::GROUPS[self.sel].name {
                        "Profiles" => self.show(ui, host, Profiles, self.profile),
                        "About phone" => self.show(ui, host, About, 0),
                        _ => self.show(ui, host, Group, 0),
                    }
                }
                _ => {}
            },
            Group => return self.group_key(ui, host, k),
            Volume => match k {
                key::LEFT | key::DOWN | key::RIGHT | key::UP => {
                    let up = k == key::RIGHT || k == key::UP;
                    let v = &mut self.volumes[self.profile];
                    *v = if up { (*v + 1).min(8) } else { v.saturating_sub(1) };
                    self.show(ui, host, Volume, 0);
                }
                _ if ok || back => self.show_group(ui, host),
                _ => {}
            },
            Brightness => match k {
                key::LEFT | key::DOWN | key::RIGHT | key::UP => {
                    let up = k == key::RIGHT || k == key::UP;
                    self.brightness = if up { (self.brightness + 1).min(8) } else { (self.brightness - 1).max(1) };
                    self.show(ui, host, Brightness, 0);
                }
                _ if ok || back => self.show_group(ui, host),
                _ => {}
            },
            Wallpapers | WallpaperPreview | WallpaperColors | Theme | FontSize | Profiles | DateTime | Reset | Language => {
                return self.personal_key(ui, host, k);
            }
            Hardware => {
                if k == key::SOFT_L {
                    return Action::BtStart;
                }
                if k == key::OK {
                    return Action::BtDump;
                }
                if k == key::RIGHT {
                    self.show(ui, host, Bluetooth, 0)
                } else if back {
                    self.show(ui, host, Tests, self.tests_sel)
                }
            }
            BtSettings => return self.bt_settings_key(ui, host, k),
            BtSend => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                key::SOFT_R | key::END => self.show(ui, host, BtSettings, 0),
                key::OK | key::SOFT_L if host.picture_count() > 0 => return Action::BtSend(self.sel),
                _ => {}
            },
            BtOffer => {
                return match k {
                    key::OK | key::SOFT_L => Action::BtOffer(true),
                    key::SOFT_R | key::END => Action::BtOffer(false),
                    _ => Action::None,
                };
            }
            Bluetooth => {
                use sc_hal::BtPair;
                if matches!(self.hardware.bt_pair, Some(BtPair::Confirm(_))) {
                    if k == key::OK || k == key::SOFT_L {
                        return Action::BtConfirm(true);
                    }
                    if back || k == key::LEFT {
                        return Action::BtConfirm(false);
                    }
                    return Action::None;
                }
                let paired = self.hardware.bt_pair == Some(BtPair::Paired);
                let visible = self.hardware.bt_visible.is_some_and(|v| v.is_ok()) || paired;
                if k == key::SOFT_L {
                    return if visible { Action::BtVisible } else { Action::BtStart };
                }
                if k == key::OK && !paired && self.hardware.bt_status.is_some_and(|s| {
                    s.error == 0 && s.controller.is_some_and(|c| c.address_ok)
                }) {
                    return Action::BtVisible;
                }
                if matches!(k, key::RIGHT | key::CALL) && !visible {
                    if let Some(addr) = self.bt_laptop() {
                        return if k == key::RIGHT {
                            Action::BtPairLaptop(addr)
                        } else {
                            Action::BtLinkTest(addr)
                        };
                    }
                }
                if back || k == key::LEFT {
                    self.show(ui, host, Hardware, 0)
                }
            }
            About | Results => {
                if ok || back {
                    self.show_group(ui, host)
                }
            }
        }
        Action::None
    }

    fn open_contacts<H: Host>(&mut self, ui: &mut Ui, host: &H) {
        self.query_len = 0;
        // the first contact, below the "New contact" row
        self.show(ui, host, Screen::Contacts, (!host.contacts().is_empty()) as usize);
    }

    fn lock(&mut self, root: Obj) {
        self.wallpaper.show(root);
        self.clock_face(root);
        let card = root.rect(14, 222, 212, 62).fill_opa(0x0c1626, 185, 10);
        if core::mem::take(&mut self.shake) {
            card.shake(9, 320);
        }
        card.label(0, 13, 212, Font::S14, ink(), Align::Center, tr("Keypad locked"));
        let hint = if self.unlocking { "Now press *" } else { "Press Unlock, then *" };
        card.label(0, 35, 212, Font::S12, if self.unlocking { accent() } else { ink2() }, Align::Center, tr(hint));
        softkeys(root, "Unlock", "");
    }

    fn dial<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Phone");
        let typed = &self.number[..self.number_len];
        let text = core::str::from_utf8(typed).unwrap_or("");
        let font = match self.number_len {
            0..=12 => Font::S28,
            13..=19 => Font::S18,
            _ => Font::S12,
        };
        let card = root.rect(8, 66, 224, 64).fill_opa(card(), 140, 10);
        if text.is_empty() {
            card.label(0, 24, 224, Font::S14, ink2(), Align::Center, tr("Enter a number"));
        } else {
            let l = card.label(4, if font == Font::S28 { 17 } else { 23 }, 216, font, ink(), Align::Center, text);
            // the number makes room for the new digit, or closes up
            if self.animate && self.dial_shown != self.number_len {
                let half = sc_nui::text_width(font, text.as_bytes()) / self.number_len as i32 / 2;
                match self.dial_shown {
                    0 => l.spring_from(0, 18, 220, 0),
                    n => l.slide_from(if n < self.number_len { half } else { -half }, 0, 100),
                }
            }
        }
        self.dial_shown = self.number_len;
        if let Some(i) = host.contacts().find_number(typed) {
            avatar(root, 100, 156, 40, 0x4f7be0);
            root.label(8, 205, 224, Font::S16, accent(), Align::Center, host.contacts().name(i)).ellipsis(20);
            root.label(0, 230, 240, Font::S12, ink2(), Align::Center, host.contacts().number(i));
        }
        softkeys(root, if text.is_empty() { "Calls" } else { "Call" }, if text.is_empty() { "Back" } else { "Delete" });
    }

    fn home(&mut self, root: Obj) {
        self.wallpaper.show(root);
        self.clock_face(root);
        self.notice_cards(root);
        softkeys(root, "Menu", "Contacts");
    }

    fn make_list(&mut self, root: Obj, y: i32, h: i32, row_h: i32) -> Obj {
        let l = root.rect(0, y, 240, h).scrollable();
        self.list = Some(l);
        self.row_h = row_h;
        self.list_h = h;
        l
    }

    fn contacts<H: Host>(&mut self, root: Obj, host: &H) {
        title(root, "Contacts");
        let all = host.contacts();
        let query = &self.query[..self.query_len];
        self.count = 0;
        if query.is_empty() {
            self.found[0] = NEW_CONTACT;
            self.count = 1;
        }
        for i in 0..all.len() {
            if all.matches(i, query) {
                self.found[self.count] = i as u16;
                self.count += 1;
            }
        }
        self.sel = self.sel.min(self.count.saturating_sub(1));
        let s = root.rect(12, 53, 216, 30).fill(card(), 8);
        icon(s, &icons::SEARCH_14, 6, 3, ink2());
        match core::str::from_utf8(query) {
            Ok(q) if !q.is_empty() => s.label(34, 7, 170, Font::S14, ink(), Align::Left, q),
            _ => s.label(34, 8, 170, Font::S12, ink2(), Align::Left, tr("Type to search")),
        };
        if all.is_empty() {
            root.label(0, 180, 240, Font::S14, ink2(), Align::Center, tr("No contacts"));
            root.label(0, 204, 240, Font::S12, ink2(), Align::Center, tr("Add one, or put .vcf files in the"));
            root.label(0, 220, 240, Font::S12, ink2(), Align::Center, tr("vCard folder on the memory card"));
        } else if self.count == 0 {
            root.label(0, 150, 240, Font::S14, ink2(), Align::Center, tr("No matches"));
        }
        softkeys(root, if self.count > 0 { "Open" } else { "" }, if query.is_empty() { "Back" } else { "Delete" });
        let l = self.make_list(root, 89, 200, 40);
        let rows = if self.recycle { POOL.min(self.count) } else { self.count.min(MAX_ROWS) };
        if rows < self.count {
            self.pool = rows;
            // gives the list its full scroll height
            l.rect(0, self.count as i32 * 40 - 1, 1, 1);
        }
        let first = self.sel.saturating_sub(rows / 2).min(self.count - rows);
        for i in first..first + rows {
            let slot = i % self.pool;
            let r = l.rect(4, i as i32 * 40 + 1, 232, 38);
            avatar(r, 8, 3, 30, 0x3a4858);
            let t = r.label(50, 10, 165, Font::S14, ink(), Align::Left, contact_label(host, self.found[i])).ellipsis(17);
            self.rows[slot] = Some(r);
            self.shown[slot] = i;
            if slot < POOL {
                self.row_text[slot] = Some(t);
            }
        }
    }

    fn contact_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let all = host.contacts();
        let i = self.found[self.contact] as usize;
        if i >= all.len() {
            return; // no such contact (the "New contact" entry, or an empty book)
        }
        avatar(root, 90, 30, 60, 0x4f7be0);
        root.label(8, 98, 224, Font::S18, ink(), Align::Center, all.name(i)).ellipsis(22);
        let number = if all.number(i).is_empty() { tr("No number") } else { all.number(i) };
        root.label(0, 124, 240, Font::S14, ink(), Align::Center, number);
        let items = [
            (&icons::PHONE_14, "Call"),
            (&icons::MESSAGE_14, "Send message"),
            (&icons::EDIT_14, "Edit"),
            (&icons::TRASH_14, "Delete"),
        ];
        for (i, (ic, t)) in items.into_iter().enumerate() {
            let r = root.rect(8, 155 + i as i32 * 34, 224, 33);
            icon(r, ic, 14, 7, ink());
            r.label(50, 8, 170, Font::S14, ink(), Align::Left, tr(t));
            self.rows[i] = Some(r);
        }
        self.count = 4;
        softkeys(root, "Select", "Back");
    }

    fn brightness_screen(&mut self, root: Obj) {
        title(root, "Brightness");
        let icon = root.icon(104, 82, &icons::BRIGHTNESS_32, accent());
        let d = self.level_change(0, self.brightness as usize);
        level_blocks(root, icon, self.brightness as i32, d);
        for (x, s) in [(32, sym::MINUS), (148, sym::PLUS)] {
            let b = root.rect(x, 206, 60, 34).fill(card(), 10);
            b.label(0, 9, 60, Font::S16, ink(), Align::Center, s);
        }
        softkeys(root, "OK", "Back");
    }

    fn volume_screen(&mut self, root: Obj) {
        title(root, "Volume");
        let volume = self.volumes[self.profile];
        root.label(0, 126, 240, Font::S12, ink2(), Align::Center, tr(PROFILES[self.profile].0));
        let icon = root.icon(104, 82, &icons::VOLUME_32, accent());
        let d = self.level_change(0, volume);
        level_blocks(root, icon, volume as i32, d);
        for (x, s) in [(32, sym::MINUS), (148, sym::PLUS)] {
            let b = root.rect(x, 206, 60, 34).fill(card(), 10);
            b.label(0, 9, 60, Font::S16, ink(), Align::Center, s);
        }
        if volume == 0 {
            root.label(0, 260, 240, Font::S12, ink2(), Align::Center, tr("Muted"));
        }
        softkeys(root, "OK", "Back");
    }

    fn about<H: Host>(&mut self, root: Obj, host: &H) {
        // The logo stands in for a title.
        match launcher::logo() {
            Some((w, h, px)) => {
                root.icon_image(w, h, px).set_pos(120 - w as i32 / 2, 25);
            }
            None => {
                title(root, "About phone");
            }
        }
        let mut apps = Text::new();
        let _ = write!(apps, "{}", host.app_count());
        let space = |v: Option<(u32, Option<u32>)>| {
            let mut t = Text::new();
            match v {
                None => t.say("Not found", &[]),
                Some((total, Some(free))) => t.say("{} of {} KB free", &[&free, &total]),
                Some((total, None)) if total < 1024 * 1024 => t.say("{} MB", &[&(total / 1024)]),
                Some((total, None)) => t.say("{}.{} GB", &[&(total >> 20), &((total & 0xfffff) * 10 >> 20)]),
            }
            t
        };
        let mut ram = Text::new();
        ram.say("{} MB", &[&4]);
        let (phone, card_size) = (space(self.info.phone), space(self.info.card));
        let mut chip = Text::new();
        let _ = write!(chip, "SC6531E, {}", ram.as_str());
        let items = [
            ("Model", "Ergo E281"),
            ("Chip, RAM", chip.as_str()),
            ("Display", "240 x 320"),
            ("Phone memory", phone.as_str()),
            ("Memory card", card_size.as_str()),
            ("Apps", apps.as_str()),
        ];
        let mut version = Text::new();
        version.say("Version {}", &[&self.version]);
        root.label(0, 128, 240, Font::S14, ink2(), Align::Center, version.as_str());
        let card = root.rect(8, 151, 224, 6 * 22 + 4).fill_opa(card(), 140, 10);
        for (i, (k, v)) in items.into_iter().enumerate() {
            let y = 2 + i as i32 * 22;
            card.label(10, y + 3, 110, Font::S12, ink2(), Align::Left, tr(k));
            card.label(84, y + 3, 130, Font::S12, ink(), Align::Right, v);
            if i + 1 < items.len() {
                card.rect(10, y + 21, 204, 1).fill(line(), 0);
            }
        }
        softkeys(root, "", "Back");
    }

    fn hardware_screen(&mut self, root: Obj) {
        title(root, "Hardware");
        let h = self.hardware;
        let mut rows: [(&str, Text); 10] = core::array::from_fn(|_| ("", Text::new()));
        for (row, name) in rows.iter_mut().zip(["Battery", "ADC reading", "Power cable", "Clock chip", "Clock", "Flash", "Saving", "Speaker ADC", "Jack inputs", "BT control"]) {
            row.0 = name;
        }
        match h.battery {
            Some(b) => {
                let _ = match b.present {
                    true => write!(rows[0].1, "{} mV, {}%", b.millivolts, b.percent),
                    false => rows[0].1.write_str(tr("No battery")),
                };
                let _ = write!(rows[1].1, "{}  ({}/{})", b.raw, b.calibration.0, b.calibration.1);
                let _ = write!(rows[2].1, "{} ({:02x} {})", tr(if b.charging { "Yes" } else { "No" }), b.charger, b.detect);
            }
            None => {
                let _ = rows[0].1.write_str(tr("No reading"));
                if let Some([a, b, c, d]) = h.battery_registers {
                    let _ = write!(rows[1].1, "{a:x} {b:x} {c:x} {d:x}");
                }
            }
        }
        let _ = match h.rtc {
            Some(s) => write!(rows[3].1, "{}d {:02}:{:02}:{:02}", s / 86400, s / 3600 % 24, s / 60 % 60, s % 60),
            None => rows[3].1.write_str(tr("No reading")),
        };
        let _ = rows[4].1.write_str(tr(match (clock::get(self.now), self.clock_offset) {
            (None, _) => "Not set",
            (Some(_), Some(_)) => "Kept by clock chip",
            (Some(_), None) => "Until reboot",
        }));
        let _ = match h.flash {
            Some(f) => write!(rows[5].1, "{:06x} sr {:02x}", f.id, f.status),
            None => rows[5].1.write_str("..."),
        };
        let _ = rows[6].1.write_str(tr(match (h.flash.and_then(|f| f.problem), h.saving) {
            (Some(problem), _) => problem,
            (None, Saving::Ready) => "OK",
            (None, Saving::Unavailable) => "No storage",
            (None, Saving::Damaged) => "Saved data is damaged",
            (None, Saving::Failed) => "Last save failed",
        }));
        let _ = match h.pa_reading {
            Some(v) => write!(rows[7].1, "{v}  (amp {})", if v > 0xbff { "B" } else { "A" }),
            None => rows[7].1.write_str(tr("No reading")),
        };
        let _ = match h.jack {
            Some(j) => write!(rows[8].1, "{:x} {:02x} {:x} {:02x}  hs {}", j[0], j[1], j[2], j[3], if self.headset_plugged() { "yes" } else { "no" }),
            None => rows[8].1.write_str(tr("No reading")),
        };
        let _ = match (h.bt_run, h.bt) {
            (Some(r), _) if matches!(r[0], 0xb | 0xc | 0xd | 0xe) => write!(rows[9].1, "{:x}.{:x} {:08x} {:08x}", r[0], r[1], r[2], r[3]),
            (Some(r), _) => write!(rows[9].1, "{:x}: {:x} {:04x} {:04x}", r[0], r[1], r[2] & 0xffff, r[3] & 0xffff),
            (None, Some(b)) => write!(rows[9].1, "{:x} {:x} {:x} {:x}", b[0] >> 15 & 1, b[1], b[2], b[3]),
            (None, None) => rows[9].1.write_str(tr("No reading")),
        };
        let card = root.rect(8, 54, 224, 10 * 23).fill_opa(card(), 140, 10);
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = i as i32 * 23;
            card.label(10, y + 5, 100, Font::S12, ink(), Align::Left, tr(k));
            card.label(84, y + 5, 130, Font::S12, ink(), Align::Right, v.as_str());
            if i + 1 < rows.len() {
                card.rect(10, y + 22, 204, 1).fill(line(), 0);
            }
        }
        softkeys(root, "BT step", "Back");
    }

    fn bluetooth_screen(&mut self, root: Obj) {
        title(root, "Bluetooth");
        let st = self.hardware.bt_status;
        let busy = self.hardware.bt_busy;
        let mut rs = BtRows { rows: core::array::from_fn(|_| ("", Text::new(), ink())), n: 0 };
        let Some(st) = st else {
            let _ = rs.row("Controller", ink()).write_str("not on this build");
            return self.bt_rows(root, &rs.rows[..rs.n], "Step");
        };
        let stage = st.stage;
        let ctl = rs.row("Controller", if st.error != 0 { BAD } else { ink() });
        let _ = match (st.error, stage, st.controller) {
            (e @ 1.., _, _) => write!(ctl, "error {e:x} (press Step)"),
            (_, 0, _) => ctl.write_str("off (press Step x12)"),
            (_, 1..=9, _) => write!(ctl, "loading, step {stage}/12"),
            (_, 10 | 11, _) => write!(ctl, "M4 running, step {stage}/12"),
            (_, _, Some(c)) if c.reset => ctl.write_str("HCI ready"),
            _ => ctl.write_str("HCI no answer"),
        };
        if let Some(c) = st.controller.filter(|c| c.reset) {
            let _ = write!(rs.row("Version", ink()), "HCI {} LMP {}, ACL {}x{}", c.hci_version, c.lmp_version, c.acl_bytes, c.acl_packets);
            let t = rs.row("Features", ink());
            if let Some(f) = c.features {
                let _ = write!(t, "{}{}{}", if f[4] & 32 == 0 { "BR/EDR " } else { "" }, if f[6] & 8 != 0 { "SSP " } else { "" }, if f[6] & 1 != 0 { "EIR " } else { "" });
            }
            let _ = t.write_str(if c.address_ok { "addr ok" } else { "NO ADDR" });
        }
        use sc_hal::BtPair;
        match self.hardware.bt_pair {
            Some(BtPair::Confirm(code)) => {
                let _ = write!(rs.row("Passkey", GOOD), "{code:06}");
                let _ = rs.row("", ink()).write_str("Compare with the Mac's code");
                return self.bt_rows(root, &rs.rows[..rs.n], "Match");
            }
            Some(BtPair::Paired) => {
                let _ = rs.row("Pairing", GOOD).write_str("Paired for this boot");
                return self.bt_rows(root, &rs.rows[..rs.n], "Stop");
            }
            Some(BtPair::Connecting) => {
                let _ = rs.row("Pairing", accent()).write_str("Connecting...");
                let _ = rs.row("", ink()).write_str("Check the Mac for a prompt");
                return self.bt_rows(root, &rs.rows[..rs.n], "Stop");
            }
            Some(BtPair::Failed(status)) => {
                let msg = rs.row("Pairing", BAD);
                if status == 0xff {
                    let _ = msg.write_str("Timed out");
                } else {
                    let _ = write!(msg, "Failed ({status:02X})");
                }
            }
            _ => {}
        }
        match self.hardware.bt_visible {
            Some(Ok(_)) => {
                let _ = rs.row("Visible", GOOD).write_str("LosOS BT (60 s)");
                let _ = rs.row("", ink()).write_str("Select LosOS BT on the Mac");
                return self.bt_rows(root, &rs.rows[..rs.n], "Stop");
            }
            Some(Err(op)) => {
                let _ = write!(rs.row("Visibility", BAD), "HCI {op:04X} failed");
            }
            None => {}
        }
        if self.hardware.bt_link_busy {
            let _ = rs.row("Laptop", accent()).write_str("Connecting...");
            return self.bt_rows(root, &rs.rows[..rs.n], "");
        }
        match self.hardware.bt_link {
            Some(Ok(())) => {
                let _ = rs.row("Laptop", GOOD).write_str("ACL link verified");
            }
            Some(Err(0xff)) => {
                let _ = rs.row("Laptop", BAD).write_str("Test timed out");
            }
            Some(Err(status)) => {
                let _ = write!(rs.row("Laptop", BAD), "HCI status {status:02X}");
            }
            None => {}
        }
        let next_scan_basic = stage == 12;
        match (busy, st.scan) {
            (true, _) => {
                let _ = write!(rs.row("Scan", accent()), "{} running...", if next_scan_basic { "standard" } else { "extended" });
                let _ = rs.row("Wait", accent()).write_str("10 s, keys do not work");
            }
            (false, None) if stage >= 12 => {
                let _ = rs.row("Scan", ink()).write_str("not run (press Scan)");
            }
            (false, None) => {}
            (false, Some(sc)) => {
                let mode = match sc.mode { 0 => "standard", 1 => "rssi", _ => "extended" };
                let _ = write!(rs.row("Scan", ink()), "#{} {} {}.{} s", sc.runs, mode, sc.ms / 1000, sc.ms / 100 % 10);
                let (text, color) = match sc.status {
                    0x11 if sc.device_count == 0 => ("done, nobody answered", BAD),
                    0x11 => ("done", ink()),
                    0x12 => ("done, earbuds found", GOOD),
                    0x13 => ("done, name seen twice", BAD),
                    0xe6 => ("not ready (no addr)", BAD),
                    0xe7 => ("event mask refused", BAD),
                    0xe8 => ("mode refused", BAD),
                    0xe9 => ("mailbox busy", BAD),
                    0xea => ("controller error", BAD),
                    0xeb => ("no end (timeout)", BAD),
                    _ => ("?", BAD),
                };
                let r = rs.row("Result", color);
                let _ = r.write_str(text);
                if sc.status == 0xea {
                    let _ = write!(r, " {:02x}", sc.hci_status);
                }
                let _ = write!(rs.row("Events", ink()), "{} in, {} answers, {} bad", sc.frames, sc.results, sc.ignored + sc.stray);
                let target = sc.devices[..sc.device_count as usize].iter().find(|d| d.target);
                match target {
                    Some(d) => {
                        let t = rs.row("Earbuds", GOOD);
                        let _ = t.write_str("visible = pairing mode");
                        if let Some(r) = d.rssi {
                            let _ = write!(t, ", {r} dBm");
                        }
                    }
                    None if sc.device_count == 0 && sc.status == 0x11 => {
                        let _ = rs.row("Earbuds", BAD).write_str("not heard: no radio?");
                    }
                    None => {
                        let _ = rs.row("Earbuds", BAD).write_str("not heard (pairing mode?)");
                    }
                }
                let mut shown = 0;
                for d in &sc.devices[..sc.device_count as usize] {
                    if rs.n >= 9 {
                        break;
                    }
                    shown += 1;
                    let mut name = [0u8; 14];
                    let len = (d.name_len as usize).min(name.len());
                    for (o, &b) in name.iter_mut().zip(&d.name[..len]) {
                        *o = if (0x20..0x7f).contains(&b) { b } else { b'?' };
                    }
                    let name = if len == 0 { "(no name)" } else { core::str::from_utf8(&name[..len]).unwrap_or("?") };
                    let t = rs.row("", if d.target { GOOD } else { ink() });
                    let _ = write!(t, "{name} {} ..{:02X}{:02X}", class_name(d.class), d.addr[1], d.addr[0]);
                    if let Some(r) = d.rssi {
                        let _ = write!(t, " {r}");
                    }
                }
                let more = sc.dropped as usize + sc.device_count as usize - shown;
                if more != 0 && rs.n < 10 {
                    let _ = write!(rs.row("", ink2()), "+{more} more devices");
                }
            }
        }
        if !busy && rs.n < 11 {
            let hint = match stage {
                0..=11 => "Step = next start stage",
                _ if self.bt_laptop().is_some() => "Right = pair with Mac",
                _ if st.controller.is_some_and(|c| c.address_ok) => "OK = pair from Mac",
                _ => "",
            };
            let _ = rs.row("Next", ink2()).write_str(hint);
        }
        let soft = if stage >= 12 { "Scan" } else { "Step" };
        self.bt_rows(root, &rs.rows[..rs.n], soft)
    }

    fn bt_laptop(&self) -> Option<[u8; 6]> {
        let scan = self.hardware.bt_status?.scan?;
        let mut computers = scan.devices[..scan.device_count as usize]
            .iter()
            .filter(|d| d.class >> 8 & 0x1f == 1);
        let laptop = computers.next()?;
        (computers.next().is_none() && scan.dropped == 0).then_some(laptop.addr)
    }

    fn bt_rows(&self, root: Obj, rows: &[(&str, Text, u32)], soft: &str) {
        let card = root.rect(8, 54, 224, rows.len() as i32 * 21 + 2).fill_opa(card(), 140, 10);
        for (i, (k, v, color)) in rows.iter().enumerate() {
            let y = i as i32 * 21;
            if k.is_empty() {
                card.label(10, y + 4, 204, Font::S12, *color, Align::Left, v.as_str());
            } else {
                card.label(10, y + 4, 70, Font::S12, ink2(), Align::Left, k);
                card.label(72, y + 4, 142, Font::S12, *color, Align::Right, v.as_str());
            }
            if i + 1 < rows.len() {
                card.rect(10, y + 20, 204, 1).fill(line(), 0);
            }
        }
        let right = if matches!(self.hardware.bt_pair, Some(sc_hal::BtPair::Confirm(_))) {
            "Reject"
        } else {
            "Back"
        };
        softkeys(root, soft, right);
    }

    fn results(&mut self, root: Obj) {
        title(root, "UI benchmark");
        let b = self.bench;
        for (r, (name, ms)) in b.rows.iter().enumerate() {
            let y = 52 + r as i32 * 26;
            let card = root.rect(6, y, 228, 23).fill_opa(card(), 140, 8);
            card.label(8, 5, 130, Font::S12, ink(), Align::Left, tr(name));
            let mut t = Text::new();
            t.say("{} ms", &[&ms]);
            card.label(130, 5, 90, Font::S12, accent(), Align::Right, t.as_str());
        }
        // what the registers say, in words; the raw values stay on the last line
        for (i, t) in cpuinfo::lines(b.cpu, b.ram_ok).iter().enumerate() {
            root.label(0, 214 + i as i32 * 15, 240, Font::S12, if i == 4 { ink2() } else { ink() }, Align::Center, t.as_str());
        }
        softkeys(root, "OK", "Back");
    }
}

impl Default for Shell {
    fn default() -> Self {
        Self::new()
    }
}

fn contact_label<H: Host>(host: &H, entry: u16) -> &str {
    if entry == NEW_CONTACT {
        tr("+  New contact")
    } else {
        host.contacts().name(entry as usize)
    }
}


struct BtRows {
    rows: [(&'static str, Text, u32); 11],
    n: usize,
}

impl BtRows {
    fn row(&mut self, k: &'static str, color: u32) -> &mut Text {
        self.rows[self.n].0 = k;
        self.rows[self.n].2 = color;
        self.n += 1;
        &mut self.rows[self.n - 1].1
    }
}

const BAD: u32 = 0xf87171;
const GOOD: u32 = 0x4ade80;

/// Short Class of Device label (major class, and the audio minor class).
fn class_name(cod: u32) -> &'static str {
    match (cod >> 8 & 0x1f, cod >> 2 & 0x3f) {
        (4, 1) => "headset",
        (4, 2) => "handsfree",
        (4, 5) => "speaker",
        (4, 6) => "headphones",
        (4, 8) => "car",
        (4, _) => "audio",
        (1, _) => "computer",
        (2, _) => "phone",
        (5, _) => "input",
        (7, _) => "watch",
        _ => "other",
    }
}
