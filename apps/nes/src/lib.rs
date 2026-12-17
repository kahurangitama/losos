//! NES emulator app. Lists `/roms/*.NES`, loads the chosen ROM into RAM and runs it.
//! Controls: arrows or 2/4/6/8 = d-pad, OK/5/3 = A, 0/1 = B, Soft-L/9 = Start, Soft-R/7 = Select,
//! `*` or End = back to the list.
#![cfg_attr(not(test), no_std)]

use core::mem::MaybeUninit;
use sc_nes::{pad, Nes, RomError, SCREEN_H, SCREEN_W};
use sc_sdk::*;

/// Largest ROM we can hold (the app arena is 1 MiB: image + bss).
const ROM_MAX: usize = 640 * 1024;
const MAX_ROMS: usize = 64;
const NAME_MAX: usize = 16;
const VIEW_Y: u16 = 40;
/// Output sample rate (one of the OS-guaranteed `AUDIO_RATES`): ~368 samples per NTSC frame.
const AUDIO_RATE: u32 = 22_050;

static mut ROM: [u8; ROM_MAX] = [0; ROM_MAX];
static mut NES: MaybeUninit<Nes> = MaybeUninit::uninit();

const BG: u16 = rgb(16, 16, 32);
const FG: u16 = rgb(255, 255, 255);
const DIM: u16 = rgb(150, 160, 190);
const SEL: u16 = rgb(40, 80, 160);
const ERR: u16 = rgb(255, 120, 120);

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
}

fn scan(sys: &Sys) -> RomList {
    let mut l = RomList { names: [[0; NAME_MAX]; MAX_ROMS], lens: [0; MAX_ROMS], sizes: [0; MAX_ROMS], count: 0 };
    let mut buf = [0u8; NAME_MAX];
    let mut idx = 0;
    while let Some((n, size)) = sys.dir_entry("/roms", idx, &mut buf) {
        idx += 1;
        let n = n.min(NAME_MAX);
        if n >= 4 && buf[n - 4..n].eq_ignore_ascii_case(b".nes") && l.count < MAX_ROMS {
            l.names[l.count][..n].copy_from_slice(&buf[..n]);
            l.lens[l.count] = n as u8;
            l.sizes[l.count] = size;
            l.count += 1;
        }
        if idx > 512 {
            break;
        }
    }
    l
}

fn clear(sys: &Sys, title: &str) {
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, BG);
    sys.text(8, 8, title, FG, BG);
}

const ROWS: usize = 16;

fn draw_list(sys: &Sys, l: &RomList, sel: usize, top: usize) {
    clear(sys, "NES - choose a game");
    if l.count == 0 {
        sys.text(8, 40, "No .NES files in /roms", ERR, BG);
        sys.text(8, 64, "Copy ROMs (8.3 names)", DIM, BG);
        sys.text(8, 80, "to /roms on the SD card", DIM, BG);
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
        sys.text(8, y, l.name(i), FG, bg);
        let mut nb = [0u8; 10];
        let kb = fmt_u32(l.sizes[i] / 1024, &mut nb);
        let x = w - 8 - (kb.len() as u16 + 1) * 8;
        sys.text(x, y, kb, DIM, bg);
        sys.text(x + kb.len() as u16 * 8, y, "K", DIM, bg);
    }
    sys.text(8, sys.screen().height - 16, "OK play  End exit", DIM, BG);
}

fn message(sys: &Sys, line1: &str, line2: &str) {
    clear(sys, "NES");
    sys.text(8, 40, line1, ERR, BG);
    sys.text(8, 64, line2, DIM, BG);
    sys.text(8, 120, "Press any key", DIM, BG);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_KEY_DOWN || ev.kind == EV_QUIT {
            break;
        }
    }
}

/// Load `/roms/<name>` into ROM. Returns the length or an error text.
fn load(sys: &Sys, name: &str, size: u32) -> Result<usize, &'static str> {
    if size as usize > ROM_MAX {
        return Err("ROM too large (max 640K)");
    }
    let mut path = [0u8; 6 + NAME_MAX];
    path[..6].copy_from_slice(b"/roms/");
    path[6..6 + name.len()].copy_from_slice(name.as_bytes());
    let path = core::str::from_utf8(&path[..6 + name.len()]).unwrap();
    clear(sys, "Loading...");
    sys.text(8, 32, name, DIM, BG);
    let rom = unsafe { &mut *core::ptr::addr_of_mut!(ROM) };
    let total = size as usize;
    let mut off = 0usize;
    const CHUNK: usize = 16 * 1024;
    while off < total {
        let n = CHUNK.min(total - off);
        match sys.read_file(path, off as u32, &mut rom[off..off + n]) {
            Some(r) if r > 0 => off += r,
            _ => return Err("SD read failed"),
        }
        let w = (200 * off / total) as u16;
        sys.fill_rect(20, 60, 200, 10, DIM);
        sys.fill_rect(20, 60, w, 10, FG);
    }
    Ok(total)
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

