//! `extern "C"` System API entry points. Generic over the hardware so only the drivers
//! the board actually uses are monomorphised into the firmware.
use crate::{input, synth, System};
use core::ffi::c_void;
use sc_abi::{Event, ScreenInfo, SysApi, ABI_VERSION, EV_NONE};
use sc_hal::{card::{app_path, APP_PATH}, Display, Keypad, Platform, Storage};

type Sys<D, K, S, P> = System<D, K, S, P>;

/// SAFETY (all shims): `ctx` is the `*mut System` set by `make_api`, valid for the whole app
/// run; the core is single-threaded and no other `&mut System` is live while the app runs.
pub(crate) unsafe fn sys<'a, D, K, S, P>(ctx: *mut c_void) -> &'a mut Sys<D, K, S, P> {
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
            input_name: input_name::<D, K, S, P>,
            input_select: input_select::<D, K, S, P>,
            input_open: input_open::<D, K, S, P>,
            input_key: input_key::<D, K, S, P>,
            input_state: input_state::<D, K, S, P>,
            mic_open: mic_open::<D, K, S, P>,
            mic_read: mic_read::<D, K, S, P>,
            mic_gain: mic_gain::<D, K, S, P>,
            mic_close: mic_close::<D, K, S, P>,
            file_append: file_append::<D, K, S, P>,
            file_patch: file_patch::<D, K, S, P>,
            file_rename: file_rename::<D, K, S, P>,
            card_space: card_space::<D, K, S, P>,
            picture_load: picture_load::<D, K, S, P>,
            film_frame: film_frame::<D, K, S, P>,
            system_volume: system_volume::<D, K, S, P>,
            camera_film: camera_film::<D, K, S, P>,
            net_get: net_get::<D, K, S, P>,
            net_poll: net_poll::<D, K, S, P>,
            net_stop: net_stop::<D, K, S, P>,
            net_step: net_step::<D, K, S, P>,
            language: language::<D, K, S, P>,
            file_move: file_move::<D, K, S, P>,
            package_install: package_install::<D, K, S, P>,
            net_picture: net_picture::<D, K, S, P>,
            synth_open: synth::synth_open::<D, K, S, P>,
            synth_close: synth::synth_close::<D, K, S, P>,
            synth_play: synth::synth_play::<D, K, S, P>,
            synth_send: synth::synth_send::<D, K, S, P>,
            synth_volume: synth::synth_volume::<D, K, S, P>,
            synth_seek: synth::synth_seek::<D, K, S, P>,
            synth_position: synth::synth_position::<D, K, S, P>,
            synth_render: synth::synth_render::<D, K, S, P>,
            mixer_level: mixer_level::<D, K, S, P>,
            secure_open: secure_open::<D, K, S, P>,
            secure_send: secure_send::<D, K, S, P>,
            secure_recv: secure_recv::<D, K, S, P>,
            secret_seal: secret_seal::<D, K, S, P>,
            secret_open: secret_open::<D, K, S, P>,
        }
    }
}

