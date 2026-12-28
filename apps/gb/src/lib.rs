//! Game Boy / Game Boy Color emulator app. Lists `/roms/*.gb` and `*.gbc`, pages ROM banks from the SD card while
//! playing, keeps cartridge RAM in `/saves/<NAME>.SAV` and save states in `/saves/<NAME>.ST0..ST4` (0 = automatic, written on
//! leaving a game; 1..4 = chosen from the pause menu). Settings, favourites and recents live in `/saves/GB.CFG`.
//! Controls: arrows or 2/4/6/8 = d-pad, OK/5/3 = A, 0/1 = B, Soft-L/9 = Start, Soft-R/7 = Select,
//! `#` = switch between 1.5x and 1x, `*` = pause menu (resume, save/load state, settings, reset, exit).
#![cfg_attr(not(test), no_std)]

use core::mem::MaybeUninit;
use sc_gb::{pad, Gb, RomError, RomSource, SCREEN_H, SCREEN_W};
use sc_sdk::ui::Ui;
use sc_sdk::*;

mod cfg;
mod menus;

use cfg::Cfg;
use menus::{Info, Pick, Tile, Txt};

const MAX_ROMS: usize = 64;
const NAME_MAX: usize = 48;
const OUT_W: usize = 240;
/// Output sample rate (one of the OS-guaranteed `AUDIO_RATES`): ~369 samples per frame.
const AUDIO_RATE: u32 = 22_050;
/// 59.7275 Hz.
const FRAME_US: u64 = 16_743;

static mut GB: MaybeUninit<Gb> = MaybeUninit::uninit();
static mut SD: MaybeUninit<SdRom> = MaybeUninit::uninit();
/// Only for cartridges with a clock (MBC3, at most 32 KB of RAM): RAM and the 5 clock bytes must be one file. Every other
/// cartridge is saved from and loaded into its RAM directly. (It used to be RAM_MAX + 8: 96 KB that now hold more ROM banks.)
static mut SAVE: [u8; 0x8000 + 8] = [0; 0x8000 + 8];
/// Rows of the 1.5x picture scaled and sent at a time (8 pairs of source rows -> 24 output rows): the picture goes to the display
/// in 9 strips, so no buffer for all 216 rows is needed (it was 103 KB, now 12 KB: the rest holds ROM banks).
const STRIP_PAIRS: usize = 8;
const STRIP_ROWS: usize = STRIP_PAIRS * 3;
/// Word-aligned so the scaler can write two pixels at a time. Menus borrow it for state previews while the game is paused
/// (they need 28 KB).
#[repr(C, align(4))]
struct View([u16; 14336]);
static mut VIEW: View = View([0; 14336]);

const BG: u16 = rgb(16, 16, 32);
const FG: u16 = rgb(255, 255, 255);
const DIM: u16 = rgb(150, 160, 190);
const SEL: u16 = rgb(40, 80, 160);
const ERR: u16 = rgb(255, 120, 120);

/// ROM bytes straight from the SD card, one `read_file` call per request.
struct SdRom {
    sys: Sys<'static>,
    path: [u8; 6 + NAME_MAX],
    plen: usize,
}

impl RomSource for SdRom {
    fn read(&mut self, offset: usize, dst: &mut [u8]) -> bool {
        let path = core::str::from_utf8(&self.path[..self.plen]).unwrap_or("");
        let mut got = 0;
        while got < dst.len() {
            match self.sys.read_file(path, (offset + got) as u32, &mut dst[got..]) {
                Some(0) => break,
                Some(n) => got += n,
                None => return false,
            }
        }
        dst[got..].fill(0xff);
        got > 0
    }
}

struct RomList {
    names: [[u8; NAME_MAX]; MAX_ROMS],
    lens: [u8; MAX_ROMS],
    sizes: [u32; MAX_ROMS],
    count: usize,
}

impl RomList {
    fn name(&self, i: usize) -> &str {
        core::str::from_utf8(&self.names[i][..self.lens[i] as usize]).unwrap_or("?")
    }
    fn swap(&mut self, a: usize, b: usize) {
        self.names.swap(a, b);
        self.lens.swap(a, b);
        self.sizes.swap(a, b);
    }
    fn find(&self, name: &str) -> Option<usize> {
        (0..self.count).find(|&i| self.name(i) == name)
    }
}

/// "Tetris (World).gb" -> "Tetris (World)"; ".gbc" files are colour games.
fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

fn is_color_name(name: &str) -> bool {
    name.len() > 4 && name.as_bytes()[name.len() - 4..].eq_ignore_ascii_case(b".gbc")
}

fn is_rom(n: &[u8]) -> bool {
    let ext = |e: &[u8]| n.len() > e.len() && n[n.len() - e.len()..].eq_ignore_ascii_case(e);
    ext(b".gb") || ext(b".gbc")
}

fn scan(sys: &Sys) -> RomList {
    let mut l = RomList { names: [[0; NAME_MAX]; MAX_ROMS], lens: [0; MAX_ROMS], sizes: [0; MAX_ROMS], count: 0 };
    sys.dir_each("/roms", |name, size, is_dir| {
        if is_dir || name.len() > NAME_MAX || !is_rom(name) || l.count >= MAX_ROMS {
            return;
        }
        let i = l.count;
        l.names[i][..name.len()].copy_from_slice(name);
        l.lens[i] = name.len() as u8;
        l.sizes[i] = size;
        l.count += 1;
    });
    // insertion sort, case-insensitive
    for i in 1..l.count {
        let mut j = i;
        while j > 0 && cmp_ci(&l.names[j - 1][..l.lens[j - 1] as usize], &l.names[j][..l.lens[j] as usize]) > 0 {
            l.swap(j - 1, j);
            j -= 1;
        }
    }
    l
}

fn cmp_ci(a: &[u8], b: &[u8]) -> i32 {
    for (x, y) in a.iter().zip(b.iter()) {
        let (x, y) = (x.to_ascii_lowercase(), y.to_ascii_lowercase());
        if x != y {
            return x as i32 - y as i32;
        }
    }
    a.len() as i32 - b.len() as i32
}

// ------------------------------------------------------------------------------------------------ plain screens (no toolkit)

fn clear(sys: &Sys, title: &str) {
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, BG);
    sys.text(8, 8, title, FG, BG);
}

const PLAIN_ROWS: usize = 16;

fn draw_list(sys: &Sys, l: &RomList, sel: usize, top: usize) {
    clear(sys, "Game Boy - choose a game");
    if l.count == 0 {
        sys.text(8, 40, "No .gb/.gbc in /roms", ERR, BG);
        sys.text(8, 64, "Copy ROMs to /roms", DIM, BG);
        sys.text(8, 80, "on the SD card", DIM, BG);
    }
    let w = sys.screen().width;
    for row in 0..PLAIN_ROWS {
        let i = top + row;
        if i >= l.count {
            break;
        }
        let y = 32 + row as u16 * 16;
        let bg = if i == sel { SEL } else { BG };
        sys.fill_rect(0, y, w, 16, bg);
        let name = l.name(i);
        let shown = name.len().min(24);
        sys.text(8, y, &name[..shown], FG, bg);
        let mut nb = [0u8; 10];
        let kb = fmt_u32(l.sizes[i] / 1024, &mut nb);
        let x = w - 8 - (kb.len() as u16 + 1) * 8;
        sys.text(x, y, kb, DIM, bg);
        sys.text(x + kb.len() as u16 * 8, y, "K", DIM, bg);
    }
    sys.text(8, sys.screen().height - 16, "OK play  End exit", DIM, BG);
}

fn message(sys: &Sys, line1: &str, line2: &str) {
    clear(sys, "Game Boy");
    sys.text(8, 40, line1, ERR, BG);
    sys.text(8, 64, line2, DIM, BG);
    sys.text(8, 120, "Press any key", DIM, BG);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_KEY_DOWN || ev.kind == EV_QUIT {
            break;
        }
    }
}

