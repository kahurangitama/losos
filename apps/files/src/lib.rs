//! File browser for the SD card: folders, sizes, hex viewer. Read-only (files are changed from a PC).
//! On firmware with the widget toolkit the UI is in `modern.rs`; the code here is the fallback for firmware without it.
//! Keys: Up/Down select, OK open, Left/Soft-R parent folder, End exit. Viewer: Up/Down line, Left/Right page.
#![cfg_attr(not(test), no_std)]

use sc_sdk::*;

mod modern;
#[path = "../../music/src/text.rs"]
#[allow(dead_code)]
mod text;

const MAX: usize = 128;
const NAME: usize = 13;
const PATH_MAX: usize = 96;
const ROWS: usize = 17;

const BG: u16 = rgb(16, 16, 32);
const FG: u16 = rgb(255, 255, 255);
const DIM: u16 = rgb(150, 160, 190);
const SEL: u16 = rgb(40, 80, 160);
const DIR: u16 = rgb(255, 215, 90);

struct Entries {
    names: [[u8; NAME]; MAX],
    lens: [u8; MAX],
    sizes: [u32; MAX],
    dirs: [bool; MAX],
    count: usize,
    truncated: bool,
}

impl Entries {
    const fn new() -> Self {
        Entries { names: [[0; NAME]; MAX], lens: [0; MAX], sizes: [0; MAX], dirs: [false; MAX], count: 0, truncated: false }
    }
    fn name(&self, i: usize) -> &str {
        core::str::from_utf8(&self.names[i][..self.lens[i] as usize]).unwrap_or("?")
    }
}

struct Path {
    buf: [u8; PATH_MAX],
    len: usize,
}

impl Path {
    fn root() -> Self {
        let mut buf = [0; PATH_MAX];
        buf[0] = b'/';
        Path { buf, len: 1 }
    }
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("/")
    }
    fn push(&mut self, name: &str) -> bool {
        let sep = (self.len > 1) as usize;
        if self.len + sep + name.len() > PATH_MAX {
            return false;
        }
        if sep == 1 {
            self.buf[self.len] = b'/';
        }
        self.buf[self.len + sep..self.len + sep + name.len()].copy_from_slice(name.as_bytes());
        self.len += sep + name.len();
        true
    }
    fn pop(&mut self) -> bool {
        if self.len <= 1 {
            return false;
        }
        while self.len > 1 && self.buf[self.len - 1] != b'/' {
            self.len -= 1;
        }
        if self.len > 1 {
            self.len -= 1;
        }
        true
    }
}

/// Fill `e` with the entries of `dir`: folders first, then files.
fn scan(sys: &Sys, dir: &str, e: &mut Entries) {
    e.count = 0;
    e.truncated = false;
    for want_dir in [true, false] {
        let mut idx = 0;
        let mut name = [0u8; NAME];
        while let Some((n, size, is_dir)) = sys.dir_list(dir, idx, &mut name) {
            idx += 1;
            if is_dir != want_dir {
                continue;
            }
            if e.count == MAX {
                e.truncated = true;
                return;
            }
            let n = n.min(NAME);
            e.names[e.count][..n].copy_from_slice(&name[..n]);
            e.lens[e.count] = n as u8;
            e.sizes[e.count] = size;
            e.dirs[e.count] = is_dir;
            e.count += 1;
            if idx > 2000 {
                return;
            }
        }
    }
}

fn fmt_size(size: u32, out: &mut [u8; 12]) -> &str {
    let mut tmp = [0u8; 10];
    let mut n = 0;
    let mut put = |s: &str, out: &mut [u8; 12]| {
        out[n..n + s.len()].copy_from_slice(s.as_bytes());
        n += s.len();
    };
    if size < 1024 {
        put(fmt_u32(size, &mut tmp), out);
        put("B", out);
    } else if size < 1024 * 1024 {
        put(fmt_u32(size / 1024, &mut tmp), out);
        put("K", out);
    } else {
        put(fmt_u32(size >> 20, &mut tmp), out);
        put(".", out);
        put(fmt_u32(((size & 0xfffff) as u64 * 10 >> 20) as u32, &mut tmp), out);
        put("M", out);
    }
    core::str::from_utf8(&out[..n]).unwrap_or("")
}

fn draw_list(sys: &Sys, path: &Path, e: &Entries, sel: usize, top: usize) {
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, BG);
    sys.text(4, 8, path.as_str(), FG, BG);
    if e.count == 0 {
        sys.text(8, 40, "(empty)", DIM, BG);
    }
    for row in 0..ROWS {
        let i = top + row;
        if i >= e.count {
            break;
        }
        let y = 28 + row as u16 * 16;
        let bg = if i == sel { SEL } else { BG };
        sys.fill_rect(0, y, s.width, 16, bg);
        if e.dirs[i] {
            sys.text(4, y, "/", DIR, bg);
            sys.text(12, y, e.name(i), DIR, bg);
        } else {
            sys.text(12, y, e.name(i), FG, bg);
            let mut b = [0u8; 12];
            let t = fmt_size(e.sizes[i], &mut b);
            sys.text(s.width - 4 - t.len() as u16 * 8, y, t, DIM, bg);
        }
    }
    let mut b = [0u8; 10];
    let n = fmt_u32(e.count as u32, &mut b);
    sys.text(4, s.height - 16, n, DIM, BG);
    sys.text(4 + n.len() as u16 * 8, s.height - 16, if e.truncated { "+ items" } else { " items" }, DIM, BG);
    sys.text(s.width - 8 * 11, s.height - 16, "OK open", DIM, BG);
}