/// Where a path an app gave leads, `sc_hal::card::app_path`. `None` if it is no path for apps.
fn path_arg<'a>(path: *const u8, plen: usize, buf: &'a mut [u8; APP_PATH]) -> Option<&'a str> {
    // SAFETY: the app promises `plen` readable bytes, for the time of the call.
    let p: &'a str = core::str::from_utf8(unsafe { core::slice::from_raw_parts(path, plen) }).ok()?;
    app_path(p, buf).filter(|_| safe_path(p))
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
    let mut pb = [0; APP_PATH];
    let Some(path) = path_arg(path, plen, &mut pb) else { return -1 };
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
    let mut pb = [0; APP_PATH];
    let Some(dir) = path_arg(dir, dlen, &mut pb) else { return -1 };
    let mut n = 0u32;
    let mut found: i32 = -1;
    let r = s.storage.list(dir, &mut |fname, fsize| {
        if found >= 0 || fname.starts_with('.') {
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
    let mut pb = [0; APP_PATH];
    let Some(dir) = path_arg(dir, dlen, &mut pb) else { return -1 };
    let mut n = 0u32;
    let mut found: i32 = -1;
    let r = s.storage.list_ex(dir, &mut |fname, fsize, is_dir| {
        if found >= 0 || fname.starts_with('.') {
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
    let mut pb = [0; APP_PATH];
    let Some(dir) = path_arg(dir, dlen, &mut pb) else { return -1 };
    let mut n = 0u32;
    let mut found: i32 = -1;
    let r = s.storage.list_long(dir, &mut |fname, fsize, is_dir| {
        if found >= 0 || fname.starts_with('.') {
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
    if sc_abi::AUDIO_RATES.contains(&rate_hz) && s.sound_open(rate_hz, false) {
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
    s.sound_write(b).min(i32::MAX as usize) as i32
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
    let mut pb = [0; APP_PATH];
    let Some(dir) = path_arg(dir, dlen, &mut pb) else { return -1 };
    match s.storage.list_long(dir, &mut |name, size, is_dir| {
        // hidden: the system's folder, and what macOS leaves beside every file
        if !name.starts_with('.') {
            f(user, name.as_ptr(), name.len(), size, is_dir as u32)
        }
    }) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

extern "C" fn file_write<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, data: *const u8, len: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(p) = path_arg(path, plen, &mut pb) else { return -1 };
    let d: &[u8] = if len == 0 { &[] } else { unsafe { core::slice::from_raw_parts(data, len) } };
    if s.storage.write_file(p, d).is_ok() { 0 } else { -1 }
}

extern "C" fn file_remove<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(p) = path_arg(path, plen, &mut pb) else { return -1 };
    if s.storage.remove(p).is_ok() || (remove_hidden(&mut s.storage, p) && s.storage.remove(p).is_ok()) { 0 } else { -1 }
}

/// Delete what an app cannot see in a folder, the files macOS leaves, if that is all there is. True if anything went.
fn remove_hidden<S: Storage>(st: &mut S, dir: &str) -> bool {
    let mut any = false;
    // a listing cannot remove files: one per round
    for _ in 0..1000 {
        let (mut path, mut len, mut seen) = ([0u8; 512], 0, false);
        let _ = st.list_long(dir, &mut |name, _, is_dir| {
            if !name.starts_with('.') || is_dir {
                seen = true;
            } else if len == 0 && dir.len() + 1 + name.len() <= path.len() {
                len = dir.len() + 1 + name.len();
                path[..dir.len()].copy_from_slice(dir.as_bytes());
                path[dir.len()] = b'/';
                path[dir.len() + 1..len].copy_from_slice(name.as_bytes());
            }
        });
        let gone = !seen && len > 0 && core::str::from_utf8(&path[..len]).is_ok_and(|p| st.remove(p).is_ok());
        if !gone {
            break;
        }
        any = true;
    }
    any
}

extern "C" fn dir_make<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(p) = path_arg(path, plen, &mut pb) else { return -1 };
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
    s.busy_at = None;
    s.platform.camera_frame(buf, w as usize, h as usize)
}

extern "C" fn camera_film<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, dst: *mut u16, w: u16, h: u16, quality: u32, out: *mut u8, out_len: usize) -> i32 {
    /// Two strips of 8 rows, and the room to align them.
    const WORK: usize = 8 * 1024;
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let pixels = w as usize * h as usize;
    if s.app_perms & sc_abi::perm::CAMERA == 0 || !dst.is_aligned() || dst.is_null() != (pixels == 0) || w % 2 != 0 || h % 2 != 0 {
        return -1;
    }
    if out.is_null() || out as usize % 256 != 0 || !(2 * WORK..=1 << 20).contains(&out_len) {
        return -1;
    }
    let preview = (pixels != 0).then(|| (unsafe { core::slice::from_raw_parts_mut(dst, pixels) }, w as usize, h as usize));
    let (out, work) = unsafe { core::slice::from_raw_parts_mut(out, out_len) }.split_at_mut(out_len - WORK);
    use sc_hal::camera::{SRC_H, SRC_W};
    let Some((head, quant)) = sc_image::encode::header(SRC_W, SRC_H, quality.clamp(1, 100), sc_image::encode::S422, 256, out) else { return -1 };
    s.touch();
    s.busy_at = Some(s.platform.millis());
    match s.platform.camera_film(preview, &quant, work, &mut out[head..]) {
        Some(0) => 0,
        Some(n) => (head + n) as i32,
        None => -1,
    }
}

extern "C" fn camera_close<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::CAMERA != 0 {
        s.busy_at = None;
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
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    s.app_radio = level.min(sc_abi::RADIO_VOLUME_MAX as u32) as u8;
    s.apply_radio_volume() as i32
}

extern "C" fn system_volume<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, change: i32) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    // two of today's steps are one of those
    volume_step(s, change.saturating_mul(2)).div_ceil(2) as i32
}

pub(crate) extern "C" fn mixer_level<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, change: i32) -> i32 {
    volume_step(unsafe { sys::<D, K, S, P>(ctx) }, change) as i32
}

fn volume_step<D: Display, K: Keypad, S: Storage, P: Platform>(s: &mut Sys<D, K, S, P>, change: i32) -> u32 {
    if change != 0 {
        s.set_volume((s.volume as i32).saturating_add(change).clamp(0, sc_abi::VOLUME_MAX as i32) as u8);
    }
    s.volume as u32
}

extern "C" fn bt_send<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, size: u32) -> i32 {
    use sc_abi::bt_send as r;
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::BLUETOOTH == 0 {
        return r::DENIED;
    }
    let mut pb = [0; APP_PATH];
    let Some(path) = path_arg(path, plen, &mut pb).filter(|p| p.len() <= crate::BT_PATH_MAX) else { return r::BAD_FILE };
    let now = s.bt.state();
    if now.status.is_none() {
        return r::UNSUPPORTED;
    }
    if !now.ready() {
        return r::OFF;
    }
    if !now.paired() {
        return r::NOT_PAIRED;
    }
    let mut b = [0u8; 1];
    if size == 0 || s.storage.read(path, size - 1, &mut b) != Ok(1) || s.storage.read(path, size, &mut b) != Ok(0) {
        return r::BAD_FILE;
    }
    match s.bt.send_for_app(path, size, &mut s.platform) {
        Ok(()) => 0,
        Err(_) => r::BUSY,
    }
}

extern "C" fn bt_send_status<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    s.bt.app_status()
}

extern "C" fn bt_send_cancel<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    s.bt.app_cancel(&mut s.platform);
}

