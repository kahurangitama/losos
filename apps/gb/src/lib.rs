//! Game Boy / Game Boy Color emulator app. Lists `/roms/*.gb` and `*.gbc`, pages ROM banks from the SD card while
//! playing, keeps cartridge RAM in `/saves/<NAME>.SAV`.
//! Controls: arrows or 2/4/6/8 = d-pad, OK/5/3 = A, 0/1 = B, Soft-L/9 = Start, Soft-R/7 = Select,
//! `#` = switch between 1.5x and 1x, `*` or End = back to the list.
#![cfg_attr(not(test), no_std)]

use core::mem::MaybeUninit;
use sc_gb::{pad, Gb, RomError, RomSource, RAM_MAX, SCREEN_H, SCREEN_W};
use sc_sdk::*;

const MAX_ROMS: usize = 64;
const NAME_MAX: usize = 48;
const OUT_W: usize = 240;
const OUT_H: usize = 216;
/// Output sample rate (one of the OS-guaranteed `AUDIO_RATES`): ~369 samples per frame.
const AUDIO_RATE: u32 = 22_050;
/// 59.7275 Hz.
const FRAME_US: u64 = 16_743;

static mut GB: MaybeUninit<Gb> = MaybeUninit::uninit();
static mut SD: MaybeUninit<SdRom> = MaybeUninit::uninit();
static mut SAVE: [u8; RAM_MAX + 8] = [0; RAM_MAX + 8];
/// Word-aligned so the scaler can write two pixels at a time.
#[repr(C, align(4))]
struct View([u16; OUT_W * OUT_H]);
static mut VIEW: View = View([0; OUT_W * OUT_H]);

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

fn clear(sys: &Sys, title: &str) {
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, BG);
    sys.text(8, 8, title, FG, BG);
}

const ROWS: usize = 16;