fn hex(b: u8, out: &mut [u8]) {
    const H: &[u8; 16] = b"0123456789ABCDEF";
    out[0] = H[(b >> 4) as usize];
    out[1] = H[(b & 15) as usize];
}

const PER_ROW: usize = 6;

/// Hex/ASCII viewer. Returns false when the OS asked to quit.
fn view(sys: &Sys, path: &Path, name: &str, size: u32) -> bool {
    let mut full = [0u8; PATH_MAX + NAME + 1];
    let mut p = Path { buf: [0; PATH_MAX], len: path.len };
    p.buf[..path.len].copy_from_slice(&path.buf[..path.len]);
    if !p.push(name) {
        return true;
    }
    full[..p.len].copy_from_slice(&p.buf[..p.len]);
    let fpath = core::str::from_utf8(&full[..p.len]).unwrap_or("/");
    let rows_total = (size as usize).div_ceil(PER_ROW);
    let mut top = 0usize;
    let s = sys.screen();
    loop {
        sys.fill_rect(0, 0, s.width, s.height, BG);
        sys.text(4, 8, name, FG, BG);
        let mut buf = [0u8; PER_ROW * ROWS];
        let off = (top * PER_ROW) as u32;
        let got = sys.read_file(fpath, off, &mut buf).unwrap_or(0);
        for r in 0..ROWS {
            let base = r * PER_ROW;
            if base >= got {
                break;
            }
            let y = 28 + r as u16 * 16;
            let mut line = [b' '; 5 + PER_ROW * 3 + PER_ROW];
            let a = off as usize + base;
            hex((a >> 8) as u8, &mut line[0..2]);
            hex(a as u8, &mut line[2..4]);
            for c in 0..PER_ROW.min(got - base) {
                let v = buf[base + c];
                hex(v, &mut line[5 + c * 3..]);
                line[5 + PER_ROW * 3 + c] = if (0x20..0x7f).contains(&v) { v } else { b'.' };
            }
            sys.text(0, y, core::str::from_utf8(&line).unwrap_or(""), FG, BG);
        }
        let mut b = [0u8; 10];
        let n = fmt_u32(size, &mut b);
        sys.text(4, s.height - 16, n, DIM, BG);
        sys.text(4 + n.len() as u16 * 8, s.height - 16, " bytes", DIM, BG);
        loop {
            let Some(ev) = sys.poll_event(u32::MAX) else { return true };
            match (ev.kind, ev.key) {
                (EV_QUIT, _) => return false,
                (EV_KEY_DOWN, key::UP) if top > 0 => top -= 1,
                (EV_KEY_DOWN, key::DOWN) if top + 1 < rows_total => top += 1,
                (EV_KEY_DOWN, key::LEFT) if top > 0 => top = top.saturating_sub(ROWS),
                (EV_KEY_DOWN, key::RIGHT) if top + ROWS < rows_total => top += ROWS,
                (EV_KEY_DOWN, key::SOFT_R) | (EV_KEY_DOWN, key::OK) | (EV_KEY_DOWN, key::END) => return true,
                _ => continue,
            }
            break;
        }
    }
}

static mut ENTRIES: Entries = Entries::new();

#[cfg_attr(target_os = "none", no_mangle)]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    if let Some(ui) = sys.ui() {
        return modern::run(&sys, ui);
    }
    if !sys.has_extended_api() {
        sys.text(8, 8, "OS too old", FG, BG);
        return 1;
    }
    let e = unsafe { &mut *core::ptr::addr_of_mut!(ENTRIES) };
    let mut path = Path::root();
    scan(&sys, path.as_str(), e);
    let (mut sel, mut top) = (0usize, 0usize);
    // remembered selection per level so that going up returns to the folder we came from
    draw_list(&sys, &path, e, sel, top);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        match ev.kind {
            EV_QUIT => break,
            EV_KEY_DOWN => {}
            _ => continue,
        }
        let mut rescan = false;
        match ev.key {
            key::UP if sel > 0 => sel -= 1,
            key::DOWN if sel + 1 < e.count => sel += 1,
            key::END => break,
            key::OK | key::RIGHT if e.count > 0 => {
                if e.dirs[sel] {
                    let mut nm = [0u8; NAME];
                    let l = e.lens[sel] as usize;
                    nm[..l].copy_from_slice(&e.names[sel][..l]);
                    if path.push(core::str::from_utf8(&nm[..l]).unwrap_or("")) {
                        rescan = true;
                    }
                } else if ev.key == key::OK {
                    let mut nm = [0u8; NAME];
                    let l = e.lens[sel] as usize;
                    nm[..l].copy_from_slice(&e.names[sel][..l]);
                    if !view(&sys, &path, core::str::from_utf8(&nm[..l]).unwrap_or(""), e.sizes[sel]) {
                        break;
                    }
                }
            }
            key::LEFT | key::SOFT_R => {
                if path.pop() {
                    rescan = true;
                }
            }
            _ => continue,
        }
        if rescan {
            scan(&sys, path.as_str(), e);
            sel = 0;
            top = 0;
        }
        if sel < top {
            top = sel;
        }
        if sel >= top + ROWS {
            top = sel + 1 - ROWS;
        }
        draw_list(&sys, &path, e, sel, top);
    }
    0
}