extern "C" fn input_name<D: Display, K: Keypad, S: Storage, P: Platform>(_ctx: *mut c_void, index: u32, buf: *mut u8, cap: usize) -> i32 {
    let Some((name, t9)) = input::get().name(index as usize) else { return 0 };
    if buf.is_null() {
        return 0;
    }
    let buf = unsafe { core::slice::from_raw_parts_mut(buf, cap) };
    let mut n = 0;
    for part in [name, if t9 { " T9" } else { "" }] {
        let Some(to) = buf.get_mut(n..n + part.len()) else { return 0 };
        to.copy_from_slice(part.as_bytes());
        n += part.len();
    }
    n as i32
}

extern "C" fn input_select<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, index: u32) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    input::get().select(&mut s.storage, index as usize) as i32
}

extern "C" fn input_open<D: Display, K: Keypad, S: Storage, P: Platform>(_ctx: *mut c_void, flags: u32) {
    input::get().open(flags & sc_abi::text_entry::NAMES != 0);
}

extern "C" fn input_key<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, key: u32, text: *mut u8, cap: usize, len: *mut usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Some(len) = (unsafe { len.as_mut() }).filter(|l| **l <= cap && !text.is_null()) else { return 0 };
    let buf = unsafe { core::slice::from_raw_parts_mut(text, cap) };
    if core::str::from_utf8(&buf[..*len]).is_err() {
        return 0;
    }
    let now = s.platform.millis();
    match input::get().key(&mut s.storage, key as u16, buf, len, now) {
        input::Used::No => sc_abi::text_entry::UNUSED,
        input::Used::Yes => sc_abi::text_entry::USED,
        input::Used::NoWord => sc_abi::text_entry::NO_WORD,
    }
}

extern "C" fn input_state<D: Display, K: Keypad, S: Storage, P: Platform>(_ctx: *mut c_void) -> u32 {
    let i = input::get();
    i.method() as u32 | (i.case as u32) << 8 | (i.composing() as u32) << 16
}

