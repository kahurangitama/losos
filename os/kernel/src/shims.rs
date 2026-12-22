//! `extern "C"` System API entry points. Generic over the hardware so only the drivers
//! the board actually uses are monomorphised into the firmware.
use crate::System;
use core::ffi::c_void;
use sc_abi::{Event, ScreenInfo, SysApi, ABI_VERSION, EV_NONE};
use sc_hal::{Display, Keypad, Platform, Storage};

type Sys<D, K, S, P> = System<D, K, S, P>;

/// SAFETY (all shims): `ctx` is the `*mut System` set by `make_api`, valid for the whole app
/// run; the core is single-threaded and no other `&mut System` is live while the app runs.
unsafe fn sys<'a, D, K, S, P>(ctx: *mut c_void) -> &'a mut Sys<D, K, S, P> {
    &mut *(ctx as *mut Sys<D, K, S, P>)
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    pub(crate) fn make_api(&mut self) -> SysApi {
        SysApi {
            abi_version: ABI_VERSION,
            size: core::mem::size_of::<SysApi>() as u16,
            ctx: self as *mut Self as *mut c_void,
            log: log::<D, K, S, P>,
            screen_info: screen_info::<D, K, S, P>,
            fill_rect: fill_rect::<D, K, S, P>,
            draw_text: draw_text::<D, K, S, P>,
            poll_event: poll_event::<D, K, S, P>,
            millis: millis::<D, K, S, P>,
            file_read: file_read::<D, K, S, P>,
            blit: blit::<D, K, S, P>,
            dir_entry: dir_entry::<D, K, S, P>,
            dir_list: dir_list::<D, K, S, P>,
            audio_open: audio_open::<D, K, S, P>,
            audio_write: audio_write::<D, K, S, P>,
            audio_space: audio_space::<D, K, S, P>,
            audio_volume: audio_volume::<D, K, S, P>,
            audio_close: audio_close::<D, K, S, P>,
            dir_list_long: dir_list_long::<D, K, S, P>,
            ui: ui::<D, K, S, P>,
            dir_each: dir_each::<D, K, S, P>,
            file_write: file_write::<D, K, S, P>,
            file_remove: file_remove::<D, K, S, P>,
            dir_make: dir_make::<D, K, S, P>,
            display_direct: display_direct::<D, K, S, P>,
            display_direct_end: display_direct_end::<D, K, S, P>,
            camera_open: camera_open::<D, K, S, P>,
            camera_frame: camera_frame::<D, K, S, P>,
            camera_close: camera_close::<D, K, S, P>,
            radio_open: radio_open::<D, K, S, P>,
            radio_start: radio_start::<D, K, S, P>,
            radio_status: radio_status::<D, K, S, P>,
            radio_close: radio_close::<D, K, S, P>,
            radio_volume: radio_volume::<D, K, S, P>,
            bt_send: bt_send::<D, K, S, P>,
            bt_send_status: bt_send_status::<D, K, S, P>,
            bt_send_cancel: bt_send_cancel::<D, K, S, P>,
        }
    }
}

/// Absolute, and no component climbs up. (`..` inside a name, as in `Wait...mp3`, is fine.)
fn safe_path(p: &str) -> bool {
    p.starts_with('/') && !p.split('/').any(|c| c == "..")
}

extern "C" fn log<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, m: *const u8, len: usize) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let b = unsafe { core::slice::from_raw_parts(m, len) };
    s.platform.log(core::str::from_utf8(b).unwrap_or("<bad utf8>"));
}

extern "C" fn screen_info<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, out: *mut ScreenInfo) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    unsafe {
        *out = ScreenInfo {
            width: s.display.width(),
            height: s.display.height(),
            font_w: sc_gfx::FONT_W as u8,
            font_h: sc_gfx::FONT_H as u8,
        }
    };
}

extern "C" fn fill_rect<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16, c: u16) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    sc_gfx::fill_rect(&mut s.display, x, y, w, h, c);
}

extern "C" fn draw_text<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, x: u16, y: u16, t: *const u8, len: usize, fg: u16, bg: u16) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let b = unsafe { core::slice::from_raw_parts(t, len) };
    sc_gfx::draw_text(&mut s.display, x, y, b, fg, bg);
}