/// Hand the samples the APU produced during the last frame to the OS. What the queue cannot take is dropped:
/// the frame pacing keeps us at real time, so a full queue only means we briefly ran ahead.
fn pump_audio(sys: &Sys, nes: &mut Nes) {
    let mut buf = [0i16; 512];
    loop {
        let n = nes.audio_read(&mut buf);
        if n > 0 {
            sys.audio_write(&buf[..n]);
        }
        if n < buf.len() {
            break;
        }
    }
}

/// Run the loaded ROM until the user leaves. Returns false if the OS asked the app to quit.
fn play(sys: &Sys, rom_len: usize) -> Result<bool, RomError> {
    let r = play_rom(sys, rom_len);
    sys.audio_close(); // the OS does this too when we return; be explicit for the list screen
    r
}

fn play_rom(sys: &Sys, rom_len: usize) -> Result<bool, RomError> {
    let rom: &'static [u8] = unsafe { core::slice::from_raw_parts(core::ptr::addr_of!(ROM) as *const u8, rom_len) };
    let slot: &'static mut MaybeUninit<Nes> = unsafe { &mut *core::ptr::addr_of_mut!(NES) };
    let nes = Nes::init(slot, rom)?;
    // No audio hardware (or driver) is fine: the game just runs silently.
    let audio = sys.audio_open(AUDIO_RATE);
    if audio {
        nes.audio_start(AUDIO_RATE);
    }
    sys.fill_rect(0, 0, sys.screen().width, sys.screen().height, rgb(0, 0, 0));

    let frame_us: u64 = if nes.is_pal() { 19_997 } else { 16_639 };
    let start = sys.millis();
    let now_us = |sys: &Sys| sys.millis().wrapping_sub(start) as u64 * 1000;
    let mut next = now_us(sys);
    let mut held: u32 = 0;
    let mut skipped = 0u32;
    let (mut fps_t, mut fps_n) = (sys.millis(), 0u32);
    let (mut emu_ms, mut blit_ms) = (0u32, 0u32);
    let ys = sys.screen().height.saturating_sub(24);

    loop {
        // input + display flush
        let mut ev = sys.poll_event(0);
        let mut leave = None;
        loop {
            match ev {
                Some(e) => match e.kind {
                    EV_KEY_DOWN if e.key == key::STAR => leave = Some(true),
                    EV_KEY_DOWN if e.key < 32 => held |= 1 << e.key,
                    EV_KEY_UP if e.key < 32 => held &= !(1 << e.key),
                    EV_QUIT => leave = Some(true),
                    _ => {}
                },
                None => break,
            }
            ev = sys.poll_event(0);
        }
        if leave.is_some() {
            return Ok(true);
        }
        nes.pad[0] = pad_mask(held);

        let now = now_us(sys);
        let lag = now.saturating_sub(next);
        let render = cfg!(feature = "bench") || lag < frame_us * 2 || skipped >= 3;
        let t0 = sys.millis();
        nes.run_frame(render);
        if audio {
            pump_audio(sys, nes);
        }
        let t1 = sys.millis();
        emu_ms += t1.wrapping_sub(t0);
        if render {
            skipped = 0;
            sys.blit(0, VIEW_Y, SCREEN_W as u16, SCREEN_H as u16, &nes.fb);
            blit_ms += sys.millis().wrapping_sub(t1);
            fps_n += 1;
        } else {
            skipped += 1;
        }
        next += frame_us;
        let now = now_us(sys);
        if now > next + frame_us * 8 {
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
                // total frames / elapsed ms since the game started (for instruction-count measurements)
                let (mut b1, mut b2) = ([0u8; 10], [0u8; 10]);
                let f = fmt_u32(nes.frame_count(), &mut b1);
                sys.fill_rect(150, ys, 90, 16, BG);
                sys.text(150, ys, f, DIM, BG);
                let ms = fmt_u32(t.wrapping_sub(start), &mut b2);
                sys.text(150 + (f.len() as u16 + 1) * 8, ys, ms, DIM, BG);
            }
        }
        // wait out the rest of the frame (keys still handled at the top of the loop)
        let now = now_us(sys);
        if next > now && !cfg!(feature = "bench") {
            let wait = ((next - now) / 1000) as u32;
            if wait > 0 {
                if let Some(e) = sys.poll_event(wait) {
                    match e.kind {
                        EV_KEY_DOWN if e.key == key::STAR => return Ok(true),
                        EV_KEY_DOWN if e.key < 32 => held |= 1 << e.key,
                        EV_KEY_UP if e.key < 32 => held &= !(1 << e.key),
                        EV_QUIT => return Ok(true),
                        _ => {}
                    }
                }
            }
        }
    }
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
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
                let name = list.name(sel);
                match load(&sys, name, list.sizes[sel]) {
                    Ok(len) => match play(&sys, len) {
                        Ok(_) => {}
                        Err(e) => {
                            let t = match e {
                                RomError::BadMagic => "Not an iNES file",
                                RomError::Truncated => "ROM is truncated",
                                RomError::Unsupported(_) => "Mapper not supported",
                            };
                            message(&sys, t, "");
                        }
                    },
                    Err(t) => message(&sys, t, ""),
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