fn draw_list(sys: &Sys, l: &RomList, sel: usize, top: usize) {
    clear(sys, "Game Boy - choose a game");
    if l.count == 0 {
        sys.text(8, 40, "No .gb/.gbc in /roms", ERR, BG);
        sys.text(8, 64, "Copy ROMs to /roms", DIM, BG);
        sys.text(8, 80, "on the SD card", DIM, BG);
    }
    let w = sys.screen().width;
    for row in 0..ROWS {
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

/// 160x144 -> 240x216 (3 output pixels per 2 source pixels, the middle one blended), both directions.
fn scale_1_5(src: &[u16; SCREEN_W * SCREEN_H], dst: &mut [u16; OUT_W * OUT_H]) {
    debug_assert!(src.as_ptr() as usize % 4 == 0 && dst.as_ptr() as usize % 4 == 0);
    let s = src.as_ptr() as *const u32;
    let d = dst.as_mut_ptr() as *mut u32;
    const SW: usize = SCREEN_W / 2; // words per source row
    const DW: usize = OUT_W / 2; // words per output row
    // SAFETY: `src` (Frame) and `dst` (View) are 4-byte aligned; every index stays inside the 144 / 216 rows.
    unsafe {
        for by in 0..SCREEN_H / 2 {
            let s0 = s.add(2 * by * SW);
            let s1 = s0.add(SW);
            let d0 = d.add(3 * by * DW);
            let d1 = d0.add(DW);
            let d2 = d1.add(DW);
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

fn write_save(sys: &Sys, gb: &Gb, path: &str) -> bool {
    let n = gb.save_len();
    if n == 0 {
        return true;
    }
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(SAVE) };
    if gb.save_data(buf) == 0 {
        return false;
    }
    sys.make_dir("/saves");
    sys.write_file(path, &buf[..n])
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

enum Stop {
    Back,
    Error(&'static str),
}

fn open_and_play(sys: &Sys<'static>, name: &str, size: u32) -> Result<(), &'static str> {
    let sd: &'static mut SdRom = unsafe { (*core::ptr::addr_of_mut!(SD)).write(SdRom { sys: *sys, path: [0; 6 + NAME_MAX], plen: 0 }) };
    sd.path[..6].copy_from_slice(b"/roms/");
    sd.path[6..6 + name.len()].copy_from_slice(name.as_bytes());
    sd.plen = 6 + name.len();
    clear(sys, "Loading...");
    sys.text(8, 32, name, DIM, BG);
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
    let want = gb.save_len();
    if want > 0 {
        let buf = unsafe { &mut *core::ptr::addr_of_mut!(SAVE) };
        if let Some(n) = sys.read_file(spath, 0, &mut buf[..want]) {
            gb.load_save(&buf[..n]);
        }
    }
    let r = play(sys, gb, spath);
    sys.audio_close();
    let saved = write_save(sys, gb, spath);
    match r {
        Stop::Error(e) => Err(e),
        Stop::Back if !saved => Err("Could not write the save file"),
        Stop::Back => Ok(()),
    }
}

fn play(sys: &Sys, gb: &mut Gb, spath: &str) -> Stop {
    let audio = sys.audio_open(AUDIO_RATE);
    if audio {
        gb.audio_start(AUDIO_RATE);
    }
    let view = unsafe { &mut (*core::ptr::addr_of_mut!(VIEW)).0 };
    let scr = sys.screen();
    let mut big = true;
    let mut redraw_bg = true;
    let start = sys.millis();
    let now_us = |sys: &Sys| sys.millis().wrapping_sub(start) as u64 * 1000;
    let mut next = now_us(sys);
    let mut held: u32 = 0;
    let mut skipped = 0u32;
    let (mut fps_t, mut fps_n) = (sys.millis(), 0u32);
    let (mut emu_ms, mut blit_ms) = (0u32, 0u32);
    let mut save_due: Option<u32> = None;
    let mut bench_mark = 0u32;
    // bench only: where the time outside run_frame/blit goes (input poll and display flush, the rest)
    let (mut poll_ms, mut poll_n) = (0u32, 0u32);
    let ys = scr.height.saturating_sub(16);

    loop {
        // input + display flush
        let tp = sys.millis();
        let mut ev = sys.poll_event(0);
        while let Some(e) = ev {
            match e.kind {
                EV_KEY_DOWN if e.key == key::STAR => return Stop::Back,
                EV_KEY_DOWN if e.key == key::POUND => {
                    big = !big;
                    redraw_bg = true;
                }
                EV_KEY_DOWN if e.key < 32 => held |= 1 << e.key,
                EV_KEY_UP if e.key < 32 => held &= !(1 << e.key),
                EV_QUIT => return Stop::Back,
                _ => {}
            }
            ev = sys.poll_event(0);
        }
        if cfg!(feature = "bench") {
            poll_ms += sys.millis().wrapping_sub(tp);
            poll_n += 1;
        }
        gb.pad = pad_mask(held);
        if cfg!(feature = "bench") {
            gb.pad = bench_pad(gb.frame_count());
        }
        if redraw_bg {
            sys.fill_rect(0, 0, scr.width, scr.height, rgb(0, 0, 0));
            redraw_bg = false;
        }

        let now = now_us(sys);
        let lag = now.saturating_sub(next);
        let render = cfg!(feature = "bench") || lag < FRAME_US * 2 || skipped >= 3;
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
        if render {
            skipped = 0;
            if big {
                scale_1_5(&gb.fb.0, view);
                sys.blit(0, 20, OUT_W as u16, OUT_H as u16, &view[..]);
            } else {
                let x = (scr.width as usize - SCREEN_W) / 2;
                sys.blit(x as u16, 88, SCREEN_W as u16, SCREEN_H as u16, &gb.fb.0);
            }
            blit_ms += sys.millis().wrapping_sub(t1);
            fps_n += 1;
        } else {
            skipped += 1;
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
        next += FRAME_US;
        let now = now_us(sys);
        if now > next + FRAME_US * 8 {
            next = now;
        }
        // frames per second readout under the picture
        let t = sys.millis();
        if t.wrapping_sub(fps_t) >= 1000 {
            let el = t.wrapping_sub(fps_t);
            let n = fps_n.max(1);
            let mut b = [0u8; 10];
            sys.fill_rect(0, ys, 240, 16, BG);
            let mut x = 8;
            let s = fmt_u32(fps_n * 1000 / el, &mut b);
            sys.text(x, ys, s, DIM, BG);
            x += s.len() as u16 * 8;
            sys.text(x, ys, "fps e", DIM, BG);
            x += 5 * 8;
            let s = fmt_u32(emu_ms / n, &mut b);
            sys.text(x, ys, s, DIM, BG);
            x += s.len() as u16 * 8;
            sys.text(x, ys, " b", DIM, BG);
            x += 16;
            let s = fmt_u32(blit_ms / n, &mut b);
            sys.text(x, ys, s, DIM, BG);
            emu_ms = 0;
            blit_ms = 0;
            fps_t = t;
            fps_n = 0;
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
                    match e.kind {
                        EV_KEY_DOWN if e.key == key::STAR => return Stop::Back,
                        EV_KEY_DOWN if e.key == key::POUND => {
                            big = !big;
                            redraw_bg = true;
                        }
                        EV_KEY_DOWN if e.key < 32 => held |= 1 << e.key,
                        EV_KEY_UP if e.key < 32 => held &= !(1 << e.key),
                        EV_QUIT => return Stop::Back,
                        _ => {}
                    }
                }
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::<'static>::from_raw(api) }) else { return -1 };
    if !sys.has_extended_api() {
        message(&sys, "OS too old", "needs blit/dir_entry");
        return 1;
    }
    let mut list = scan(&sys);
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
                if let Err(t) = open_and_play(&sys, list.name(sel), list.sizes[sel]) {
                    message(&sys, t, "");
                }
                list = scan(&sys);
                sel = sel.min(list.count.saturating_sub(1));
            }
            key::SOFT_R => {
                list = scan(&sys);
                sel = 0;
                top = 0;
            }
            _ => continue,
        }
        if sel < top {
            top = sel;
        }
        if sel >= top + ROWS {
            top = sel + 1 - ROWS;
        }
        draw_list(&sys, &list, sel, top);
    }
    0
}