extern "C" fn poll_event<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, ev: *mut Event, timeout_ms: u32) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    match s.next_event(timeout_ms) {
        Some(e) => {
            unsafe { *ev = e };
            1
        }
        None => {
            unsafe { *ev = Event { kind: EV_NONE, key: 0, arg: 0 } };
            0
        }
    }
}

extern "C" fn millis<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) -> u32 {
    unsafe { sys::<D, K, S, P>(ctx) }.platform.millis()
}

extern "C" fn file_read<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, off: u32, buf: *mut u8, blen: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Ok(path) = core::str::from_utf8(unsafe { core::slice::from_raw_parts(path, plen) }) else { return -1 };
    if !safe_path(path) {
        return -1;
    }
    let buf = unsafe { core::slice::from_raw_parts_mut(buf, blen) };
    match s.storage.read(path, off, buf) {
        Ok(n) => n as i32,
        Err(_) => -1,
    }
}

extern "C" fn blit<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16, px: *const u16) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let (dw, dh) = (s.display.width(), s.display.height());
    if px.is_null() || w == 0 || h == 0 || x >= dw || y >= dh {
        return;
    }
    let (cw, ch) = (w.min(dw - x), h.min(dh - y));
    if cw == w {
        // fully inside horizontally: one window, one pixel stream
        s.display.set_window(x, y, x + cw - 1, y + ch - 1);
        s.display.write_pixels(unsafe { core::slice::from_raw_parts(px, w as usize * ch as usize) });
    } else {
        for row in 0..ch {
            s.display.set_window(x, y + row, x + cw - 1, y + row);
            s.display.write_pixels(unsafe { core::slice::from_raw_parts(px.add(row as usize * w as usize), cw as usize) });
        }
    }
}

extern "C" fn dir_entry<D: Display, K: Keypad, S: Storage, P: Platform>(
    ctx: *mut c_void,
    dir: *const u8,
    dlen: usize,
    index: u32,
    name: *mut u8,
    ncap: usize,
    size: *mut u32,
) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Ok(dir) = core::str::from_utf8(unsafe { core::slice::from_raw_parts(dir, dlen) }) else { return -1 };
    if !safe_path(dir) {
        return -1;
    }
    let mut n = 0u32;
    let mut found: i32 = -1;
    let r = s.storage.list(dir, &mut |fname, fsize| {
        if found >= 0 {
            return;
        }
        if n == index {
            let b = fname.as_bytes();
            let l = b.len().min(ncap);
            unsafe {
                core::ptr::copy_nonoverlapping(b.as_ptr(), name, l);
                if !size.is_null() {
                    *size = fsize;
                }
            }
            found = l as i32;
        }
        n += 1;
    });
    if r.is_err() {
        -1
    } else {
        found
    }
}

extern "C" fn dir_list<D: Display, K: Keypad, S: Storage, P: Platform>(
    ctx: *mut c_void,
    dir: *const u8,
    dlen: usize,
    index: u32,
    name: *mut u8,
    ncap: usize,
    size: *mut u32,
    flags: *mut u32,
) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Ok(dir) = core::str::from_utf8(unsafe { core::slice::from_raw_parts(dir, dlen) }) else { return -1 };
    if !safe_path(dir) {
        return -1;
    }
    let mut n = 0u32;
    let mut found: i32 = -1;
    let r = s.storage.list_ex(dir, &mut |fname, fsize, is_dir| {
        if found >= 0 {
            return;
        }
        if n == index {
            let b = fname.as_bytes();
            let l = b.len().min(ncap);
            unsafe {
                core::ptr::copy_nonoverlapping(b.as_ptr(), name, l);
                if !size.is_null() {
                    *size = fsize;
                }
                if !flags.is_null() {
                    *flags = is_dir as u32;
                }
            }
            found = l as i32;
        }
        n += 1;
    });
    if r.is_err() {
        -1
    } else {
        found
    }
}