// ------------------------------------------------------------------------------------------------ input and picture

/// Bench builds ignore the keys and press buttons by frame number (the same script as the core's `golden` example: Start and
/// A taps until frame 1400, which get GTA past its title and menus, then a slow walk), so that two builds play exactly the
/// same game and their times can be compared.
fn bench_pad(f: u32) -> u8 {
    let t = f % 100;
    let mut m = 0;
    if f > 400 && f < 1400 {
        if t < 6 {
            m |= pad::START;
        }
        if (25..31).contains(&t) {
            m |= pad::A;
        }
    }
    if f >= 1400 {
        m |= match (f / 90) % 4 {
            0 => pad::RIGHT,
            1 => pad::DOWN,
            2 => pad::LEFT,
            _ => pad::UP,
        };
    }
    m
}

fn pad_mask(held: u32) -> u8 {
    let k = |c: u16| held & (1 << c) != 0;
    let d = |n: u16| k(key::DIGIT0 + n);
    let mut m = 0;
    if k(key::UP) || d(2) {
        m |= pad::UP;
    }
    if k(key::DOWN) || d(8) {
        m |= pad::DOWN;
    }
    if k(key::LEFT) || d(4) {
        m |= pad::LEFT;
    }
    if k(key::RIGHT) || d(6) {
        m |= pad::RIGHT;
    }
    if k(key::OK) || d(5) || d(3) {
        m |= pad::A;
    }
    if d(0) || d(1) {
        m |= pad::B;
    }
    if k(key::SOFT_L) || d(9) {
        m |= pad::START;
    }
    if k(key::SOFT_R) || d(7) {
        m |= pad::SELECT;
    }
    m
}

/// Average of two RGB565 pixels, two pixel pairs at a time (`a` and `b` each hold two pixels).
#[inline(always)]
fn avg2(a: u32, b: u32) -> u32 {
    (((a ^ b) & 0xf7de_f7de) >> 1) + (a & b)
}

/// 4 source pixels (2 words) -> 6 output pixels (3 words): a0 (a0+b0) b0 a1 (a1+b1) b1.
#[inline(always)]
unsafe fn hrow4(s: *const u32, d: *mut u32) {
    let (p0, p1) = (*s, *s.add(1));
    let a = (p0 & 0xffff) | (p1 << 16);
    let b = (p0 >> 16) | (p1 & 0xffff_0000);
    let m = avg2(a, b);
    *d = (p0 & 0xffff) | (m << 16);
    *d.add(1) = (p0 >> 16) | (p1 << 16);
    *d.add(2) = (m >> 16) | (p1 & 0xffff_0000);
}