extern "C" fn mic_open<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, rate_hz: u32, gain: u32) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let allowed = s.app_perms & sc_abi::perm::MICROPHONE != 0 && sc_abi::MIC_RATES.contains(&rate_hz);
    s.mic = allowed && s.platform.mic_open(rate_hz, gain.min(255) as u8);
    if s.mic { 0 } else { -1 }
}

extern "C" fn mic_read<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, pcm: *mut i16, count: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::MICROPHONE == 0 || pcm.is_null() || !pcm.is_aligned() || count < 512 || count > isize::MAX as usize / 2 {
        return -1;
    }
    let b = unsafe { core::slice::from_raw_parts_mut(pcm, count) };
    s.platform.mic_read(b).map_or(-1, |n| n as i32)
}

extern "C" fn mic_gain<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, gain: u32) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::MICROPHONE != 0 {
        s.platform.mic_gain(gain.min(255) as u8);
    }
}

extern "C" fn mic_close<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    s.mic = false;
    s.platform.mic_close();
}

fn bytes<'a>(data: *const u8, len: usize) -> &'a [u8] {
    if len == 0 { &[] } else { unsafe { core::slice::from_raw_parts(data, len) } }
}

extern "C" fn file_append<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, data: *const u8, len: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(p) = path_arg(path, plen, &mut pb) else { return -1 };
    if s.storage.append(p, bytes(data, len)).is_ok() { 0 } else { -1 }
}

extern "C" fn file_patch<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, offset: u32, data: *const u8, len: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(p) = path_arg(path, plen, &mut pb) else { return -1 };
    if s.storage.patch(p, offset, bytes(data, len)).is_ok() { 0 } else { -1 }
}

extern "C" fn file_rename<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, name: *const u8, nlen: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(p) = path_arg(path, plen, &mut pb) else { return -1 };
    let Ok(name) = core::str::from_utf8(bytes(name, nlen)) else { return -1 };
    if s.storage.rename(p, name).is_ok() { 0 } else { -1 }
}

extern "C" fn picture_load<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, cover: u32, w: usize, h: usize, out: *mut u16, work: *mut u8, work_len: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(path) = path_arg(path, plen, &mut pb) else { return -1 };
    if out.is_null() || !out.is_aligned() || work.is_null() || w > 1024 || h > 1024 {
        return -1;
    }
    let (out, work) = unsafe { (core::slice::from_raw_parts_mut(out, w * h), core::slice::from_raw_parts_mut(work, work_len)) };
    let mode = if cover != 0 { sc_image::Mode::Cover } else { sc_image::Mode::Contain };
    if s.picture_load(path, mode, w, h, out, work) { 0 } else { -1 }
}

extern "C" fn film_frame<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, offset: u32, size: u32, y: u32, h: u32, sideways: u32, work: *mut u8, work_len: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(path) = path_arg(path, plen, &mut pb) else { return -1 };
    if work.is_null() || y > 1024 || h > 1024 {
        return -1;
    }
    let work = unsafe { core::slice::from_raw_parts_mut(work, work_len) };
    if s.film_frame(path, (offset, size), (y as u16, h as u16), sideways != 0, work) { 0 } else { -1 }
}

extern "C" fn card_space<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, out: *mut u32) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Some((total, free)) = s.storage.space("/") else { return -1 };
    unsafe {
        *out = total;
        *out.add(1) = free.unwrap_or(u32::MAX);
    }
    0
}

extern "C" fn net_get<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, url: *const u8, len: usize) -> i32 {
    fetch::<D, K, S, P>(ctx, url, len, sc_hal::Want::Page)
}

extern "C" fn net_picture<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, url: *const u8, len: usize) -> i32 {
    fetch::<D, K, S, P>(ctx, url, len, sc_hal::Want::Picture)
}

fn fetch<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, url: *const u8, len: usize, want: sc_hal::Want) -> i32 {
    use sc_abi::net;
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::INTERNET == 0 {
        return net::DENIED;
    }
    let Ok(url) = core::str::from_utf8(bytes(url, len)) else { return net::BAD_ADDRESS };
    // the platform says no more than that there is no network
    if s.platform.http_page(url, want) { 0 } else { net::OFF }
}