extern "C" fn dir_list_long<D: Display, K: Keypad, S: Storage, P: Platform>(
    ctx: *mut c_void,
    dir: *const u8,
    dlen: usize,
    index: u32,
    name: *mut u8,
    ncap: usize,
    size: *mut u32,
    flags: *mut u32,
) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Ok(dir) = core::str::from_utf8(unsafe { core::slice::from_raw_parts(dir, dlen) }) else { return -1 };
    if !safe_path(dir) {
        return -1;
    }
    let mut n = 0u32;
    let mut found: i32 = -1;
    let r = s.storage.list_long(dir, &mut |fname, fsize, is_dir| {
        if found >= 0 {
            return;
        }
        if n == index {
            let b = fname.as_bytes();
            let l = b.len().min(ncap);
            unsafe {
                core::ptr::copy_nonoverlapping(b.as_ptr(), name, l);
                if !size.is_null() {
                    *size = fsize;
                }
                if !flags.is_null() {
                    *flags = is_dir as u32;
                }
            }
            found = l as i32;
        }
        n += 1;
    });
    if r.is_err() {
        -1
    } else {
        found
    }
}

extern "C" fn audio_open<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, rate_hz: u32) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if sc_abi::AUDIO_RATES.contains(&rate_hz) && s.platform.audio_open(rate_hz) {
        s.apply_volume();
        0
    } else {
        -1
    }
}

extern "C" fn audio_write<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, pcm: *const i16, count: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if pcm.is_null() || count == 0 {
        return 0;
    }
    // SAFETY: the app promises `count` readable samples; i16 alignment is required of `pcm`.
    if pcm as usize % 2 != 0 {
        return -1;
    }
    let b = unsafe { core::slice::from_raw_parts(pcm, count) };
    s.platform.audio_write(b).min(i32::MAX as usize) as i32
}

extern "C" fn audio_space<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) -> i32 {
    unsafe { sys::<D, K, S, P>(ctx) }.platform.audio_space().min(i32::MAX as usize) as i32
}

extern "C" fn audio_volume<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, volume: u8) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    s.app_volume = volume;
    s.apply_volume();
}

extern "C" fn audio_close<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    unsafe { sys::<D, K, S, P>(ctx) }.platform.audio_close();
}

extern "C" fn ui<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) -> *const sc_abi::UiApi {
    unsafe { sys::<D, K, S, P>(ctx) }.ui.map_or(core::ptr::null(), |u| u.api as *const _)
}

extern "C" fn dir_each<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, dir: *const u8, dlen: usize, f: sc_abi::DirEachFn, user: *mut c_void) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Ok(dir) = core::str::from_utf8(unsafe { core::slice::from_raw_parts(dir, dlen) }) else { return -1 };
    if !safe_path(dir) {
        return -1;
    }
    match s.storage.list_long(dir, &mut |name, size, is_dir| f(user, name.as_ptr(), name.len(), size, is_dir as u32)) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

fn path_arg<'a>(path: *const u8, plen: usize) -> Option<&'a str> {
    let p = core::str::from_utf8(unsafe { core::slice::from_raw_parts(path, plen) }).ok()?;
    safe_path(p).then_some(p)
}

extern "C" fn file_write<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, data: *const u8, len: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Some(p) = path_arg(path, plen) else { return -1 };
    let d: &[u8] = if len == 0 { &[] } else { unsafe { core::slice::from_raw_parts(data, len) } };
    if s.storage.write_file(p, d).is_ok() { 0 } else { -1 }
}

extern "C" fn file_remove<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Some(p) = path_arg(path, plen) else { return -1 };
    if s.storage.remove(p).is_ok() { 0 } else { -1 }
}

extern "C" fn dir_make<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Some(p) = path_arg(path, plen) else { return -1 };
    if s.storage.mkdir(p).is_ok() { 0 } else { -1 }
}

extern "C" fn display_direct<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16, stride: *mut u32) -> *mut u16 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::DISPLAY_DIRECT == 0 {
        return core::ptr::null_mut();
    }
    match s.display.direct(x, y, w, h) {
        Some((p, st)) if !stride.is_null() => {
            unsafe { *stride = st as u32 };
            p
        }
        _ => core::ptr::null_mut(),
    }
}

