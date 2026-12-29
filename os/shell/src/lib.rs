//! Home screen and launcher. [`Shell`] holds the screens and reacts to keys; [`run`] connects it to a [`System`].
#![no_std]

#[cfg(feature = "store")]
mod caviar;
mod appui;
mod battery;
mod book;
mod call;
mod bluetooth;
mod clock;
/// For simulations: it is so many seconds after the beginning of 2000.
#[cfg(feature = "dev")]
pub fn simulate_clock(seconds: i64) {
    clock::restore(seconds, 0)
}
mod contacts;
#[cfg(feature = "dev")]
mod cpuinfo;
mod draw;
mod layout;
#[cfg(feature = "compact")]
mod compact;
#[cfg(test)]
mod design;
mod editor;
mod home;
pub mod lang;
mod menus;
mod motion;
#[cfg(feature = "dev")]
mod online;
mod options;
mod launcher;
mod uninstall;
mod palettes;
mod personal;
mod charge;
mod picture;
mod pictures;
mod ringer;
mod runner;
mod settings;
#[cfg(feature = "dev")]
mod sweep;
mod calls;
mod journal;
mod messages;
mod sms;
#[cfg(feature = "dev")]
pub mod tests;
#[cfg(feature = "dev")]
mod testrun;
mod ussd;
#[cfg(test)]
mod walk;
mod wallpaper;
mod write;
pub use wallpaper::Wallpaper;

pub use contacts::Contacts;
pub use calls::Calls;
pub use messages::Messages;

pub use runner::{run, Hooks};

use core::fmt::Write;
use draw::*;
use sc_abi::key;
use sc_appmgr::Tile;
use sc_kernel::input::{self, Used};
use sc_nui::{icons, sym, Align, Font, Obj, Ui};
use layout::{fit, pick, FLAT, BAR, PAGE_H, TOP, WIDE};

/// What the shell needs from the outside world.
pub trait Host {
    /// How many tiles the launcher has: the entries of the shell and the apps, in the order they are shown.
    fn tile_count(&self) -> usize {
        0
    }
    /// Tile `index`; `None` when the card does not give it.
    fn tile(&self, _index: usize) -> Option<Tile> {
        None
    }
    /// Every tile in turn, until `f` returns true. One pass over the card: for a search, not for a row of a list.
    fn each_tile(&self, _f: &mut dyn FnMut(usize, &Tile) -> bool) {}
    /// The app with this id and its place.
    fn find_app(&self, id: &str) -> Option<(usize, Tile)> {
        let mut found = None;
        self.each_tile(&mut |i, t| {
            if t.id() == id {
                found = Some((i, *t));
            }
            found.is_some()
        });
        found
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
    /// MIDI files that can be a tone of the phone; `None` without a synthesizer.
    fn tone_count(&self) -> Option<usize> {
        None
    }
    fn tone_path(&self, _index: usize) -> &str {
        ""
    }
    /// Give a key to the text entry of the OS, which reads its dictionaries from the card.
    fn type_key(&self, k: u16, text: &mut [u8], len: &mut usize, now: u32) -> Used {
        input::get().key(&mut input::NoCard, k, text, len, now)
    }
    /// Read the icon of an app whose side is `side` (24 or 48) into `out`, which is exactly
    /// `sc_abi::icon_bytes(side)` bytes: `side * side` RGB565 pixels (little-endian), then `side * side` alpha bytes. False if the app ships no icons; its tile is then a letter.
    fn tile_icon(&self, _tile: &Tile, _side: usize, _out: &mut [u8]) -> bool {
        false
    }
}

/// What About phone shows about storage, as `(total, free)` in KiB.
#[derive(Clone, Copy, Default)]
pub struct Info {
    pub card: Option<(u32, Option<u32>)>,
    pub phone: Option<(u32, Option<u32>)>,
}

const BACKLIGHT_TIMES: [(u32, &str); 5] = [(15, "15 s"), (30, "30 s"), (60, "1 min"), (300, "5 min"), (0, "Never")];
const LOCK_TIMES: [(u32, &str); 4] = [(0, "Never"), (30, "after 30 s"), (60, "after 1 min"), (300, "after 5 min")];
const PROFILES: [&str; 3] = ["General", "Quiet", "Silent"];
/// The levels of the mixer (`Shell::levels`): programs, calls and messages that come in, the voice in a call.
const PROGRAMS: usize = 0;
const RING: usize = 1;
const VOICE: usize = 2;
const LEVELS: [u8; 3] = [10, 12, 7];
const LOUDEST: u8 = sc_hal::mixer::STEPS;
/// Steps of the brightness, those the backlight has.
const BRIGHTEST: u32 = 16;
const MENU_LAYOUTS: [&str; 2] = ["Grid 3x4", "List"];

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    None,
    /// Start the app of this tile.
    Launch(usize),
    /// Let two tiles change places, then [`Shell::tile_moved`].
    MoveTile(usize, usize),
    #[cfg(feature = "dev")]
    Benchmark,
    PowerOff,
    #[cfg(feature = "dev")]
    DisplayTest,
    /// Load wallpaper choice `n` and show it with [`Shell::preview_wallpaper`].
    PreviewWallpaper(usize),
    /// Look for MIDI files and choose the tone for calls (0) or messages (1).
    Tones(usize),
    /// Paint the built-in wallpaper a reset goes back to.
    DefaultWallpaper,
    /// Keep the previewed wallpaper, which is choice `n`.
    SetWallpaper(usize),
    /// Switch the interface to language `n` of [`Shell::languages`].
    SetLanguage(usize),
    /// Remove the app the question was about, and its data if that was marked.
    Uninstall,
    /// Store what [`Shell::edited_contact`] returns.
    SaveContact,
    DeleteContact(usize),
    /// Make this contact the favourite of a key, 2 to 9; 0 ends it.
    Favourite(usize, u8),
    /// Send what [`Shell::written`] returns.
    SendMessage,
    /// Read, delete or keep messages: [`Shell::change_messages`].
    ChangeMessages(sms::Edit),
    /// Send a message that did not leave once more.
    ResendMessage(u16),
    /// Call the number [`Shell::dialled`] returns.
    Dial,
    Call(sc_hal::dsp::Order),
    /// Send the code or the answer that `code_to_send` returns.
    SendCode,
    /// Give up the dialogue with the network.
    StopCode,
    /// Change the list of calls.
    ChangeCalls(calls::Edit),
    /// Switch the mobile network on or off.
    Network,
    /// Switch the torch on or off.
    Torch,
    /// Switch the mobile network and Bluetooth off, or put both back.
    Flight,
    SubmitSimPin,
    /// Add the contacts from the vCard files that are not in the book yet.
    ImportContacts,
    /// Give the SD card to a computer over USB until the user stops it; the host shows progress with
    /// [`Shell::set_usb_line`].
    UsbStorage,
    #[cfg(feature = "dev")]
    /// Play a test signal and tune the output chain live; the host runs it (see `Shell::set_tune_rows`).
    AudioTest,
    #[cfg(feature = "dev")]
    /// Colour test page: gradients in RGB565 and RGB666 on the panel, for comparing; the host runs it.
    ColorTest,
    /// Start or stop the laptop-side Bluetooth discovery test.
    BtVisible,
    /// Accept or decline the offered file.
    BtConfirm(bool),
    /// Send picture `n` of the picture list to the paired device.
    BtSend(usize),
    /// Forget the paired device and switch Bluetooth off.
    BtUnpair,
    BtPairLaptop([u8; 6]),
    /// Settings > Bluetooth: switch the controller on (all start stages) or off.
    BtPower(bool),
    /// Settings > Bluetooth: extended inquiry, names included.
    BtSearch,
    #[cfg(feature = "dev")]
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
    Favourites,
    Contact,
    ContactMenu,
    EditContact,
    DeleteContact,
    Calls,
    /// Everything about one number of the log.
    CallCard,
    CallMenu,
    /// The question before calls are deleted or the totals begin again.
    AskCalls,
    ClearCalls,
    CallMarks,
    CallTimes,
    QuickSms,
    Messages,
    Message,
    MessageMenu,
    DeleteMessage,
    WriteMessage,
    Folders,
    Drafts,
    Marks,
    MessageInfo,
    Symbols,
    Templates,
    Whom,
    #[cfg(feature = "dev")]
    Hardware,
    Settings,
    /// A page of rows: entry `settings_sel` of `menus::GROUPS`.
    Group,
    SimPin,
    Battery,
    Brightness,
    Picture,
    Mixer,
    Dial,
    /// The phone call there is, or how the last one ended.
    Call,
    /// A code sent to the network and what it says.
    Code,
    Lock,
    Wallpapers,
    WallpaperPreview,
    WallpaperColors,
    Theme,
    Hue,
    FontSize,
    Profiles,
    Tones,
    DateTime,
    Reset,
    Language,
    About,
    #[cfg(feature = "dev")]
    Results,
    /// Hold OK on a launcher entry: Move / Info.
    MenuOptions,
    DeleteApp,
    AppInfo,
    Usb,
    #[cfg(feature = "dev")]
    AudioTune,
    #[cfg(feature = "dev")]
    /// The service menu (`tests::CODE`)
    Tests,
    #[cfg(feature = "dev")]
    /// The result of one test
    Table,
    #[cfg(feature = "dev")]
    /// What the connection to the internet does (`online.rs`)
    Online,
    /// Bluetooth test details (from the Hardware page).
    /// Settings > Bluetooth.
    BtSettings,
    /// A file offered over Bluetooth: accept or decline.
    /// Choose a picture to send over Bluetooth.
    BtSend,
    /// The store: its list, one app, and the question before one is deleted.
    #[cfg(feature = "store")]
    Caviar,
    #[cfg(feature = "store")]
    CaviarApp,
    #[cfg(feature = "store")]
    CaviarRemove,
    /// A picture of the app, on the whole display.
    #[cfg(feature = "store")]
    CaviarShot,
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
    /// See `Platform::bt_indicator`.
    pub bt_sign: Option<bool>,
    /// Speaker amplifier selector reading (shown on the Hardware page).
    pub pa_reading: Option<u16>,
    /// DMA channels that have link lists (bit n-1 = channel n), see `Platform::dma_full_channels`.
    pub dma_full: Option<u32>,
    pub saving: Saving,
    pub flash: Option<sc_hal::FlashProbe>,
}