extern "C" fn net_poll<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, buf: *mut u8, cap: usize) -> i32 {
    use sc_abi::net;
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::INTERNET == 0 {
        return net::DENIED;
    }
    if buf.is_null() || cap == 0 {
        return 0;
    }
    came(s.platform.http_poll(unsafe { core::slice::from_raw_parts_mut(buf, cap.min(1 << 20)) }))
}

/// As the apps are told.
fn came(what: sc_hal::Http) -> i32 {
    use sc_abi::net;
    use sc_hal::{Http, HttpProblem as Problem};
    match what {
        Http::Waiting => 0,
        Http::Data(n) => n as i32,
        Http::End => net::END,
        Http::Failed(p) => match p {
            Problem::Moved => net::MOVED,
            Problem::Network => net::BROKEN,
            Problem::Date => net::DATE,
            Problem::Untrusted => net::UNTRUSTED,
            Problem::Address => net::BAD_ADDRESS,
            Problem::Answer(n) => net::ANSWER - n as i32,
        },
    }
}

extern "C" fn net_stop<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::INTERNET != 0 {
        s.platform.http_stop();
    }
}

extern "C" fn net_step<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) -> u32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::INTERNET != 0 { s.platform.http_step() } else { 0 }
}

extern "C" fn language<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void) -> u32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    u32::from_le_bytes(s.app_language)
}

extern "C" fn file_move<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize, to: *const u8, tlen: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let (mut pb, mut tb) = ([0; APP_PATH], [0; APP_PATH]);
    let (Some(p), Some(to)) = (path_arg(path, plen, &mut pb), path_arg(to, tlen, &mut tb)) else { return -1 };
    if s.storage.relocate(p, to).is_ok() { 0 } else { -1 }
}

extern "C" fn package_install<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, path: *const u8, plen: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let mut pb = [0; APP_PATH];
    let Some(p) = path_arg(path, plen, &mut pb) else { return sc_abi::install::CARD };
    s.install(p)
}

extern "C" fn secure_open<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, host: *const u8, len: usize, port: u32) -> i32 {
    use sc_abi::net;
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::INTERNET == 0 {
        return net::DENIED;
    }
    let (Ok(host), Ok(port)) = (core::str::from_utf8(bytes(host, len)), u16::try_from(port)) else { return net::BAD_ADDRESS };
    if s.platform.secure_open(host, port) { 0 } else { net::OFF }
}

extern "C" fn secure_send<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, data: *const u8, len: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::INTERNET == 0 {
        return sc_abi::net::DENIED;
    }
    s.platform.secure_send(bytes(data, len)) as i32
}

extern "C" fn secure_recv<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, buf: *mut u8, cap: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if s.app_perms & sc_abi::perm::INTERNET == 0 {
        return sc_abi::net::DENIED;
    }
    if buf.is_null() || cap == 0 {
        return 0;
    }
    // SAFETY: the app promises `cap` bytes.
    came(s.platform.secure_recv(unsafe { core::slice::from_raw_parts_mut(buf, cap.min(1 << 20)) }))
}

extern "C" fn secret_seal<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, data: *mut u8, len: usize, cap: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    if data.is_null() || len > cap {
        return -1;
    }
    if s.vault.is_none() {
        s.vault = s.platform.new_key();
    }
    let Some(key) = s.vault else { return -1 };
    // SAFETY: the app promises `cap` bytes.
    let data = unsafe { core::slice::from_raw_parts_mut(data, cap.min(1 << 16)) };
    s.platform.seal(&key, &s.app_id, data, len).map_or(-1, |n| n as i32)
}

extern "C" fn secret_open<D: Display, K: Keypad, S: Storage, P: Platform>(ctx: *mut c_void, data: *mut u8, len: usize) -> i32 {
    let s = unsafe { sys::<D, K, S, P>(ctx) };
    let Some(key) = s.vault.filter(|_| !data.is_null()) else { return -1 };
    // SAFETY: the app promises `len` bytes.
    let data = unsafe { core::slice::from_raw_parts_mut(data, len.min(1 << 16)) };
    s.platform.unseal(&key, &s.app_id, data, len).map_or(-1, |n| n as i32)
}