extern "C" fn display_direct_end<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::DISPLAY_DIRECT != 0 {
        s.display.direct_end(x, y, w, h);
    }
}

extern "C" fn camera_open<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, out: *mut sc_abi::CameraInfo) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::CAMERA == 0 || out.is_null() || !out.is_aligned() {
        return 0;
    }
    match s.platform.camera_open() {
        Some(i) => {
            unsafe { *out = sc_abi::CameraInfo { width: i.width, height: i.height, flags: i.flash as u32, name: i.name } };
            1
        }
        None => 0,
    }
}

extern "C" fn camera_frame<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, dst: *mut u16, w: u16, h: u16) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::CAMERA == 0 || dst.is_null() || w == 0 || h == 0 || w % 2 != 0 || h % 2 != 0 {
        return -1;
    }
    let pixels = w as usize * h as usize;
    if !dst.is_aligned() || pixels > isize::MAX as usize / 2 || (dst as usize).checked_add(pixels * 2).is_none() {
        return -1;
    }
    let buf = unsafe { core::slice::from_raw_parts_mut(dst, pixels) };
    s.platform.camera_frame(buf, w as usize, h as usize)
}

extern "C" fn camera_close<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::CAMERA != 0 {
        s.platform.camera_close();
    }
}

extern "C" fn radio_open<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) -> i32 {
    unsafe { sys::<D, K, S, P>(ctx) }.platform.radio_open() as i32
}

extern "C" fn radio_start<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, khz: u32, seek: i32) -> i32 {
    unsafe { sys::<D, K, S, P>(ctx) }.platform.radio_start(khz, seek) as i32
}

extern "C" fn radio_status<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, out: *mut sc_abi::RadioStatus) -> i32 {
    if out.is_null() || !out.is_aligned() {
        return 0;
    }
    match unsafe { sys::<D, K, S, P>(ctx) }.platform.radio_status() {
        Some(s) => {
            unsafe { *out = s };
            1
        }
        None => 0,
    }
}

extern "C" fn radio_close<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    unsafe { sys::<D, K, S, P>(ctx) }.platform.radio_close();
}

extern "C" fn radio_volume<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, level: u32) -> i32 {
    unsafe { sys::<D, K, S, P>(ctx) }.platform.radio_volume(level.min(sc_abi::RADIO_VOLUME_MAX as u32) as u8) as i32
}

extern "C" fn bt_send<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, size: u32) -> i32 {
    use sc_abi::bt_send as r;
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::BLUETOOTH == 0 {
        return r::DENIED;
    }
    let Some(path) = path_arg(path, plen).filter(|p| p.len() <= crate::BT_PATH_MAX) else { return r::BAD_FILE };
    match s.platform.bt_status() {
        None => return r::UNSUPPORTED,
        Some(st) if st.stage < 12 || st.error != 0 => return r::OFF,
        _ => {}
    }
    if s.platform.bt_pair_poll() != Some(sc_hal::BtPair::Paired) {
        return r::NOT_PAIRED;
    }
    let mut b = [0u8; 1];
    if size == 0 || s.storage.read(path, size - 1, &mut b) != Ok(1) || s.storage.read(path, size, &mut b) != Ok(0) {
        return r::BAD_FILE;
    }
    if !s.platform.bt_send_start(path.rsplit('/').next().unwrap_or(path).as_bytes(), size as usize) {
        return r::BUSY;
    }
    s.bt_path[..path.len()].copy_from_slice(path.as_bytes());
    s.bt_len = path.len();
    0
}

extern "C" fn bt_send_status<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.bt_len == 0 {
        return sc_abi::bt_send::IDLE;
    }
    match s.platform.bt_send_poll() {
        sc_hal::BtSend::Idle => sc_abi::bt_send::IDLE,
        sc_hal::BtSend::Busy(p) => p.min(100) as i32,
        sc_hal::BtSend::Done => sc_abi::bt_send::DONE,
        sc_hal::BtSend::Failed(c) => -(c.max(1) as i32),
    }
}

extern "C" fn bt_send_cancel<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.bt_len != 0 {
        s.platform.bt_send_cancel();
    }
}