#[cfg(feature = "dev")]
pub const BENCH_ROWS: usize = 6;

#[cfg(feature = "dev")]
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
    /// The MIDI files for a call and for a message; empty = the phone's own tune.
    pub(crate) ring_tones: [settings::Source; 2],
    /// The key for the secrets of apps (`System::vault`); after a reset it is to be forgotten there too.
    pub(crate) vault: Option<[u8; 32]>,
    pub(crate) vault_gone: bool,
    /// Which of them is being chosen, and the row to be heard, since when.
    tone_of: usize,
    tone_try: Option<(usize, u32)>,
    /// Wall-clock seconds minus RTC seconds, and the RTC reading when that was established.
    clock_offset: Option<(i64, u32)>,
    /// OK was pressed once on Power off.
    power_off_armed: bool,
    number: [u8; 32],
    number_len: usize,
    dial_from_home: bool,
    /// The alarm that has a card on Home.
    next_alarm: Option<(u8, u8)>,
    /// The first key of the unlock sequence has been pressed.
    unlocking: bool,
    torch: bool,
    /// In flight mode: whether the mobile network and Bluetooth were on before.
    flight: Option<(bool, bool)>,
    /// The profile before the silent one.
    loud_profile: usize,
    /// Show what is new on the lock screen.
    lock_notices: bool,
    /// The unread messages were put off: no card on the lock screen until the next one, or until this time.
    put_off: bool,
    remind_at: Option<u32>,
    remind: bool,
    pub(crate) pin_tries: u8,
    settings_sel: usize,
    group_sel: usize,
    brightness: u32,
    /// The mixer, 0..=`LOUDEST` each.
    pub(crate) mixer: [u8; 3],
    /// The level that was just changed is to be heard, since when.
    level_try: Option<(usize, u32)>,
    profile: usize,
    backlight_time: usize,
    /// The loudspeaker amplifier stays off (a broken speaker; headset only)
    speaker_off: bool,
    /// Panel pixel format. Not saved: it starts as RGB565 at every boot, so a bad 666 path can never lock the user out.
    color_mode: sc_hal::ColorMode,
    /// The voltages and curves of the panel.
    picture: sc_hal::Picture,
    /// The languages on the card, and the chosen one. The choice is kept while its pack is missing.
    pub languages: lang::Languages,
    pub(crate) language: lang::Code,
    /// The chosen text entry layout (`sc_kernel::input`), for the saved settings.
    pub(crate) input_method: input::Code,
    lock_time: usize,
    /// Size of the texts of lists and messages, one of `sc_nui::TEXT_SIZES`.
    font_size: u8,
    /// Save power now; do it by itself when the battery is low.
    saving: bool,
    saving_low: bool,
    /// Whether power was saved when the shell last looked.
    saved_power: bool,
    history: battery::History,
    pub(crate) power: sc_kernel::Power,
    /// Charge to 80 % only.
    charge_limit: bool,
    /// Belongs to the kernel; kept here to be saved with the settings.
    pub(crate) bond: Option<sc_kernel::bluetooth::Bond>,
    pub(crate) grants: settings::Grants,
    templates: write::Templates,
    /// The screen the templates were opened from.
    templates_for: Screen,
    /// Index into `MENU_LAYOUTS`: 0 = grid 3x4, 1 = list
    menu_layout: usize,
    /// The saved launcher order as name hashes (`tile_hash`); tiles that are not in it follow in the default order.
    saved_order: [u16; MAX_TILES],
    saved_len: usize,
    /// Arrow keys move the selected launcher entry.
    moving: bool,
    usb_line: &'static str,
    #[cfg(feature = "dev")]
    tune_rows: [(&'static str, u8, u8); 12],
    #[cfg(feature = "dev")]
    tune_len: usize,
    /// The power bank output is on (the kernel switches it, and off again when the battery is low).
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
    /// What Info shows.
    info_tile: Option<Tile>,
    /// The app or extension that may be removed.
    removal: uninstall::Removal,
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
    /// The menu or the question that stands above the screen, if there is one.
    dialog: Option<Obj>,
    /// A letter is still being chosen by pressing its key again.
    tapping: bool,
    book: book::Book,
    pub(crate) journal: journal::Journal,
    /// Create only `POOL` rows for long lists (off only to benchmark the difference).
    pub recycle: bool,
    list: Option<Obj>,
    /// Menu title, which shows the name of the selected tile.
    menu_title: Option<Obj>,
    /// The focus of the launcher grid, under the tiles.
    menu_box: Option<Obj>,
    /// The icons of the page shown.
    tile_icons: [Option<Obj>; launcher::PAGE],
    /// The key of the tile in the focus.
    menu_key: Option<Obj>,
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
    levels: [Option<usize>; 3],
    /// Digits of the dialled number as last drawn.
    dial_shown: usize,
    /// The next clock face, notice or lock card drawn moves.
    minute_new: bool,
    notice_new: bool,
    shake: bool,
    /// The dots of a call that is not answered yet, and the picture above them.
    call_dots: Option<([Obj; 3], Obj)>,
    /// Keys pressed during the call.
    tones: Text,
    dots_at: u32,
    toast_until: u32,
    notices: [Option<home::Notice>; home::NOTICES],
    notice_sel: Option<usize>,
    /// The favourite in the focus while Home shows them.
    faves: Option<usize>,
    /// CRC-32 of the ids of the launched apps, most recent first
    recent: [u32; home::RECENT],
    /// The tile of each row of the recent apps.
    recent_tiles: [usize; home::RECENT],
    recent_len: usize,
    /// the low-battery notice was posted and the battery has not recovered since
    low_battery_posted: bool,
    clock_notice_posted: bool,
    now: u32,
    /// Motion of all kinds. The benchmark turns it off to time complete frames.
    pub animate: bool,
    #[cfg(feature = "dev")]
    pub bench: Bench,
    #[cfg(feature = "dev")]
    pub(crate) table: tests::Table,
    #[cfg(feature = "dev")]
    /// The connection to the internet, and the level of the signal.
    pub(crate) online: (sc_hal::dsp::Online, u8),
    #[cfg(feature = "dev")]
    /// The last wish for one was accepted.
    pub(crate) online_asked: bool,
    #[cfg(feature = "dev")]
    /// PIN typed on a SIM test's table, kept until the phone is switched off or the card refuses it.
    pub(crate) pin: ([u8; 8], usize),
    sim_pin: ([u8; 8], usize),
    #[cfg(feature = "dev")]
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
    code: ussd::Code,
    /// When `*` was last typed: twice in a row is a `+`.
    star_at: u32,
    /// State of the mobile network for Settings, and its bars in the status bar.
    pub(crate) net_line: &'static str,
    pub(crate) signal: Option<u8>,
    /// The cell offers packet data.
    pub(crate) packets: bool,
    #[cfg(feature = "dev")]
    tests_sel: usize,
    #[cfg(feature = "dev")]
    last_test: usize,
    #[cfg(feature = "dev")]
    test_values: [Text; tests::TESTS.len()],
    #[cfg(feature = "store")]
    caviar: caviar::Caviar,
}

/// Entries every phone has. Anything that depends on hardware (a camera, a radio) is an app.
/// The launcher entries that are part of the OS; every app on the SD card gets a tile of its own after them.
#[cfg(not(feature = "store"))]
pub const BUILTIN: [&str; 4] = ["Phone", "Contacts", "Messages", "Settings"];
#[cfg(feature = "store")]
pub const BUILTIN: [&str; 5] = ["Phone", "Contacts", "Messages", "Settings", "Caviar"];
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
            ring_tones: [settings::Source::NONE; 2],
            vault: None,
            vault_gone: false,
            tone_of: 0,
            tone_try: None,
            clock_offset: None,
            power_off_armed: false,
            torch: false,
            flight: None,
            loud_profile: 0,
            lock_notices: true,
            put_off: false,
            remind_at: None,
            remind: false,
            pin_tries: 0,
            number: [0; 32],
            number_len: 0,
            dial_from_home: false,
            next_alarm: None,
            unlocking: false,
            settings_sel: 0,
            group_sel: 0,
            brightness: BRIGHTEST,
            mixer: LEVELS,
            level_try: None,
            profile: 0,
            backlight_time: 1,
            speaker_off: false,
            color_mode: sc_hal::ColorMode::Rgb565,
            picture: sc_hal::Picture::default(),
            languages: lang::Languages::new(),
            language: lang::ENGLISH,
            input_method: [0; 4],
            lock_time: 2,
            font_size: sc_nui::TEXT_SIZE,
            saving: false,
            saving_low: false,
            saved_power: false,
            history: battery::History::new(),
            power: sc_kernel::Power::Battery,
            charge_limit: false,
            bond: None,
            grants: settings::Grants::NONE,
            templates: write::Templates::new(),
            templates_for: Screen::Folders,
            menu_layout: 0,
            saved_order: [0; MAX_TILES],
            saved_len: 0,
            moving: false,
            usb_line: "",
            #[cfg(feature = "dev")]
            tune_rows: [("", 0, 0); 12],
            #[cfg(feature = "dev")]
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
            info_tile: None,
            removal: Default::default(),
            wallpaper: Wallpaper::PLAIN,
            wallpaper_name: {
                let mut t = Text::new();
                let _ = t.write_str(wallpaper::DEFAULT_NAME);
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
            dialog: None,
            tapping: false,
            book: book::Book::new(),
            journal: journal::Journal::new(),
            recycle: true,
            list: None,
            menu_title: None,
            menu_key: None,
            tile_icons: [None; launcher::PAGE],
            menu_box: None,
            row_h: 0,
            list_h: 0,
            scroll: 0,
            toast: None,
            toast_leaves: false,
            mark: None,
            back: false,
            page_turn: 0,
            levels: [None; 3],
            dial_shown: 0,
            minute_new: false,
            notice_new: false,
            shake: false,
            call_dots: None,
            tones: Text::new(),
            dots_at: 0,
            toast_until: 0,
            notices: [None; home::NOTICES],
            notice_sel: None,
            faves: None,
            recent: [0; home::RECENT],
            recent_tiles: [0; home::RECENT],
            recent_len: 0,
            low_battery_posted: false,
            clock_notice_posted: false,
            now: 0,
            animate: true,
            #[cfg(feature = "dev")]
            bench: Bench::default(),
            #[cfg(feature = "dev")]
            table: tests::Table::new(),
            #[cfg(feature = "dev")]
            online: (sc_hal::dsp::Online::NONE, 0),
            #[cfg(feature = "dev")]
            online_asked: false,
            #[cfg(feature = "dev")]
            pin: ([0; 8], 0),
            sim_pin: ([0; 8], 0),
            #[cfg(feature = "dev")]
            sms_to: ([0; 15], 0),
            sms: sms::Sms::new(),
            call: Default::default(),
            talked: false,
            declined: false,
            ended: None,
            call_back: (Screen::Home, 0),
            code: ussd::Code::NEW,
            star_at: 0,
            net_line: "Off",
            signal: None,
            packets: false,
            #[cfg(feature = "store")]
            caviar: caviar::Caviar::new(),
            #[cfg(feature = "dev")]
            tests_sel: 0,
            #[cfg(feature = "dev")]
            last_test: 0,
            #[cfg(feature = "dev")]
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
        self.light().0 * 100 / BRIGHTEST
    }

    /// 0 = never.
    pub fn backlight_timeout_ms(&self) -> u32 {
        self.light().1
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

    /// The message the lock screen shows a card of.
    fn lock_card<H: Host>(&self, host: &H) -> Option<u16> {
        if self.screen != Screen::Lock || !self.lock_notices || self.put_off {
            return None;
        }
        sms::newest(host.messages()?)
    }

    /// A message has come: whatever was put off is shown again.
    pub(crate) fn message_came(&mut self) {
        (self.put_off, self.remind_at) = (false, None);
    }

    /// True once when it is time to remind of an unread message.
    pub(crate) fn take_reminder(&mut self) -> bool {
        core::mem::take(&mut self.remind)
    }

    /// The phone is locked, also while a message is read from the lock screen.
    pub(crate) fn is_locked(&self) -> bool {
        self.screen == Screen::Lock || self.sms.from_lock
    }

    fn signs<H: Host>(&self, host: &H) -> draw::Signs {
        let card = self.lock_card(host).is_some();
        draw::Signs {
            headset: self.headset_plugged(),
            bluetooth: self.hardware.bt_sign,
            alarm: self.alarm_on,
            silent: self.ring_volume() == 0,
            messages: host.messages().is_some_and(|m| m.count_new() > 0),
            missed: host.calls().is_some_and(|c| c.missed() > 0),
            saving: self.saves_power(),
            locked: matches!(self.screen, Screen::Lock | Screen::SimPin),
            plain: !card && matches!(self.screen, Screen::Lock | Screen::Messages | Screen::Message | Screen::MessageMenu | Screen::DeleteMessage | Screen::WriteMessage | Screen::Folders | Screen::Drafts | Screen::Marks | Screen::MessageInfo | Screen::Symbols | Screen::Templates | Screen::Whom),
            time: card || !matches!(self.screen, Screen::Home | Screen::Lock) || self.screen == Screen::Home && (self.faves.is_some() || self.notice_target() == Some(home::NoticeKind::Calls)),
            sims: [self.signal.map(|bars| draw::Mobile { bars, data: self.packets.then_some("G") }), None],
        }
    }

    /// Of programs, 0..=`LOUDEST`. No profile changes it.
    pub fn volume(&self) -> u8 {
        self.mixer[PROGRAMS]
    }

    pub fn set_volume(&mut self, volume: u8) {
        self.mixer[PROGRAMS] = volume.min(LOUDEST);
    }

    /// Of calls and messages that come in, with the profile in use.
    pub fn ring_volume(&self) -> u8 {
        match PROFILES[self.profile] {
            "Silent" => 0,
            // 8 dB
            "Quiet" => self.mixer[RING].saturating_sub(4).max((self.mixer[RING] > 0) as u8),
            _ => self.mixer[RING],
        }
    }

    /// Of the voice in a call, in the nine steps of the modem.
    pub fn call_volume(&self) -> u8 {
        ((self.mixer[VOICE] * 9 + 8) / 16).clamp(1, 9)
    }

    /// One of those steps in ours.
    pub(crate) fn call_level(step: u8) -> u8 {
        (step.min(9) * 16 + 4) / 9
    }

    pub fn show<H: Host>(&mut self, ui: &mut Ui, host: &H, screen: Screen, sel: usize) {
        let from = core::mem::replace(&mut self.screen, screen);
        if screen != Screen::Home {
            self.faves = None;
        }
        self.journal.left &= !matches!(screen, Screen::Home | Screen::Menu | Screen::Contacts | Screen::Calls);
        if from == Screen::SimPin && screen != Screen::SimPin {
            self.sim_pin = ([0; 8], 0);
        }
        self.sms.from_lock &= screen == Screen::Message;
        self.sel = sel;
        self.rows = [None; MAX_ROWS];
        self.count = 0;
        self.pool = MAX_ROWS;
        self.shown = core::array::from_fn(|i| i);
        self.row_text = [None; POOL];
        self.dialog = None;
        self.tapping = false;
        self.list = None;
        self.menu_title = None;
        self.menu_key = None;
        self.menu_box = None;
        self.tile_icons = [None; launcher::PAGE];
        self.scroll = 0;
        self.toast = None;
        self.toast_leaves = false;
        self.mark = None;
        self.call_dots = None;
        if from != screen {
            self.levels = [None; 3];
            self.dial_shown = 0;
        }
        draw::begin_switches(from == screen && self.animate);
        draw::forget_battery_fill();
        let root = ui.clear();
        root.fill(bg(), 0);
        draw::set_signs(self.signs(host));
        sc_nui::set_scroll_bar(raised(), accent());
        match screen {
            Screen::Home => self.home(root, host),
            Screen::Menu => self.menu(root, host),
            Screen::Widgets => self.widgets_screen(root),
            Screen::Control => self.control_screen(root),
            Screen::Recents => self.recents_screen(root, host),
            Screen::Contacts => self.contacts(root, host),
            Screen::Favourites => self.favourites_screen(root, host),
            Screen::Contact => self.contact_screen(root, host),
            Screen::ContactMenu => self.contact_menu_screen(root, host),
            Screen::EditContact => self.edit_contact_screen(root),
            Screen::DeleteContact => self.delete_contact_screen(root, host),
            Screen::Calls => self.calls_screen(root, host),
            Screen::CallCard => self.call_card_screen(root, host),
            Screen::CallMenu => self.call_menu_screen(root, host),
            Screen::AskCalls => self.ask_calls_screen(root, host),
            Screen::ClearCalls => self.clear_calls_screen(root, host),
            Screen::CallMarks => self.call_marks_screen(root, host),
            Screen::CallTimes => self.call_times_screen(root, host),
            Screen::QuickSms => self.quick_sms_screen(root, host),
            Screen::Messages => self.messages_screen(root, host),
            Screen::Message => self.message_screen(root, host),
            Screen::MessageMenu => self.message_menu_screen(root, host),
            Screen::DeleteMessage => self.delete_message_screen(root, host),
            Screen::WriteMessage => self.write_screen(root, host),
            Screen::Folders => self.folders_screen(root, host),
            Screen::Drafts => self.drafts_screen(root, host),
            Screen::Marks => self.marks_screen(root, host),
            Screen::MessageInfo => self.message_info_screen(root, host),
            Screen::Symbols => self.symbols_screen(root, host),
            Screen::Templates => self.templates_screen(root),
            Screen::Whom => self.whom_screen(root, host),
            #[cfg(feature = "dev")]
            Screen::Hardware => self.hardware_screen(root),
            Screen::BtSettings => self.bt_settings_screen(root),
            Screen::BtSend => self.bt_send_screen(root, host),
            Screen::Mixer => self.mixer_screen(root),
            Screen::Dial => self.dial(root, host),
            Screen::Call => self.call_screen(root, host),
            Screen::Code => self.code_screen(root),
            Screen::Lock => self.lock(root, host),
            Screen::Wallpapers => self.wallpapers(root, host),
            Screen::WallpaperPreview => self.wallpaper_preview(root, host),
            Screen::WallpaperColors => self.wallpaper_colors_screen(root),
            Screen::Theme => self.theme_screen(root),
            Screen::Hue => self.hue_screen(root),
            Screen::FontSize => self.font_screen(root),
            Screen::Profiles => self.profiles_screen(root),
            Screen::Tones => self.tones_screen(root, host),
            Screen::DateTime => self.date_time(root),
            Screen::Reset => self.reset_screen(root),
            Screen::Language => self.language_screen(root),
            Screen::Settings => self.settings(root),
            Screen::Group => self.group_screen(root),
            Screen::SimPin => self.sim_pin_screen(root),
            Screen::Battery => self.battery_screen(root),
            Screen::Brightness => self.brightness_screen(root),
            Screen::Picture => self.picture_screen(root),
            Screen::About => self.about(root, host),
            #[cfg(feature = "dev")]
            Screen::Results => self.results(root),
            Screen::MenuOptions => self.menu_options_screen(root),
            Screen::DeleteApp => self.delete_app_screen(root, host),
            Screen::AppInfo => self.app_info_screen(root),
            Screen::Usb => self.usb_screen(root),
            #[cfg(feature = "dev")]
            Screen::AudioTune => self.tune_screen(root),
            #[cfg(feature = "dev")]
            Screen::Tests => self.tests_screen(root),
            #[cfg(feature = "dev")]
            Screen::Table => self.table_screen(root),
            #[cfg(feature = "dev")]
            Screen::Online => self.online_screen(root),
            #[cfg(feature = "store")]
            Screen::Caviar => self.caviar_screen(root, host),
            #[cfg(feature = "store")]
            Screen::CaviarApp => self.caviar_app_screen(root, host),
            #[cfg(feature = "store")]
            Screen::CaviarRemove => self.caviar_remove_screen(root),
            #[cfg(feature = "store")]
            Screen::CaviarShot => self.caviar_shot_screen(root),
        }
        self.mark = self.row_obj(self.sel).filter(|_| self.count > 0).map(|r| r.under().fill(draw::sel(), 6).border(draw::sel_line(), 1));
        let content = root.child_count();
        // a dialog stands above a screen that has its own
        #[cfg(feature = "store")]
        let bare = screen == Screen::CaviarShot;
        #[cfg(not(feature = "store"))]
        let bare = false;
        if self.dialog.is_none() && !bare {
            status_bar(root);
        }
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
        // the value of the row
        let (from, to) = if on { (ink2(), sel_sub()) } else { (sel_sub(), ink2()) };
        if on {
            r.recolor_icon(from, ink());
        } else {
            r.recolor_icon(ink(), to);
        }
        r.recolor(from, to);
        r.slide_texts(on);
    }

    /// Scroll the list so that the selected row is fully visible.
    fn reveal(&mut self, animated: bool) {
        let Some(list) = self.list else { return };
        let even = (self.sel as i32 * self.row_h, (self.sel as i32 + 1) * self.row_h);
        let (top, end) = match self.screen {
            Screen::Group => self.group_span(),
            Screen::Contacts | Screen::ContactMenu | Screen::DeleteContact => self.contact_span(),
            Screen::Calls | Screen::CallMarks | Screen::CallMenu | Screen::AskCalls | Screen::ClearCalls | Screen::QuickSms => self.call_span(),
            _ => None,
        }
        .unwrap_or(even);
        let mut y = self.scroll;
        if top < y {
            y = top;
        } else if end > y + self.list_h {
            y = end - self.list_h;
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
        if self.screen == Screen::Contacts {
            self.fill_contact(host, old);
            self.fill_contact(host, i);
        }
        if self.lists_calls() {
            self.fill_call(host, old);
            self.fill_call(host, i);
        }
        if self.lists_talks() {
            self.fill_talk(host, old);
            self.fill_talk(host, i);
        }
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
            if self.screen == Screen::Contacts {
                self.place_contact(host, i, slot);
                continue;
            }
            if self.lists_calls() {
                self.place_call_row(host, i, slot);
                self.style_row(i);
                continue;
            }
            let Some(r) = self.rows[slot] else { continue };
            r.set_y(i as i32 * self.row_h + 1);
            if self.lists_talks() {
                self.fill_talk(host, i);
                continue;
            }
            #[cfg(feature = "store")]
            if self.screen == Screen::Caviar {
                self.fill_app(i);
            }
            if self.screen == Screen::Menu {
                r.clear();
                self.menu_row(host, r, i, slot);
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
                let w = (sc_nui::text_width(Font::Small, tr(text).as_bytes()) + 24).min(WIDE - 16);
                let b = ui.screen().rect((WIDE - w) / 2, BAR - 30, w, 22).fill(raised(), 11).border(line(), 1);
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
        let w = (sc_nui::text_width(Font::Small, tr(text).as_bytes()) + 24).min(WIDE - 16);
        t.set_pos((WIDE - w) / 2, BAR - 30);
        t.resize(w, 22);
        t.label(4, 3, w - 8, Font::Small, ink(), Align::Center, tr(text)).ellipsis(16);
        self.toast_until = self.now.wrapping_add(2000);
    }

    /// Call regularly: expires the toast and keeps the clock current.
    pub fn tick<H: Host>(&mut self, ui: &mut Ui, host: &H, now_ms: u32) {
        self.now = now_ms;
        if self.saves_power() != self.saved_power {
            self.saved_power = !self.saved_power;
            self.animate = !self.saved_power;
        }
        draw::charge_animation(now_ms);
        self.update_notices(ui, host);
        self.check_alarm(ui, host);
        if self.remind_at.is_some_and(|t| now_ms.wrapping_sub(t) < u32::MAX / 2) {
            self.message_came();
            self.remind = host.messages().is_some_and(|m| m.count_new() > 0);
            if self.remind && self.screen == Screen::Lock {
                self.show(ui, host, Screen::Lock, 0);
            }
        }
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
        self.jump_expires(ui, host);
        if self.tapping && sc_kernel::input::get().tapping(now_ms).is_none() {
            self.show(ui, host, self.screen, self.sel);
        }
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
            self.push_recent(host, i);
        }
        action
    }

    /// Open what the selected tile of the launcher stands for.
    fn open_tile<H: Host>(&mut self, ui: &mut Ui, host: &H) -> Action {
        self.menu_sel = self.sel;
        let Some(tile) = host.tile(self.sel) else { return Action::None };
        let Some(entry) = tile.system().and_then(|n| BUILTIN.get(n)) else { return Action::Launch(self.sel) };
        match *entry {
            "Phone" => {
                self.number_len = 0;
                self.dial_from_home = false;
                self.show(ui, host, Screen::Dial, 0)
            }
            "Contacts" => self.open_contacts(ui, host),
            "Messages" => self.open_messages(ui, host),
            #[cfg(feature = "store")]
            "Caviar" => self.open_caviar(ui, host),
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
                key::LEFT | key::RIGHT if self.faves.is_some() => {
                    self.move_fave(host, if k == key::LEFT { -1 } else { 1 });
                    self.show(ui, host, Home, 0)
                }
                key::DOWN if self.faves.take().is_some() => self.show(ui, host, Home, 0),
                key::CALL if self.fave(host).is_some() => {
                    let Some((_, who)) = self.fave(host) else { return Action::None };
                    return self.call_contact(ui, host, who);
                }
                key::LEFT => {
                    self.show(ui, host, Widgets, 0)
                }
                key::RIGHT => {
                    self.show(ui, host, Menu, self.menu_start(host))
                }
                key::UP => {
                    if self.notice_target().is_none() && self.faves.is_none() {
                        self.faves = (home::faves(host).0 > 0).then_some(0);
                    }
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
                    Some(home::NoticeKind::Messages) => self.open_messages(ui, host),
                    Some(home::NoticeKind::Calls) => {
                        (self.number_len, self.dial_from_home) = (0, true);
                        self.open_calls(ui, host, 1)
                    }
                    Some(home::NoticeKind::NextAlarm) => {
                        self.enter_group(menus::TIME, 1);
                        self.show(ui, host, Group, 1)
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
                key::SOFT_L if self.notice_target() == Some(home::NoticeKind::Calls) => return Action::ChangeCalls(calls::Edit::Seen(u32::MAX)),
                key::CALL if self.notice_target() == Some(home::NoticeKind::Calls) => return self.call_back_missed(ui, host),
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
            Widgets => return self.widgets_key(ui, host, k),
            Control => return self.control_key(ui, host, k, power_off_armed),
            Recents => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => {
                    self.show(ui, host, Home, 0)
                }
                _ if ok && self.count > 0 => return Action::Launch(self.recent_tiles[self.sel]),
                _ => {}
            },
            Lock => match k {
                key::OK if !self.unlocking && self.lock_card(host).is_some() => {
                    let Some(id) = self.lock_card(host) else { return Action::None };
                    self.sms.from_lock = true;
                    self.open_message(ui, host, id);
                    return Action::ChangeMessages(sms::Edit::Read);
                }
                key::SOFT_R | key::DIGIT0 if !self.unlocking && self.lock_card(host).is_some() => {
                    self.put_off = true;
                    self.remind_at = (k == key::DIGIT0).then(|| self.now.wrapping_add(10 * 60_000));
                    self.show(ui, host, Lock, 0);
                    if k == key::DIGIT0 {
                        self.toast(ui, "I will remind you in 10 minutes");
                    }
                }
                key::SOFT_L => {
                    self.unlocking = true;
                    self.show(ui, host, Lock, 0)
                }
                key::STAR if self.unlocking => {
                    // the left key was "Open"
                    let to = if self.lock_card(host).is_some() { Messages } else { Home };
                    self.unlocking = false;
                    if to == Messages {
                        self.open_messages(ui, host)
                    } else {
                        self.show(ui, host, to, 0)
                    }
                }
                _ => {
                    self.unlocking = false;
                    self.shake = self.animate;
                    self.show(ui, host, Lock, 0)
                }
            },
            Call => return self.call_key(ui, host, k),
            Code => return self.code_key(ui, host, k),
            #[cfg(feature = "store")]
            Caviar => return self.caviar_key(ui, host, k),
            #[cfg(feature = "store")]
            CaviarApp => return self.caviar_app_key(ui, host, k),
            #[cfg(feature = "store")]
            CaviarRemove => return self.caviar_remove_key(ui, host, k),
            #[cfg(feature = "store")]
            CaviarShot => return self.caviar_shot_key(ui, host, k),
            Dial => match dial_char(k) {
                Some(b'*') if self.number_len == 1 && self.number[0] == b'*' && self.now.wrapping_sub(self.star_at) < 1500 => {
                    self.number[0] = b'+';
                    self.show(ui, host, Dial, 0)
                }
                Some(c) if self.number_len < self.number.len() => {
                    self.star_at = self.now;
                    self.number[self.number_len] = c;
                    self.number_len += 1;
                    #[cfg(feature = "dev")]
                    if self.dialled() == tests::CODE {
                        self.number_len = 0;
                        self.show(ui, host, Tests, 0);
                        return Action::None;
                    }
                    self.show(ui, host, Dial, 0)
                }
                Some(_) => {}
                None if back && self.number_len > 0 => {
                    self.number_len -= 1;
                    self.show(ui, host, Dial, 0)
                }
                None if back && self.dial_from_home => self.show(ui, host, Home, 0),
                None if back => self.show(ui, host, Menu, self.menu_sel),
                None if ok && self.number_len == 0 => self.open_calls(ui, host, 0),
                None if ok && self.sel > 0 => return self.call_match(ui, host),
                None if k == key::SOFT_L => self.dial_options(ui, host),
                None if k == key::UP || k == key::DOWN => {
                    let n = self.dial_matches(host).1 + 1;
                    let sel = (self.sel + if k == key::UP { n - 1 } else { 1 }) % n;
                    self.show(ui, host, Dial, sel)
                }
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
                    Some(t) if t < self.count => return Action::MoveTile(self.sel, t),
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
            Contacts | Favourites | Contact | ContactMenu | DeleteContact => return self.book_key(ui, host, k),
            EditContact => {
                // the left soft key changes the layout, as Left does
                let k = if k == key::SOFT_L { key::LEFT } else { k };
                match self.editor.key(k, |text, len| host.type_key(k, text, len, self.now)) {
                    editor::Outcome::Editing => self.show(ui, host, EditContact, 0),
                    editor::Outcome::Save => return Action::SaveContact,
                    editor::Outcome::Cancel => {
                        self.back = true;
                        self.contact_back(ui, host)
                    }
                }
            }
            Calls | CallCard | CallMenu | AskCalls | ClearCalls | CallMarks | CallTimes | QuickSms => return self.calls_key(ui, host, k),
            Messages | Message | MessageMenu | DeleteMessage | WriteMessage | Folders | Drafts | Marks | MessageInfo | Symbols | Templates | Whom => return self.messages_key(ui, host, k),
            DeleteApp => return self.delete_app_key(ui, host, k),
            MenuOptions => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok => {
                    match self.sel {
                        0 => {
                            self.moving = true;
                            self.show(ui, host, Menu, self.menu_sel);
                            self.toast(ui, "Arrows move it, OK drops it");
                        }
                        1 => self.show(ui, host, AppInfo, 0),
                        _ => {
                            self.removal = uninstall::Removal::of(self.info_tile.as_ref().map_or("", |t| t.id()), false);
                            self.show(ui, host, DeleteApp, 0)
                        }
                    }
                }
                _ => {}
            },
            Usb => {}
            #[cfg(feature = "dev")]
            AudioTune => {}
            #[cfg(feature = "dev")]
            Tests | Table | Online => return self.tests_key(ui, host, k),
            AppInfo => match k {
                _ if back || ok => self.show(ui, host, Menu, self.menu_sel),
                _ => {}
            },
            Settings => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                _ if back => self.show(ui, host, Menu, self.menu_sel),
                _ if ok => self.open_group(ui, host),
                _ => {}
            },
            Group => return self.group_key(ui, host, k),
            SimPin => return self.sim_pin_key(ui, host, k),
            Mixer => match k {
                key::UP => self.step(host, -1),
                key::DOWN => self.step(host, 1),
                key::LEFT | key::RIGHT => {
                    let v = &mut self.mixer[self.sel];
                    // a voice is never silent
                    let least = (self.sel == VOICE) as u8;
                    *v = if k == key::RIGHT { (*v + 1).min(LOUDEST) } else { v.saturating_sub(1).max(least) };
                    self.level_try = (self.sel != VOICE).then_some((self.sel, self.now));
                    self.show(ui, host, Mixer, self.sel);
                }
                _ if ok || back => self.show_group(ui, host),
                _ => {}
            },
            Brightness => match k {
                key::LEFT | key::DOWN | key::RIGHT | key::UP => {
                    let up = k == key::RIGHT || k == key::UP;
                    self.brightness = if up { (self.brightness + 1).min(BRIGHTEST) } else { (self.brightness - 1).max(1) };
                    self.show(ui, host, Brightness, 0);
                }
                _ if ok || back => self.show_group(ui, host),
                _ => {}
            },
            Picture => self.picture_key(ui, host, k),
            Battery => self.battery_key(ui, host, k),
            Wallpapers | WallpaperPreview | WallpaperColors | Theme | Hue | FontSize | Profiles | Tones | DateTime | Reset | Language => {
                return self.personal_key(ui, host, k);
            }
            #[cfg(feature = "dev")]
            Hardware => {
                if back {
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
            About => {
                if ok || back {
                    self.show_group(ui, host)
                }
            }
            #[cfg(feature = "dev")]
            Results => {
                if ok || back {
                    self.show_group(ui, host)
                }
            }
        }
        Action::None
    }

    fn lock<H: Host>(&mut self, root: Obj, host: &H) {
        if let Some((all, id)) = host.messages().zip(self.lock_card(host)) {
            return self.lock_message(root, host, all, id);
        }
        self.wallpaper.show(root);
        self.clock_face(root, 0, pick(30, 24));
        let disc = root.rect((WIDE - 48) / 2, fit(213, 100, 74), 48, 48).fill(raised(), 24);
        disc.icon(12, 12, &icons::LOCK_24, accent());
        let left = key_chip(root, WIDE / 2 - 20, fit(278, 160, 128), !self.unlocking);
        // the strokes of the left soft key
        left.rect(3, 6, 10, 2).fill(ink(), 1);
        left.rect(3, 6, 2, 5).fill(ink(), 1);
        let star = key_face(root, WIDE / 2 + 4, fit(278, 160, 128), ink3(), if self.unlocking { pressed() } else { off() });
        star.label(0, -1, 16, Font::Splash, ink(), Align::Center, "*");
        if core::mem::take(&mut self.shake) {
            disc.shake(9, 320);
        } else if self.animate && self.unlocking {
            star.hop(-5, 230, 0);
        } else if self.animate && !self.minute_new {
            left.slide_from(12, 0, 220);
            star.spring_from(8, 13, 230, 190);
        }
    }

    /// The lock screen with a card of the newest unread message (51:920).
    fn lock_message<H: Host>(&mut self, root: Obj, host: &H, all: &Messages, id: u16) {
        use core::fmt::Write;
        let Some(m) = all.first(id) else { return };
        root.fill(deep(), 0).gradient(bg());
        root.rect(0, 0, WIDE, 20).fill(bg(), 0);
        self.clock_face(root, 0, pick(34, 20));
        let y = fit(104, 80, 62);
        root.rect(8, y, WIDE - 16, fit(128, 106, 85)).fill(card(), 8).border(sel_line(), 1);
        tile(root, 16, y + 8, &icons::MESSAGE_13, (0x38db86, 0x108a51));
        root.label(48, y + 6, WIDE - 100, Font::Body, ink(), Align::Left, sms::name_of(host.contacts(), m.who).unwrap_or(m.who)).ellipsis(17);
        root.label(48, y + 22, WIDE - 82, Font::Caption, ink2(), Align::Left, tr("New message")).ellipsis(14);
        let [_, month, day, hour, minute] = m.time;
        let mut when = Text::new();
        match clock::get(self.now) {
            _ if month == 0 => {}
            Some(t) if (t.month, t.day) != (month, day) => drop(write!(when, "{day:02}.{month:02}")),
            _ => drop(write!(when, "{hour:02}:{minute:02}")),
        }
        root.label(WIDE - 52, y + 6, 36, Font::Caption, ink2(), Align::Right, when.as_str());
        let new = all.count_new();
        draw::badge(root, if new > 9 { WIDE - 34 } else { WIDE - 28 }, y + 24, new);
        // more than fits in two lines is cut anyway
        let mut text = Text::new();
        all.text(id, &mut |s| {
            for c in s.chars() {
                let _ = text.write_char(if c < ' ' { ' ' } else { c });
            }
        });
        root.label(16, y + pick(42, 40), WIDE - 32, Font::Body, ink(), Align::Left, text.as_str()).ellipsis(fit(34, 36, 18));
        root.rect(16, y + fit(92, 82, 61), WIDE - 32, 1).fill(line(), 0);
        root.label(16, y + fit(100, 86, 64), WIDE - 32, Font::Caption, ink2(), Align::Left, tr("0 — remind in 10 min"));
        if !layout::COMPACT {
            root.label(8, 272, WIDE - 16, Font::Caption, ink2(), Align::Center, tr(if self.unlocking { "Now press *" } else { "Keypad locked · Left + *" }));
        }
        keys(root, "Open", "Read message", "Later");
        self.shake = false;
    }

    fn home<H: Host>(&mut self, root: Obj, host: &H) {
        self.wallpaper.show(root);
        if self.notice_target() == Some(home::NoticeKind::Calls) && host.calls().is_some_and(|c| c.missed() > 0) {
            self.clock_face(root, -1, pick(26, 20));
            self.missed_on_home(root, host);
            return keys(root, "Close", "Open", "Contacts");
        }
        if self.faves.is_some() {
            self.clock_face(root, -1, pick(26, 20));
            self.faves_card(root, host);
        } else {
            self.clock_face(root, -1, pick(34, 22));
            self.notice_cards(root, host);
        }
        keys(root, "Menu", if self.notice_target().is_some() { "Open" } else { draw::GRID }, "Contacts");
    }

    fn make_list(&mut self, root: Obj, y: i32, h: i32, row_h: i32) -> Obj {
        let l = root.rect(0, y, WIDE, h).scrollable();
        self.list = Some(l);
        self.row_h = row_h;
        self.list_h = h;
        l
    }

    fn brightness_screen(&mut self, root: Obj) {
        title(root, "Brightness");
        let icon = root.icon((WIDE - 32) / 2, fit(82, 50, 42), &icons::BRIGHTNESS_32, accent());
        let d = self.level_change(0, self.brightness as usize);
        level_blocks16(root, icon, self.brightness as i32, d);
        for (x, s) in [(pick(32, 15), sym::MINUS), (pick(148, 96), sym::PLUS)] {
            if FLAT {
                break;
            }
            let b = root.rect(x, pick(206, 144), 60, 34).fill(card(), 10);
            b.label(0, 9, 60, Font::S16, ink(), Align::Center, s);
        }
        softkeys(root, "OK", "Back");
    }

    /// Three levels on one scale.
    fn mixer_screen(&mut self, root: Obj) {
        title(root, "Mixer");
        let text = sc_nui::line_height(Font::Row).max(17);
        let high = text + 41;
        let l = self.make_list(root, TOP, PAGE_H, high);
        for (i, (icon, name)) in [(&icons::VOLUME_14, "Music and apps"), (&icons::BELL_14, "Calls and messages"), (&icons::USERS_14, "Voice in a call")].into_iter().enumerate() {
            let level = self.mixer[i];
            let r = l.rect(4, i as i32 * high + 1, WIDE - 8, high - 2);
            r.icon(8, 6 + (text - 14) / 2, icon, accent());
            r.label(28, 6, WIDE - 72, Font::Row, ink(), Align::Left, tr(name)).ellipsis(text);
            let mut t = Text::new();
            t.say("{}", &[&level]);
            r.label(WIDE - 44, 6, 28, Font::RowValue, ink2(), Align::Right, t.as_str());
            let d = self.level_change(i, level as usize);
            segments16(r, 8, text + 13, 14, level as i32, d);
            self.rows[i] = Some(r);
        }
        self.count = 3;
        if self.ring_volume() < self.mixer[RING] {
            let text = if self.ring_volume() == 0 { "Profile Silent: calls are not heard" } else { "Profile Quiet: calls are quieter" };
            root.label(8, 48 + 3 * high, WIDE - 16, Font::S12, ink2(), Align::Center, tr(text));
        }
        softkeys(root, "OK", "Back");
    }

    /// The level that was changed last is to be heard now.
    pub(crate) fn level_to_try(&mut self, now: u32) -> Option<bool> {
        let (row, since) = self.level_try.filter(|_| self.screen == Screen::Mixer)?;
        (now.wrapping_sub(since) >= 250).then(|| {
            self.level_try = None;
            row == PROGRAMS
        })
    }

    fn about<H: Host>(&mut self, root: Obj, host: &H) {
        // The logo stands in for a title.
        match launcher::logo() {
            Some((w, h, px)) => {
                root.icon_image(w, h, px).set_pos(120 - w as i32 / 2, 36);
            }
            None => {
                title(root, "About phone");
            }
        }
        let mut apps = Text::new();
        let _ = write!(apps, "{}", host.tile_count().saturating_sub(BUILTIN.len()));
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
        root.label(0, 128, WIDE, Font::S14, ink2(), Align::Center, version.as_str());
        let card = root.rect(8, 151, WIDE - 16, 6 * 22 + 4).fill_opa(card(), 140, 10);
        for (i, (k, v)) in items.into_iter().enumerate() {
            let y = 2 + i as i32 * 22;
            card.label(10, y + 3, WIDE - 130, Font::S12, ink2(), Align::Left, tr(k));
            card.label(84, y + 3, WIDE - 110, Font::S12, ink(), Align::Right, v);
            if i + 1 < items.len() {
                card.rect(10, y + 21, WIDE - 36, 1).fill(line(), 0);
            }
        }
        softkeys(root, "", "Back");
    }

    #[cfg(feature = "dev")]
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
        let _ = match (self.bt.state.status.map_or(0, |s| s.error), h.bt) {
            (e @ 1.., _) => write!(rows[9].1, "error {e:x}"),
            (_, Some(b)) => write!(rows[9].1, "{:x} {:x} {:x} {:x}", b[0] >> 15 & 1, b[1], b[2], b[3]),
            (_, None) => rows[9].1.write_str(tr("No reading")),
        };
        let card = root.rect(8, 54, WIDE - 16, 10 * 23).fill_opa(card(), 140, 10);
        for (i, (k, v)) in rows.iter().enumerate() {
            let y = i as i32 * 23;
            card.label(10, y + 5, WIDE - 140, Font::S12, ink(), Align::Left, tr(k));
            card.label(84, y + 5, WIDE - 110, Font::S12, ink(), Align::Right, v.as_str());
            if i + 1 < rows.len() {
                card.rect(10, y + 22, WIDE - 36, 1).fill(line(), 0);
            }
        }
        softkeys(root, "", "Back");
    }

    #[cfg(feature = "dev")]
    fn results(&mut self, root: Obj) {
        title(root, "UI benchmark");
        let b = self.bench;
        for (r, (name, ms)) in b.rows.iter().enumerate() {
            let y = 52 + r as i32 * 26;
            let card = root.rect(6, y, WIDE - 12, 23).fill_opa(card(), 140, 8);
            card.label(8, 5, WIDE - 110, Font::S12, ink(), Align::Left, tr(name));
            let mut t = Text::new();
            t.say("{} ms", &[&ms]);
            card.label(WIDE - 110, 5, 90, Font::S12, accent(), Align::Right, t.as_str());
        }
        // what the registers say, in words; the raw values stay on the last line
        for (i, t) in cpuinfo::lines(b.cpu, b.ram_ok).iter().enumerate() {
            root.label(0, 214 + i as i32 * 15, WIDE, Font::S12, if i == 4 { ink2() } else { ink() }, Align::Center, t.as_str());
        }
        softkeys(root, "OK", "Back");
    }
}

impl Default for Shell {
    fn default() -> Self {
        Self::new()
    }
}