/// Rows `pair0*2 ..` of the 160x144 picture -> `pairs * 3` rows of the 240-wide 1.5x picture (3 output pixels per 2 source pixels,
/// the middle one blended; 3 output rows per 2 source rows, the middle one blended), into the start of `dst`.
///
/// # Safety
/// `dst` must be 4-byte aligned and point at `pairs * 3` rows `stride` pixels apart (`stride` even, at least `OUT_W`), each row
/// with room for `OUT_W` pixels.
unsafe fn scale_1_5(src: &[u16; SCREEN_W * SCREEN_H], pair0: usize, pairs: usize, dst: *mut u16, stride: usize) {
    debug_assert!(src.as_ptr() as usize % 4 == 0 && dst as usize % 4 == 0 && stride % 2 == 0 && stride >= OUT_W);
    assert!(pair0 + pairs <= SCREEN_H / 2);
    let s = src.as_ptr() as *const u32;
    let d = dst as *mut u32;
    let ds = stride / 2; // words between output rows
    const SW: usize = SCREEN_W / 2; // words per source row
    const DW: usize = OUT_W / 2; // words per output row
    // SAFETY: `src` (Frame) is 4-byte aligned and the assert keeps its indices inside; `dst` is the caller's promise.
    unsafe {
        for k in 0..pairs {
            let s0 = s.add(2 * (pair0 + k) * SW);
            let s1 = s0.add(SW);
            let d0 = d.add(3 * k * ds);
            let d1 = d0.add(ds);
            let d2 = d1.add(ds);
            for i in 0..SW / 2 {
                hrow4(s0.add(2 * i), d0.add(3 * i));
                hrow4(s1.add(2 * i), d2.add(3 * i));
            }
            for w in 0..DW {
                *d1.add(w) = avg2(*d0.add(w), *d2.add(w));
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ files

/// 8.3 save name: five letters/digits of the ROM name plus three hex digits of its hash, so that
/// "Pokemon Red.gb" and "Pokemon Blue.gb" never share a file.
fn save_path(name: &str, out: &mut [u8; 20]) -> usize {
    let mut h: u32 = 2166136261;
    for b in name.bytes() {
        h = (h ^ b as u32).wrapping_mul(16777619);
    }
    out[..7].copy_from_slice(b"/saves/");
    let mut n = 7;
    for b in name.bytes() {
        if b == b'.' {
            break;
        }
        if b.is_ascii_alphanumeric() && n < 12 {
            out[n] = b.to_ascii_uppercase();
            n += 1;
        }
    }
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for s in [8u32, 4, 0] {
        out[n] = HEX[((h >> s) & 15) as usize];
        n += 1;
    }
    out[n..n + 4].copy_from_slice(b".SAV");
    n + 4
}

/// The path of state slot `slot` (0..=4) for the game whose battery save is `spath` ("/saves/XXXXXHHH.SAV" -> ".ST<slot>").
fn state_path(spath: &str, slot: u8, out: &mut [u8; 24]) -> usize {
    let n = spath.len().min(20);
    out[..n].copy_from_slice(&spath.as_bytes()[..n]);
    out[n - 3] = b'S';
    out[n - 2] = b'T';
    out[n - 1] = b'0' + slot;
    n
}

fn write_save(sys: &Sys, gb: &Gb, path: &str) -> bool {
    let n = gb.save_len();
    if n == 0 {
        return true;
    }
    sys.make_dir("/saves");
    if !gb.info.rtc {
        return sys.write_file(path, gb.ram());
    }
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(SAVE) };
    if n > buf.len() || gb.save_data(buf) == 0 {
        return false;
    }
    sys.write_file(path, &buf[..n])
}

/// Read a whole file (or as much as fits) into `dst`; the count, 0 if it is missing.
fn read_all(sys: &Sys, path: &str, dst: &mut [u8]) -> usize {
    let mut got = 0;
    while got < dst.len() {
        match sys.read_file(path, got as u32, &mut dst[got..]) {
            Some(0) | None => break,
            Some(k) => got += k,
        }
    }
    got
}

/// Load the battery save of the game into the cartridge RAM.
fn read_save(sys: &Sys, gb: &mut Gb, path: &str) {
    let want = gb.save_len();
    if want == 0 {
        return;
    }
    if !gb.info.rtc {
        read_all(sys, path, gb.ram_mut());
    } else if want <= 0x8000 + 8 {
        let buf = unsafe { &mut *core::ptr::addr_of_mut!(SAVE) };
        let n = read_all(sys, path, &mut buf[..want]);
        gb.load_save(&buf[..n]);
    }
}

fn wall_stamp(ui: Option<Ui>) -> u32 {
    ui.and_then(|u| u.wall_seconds()).map_or(0, |s| s.max(0) as u32)
}

/// Write the state of the paused game into slot `slot`.
fn save_state(sys: &Sys, ui: Option<Ui>, gb: &mut Gb, spath: &str, slot: u8) -> bool {
    let mut p = [0u8; 24];
    let n = state_path(spath, slot, &mut p);
    let path = core::str::from_utf8(&p[..n]).unwrap_or("");
    sys.make_dir("/saves");
    let ok = match gb.save_state(wall_stamp(ui)) {
        Ok(bytes) => sys.write_file(path, bytes),
        Err(_) => false,
    };
    gb.end_state();
    ok
}

/// Replace the running game with the state in slot `slot` (nothing changes if the file is missing or damaged).
fn load_state(sys: &Sys, gb: &mut Gb, spath: &str, slot: u8) -> bool {
    let mut p = [0u8; 24];
    let n = state_path(spath, slot, &mut p);
    let path = core::str::from_utf8(&p[..n]).unwrap_or("");
    let buf = gb.scratch();
    let mut got = 0;
    while got < buf.len() {
        match sys.read_file(path, got as u32, &mut buf[got..]) {
            Some(0) => break,
            Some(k) => got += k,
            None => {
                got = 0;
                break;
            }
        }
    }
    if got == 0 {
        gb.end_state();
        return false;
    }
    gb.load_state(got).is_ok()
}

fn load_cfg(sys: &Sys) -> Cfg {
    let mut b = [0u8; cfg::FILE_BYTES];
    match sys.read_file("/saves/GB.CFG", 0, &mut b) {
        Some(n) if n == b.len() => Cfg::from_bytes(&b),
        _ => Cfg::new(),
    }
}

fn store_cfg(sys: &Sys, c: &Cfg) {
    let mut b = [0u8; cfg::FILE_BYTES];
    c.to_bytes(&mut b);
    sys.make_dir("/saves");
    sys.write_file("/saves/GB.CFG", &b);
}

/// Hand the samples the APU produced during the last frame to the OS (what the queue cannot take is dropped).
fn pump_audio(sys: &Sys, gb: &mut Gb) {
    let mut buf = [0i16; 512];
    loop {
        let n = gb.audio_read(&mut buf);
        if n > 0 {
            sys.audio_write(&buf[..n]);
        }
        if n < buf.len() {
            break;
        }
    }
}

// ------------------------------------------------------------------------------------------------ playing

enum Stop {
    Back,
    Reset,
    Error(&'static str),
}

/// What the pause menu decided.
enum Pause {
    Resume,
    Reset,
    Exit,
}

/// Start (or restart after a reset) the game `name`. `resume`: continue from the automatic state if there is one.
fn open_and_play(sys: &Sys<'static>, ui: Option<Ui>, cfg: &mut Cfg, name: &str, size: u32, mut resume: bool) -> Result<(), &'static str> {
    loop {
        let sd: &'static mut SdRom = unsafe { (*core::ptr::addr_of_mut!(SD)).write(SdRom { sys: *sys, path: [0; 6 + NAME_MAX], plen: 0 }) };
        sd.path[..6].copy_from_slice(b"/roms/");
        sd.path[6..6 + name.len()].copy_from_slice(name.as_bytes());
        sd.plen = 6 + name.len();
        match ui {
            Some(u) => {
                let root = u.page("Game Boy", "", "");
                root.label(0, 120, 240, sc_sdk::ui::font::S18, 0xf4f1ff, sc_sdk::ui::align::CENTER, "Loading...");
                root.label(10, 150, 220, sc_sdk::ui::font::S14, 0xaaa4d4, sc_sdk::ui::align::CENTER, menus_stem(name));
            }
            None => {
                clear(sys, "Loading...");
                sys.text(8, 32, name, DIM, BG);
            }
        }
        let slot: &'static mut MaybeUninit<Gb> = unsafe { &mut *core::ptr::addr_of_mut!(GB) };
        let gb = match Gb::init(slot, sd, size as usize) {
            Ok(g) => g,
            Err(RomError::Unreadable) => return Err("Cannot read the ROM"),
            Err(RomError::BadHeader) => return Err("Not a Game Boy ROM"),
            Err(RomError::Unsupported(_)) => return Err("Cartridge type not supported"),
            Err(RomError::RamTooBig) => return Err("Cartridge RAM too big"),
            Err(RomError::BadSize) => return Err("ROM size is wrong"),
        };
        let mut sp = [0u8; 20];
        let sn = save_path(name, &mut sp);
        let spath = core::str::from_utf8(&sp[..sn]).unwrap_or("/saves/GAME.SAV");
        read_save(sys, gb, spath);
        gb.set_dmg_palette(menus::palette565(cfg.palette));
        if resume {
            load_state(sys, gb, spath, 0);
            resume = false;
        }
        cfg.push_recent(name);
        store_cfg(sys, cfg);
        let r = play(sys, ui, gb, spath, cfg);
        sys.audio_close();
        let saved = write_save(sys, gb, spath);
        match r {
            Stop::Error(e) => return Err(e),
            _ if !saved => return Err("Could not write the save file"),
            Stop::Reset => continue,
            Stop::Back => return Ok(()),
        }
    }
}

fn menus_stem(name: &str) -> &str {
    stem(name)
}

/// One key event while playing.
enum Act {
    None,
    Menu,
    Scale,
    Quit,
}

fn game_key(e: sc_sdk::Event, held: &mut u32) -> Act {
    match e.kind {
        EV_KEY_DOWN if e.key == key::STAR => Act::Menu,
        EV_KEY_DOWN if e.key == key::POUND => Act::Scale,
        EV_KEY_DOWN if e.key < 32 => {
            *held |= 1 << e.key;
            Act::None
        }
        EV_KEY_UP if e.key < 32 => {
            *held &= !(1 << e.key);
            Act::None
        }
        EV_QUIT => Act::Quit,
        _ => Act::None,
    }
}

const GREEN: u16 = rgb(110, 235, 130);
const AMBER: u16 = rgb(250, 200, 70);
const RED: u16 = rgb(255, 110, 100);
const HUD_BG: u16 = rgb(0, 0, 0);

/// Numbers for the readout, gathered over one second.
struct Stats {
    fps10: u32,
    speed: u32,
    cpu: u32,
    emu: u32,
    blit: u32,
    skipped: u32,
    /// ROM banks read from the card during the second.
    loads: u32,
    /// Of `blit`: milliseconds spent scaling (the rest is handing the strips to the display).
    scale: u32,
}

fn text_at(sys: &Sys, x: u16, y: u16, t: &Txt, c: u16) {
    sys.text(x, y, t.as_str(), c, HUD_BG);
}

/// The readout under (and over) the picture. `mode`: 1 minimal, 2 bar, 3 debug.
fn draw_hud(sys: &Sys, mode: u8, s: &Stats, gb: &Gb) {
    let col = if s.speed >= 95 { GREEN } else if s.speed >= 75 { AMBER } else { RED };
    match mode {
        1 => {
            sys.fill_rect(0, 0, 240, 18, HUD_BG);
            let mut t = Txt::new();
            t.tenths(s.fps10).s(" FPS");
            text_at(sys, 6, 1, &t, col);
            let mut t = Txt::new();
            t.s("e").n(s.emu).s(" b").n(s.blit).s(" ms");
            text_at(sys, 240 - 6 - t.as_str().len() as u16 * 8, 1, &t, DIM);
        }
        2 => {
            sys.fill_rect(0, 240, 240, 80, HUD_BG);
            let mut t = Txt::new();
            t.s("FPS ").tenths(s.fps10);
            text_at(sys, 6, 244, &t, col);
            let mut t = Txt::new();
            t.s("Speed ").n(s.speed).s("%");
            text_at(sys, 90, 244, &t, col);
            let mut t = Txt::new();
            t.s("CPU ").n(s.cpu).s("%");
            text_at(sys, 178, 244, &t, DIM);
            let mut t = Txt::new();
            t.s("emu ").n(s.emu).s(" ms  blit ").n(s.blit).s(" ms  skip ").n(s.skipped);
            text_at(sys, 6, 266, &t, DIM);
        }
        3 => {
            sys.fill_rect(0, 240, 240, 80, HUD_BG);
            let mut t = Txt::new();
            t.s("FPS ").tenths(s.fps10).s("  Speed ").n(s.speed).s("%");
            text_at(sys, 6, 240, &t, col);
            let mut t = Txt::new();
            t.s("emu ").n(s.emu).s("  blit ").n(s.blit).s(" (scale ").n(s.scale).s(") ms");
            text_at(sys, 6, 256, &t, DIM);
            let mut t = Txt::new();
            t.s("CPU ").n(s.cpu).s("%  skipped ").n(s.skipped);
            text_at(sys, 6, 272, &t, DIM);
            let mut t = Txt::new();
            t.s(if gb.is_cgb() { "GBC  " } else { "GB  " }).n(gb.info.banks as u32 * 16).s("K ROM  ").n(gb.info.ram_bytes as u32 / 1024).s("K RAM");
            text_at(sys, 6, 288, &t, DIM);
            let mut t = Txt::new();
            t.s("frame ").n(gb.frame_count()).s("  bank loads ").n(s.loads);
            text_at(sys, 6, 304, &t, DIM);
        }
        _ => {}
    }
}

/// The pause menu. Returns what to do next; game state changes (load) happen inside.
fn pause(sys: &Sys, ui: Ui, gb: &mut Gb, spath: &str, cfg: &mut Cfg, toast: &mut &'static str) -> Pause {
    menus::black(ui);
    let mut sel = 0usize;
    loop {
        let mut row = |i: usize, a: &mut Txt, _b: &mut Txt, _c: &mut Txt| {
            a.s(menus::PAUSE_ITEMS[i]);
            false
        };
        match menus::list(sys, ui, "Game Menu", "", "Back", menus::PAUSE_ITEMS.len(), &mut sel, "", &mut row) {
            Pick::Back => return Pause::Resume,
            Pick::Quit => return Pause::Exit,
            Pick::Left(_) => {}
            Pick::Open(0) => return Pause::Resume,
            Pick::Open(1) => {
                if let Some(s) = menus::slots(sys, ui, spath, true) {
                    *toast = if save_state(sys, Some(ui), gb, spath, s) { "State saved" } else { "Save failed" };
                    return Pause::Resume;
                }
            }
            Pick::Open(2) => {
                if let Some(s) = menus::slots(sys, ui, spath, false) {
                    *toast = if load_state(sys, gb, spath, s) { "State loaded" } else { "Load failed" };
                    return Pause::Resume;
                }
            }
            Pick::Open(3) => {
                menus::settings(sys, ui, cfg, &mut |c| {
                    gb.set_dmg_palette(menus::palette565(c.palette));
                });
                store_cfg(sys, cfg);
            }
            Pick::Open(4) => return Pause::Reset,
            Pick::Open(_) => return Pause::Exit,
        }
    }
}

fn play(sys: &Sys, ui: Option<Ui>, gb: &mut Gb, spath: &str, cfg: &mut Cfg) -> Stop {
    let audio = cfg.sound && sys.audio_open(AUDIO_RATE);
    if audio {
        gb.audio_start(AUDIO_RATE);
    }
    if let Some(u) = ui {
        menus::black(u);
    }
    let view = unsafe { &mut (*core::ptr::addr_of_mut!(VIEW)).0 };
    let scr = sys.screen();
    let mut redraw_bg = true;
    let start = sys.millis();
    let now_us = |sys: &Sys| sys.millis().wrapping_sub(start) as u64 * 1000;
    let mut next = now_us(sys);
    let mut held: u32 = 0;
    let mut skipped = 0u32;
    let (mut fps_t, mut fps_n, mut ran_n, mut skip_n) = (sys.millis(), 0u32, 0u32, 0u32);
    let (mut emu_ms, mut blit_ms, mut scale_ms) = (0u32, 0u32, 0u32);
    let mut save_due: Option<u32> = None;
    let mut bench_mark = 0u32;
    let mut carry = Act::None;
    let mut loads_then = gb.bank_loads();
    let mut toast: &'static str = "";
    let mut toast_until: Option<u32> = None;
    let (mut last_scale, mut last_hud) = (cfg.scale, cfg.hud);
    // bench only: where the time outside run_frame/blit goes (input poll and display flush, the rest)
    let (mut poll_ms, mut poll_n) = (0u32, 0u32);
    let ys = scr.height.saturating_sub(16);

    loop {
        // input + display flush
        let tp = sys.millis();
        let mut act = core::mem::replace(&mut carry, Act::None);
        let mut ev = sys.poll_event(0);
        while let Some(e) = ev {
            match game_key(e, &mut held) {
                Act::None => {}
                a => act = a,
            }
            ev = sys.poll_event(0);
        }
        if cfg!(feature = "bench") {
            poll_ms += sys.millis().wrapping_sub(tp);
            poll_n += 1;
        }
        loop {
            match act {
                Act::Quit => {
                    if let Some(_) = ui {
                        save_state(sys, ui, gb, spath, 0);
                    }
                    return Stop::Back;
                }
                Act::Scale => {
                    cfg.scale ^= 1;
                    store_cfg(sys, cfg);
                    act = Act::None;
                }
                Act::Menu => {
                    let Some(u) = ui else { return Stop::Back };
                    match pause(sys, u, gb, spath, cfg, &mut toast) {
                        Pause::Resume => {}
                        Pause::Reset => return Stop::Reset,
                        Pause::Exit => {
                            menus::black(u);
                            save_state(sys, ui, gb, spath, 0);
                            return Stop::Back;
                        }
                    }
                    menus::black(u);
                    if audio {
                        gb.audio_start(AUDIO_RATE);
                    }
                    held = 0;
                    redraw_bg = true;
                    next = now_us(sys);
                    if !toast.is_empty() {
                        toast_until = Some(sys.millis().wrapping_add(1500));
                    }
                    act = Act::None;
                }
                Act::None => break,
            }
        }
        if cfg.scale != last_scale || cfg.hud != last_hud {
            last_scale = cfg.scale;
            last_hud = cfg.hud;
            redraw_bg = true;
        }
        let big = cfg.scale == 0;
        let mut m = pad_mask(held);
        // turbo: the button is released every other pair of frames while it is held
        let off = (gb.frame_count() >> 1) & 1 == 1;
        if off && cfg.turbo_a {
            m &= !pad::A;
        }
        if off && cfg.turbo_b {
            m &= !pad::B;
        }
        gb.pad = m;
        if cfg!(feature = "bench") {
            gb.pad = bench_pad(gb.frame_count());
        }
        if redraw_bg {
            sys.fill_rect(0, 0, scr.width, scr.height, rgb(0, 0, 0));
            redraw_bg = false;
        }

        let now = now_us(sys);
        let lag = now.saturating_sub(next);
        let may_skip = cfg.frameskip == 0 && !cfg!(feature = "bench");
        let render = !may_skip || lag < FRAME_US * 2 || skipped >= 3;
        let t0 = sys.millis();
        gb.run_frame(render);
        if audio {
            pump_audio(sys, gb);
        }
        if gb.rom_error {
            return Stop::Error("SD card read failed");
        }
        let t1 = sys.millis();
        emu_ms += t1.wrapping_sub(t0);
        ran_n += 1;
        if render {
            skipped = 0;
            if big {
                for k in 0..SCREEN_H / 2 / STRIP_PAIRS {
                    let ts = sys.millis();
                    let y = 20 + (k * STRIP_ROWS) as u16;
                    // With the `display.direct` permission the strip is scaled straight into the next frame (no copy);
                    // otherwise (or if the OS says no) into `view` and handed over with `blit`.
                    // SAFETY: the OS gives a 4-byte aligned pointer to STRIP_ROWS rows of OUT_W pixels; the closure checks
                    // alignment and an even stride before writing.
                    let done = unsafe {
                        sys.display_direct(0, y, OUT_W as u16, STRIP_ROWS as u16, |p, stride| {
                            if p as usize % 4 == 0 && stride % 2 == 0 {
                                scale_1_5(&gb.fb.0, k * STRIP_PAIRS, STRIP_PAIRS, p, stride);
                            } else {
                                // cannot happen on this hardware; leave the rows as they were
                            }
                        })
                    };
                    if !done {
                        unsafe { scale_1_5(&gb.fb.0, k * STRIP_PAIRS, STRIP_PAIRS, view.as_mut_ptr(), OUT_W) };
                        scale_ms += sys.millis().wrapping_sub(ts);
                        sys.blit(0, y, OUT_W as u16, STRIP_ROWS as u16, &view[..OUT_W * STRIP_ROWS]);
                    } else {
                        scale_ms += sys.millis().wrapping_sub(ts);
                    }
                }
            } else {
                let x = (scr.width as usize - SCREEN_W) / 2;
                sys.blit(x as u16, 88, SCREEN_W as u16, SCREEN_H as u16, &gb.fb.0);
            }
            blit_ms += sys.millis().wrapping_sub(t1);
            fps_n += 1;
        } else {
            skipped += 1;
            skip_n += 1;
        }
        if cfg!(feature = "bench") {
            // reproducible reading: milliseconds for frames 1550..1850, then stand still
            match gb.frame_count() {
                1550 => bench_mark = sys.millis(),
                1850 => {
                    let mut b = [0u8; 10];
                    let ms = fmt_u32(sys.millis().wrapping_sub(bench_mark), &mut b);
                    sys.fill_rect(0, ys - 16, 240, 16, BG);
                    sys.text(8, ys - 16, "300 frames ms:", FG, BG);
                    sys.text(8 + 15 * 8, ys - 16, ms, FG, BG);
                    let mut b2 = [0u8; 10];
                    let pm = fmt_u32(poll_ms * 100 / poll_n.max(1), &mut b2);
                    sys.fill_rect(0, ys - 32, 240, 16, BG);
                    sys.text(8, ys - 32, "poll ms*100/frame:", FG, BG);
                    sys.text(8 + 19 * 8, ys - 32, pm, FG, BG);
                    loop {
                        sys.poll_event(u32::MAX);
                    }
                }
                _ => {}
            }
        }
        // battery saves: write two seconds after the last change, so a save menu does not stall the game
        let tn = sys.millis();
        if gb.take_dirty() {
            save_due = Some(tn.wrapping_add(2000));
        }
        if let Some(due) = save_due {
            if tn.wrapping_sub(due) < 0x8000_0000 {
                write_save(sys, gb, spath);
                save_due = None;
            }
        }
        // message from the pause menu ("State saved")
        if let Some(until) = toast_until {
            if tn.wrapping_sub(until) < 0x8000_0000 {
                sys.fill_rect(0, 0, 240, 18, HUD_BG);
                toast_until = None;
                toast = "";
            } else {
                sys.fill_rect(0, 0, 240, 18, HUD_BG);
                sys.text(6, 1, toast, AMBER, HUD_BG);
            }
        }
        next += FRAME_US;
        let now = now_us(sys);
        if now > next + FRAME_US * 8 {
            next = now;
        }
        // readout once a second
        let t = sys.millis();
        if t.wrapping_sub(fps_t) >= 1000 {
            let el = t.wrapping_sub(fps_t).max(1);
            let n = fps_n.max(1);
            let s = Stats {
                fps10: fps_n * 10_000 / el,
                speed: ran_n * 100_000 / el * 100 / 5973,
                cpu: ((emu_ms + blit_ms) * 100 / el).min(100),
                emu: emu_ms / n,
                blit: blit_ms / n,
                skipped: skip_n,
                loads: gb.bank_loads().wrapping_sub(loads_then),
                scale: scale_ms / n,
            };
            loads_then = gb.bank_loads();
            if cfg!(feature = "bench") {
                draw_hud(sys, 1, &s, gb);
            } else if toast_until.is_none() || cfg.hud >= 2 {
                draw_hud(sys, cfg.hud, &s, gb);
            }
            emu_ms = 0;
            blit_ms = 0;
            scale_ms = 0;
            fps_t = t;
            fps_n = 0;
            ran_n = 0;
            skip_n = 0;
            if cfg!(feature = "bench") {
                // total emulated frames / elapsed ms since the game started (full speed = 60 frames per 1000 ms)
                let (mut b1, mut b2) = ([0u8; 10], [0u8; 10]);
                let f = fmt_u32(gb.frame_count(), &mut b1);
                sys.fill_rect(150, ys, 90, 16, BG);
                sys.text(150, ys, f, DIM, BG);
                let ms = fmt_u32(t.wrapping_sub(start), &mut b2);
                sys.text(150 + (f.len() as u16 + 1) * 8, ys, ms, DIM, BG);
            }
        }
        // wait out the rest of the frame (keys are handled again at the top of the loop)
        let now = now_us(sys);
        if next > now && !cfg!(feature = "bench") {
            let wait = ((next - now) / 1000) as u32;
            if wait > 0 {
                if let Some(e) = sys.poll_event(wait) {
                    // a key arriving now is acted on at the top of the next frame (held keys are tracked right here)
                    carry = game_key(e, &mut held);
                }
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ browsing

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    All,
    Recent,
    Fav,
}

/// Indexes into the ROM list for one of the three game lists.
fn pick_games(l: &RomList, cfg: &Cfg, kind: Kind, out: &mut [u8; MAX_ROMS]) -> usize {
    let mut n = 0;
    match kind {
        Kind::All => {
            for i in 0..l.count {
                out[n] = i as u8;
                n += 1;
            }
        }
        Kind::Fav => {
            for i in 0..l.count {
                if cfg.is_fav(l.name(i)) {
                    out[n] = i as u8;
                    n += 1;
                }
            }
        }
        Kind::Recent => {
            for r in 0..cfg.recents() {
                if let Some(i) = l.find(cfg.recent(r)) {
                    out[n] = i as u8;
                    n += 1;
                }
            }
        }
    }
    n
}

fn rom_info(sys: &Sys, name: &str) -> Option<Info> {
    let mut path = [0u8; 6 + NAME_MAX];
    path[..6].copy_from_slice(b"/roms/");
    path[6..6 + name.len()].copy_from_slice(name.as_bytes());
    let mut h = [0u8; 0x150];
    let p = core::str::from_utf8(&path[..6 + name.len()]).ok()?;
    if sys.read_file(p, 0, &mut h)? < h.len() {
        return None;
    }
    let i = sc_gb::parse_header(&h, 0x8000_0000).ok()?;
    Some(Info {
        cgb: i.cgb,
        mbc: match i.mbc {
            sc_gb::Mbc::None => "ROM only",
            sc_gb::Mbc::M1 => "MBC1",
            sc_gb::Mbc::M2 => "MBC2",
            sc_gb::Mbc::M3 => "MBC3",
            sc_gb::Mbc::M5 => "MBC5",
        },
        banks: i.banks,
        ram_kib: i.ram_bytes / 1024,
        battery: i.battery,
    })
}

/// Start `list.name(i)`; shows a message page on failure.
fn launch(sys: &Sys<'static>, ui: Ui, cfg: &mut Cfg, list: &RomList, i: usize, resume: bool) {
    let name = list.name(i);
    if let Err(t) = open_and_play(sys, Some(ui), cfg, name, list.sizes[i], resume) {
        menus::notice(sys, ui, "Game Boy", t, "");
    }
}

fn has_auto_state(sys: &Sys, name: &str) -> bool {
    let mut sp = [0u8; 20];
    let n = save_path(name, &mut sp);
    let spath = core::str::from_utf8(&sp[..n]).unwrap_or("");
    menus::peek_slots(sys, spath)[0].is_some()
}

fn browse(sys: &Sys<'static>, ui: Ui, cfg: &mut Cfg, list: &RomList, kind: Kind) {
    let mut sel = 0usize;
    loop {
        let mut idx = [0u8; MAX_ROMS];
        let n = pick_games(list, cfg, kind, &mut idx);
        let (title, empty) = match kind {
            Kind::All => ("Library", "No .gb/.gbc files in /roms"),
            Kind::Recent => ("Recents", "Nothing played yet"),
            Kind::Fav => ("Favorites", "Press Options on a game\nto add it here"),
        };
        let mut row = |k: usize, a: &mut Txt, b: &mut Txt, c: &mut Txt| {
            let i = idx[k] as usize;
            let name = list.name(i);
            a.s(stem(name));
            b.s(if is_color_name(name) { "GBC" } else { "GB" });
            c.n(list.sizes[i] / 1024).s(" KiB");
            cfg_is_fav(cfg, name)
        };
        let pick = menus::list(sys, ui, title, "Options", "Back", n, &mut sel, empty, &mut row);
        match pick {
            Pick::Back | Pick::Quit => return,
            Pick::Open(k) => launch(sys, ui, cfg, list, idx[k] as usize, false),
            Pick::Left(k) => {
                let i = idx[k] as usize;
                options(sys, ui, cfg, list, i);
            }
        }
    }
}

fn cfg_is_fav(cfg: &Cfg, name: &str) -> bool {
    cfg.is_fav(name)
}

/// The "Options" menu of one game.
fn options(sys: &Sys<'static>, ui: Ui, cfg: &mut Cfg, list: &RomList, i: usize) {
    let name = list.name(i);
    let mut sel = 0usize;
    loop {
        let fav = cfg.is_fav(name);
        let cont = has_auto_state(sys, name);
        // items: Play, [Continue], Favorite, Game info
        let items: [&str; 4] = ["Play", "Continue where I left", if fav { "Remove from favorites" } else { "Add to favorites" }, "Game info"];
        let mut map = [0usize; 4];
        let mut n = 0;
        for (k, _) in items.iter().enumerate() {
            if k == 1 && !cont {
                continue;
            }
            map[n] = k;
            n += 1;
        }
        let mut row = |r: usize, a: &mut Txt, b: &mut Txt, _c: &mut Txt| {
            a.s(items[map[r]]);
            if r == 0 {
                b.s(stem(name));
            }
            false
        };
        match menus::list(sys, ui, "Options", "", "Back", n, &mut sel, "", &mut row) {
            Pick::Back | Pick::Quit | Pick::Left(_) => return,
            Pick::Open(r) => match map[r] {
                0 => {
                    launch(sys, ui, cfg, list, i, false);
                    return;
                }
                1 => {
                    launch(sys, ui, cfg, list, i, true);
                    return;
                }
                2 => {
                    cfg.set_fav(name, !fav);
                    store_cfg(sys, cfg);
                }
                _ => {
                    let info = rom_info(sys, name);
                    let mut sp = [0u8; 20];
                    let k = save_path(name, &mut sp);
                    let spath = core::str::from_utf8(&sp[..k]).unwrap_or("");
                    let states = menus::peek_slots(sys, spath)[1..].iter().filter(|s| s.is_some()).count();
                    menus::game_info(sys, ui, stem(name), list.sizes[i], info.as_ref(), states, fav);
                }
            },
        }
    }
}

fn main_menu(sys: &Sys<'static>, ui: Ui, cfg: &mut Cfg) {
    let mut list = scan(sys);
    let mut sel = 1usize;
    loop {
        let Some(tile) = menus::home(sys, ui, &mut sel, list.count) else { return };
        match tile {
            Tile::Library => browse(sys, ui, cfg, &list, Kind::All),
            Tile::Recents => browse(sys, ui, cfg, &list, Kind::Recent),
            Tile::Favorites => browse(sys, ui, cfg, &list, Kind::Fav),
            Tile::Continue => match cfg.recents() > 0 && list.find(cfg.recent(0)).is_some() {
                true => {
                    let i = list.find(cfg.recent(0)).unwrap_or(0);
                    let resume = has_auto_state(sys, list.name(i));
                    launch(sys, ui, cfg, &list, i, resume);
                }
                false => menus::notice(sys, ui, "Continue", "Nothing played yet", "Pick a game in the Library"),
            },
            Tile::Settings => {
                menus::settings(sys, ui, cfg, &mut |_| {});
                store_cfg(sys, cfg);
            }
            Tile::About => menus::about(sys, ui),
        }
        // the card may have changed while a game was running or a menu was open
        list = scan(sys);
    }
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::<'static>::from_raw(api) }) else { return -1 };
    if !sys.has_extended_api() {
        message(&sys, "OS too old", "needs blit/dir_entry");
        return 1;
    }
    let mut cfg = load_cfg(&sys);
    if cfg!(feature = "bench") {
        // speed measurements start the first game at once
        let list = scan(&sys);
        if list.count > 0 {
            let _ = open_and_play(&sys, sys.ui(), &mut cfg, list.name(0), list.sizes[0], false);
        }
        return 0;
    }
    if let Some(ui) = sys.ui() {
        main_menu(&sys, ui, &mut cfg);
        return 0;
    }
    // firmware without the widget toolkit: the plain list, no pause menu
    let list = scan(&sys);
    let (mut sel, mut top) = (0usize, 0usize);
    draw_list(&sys, &list, sel, top);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_QUIT {
            break;
        }
        if ev.kind != EV_KEY_DOWN {
            continue;
        }
        match ev.key {
            key::UP if sel > 0 => sel -= 1,
            key::DOWN if sel + 1 < list.count => sel += 1,
            key::END => break,
            key::OK if list.count > 0 => {
                if let Err(t) = open_and_play(&sys, None, &mut cfg, list.name(sel), list.sizes[sel], false) {
                    message(&sys, t, "");
                }
            }
            _ => continue,
        }
        if sel < top {
            top = sel;
        }
        if sel >= top + PLAIN_ROWS {
            top = sel + 1 - PLAIN_ROWS;
        }
        draw_list(&sys, &list, sel, top);
    }
    0
}

#[cfg(test)]
mod tests {
    //! The save-state file path of the app against a fake System API with an in-memory card.
    use super::*;
    use core::ffi::c_void;
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static FILES: RefCell<HashMap<String, Vec<u8>>> = RefCell::new(HashMap::new());
    }

    fn path(p: *const u8, n: usize) -> String {
        String::from_utf8(unsafe { core::slice::from_raw_parts(p, n) }.to_vec()).unwrap()
    }
    extern "C" fn nop_log(_: *mut c_void, _: *const u8, _: usize) {}
    extern "C" fn screen_info(_: *mut c_void, o: *mut ScreenInfo) {
        unsafe { *o = ScreenInfo { width: 240, height: 320, font_w: 8, font_h: 16 } }
    }
    extern "C" fn fill(_: *mut c_void, _: u16, _: u16, _: u16, _: u16, _: u16) {}
    extern "C" fn text(_: *mut c_void, _: u16, _: u16, _: *const u8, _: usize, _: u16, _: u16) {}
    extern "C" fn poll(_: *mut c_void, _: *mut Event, _: u32) -> i32 {
        0
    }
    extern "C" fn millis(_: *mut c_void) -> u32 {
        0
    }
    extern "C" fn file_read(_: *mut c_void, p: *const u8, pl: usize, off: u32, buf: *mut u8, bl: usize) -> i32 {
        FILES.with(|f| match f.borrow().get(&path(p, pl)) {
            Some(d) => {
                let off = (off as usize).min(d.len());
                let n = bl.min(d.len() - off);
                unsafe { core::ptr::copy_nonoverlapping(d[off..].as_ptr(), buf, n) };
                n as i32
            }
            None => -1,
        })
    }
    extern "C" fn blit(_: *mut c_void, _: u16, _: u16, _: u16, _: u16, _: *const u16) {}
    extern "C" fn dir_entry(_: *mut c_void, _: *const u8, _: usize, _: u32, _: *mut u8, _: usize, _: *mut u32) -> i32 {
        -1
    }
    extern "C" fn dir_list(_: *mut c_void, _: *const u8, _: usize, _: u32, _: *mut u8, _: usize, _: *mut u32, _: *mut u32) -> i32 {
        -1
    }
    extern "C" fn audio_open(_: *mut c_void, _: u32) -> i32 {
        -1
    }
    extern "C" fn audio_write(_: *mut c_void, _: *const i16, _: usize) -> i32 {
        0
    }
    extern "C" fn audio_space(_: *mut c_void) -> i32 {
        0
    }
    extern "C" fn audio_volume(_: *mut c_void, _: u8) {}
    extern "C" fn audio_close(_: *mut c_void) {}
    extern "C" fn ui(_: *mut c_void) -> *const sc_abi::UiApi {
        core::ptr::null()
    }
    extern "C" fn dir_each(_: *mut c_void, _: *const u8, _: usize, _: sc_abi::DirEachFn, _: *mut c_void) -> i32 {
        -1
    }
    extern "C" fn file_write(_: *mut c_void, p: *const u8, pl: usize, d: *const u8, n: usize) -> i32 {
        FILES.with(|f| f.borrow_mut().insert(path(p, pl), unsafe { core::slice::from_raw_parts(d, n) }.to_vec()));
        0
    }
    extern "C" fn file_remove(_: *mut c_void, p: *const u8, pl: usize) -> i32 {
        FILES.with(|f| f.borrow_mut().remove(&path(p, pl)).map_or(-1, |_| 0))
    }
    extern "C" fn dir_make(_: *mut c_void, _: *const u8, _: usize) -> i32 {
        0
    }

    extern "C" fn display_direct(_: *mut c_void, _: u16, _: u16, _: u16, _: u16, _: *mut u32) -> *mut u16 {
        core::ptr::null_mut()
    }
    extern "C" fn display_direct_end(_: *mut c_void, _: u16, _: u16, _: u16, _: u16) {}
    extern "C" fn camera_open(_: *mut c_void, _: *mut sc_abi::CameraInfo) -> i32 {
        0
    }
    extern "C" fn camera_frame(_: *mut c_void, _: *mut u16, _: u16, _: u16) -> i32 {
        -1
    }
    extern "C" fn camera_close(_: *mut c_void) {}
    extern "C" fn radio_open(_: *mut c_void) -> i32 {
        0
    }
    extern "C" fn radio_start(_: *mut c_void, _: u32, _: i32) -> i32 {
        0
    }
    extern "C" fn radio_status(_: *mut c_void, _: *mut sc_abi::RadioStatus) -> i32 {
        0
    }
    extern "C" fn radio_close(_: *mut c_void) {}
    extern "C" fn bt_send(_: *mut c_void, _: *const u8, _: usize, _: u32) -> i32 {
        sc_abi::bt_send::UNSUPPORTED
    }
    extern "C" fn bt_send_status(_: *mut c_void) -> i32 {
        sc_abi::bt_send::IDLE
    }
    extern "C" fn bt_send_cancel(_: *mut c_void) {}
    extern "C" fn input_name(_: *mut c_void, _: u32, _: *mut u8, _: usize) -> i32 {
        0
    }
    extern "C" fn input_select(_: *mut c_void, _: u32) -> i32 {
        0
    }
    extern "C" fn input_open(_: *mut c_void, _: u32) {}
    extern "C" fn input_key(_: *mut c_void, _: u32, _: *mut u8, _: usize, _: *mut usize) -> i32 {
        0
    }
    extern "C" fn input_state(_: *mut c_void) -> u32 {
        0
    }
    extern "C" fn radio_volume(_: *mut c_void, _: u32) -> i32 {
        0
    }

    extern "C" fn mic_open(_: *mut c_void, _: u32, _: u32) -> i32 {
        -1
    }
    extern "C" fn mic_read(_: *mut c_void, _: *mut i16, _: usize) -> i32 {
        -1
    }
    extern "C" fn mic_gain(_: *mut c_void, _: u32) {}
    extern "C" fn mic_close(_: *mut c_void) {}
    extern "C" fn file_append(_: *mut c_void, _: *const u8, _: usize, _: *const u8, _: usize) -> i32 {
        -1
    }
    extern "C" fn file_patch(_: *mut c_void, _: *const u8, _: usize, _: u32, _: *const u8, _: usize) -> i32 {
        -1
    }
    extern "C" fn file_rename(_: *mut c_void, _: *const u8, _: usize, _: *const u8, _: usize) -> i32 {
        -1
    }
    extern "C" fn card_space(_: *mut c_void, _: *mut u32) -> i32 {
        -1
    }
    extern "C" fn picture_load(_: *mut c_void, _: *const u8, _: usize, _: u32, _: usize, _: usize, _: *mut u16, _: *mut u8, _: usize) -> i32 {
        -1
    }

    extern "C" fn film_frame(_: *mut c_void, _: *const u8, _: usize, _: u32, _: u32, _: u32, _: u32, _: u32, _: *mut u8, _: usize) -> i32 {
        -1
    }

    extern "C" fn secure_open(_: *mut c_void, _: *const u8, _: usize, _: u32) -> i32 {
        -9
    }
    extern "C" fn secure_send(_: *mut c_void, _: *const u8, _: usize) -> i32 {
        -9
    }
    extern "C" fn secure_recv(_: *mut c_void, _: *mut u8, _: usize) -> i32 {
        -9
    }
    extern "C" fn secret_seal(_: *mut c_void, _: *mut u8, _: usize, _: usize) -> i32 {
        -1
    }
    extern "C" fn secret_open(_: *mut c_void, _: *mut u8, _: usize) -> i32 {
        -1
    }
    extern "C" fn mixer_level(_: *mut c_void, _: i32) -> i32 {
        8
    }
    extern "C" fn synth_open(_: *mut c_void, _: u32) -> i32 {
        -1
    }
    extern "C" fn synth_close(_: *mut c_void) {}
    extern "C" fn synth_play(_: *mut c_void, _: u32, _: *const u8, _: usize, _: u32) -> i32 {
        -1
    }
    extern "C" fn synth_send(_: *mut c_void, _: u32) -> i32 {
        -1
    }
    extern "C" fn synth_volume(_: *mut c_void, _: u32, _: u32) -> i32 {
        -1
    }
    extern "C" fn synth_seek(_: *mut c_void, _: u32, _: u32) -> i32 {
        -1
    }
    extern "C" fn synth_position(_: *mut c_void, _: u32) -> i32 {
        -1
    }
    extern "C" fn synth_render(_: *mut c_void, _: *mut i16, _: usize) -> i32 {
        -1
    }
    extern "C" fn system_volume(_: *mut c_void, _: i32) -> i32 {
        4
    }

    extern "C" fn net_get(_: *mut c_void, _: *const u8, _: usize) -> i32 {
        sc_abi::net::OFF
    }
    extern "C" fn net_poll(_: *mut c_void, _: *mut u8, _: usize) -> i32 {
        sc_abi::net::BROKEN
    }
    extern "C" fn net_stop(_: *mut c_void) {}
    extern "C" fn language(_: *mut c_void) -> u32 {
        u32::from_le_bytes(*b"en\0\0")
    }
    extern "C" fn file_move(_: *mut c_void, _: *const u8, _: usize, _: *const u8, _: usize) -> i32 {
        -1
    }
    extern "C" fn net_picture(_: *mut c_void, _: *const u8, _: usize) -> i32 {
        -1
    }
    extern "C" fn package_install(_: *mut c_void, _: *const u8, _: usize) -> i32 {
        -1
    }
    extern "C" fn net_step(_: *mut c_void) -> u32 {
        0
    }
    extern "C" fn camera_film(_: *mut c_void, _: *mut u16, _: u16, _: u16, _: u32, _: *mut u8, _: usize) -> i32 {
        -1
    }

    fn api() -> &'static SysApi {
        Box::leak(Box::new(SysApi {
            abi_version: sc_abi::ABI_VERSION,
            size: core::mem::size_of::<SysApi>() as u16,
            ctx: core::ptr::null_mut(),
            log: nop_log,
            screen_info,
            fill_rect: fill,
            draw_text: text,
            poll_event: poll,
            millis,
            file_read,
            blit,
            dir_entry,
            dir_list,
            audio_open,
            audio_write,
            audio_space,
            audio_volume,
            audio_close,
            dir_list_long: dir_list,
            ui,
            dir_each,
            file_write,
            file_remove,
            dir_make,
            display_direct,
            display_direct_end,
            camera_open,
            camera_frame,
            camera_close,
            radio_open,
            radio_start,
            radio_status,
            radio_close,
            radio_volume,
            bt_send,
            bt_send_status,
            bt_send_cancel,
            input_name,
            input_select,
            input_open,
            input_key,
            input_state,
            mic_open,
            mic_read,
            mic_gain,
            mic_close,
            file_append,
            file_patch,
            file_rename,
            card_space,
            picture_load,
            film_frame,
            system_volume,
            camera_film,
            net_get,
            net_poll,
            net_stop,
            net_step,
            language,
            file_move,
            package_install,
            net_picture,
            synth_open,
            synth_close,
            synth_play,
            synth_send,
            synth_volume,
            synth_seek,
            synth_position,
            synth_render,
            mixer_level,
            secure_open,
            secure_send,
            secure_recv,
            secret_seal,
            secret_open,
        }))
    }

    struct VecRom(Vec<u8>);
    impl RomSource for VecRom {
        fn read(&mut self, offset: usize, dst: &mut [u8]) -> bool {
            let n = dst.len().min(self.0.len().saturating_sub(offset));
            dst[..n].copy_from_slice(&self.0[offset..offset + n]);
            dst[n..].fill(0xff);
            true
        }
    }

    fn boot() -> &'static mut Gb {
        boot_cart(0, 0)
    }

    fn boot_cart(kind: u8, ram: u8) -> &'static mut Gb {
        // 32 KB cartridge whose program scribbles over memory: loop: inc (hl); inc hl; jr loop
        let mut r = vec![0u8; 0x8000];
        r[0x147] = kind;
        r[0x149] = ram;
        r[0x100..0x104].copy_from_slice(&[0x34, 0x23, 0x18, 0xfc]);
        let mut sum = 0u8;
        for &b in &r[0x134..0x14d] {
            sum = sum.wrapping_sub(b).wrapping_sub(1);
        }
        r[0x14d] = sum;
        let len = r.len();
        let src: &'static mut VecRom = Box::leak(Box::new(VecRom(r)));
        let slot: &'static mut MaybeUninit<Gb> = Box::leak(Box::<Gb>::new_uninit());
        Gb::init(slot, src, len).unwrap()
    }

    fn fingerprint(g: &mut Gb) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for a in 0x8000u16..=0xfdff {
            h = (h ^ g.debug_peek(a) as u64).wrapping_mul(0x100000001b3);
        }
        // (the picture is not part of a state: the next frame draws it again)
        h
    }

    #[test]
    fn slots_are_written_listed_loaded_and_refused_when_empty() {
        let sys = unsafe { Sys::<'static>::from_raw(api()) }.unwrap();
        let g = boot();
        let spath = "/saves/TEST123.SAV";
        for _ in 0..30 {
            g.run_frame(true);
        }
        assert!(save_state(&sys, None, g, spath, 2));
        let file = FILES.with(|f| f.borrow().get("/saves/TEST123.ST2").cloned()).expect("state file written");
        assert_eq!(&file[..4], b"GBS1");
        // the slot list sees slot 2 only
        let slots = menus::peek_slots(&sys, spath);
        assert!(slots[2].is_some() && slots[1].is_none() && slots[0].is_none() && slots[4].is_none());
        assert_eq!(slots[2].unwrap().frames, 30);
        // go on, then go back
        let want = fingerprint(g);
        for _ in 0..25 {
            g.run_frame(true);
        }
        assert_ne!(fingerprint(g), want);
        assert!(load_state(&sys, g, spath, 2));
        assert_eq!(fingerprint(g), want);
        // an empty slot and a damaged file change nothing
        let again = fingerprint(g);
        assert!(!load_state(&sys, g, spath, 3));
        FILES.with(|f| f.borrow_mut().get_mut("/saves/TEST123.ST2").unwrap()[100] ^= 1);
        assert!(!load_state(&sys, g, spath, 2));
        assert_eq!(fingerprint(g), again);
        // the machine still runs afterwards (ROM banks are back in the cache)
        g.run_frame(true);
    }

    #[test]
    fn battery_saves_go_straight_from_and_to_the_cartridge_ram() {
        let sys = unsafe { Sys::<'static>::from_raw(api()) }.unwrap();
        // MBC1 + RAM + battery, 8 KB
        let g = boot_cart(0x03, 2);
        g.ram_mut()[5] = 0x42;
        g.ram_mut()[0x1fff] = 0x99;
        assert!(write_save(&sys, g, "/saves/BAT.SAV"));
        assert_eq!(FILES.with(|f| f.borrow().get("/saves/BAT.SAV").map(|d| d.len())), Some(0x2000));
        let h = boot_cart(0x03, 2);
        read_save(&sys, h, "/saves/BAT.SAV");
        assert_eq!((h.ram()[5], h.ram()[0x1fff]), (0x42, 0x99));
        // MBC3 + RAM + battery + timer: RAM and the 5 clock bytes in one file
        let g = boot_cart(0x10, 2);
        g.ram_mut()[7] = 0x77;
        assert!(write_save(&sys, g, "/saves/CLK.SAV"));
        assert_eq!(FILES.with(|f| f.borrow().get("/saves/CLK.SAV").map(|d| d.len())), Some(0x2005));
        let h = boot_cart(0x10, 2);
        read_save(&sys, h, "/saves/CLK.SAV");
        assert_eq!(h.ram()[7], 0x77);
        // no battery: nothing is written
        let g = boot_cart(0x02, 2);
        assert!(write_save(&sys, g, "/saves/NO.SAV") && FILES.with(|f| !f.borrow().contains_key("/saves/NO.SAV")));
    }

    #[test]
    fn state_paths_follow_the_battery_save_name() {
        let mut p = [0u8; 24];
        let n = state_path("/saves/POKEM1A2.SAV", 4, &mut p);
        assert_eq!(core::str::from_utf8(&p[..n]).unwrap(), "/saves/POKEM1A2.ST4");
    }

    #[test]
    fn settings_file_round_trips_through_the_card() {
        let sys = unsafe { Sys::<'static>::from_raw(api()) }.unwrap();
        let mut c = Cfg::new();
        c.palette = 4;
        c.set_fav("Zelda.gbc", true);
        store_cfg(&sys, &c);
        let d = load_cfg(&sys);
        assert!(d.palette == 4 && d.is_fav("Zelda.gbc"));
    }
}
