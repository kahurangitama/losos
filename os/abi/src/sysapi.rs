//! The System API table handed to every app. Apps never touch hardware directly.
//! Every function takes `ctx` first (opaque, owned by the OS). Append-only: new
//! functions go at the end and `size` lets apps detect what is available.

use core::ffi::c_void;

pub type Color = u16; // RGB565

pub const EV_NONE: u16 = 0;
pub const EV_KEY_DOWN: u16 = 1;
pub const EV_KEY_UP: u16 = 2;
pub const EV_TIMER: u16 = 3;
/// OS asks the app to return from its entry point (End key / low memory).
pub const EV_QUIT: u16 = 4;
/// A button of Bluetooth headphones, `key::MEDIA_*`. Comes once per press, there is no release.
pub const EV_MEDIA: u16 = 5;

pub mod key {
    pub const UP: u16 = 1;
    pub const DOWN: u16 = 2;
    pub const LEFT: u16 = 3;
    pub const RIGHT: u16 = 4;
    pub const OK: u16 = 5;
    pub const SOFT_L: u16 = 6;
    pub const SOFT_R: u16 = 7;
    pub const CALL: u16 = 8;
    pub const END: u16 = 9;
    pub const STAR: u16 = 10;
    pub const POUND: u16 = 11;
    /// Side/special keys (matrix idx 30/31, vendor codes 0x2f/0x1d; which is camera and which is FM is unconfirmed).
    pub const EXT_A: u16 = 12;
    pub const EXT_B: u16 = 13;
    /// Digits '0'..='9' are DIGIT0 + n.
    pub const DIGIT0: u16 = 16;
    /// Only with `EV_MEDIA`.
    pub const MEDIA_PLAY: u16 = 32;
    pub const MEDIA_PAUSE: u16 = 33;
    pub const MEDIA_STOP: u16 = 34;
    pub const MEDIA_NEXT: u16 = 35;
    pub const MEDIA_PREV: u16 = 36;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Event {
    pub kind: u16,
    pub key: u16,
    pub arg: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ScreenInfo {
    pub width: u16,
    pub height: u16,
    pub font_w: u8,
    pub font_h: u8,
}

#[repr(C)]
pub struct SysApi {
    pub abi_version: u16,
    /// size_of::<SysApi>() as built by the OS.
    pub size: u16,
    pub ctx: *mut c_void,

    pub log: extern "C" fn(ctx: *mut c_void, msg: *const u8, len: usize),
    pub screen_info: extern "C" fn(ctx: *mut c_void, out: *mut ScreenInfo),
    pub fill_rect: extern "C" fn(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16, c: Color),
    pub draw_text: extern "C" fn(ctx: *mut c_void, x: u16, y: u16, s: *const u8, len: usize, fg: Color, bg: Color),
    /// Wait up to `timeout_ms` (0 = poll, u32::MAX = forever). Returns 1 if `*ev` was filled.
    pub poll_event: extern "C" fn(ctx: *mut c_void, ev: *mut Event, timeout_ms: u32) -> i32,
    pub millis: extern "C" fn(ctx: *mut c_void) -> u32,
    /// Read from a file (UTF-8 path, not NUL-terminated). Returns bytes read or <0 on error.
    pub file_read: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, offset: u32, buf: *mut u8, buf_len: usize) -> i32,

    // ---- appended in the same ABI version: apps must check `size` before using these ----
    /// Copy an RGB565 image (row-major, `w*h` pixels) to the screen at (x, y). Clipped to the screen.
    pub blit: extern "C" fn(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16, px: *const u16),
    /// Enumerate regular files in a directory: copies the name of entry `index` into `name`
    /// (up to `name_cap` bytes, no NUL) and stores its size in `*size`. Returns the name length,
    /// or <0 if `index` is past the end / the directory does not exist.
    pub dir_entry: extern "C" fn(ctx: *mut c_void, dir: *const u8, dir_len: usize, index: u32, name: *mut u8, name_cap: usize, size: *mut u32) -> i32,
    /// Like `dir_entry` but includes sub-directories and reports a type: `*flags` bit 0 = directory.
    pub dir_list: extern "C" fn(ctx: *mut c_void, dir: *const u8, dir_len: usize, index: u32, name: *mut u8, name_cap: usize, size: *mut u32, flags: *mut u32) -> i32,

    // ---- audio (appended; check `size` first). Mono, signed 16-bit PCM, one stream at a time. ----
    /// Start output at `rate_hz`. Returns 0, or <0 if the device has no audio or does not support that rate
    /// (`AUDIO_RATES`). Restarting discards queued samples.
    pub audio_open: extern "C" fn(ctx: *mut c_void, rate_hz: u32) -> i32,
    /// Queue `count` samples; returns how many were accepted (0..=count). Never blocks: the caller drops or retries.
    pub audio_write: extern "C" fn(ctx: *mut c_void, pcm: *const i16, count: usize) -> i32,
    /// Free space in the output queue, in samples (0 if audio is not open).
    pub audio_space: extern "C" fn(ctx: *mut c_void) -> i32,
    /// Output volume, 0 (mute) ..= 255 (full scale).
    pub audio_volume: extern "C" fn(ctx: *mut c_void, volume: u8),
    /// Stop output and discard queued samples. The OS also does this when the app returns.
    pub audio_close: extern "C" fn(ctx: *mut c_void),

    // ---- appended; check `size` first ----
    /// Like `dir_list`, but reports long file names (UTF-8, up to 255 bytes). `file_read` accepts them in paths.
    pub dir_list_long: extern "C" fn(ctx: *mut c_void, dir: *const u8, dir_len: usize, index: u32, name: *mut u8, name_cap: usize, size: *mut u32, flags: *mut u32) -> i32,

    // ---- appended; check `size` first ----
    /// The widget toolkit, or null if this firmware has none (draw with `fill_rect`/`draw_text`/`blit` then).
    pub ui: extern "C" fn(ctx: *mut c_void) -> *const UiApi,
    /// Call `f(user, name, name_len, size, flags)` once per entry of `dir`, with the same names and flags as
    /// `dir_list_long` but in a single pass over the directory. Returns 0, or <0 if it cannot be read.
    pub dir_each: extern "C" fn(ctx: *mut c_void, dir: *const u8, dir_len: usize, f: DirEachFn, user: *mut c_void) -> i32,

    // ---- appended; check `size` first. Only a writable card supports these. ----
    /// Create or replace the file at `path` (absolute, 8.3 name in an existing folder) with `data`.
    /// Returns 0, or <0 (no card, read-only volume, no space, bad name).
    pub file_write: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, data: *const u8, len: usize) -> i32,
    /// Delete a file or an empty folder. Returns 0 or <0.
    pub file_remove: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize) -> i32,
    /// Create a folder. Returns 0 or <0.
    pub dir_make: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize) -> i32,

    // ---- appended; check `size` first. Needs the `display.direct` permission (see `perm`). ----
    /// Direct access to the pixels of the rectangle `(x, y, w, h)` of the next frame: returns a pointer to its top-left pixel
    /// (RGB565, 2-byte aligned, 4-byte aligned when `x` is even) and stores the distance between rows, in pixels, in `*stride`.
    /// Null if the app does not hold the permission, the rectangle is empty or not inside the screen, or the display has no
    /// frame buffer. Write only inside the rectangle, then call `display_direct_end`; nothing is sent before that.
    pub display_direct: extern "C" fn(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16, stride: *mut u32) -> *mut u16,
    /// The rectangle is written; send it with the next frame.
    pub display_direct_end: extern "C" fn(ctx: *mut c_void, x: u16, y: u16, w: u16, h: u16),

    // ---- appended; check `size` first. Need the `camera` permission. ----
    /// Power up the camera and describe it in `*out`. Returns 1 if a sensor is running, 0 if the phone has none or it could
    /// not be started (or the app lacks the permission). Call `camera_close` when done.
    pub camera_open: extern "C" fn(ctx: *mut c_void, out: *mut CameraInfo) -> i32,
    /// Copy the newest picture, scaled to `w` x `h` (RGB565, both even, at most the sensor size), into `dst`. Returns 1 for a
    /// new picture, 0 if there is none yet (try again later), <0 on error.
    pub camera_frame: extern "C" fn(ctx: *mut c_void, dst: *mut u16, w: u16, h: u16) -> i32,
    /// Power the camera down.
    pub camera_close: extern "C" fn(ctx: *mut c_void),

    // ---- appended; check `size` first ----
    /// Power the FM receiver up (it works without a headset). Returns 1, or 0 if the phone has none or it does not answer.
    pub radio_open: extern "C" fn(ctx: *mut c_void) -> i32,
    /// Tune to `khz` (87500..=108000) with `seek` = 0, or look for the next station above (`seek` > 0) or below (< 0) it.
    /// Returns 1 if started; `radio_status` tells when it ended.
    pub radio_start: extern "C" fn(ctx: *mut c_void, khz: u32, seek: i32) -> i32,
    /// Returns 1 and fills `*out`, or 0 while the receiver is busy or closed.
    pub radio_status: extern "C" fn(ctx: *mut c_void, out: *mut RadioStatus) -> i32,
    /// Power the receiver down (the OS also does it when the app returns).
    pub radio_close: extern "C" fn(ctx: *mut c_void),

    // ---- appended; check `size` first ----
    /// Volume of the radio, 0 (silent, also after `radio_open`) to `RADIO_VOLUME_MAX`; headphones only. It fades, and is silent
    /// while the receiver is busy. Returns 1, or 0 if the receiver is closed.
    pub radio_volume: extern "C" fn(ctx: *mut c_void, level: u32) -> i32,

    // ---- appended; check `size` first. Need the `bluetooth` permission ----
    /// Start sending the file at `path`, `size` bytes long, to the paired device. The transfer runs while the app waits in
    /// `poll_event` and is cancelled when the app returns. Returns 0 or one of `bt_send::*` (negative).
    pub bt_send: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, size: u32) -> i32,
    /// 0..=100: percent sent; `bt_send::DONE`; negative: failed (`bt_send::NO_SERVICE`, `REFUSED` or another code), or
    /// `bt_send::IDLE` if this app has sent nothing.
    pub bt_send_status: extern "C" fn(ctx: *mut c_void) -> i32,
    pub bt_send_cancel: extern "C" fn(ctx: *mut c_void),

    // ---- appended; check `size` first. Text entry ----
    /// Copy the name of layout `index` ("English", "Українська T9") into `buf`. Returns its length in bytes, 0 past the last one.
    pub input_name: extern "C" fn(ctx: *mut c_void, index: u32, buf: *mut u8, cap: usize) -> i32,
    /// Use layout `index`, here and in the rest of the OS. Returns 1, or 0 if it cannot be loaded (then it is English).
    pub input_select: extern "C" fn(ctx: *mut c_void, index: u32) -> i32,
    /// Start with a text field, or finish the word being entered before the text is used or changed. `flags`: `text_entry::NAMES`.
    pub input_open: extern "C" fn(ctx: *mut c_void, flags: u32),
    /// Handle a pressed key for the UTF-8 text `text[..*len]`, which may grow up to `cap` bytes. Returns `text_entry::UNUSED`, `USED`
    /// or `NO_WORD`.
    pub input_key: extern "C" fn(ctx: *mut c_void, key: u32, text: *mut u8, cap: usize, len: *mut usize) -> i32,
    /// For drawing the field: layout | case (`text_entry::CASE_*`) << 8 | bytes of the unfinished word at the end of the text << 16.
    pub input_state: extern "C" fn(ctx: *mut c_void) -> u32,

    // ---- appended; check `size` first. Need the `microphone` permission ----
    /// Record the microphone: mono signed 16-bit PCM at one of `MIC_RATES`. Playback stops, and starting playback ends the recording.
    /// `gain`: 0 (quietest) to 255. Returns 0, or <0 if there is no microphone or no permission.
    pub mic_open: extern "C" fn(ctx: *mut c_void, rate_hz: u32, gain: u32) -> i32,
    /// Take up to `count` (at least 512) recorded samples without waiting. Returns how many, or <0 if nothing is being recorded any
    /// more. The OS keeps about 0.3 s at 48 kHz, 0.9 s at 16 kHz; what does not fit is lost.
    pub mic_read: extern "C" fn(ctx: *mut c_void, pcm: *mut i16, count: usize) -> i32,
    /// Change the gain while recording.
    pub mic_gain: extern "C" fn(ctx: *mut c_void, gain: u32),
    /// Stop recording (the OS also does it when the app returns).
    pub mic_close: extern "C" fn(ctx: *mut c_void),

    // ---- appended; check `size` first. Only a writable card supports these ----
    /// Add to the end of the file at `path`, which is created if missing. Returns 0 or <0.
    pub file_append: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, data: *const u8, len: usize) -> i32,
    /// Overwrite part of an existing file; it does not grow. Returns 0 or <0.
    pub file_patch: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, offset: u32, data: *const u8, len: usize) -> i32,
    /// Give the file or folder at `path` a new name in its folder; any letters, not only 8.3. Returns 0 or <0 (also if the name is
    /// taken).
    pub file_rename: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, name: *const u8, name_len: usize) -> i32,
    /// Size of the card and free space on it, in KiB, in `out[0]` and `out[1]` (`u32::MAX`: not known). Returns 0 or <0.
    pub card_space: extern "C" fn(ctx: *mut c_void, out: *mut u32) -> i32,

    // ---- appended; check `size` first ----
    /// Decode the JPEG at `path` in hardware into `w` x `h` RGB565 pixels at `out`, filling them (`cover` != 0) or fitting inside
    /// them. `work`: any 64 KiB. Returns 0, or <0 if the app has to decode the file itself.
    pub picture_load: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, cover: u32, w: usize, h: usize, out: *mut u16, work: *mut u8, work_len: usize) -> i32,

    // ---- appended; check `size` first ----
    /// Show a frame of a film: the JPEG that is `size` bytes at `offset` of the file at `path`, as big as fits in rows `y..y + h` of the
    /// screen, or with `sideways` != 0 turned clockwise for a phone held on its side. The rows around it turn black, the backlight stays
    /// on. `work`: any 64 KiB. Returns 0, or <0 if the app has to decode the frame itself.
    pub film_frame: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, offset: u32, size: u32, y: u32, h: u32, sideways: u32, work: *mut u8, work_len: usize) -> i32,

    // ---- appended; check `size` first ----
    /// The volume of the phone, one for all apps, 0 (silent) to `VOLUME_MAX`: moved by `change` steps (0: only read) and returned. The
    /// OS remembers it. `audio_volume` and `radio_volume` are relative to it.
    pub system_volume: extern "C" fn(ctx: *mut c_void, change: i32) -> i32,

    // ---- appended; check `size` first ----
    /// `camera_frame` that also gives the whole 240x320 picture as a JPEG file at `out` (starts on a multiple of 256; 16 KiB to 1 MiB, the
    /// last 8 KiB are used for work), made in hardware at `quality` 1 to 100. `dst` null with `w`, `h` 0: no picture for the screen. The
    /// backlight stays on. Returns the size, 0 = no picture this time, <0 = no camera, or the OS cannot do it.
    pub camera_film: extern "C" fn(ctx: *mut c_void, dst: *mut u16, w: u16, h: u16, quality: u32, out: *mut u8, out_len: usize) -> i32,

    // ---- appended; check `size` first. Need the `internet` permission ----
    /// Start fetching the text page at `url` (`https://` only), instead of the one before. Never waits. Returns 0 or one of `net::*`:
    /// `OFF` if the mobile network is off; the OS does not switch it on.
    pub net_get: extern "C" fn(ctx: *mut c_void, url: *const u8, url_len: usize) -> i32,
    /// More of the page: how many bytes were put at `buf`, 0 = nothing yet, or one of `net::*`, after which the download is over. It
    /// moves on in these calls; wait in `poll_event` between them.
    pub net_poll: extern "C" fn(ctx: *mut c_void, buf: *mut u8, cap: usize) -> i32,
    /// Drop the download (the OS also does it when the app returns).
    pub net_stop: extern "C" fn(ctx: *mut c_void),

    // ---- appended; check `size` first. Needs the `internet` permission ----
    /// What the download waits for, to tell the user: 0 = not known, else `net::STEP_*`.
    pub net_step: extern "C" fn(ctx: *mut c_void) -> u32,

    // ---- appended; check `size` first ----
    /// The language the app should speak: four bytes of its code, zero padded, the first one lowest (`"uk"` = 0x6b75). It is the one the
    /// user chose for the phone if the metadata lists it or lists none, else the first of that list. Does not change while the app runs.
    pub language: extern "C" fn(ctx: *mut c_void) -> u32,

    // ---- appended (OS 0.9.4); check `size` first ----
    /// Move a file or folder to the path `to`, which ends in its name there. The folder of `to` must exist; nothing is replaced, and the
    /// data is not copied. 0, or -1: the name is taken, the card cannot do it, or a folder was to go into itself.
    pub file_move: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize, to: *const u8, to_len: usize) -> i32,
    /// Install the package at `path`, which is moved to the other apps and extensions; an older version goes. The menu has it when the
    /// app returns. Returns the kind of the package (0 = an app) or one of `install::*`.
    pub package_install: extern "C" fn(ctx: *mut c_void, path: *const u8, path_len: usize) -> i32,

    // ---- appended (OS 0.9.5); check `size` first. Needs the `internet` permission ----
    /// Like `net_get`, for a picture: `net_poll` hands over the file as it is, JPEG, PNG, BMP or an icon. Since OS 0.9.5 both take
    /// `http://` addresses too. **Nothing is encrypted or proved there**: an app must tell the user before it shows such a page.
    pub net_picture: extern "C" fn(ctx: *mut c_void, url: *const u8, url_len: usize) -> i32,

    // ---- appended (OS 0.9.6); check `size` first. Music from notes, made by the synthesizer extension ----
    /// Load the synthesizer into the memory behind the app, for sound at `rate_hz` (`AUDIO_RATES`; its samples have 16000). 0, or one of
    /// `synth::*`: an app goes on without music then. It takes up to about 360 KB and gives them back in `synth_close` or when the app
    /// returns. It opens no output: that is `audio_open`, at the same rate.
    pub synth_open: extern "C" fn(ctx: *mut c_void, rate_hz: u32) -> i32,
    pub synth_close: extern "C" fn(ctx: *mut c_void),
    /// Play a MIDI file as `voice` (`synth::MUSIC`, `synth::EFFECT`) from its start. `data` must stay as it is while it plays. The sounds it
    /// needs are read from the card now. `len` 0: stop. Returns its length in ms or one of `synth::*`.
    pub synth_play: extern "C" fn(ctx: *mut c_void, voice: u32, data: *const u8, len: usize, flags: u32) -> i32,
    /// One MIDI channel message, now: `status | first << 8 | second << 16`. It has 16 channels of its own, apart from what is played.
    pub synth_send: extern "C" fn(ctx: *mut c_void, message: u32) -> i32,
    /// 0..=100 percent, reached within 60 ms. 100 at the start.
    pub synth_volume: extern "C" fn(ctx: *mut c_void, voice: u32, percent: u32) -> i32,
    pub synth_seek: extern "C" fn(ctx: *mut c_void, voice: u32, ms: u32) -> i32,
    /// How far it is in ms, or `synth::ENDED`.
    pub synth_position: extern "C" fn(ctx: *mut c_void, voice: u32) -> i32,
    /// Make the next `count` samples of everything together, for `audio_write`; an app can add sounds of its own. 1, or 0: all of it is
    /// silence and stays so until something is played.
    pub synth_render: extern "C" fn(ctx: *mut c_void, pcm: *mut i16, count: usize) -> i32,

    // ---- appended (OS 0.9.6); check `size` first ----
    /// Change the level of all programs in the mixer by `change` steps (0: only read it). Returns it, 0..=`VOLUME_MAX`; a step is 2 dB. The
    /// radio follows it too. `system_volume` is the same in the eight steps of older systems.
    pub mixer_level: extern "C" fn(ctx: *mut c_void, change: i32) -> i32,

    // ---- appended (OS 0.9.7); check `size` first. Need the `internet` permission ----
    /// Connect to a server over TLS 1.3, for protocols where each side speaks in its turn, such as mail. The server must prove that it is
    /// `host`; there is no way without that. One connection or download at a time; `net_stop` drops it, `net_step` tells how far it is.
    /// Returns 0 or one of `net::*`.
    pub secure_open: extern "C" fn(ctx: *mut c_void, host: *const u8, host_len: usize, port: u32) -> i32,
    /// Give the server something; how many bytes were taken (they leave with the next `secure_recv`; 0 = call that first), or `net::*`.
    pub secure_send: extern "C" fn(ctx: *mut c_void, data: *const u8, len: usize) -> i32,
    /// What the server says: how many bytes were put at `buf`, 0 = nothing yet, or `net::*`, after which the connection is over
    /// (`net::END`: the server closed it). Call it only when the server has something to say: until then nothing more is sent.
    pub secure_recv: extern "C" fn(ctx: *mut c_void, buf: *mut u8, cap: usize) -> i32,

    // ---- appended (OS 0.9.7); check `size` first ----
    /// Seal a secret for the card: the first `len` of the `cap` bytes at `data` become `SEALED` longer. Only this app on this phone opens it
    /// again. Returns the new length, or -1.
    pub secret_seal: extern "C" fn(ctx: *mut c_void, data: *mut u8, len: usize, cap: usize) -> i32,
    /// Returns the length of the secret, or -1: another app's, another phone's, from before the settings were reset, or damaged.
    pub secret_open: extern "C" fn(ctx: *mut c_void, data: *mut u8, len: usize) -> i32,
}

/// `SysApi::secret_seal`
pub const SEALED: usize = 28;

/// Results of `SysApi::package_install`.
pub mod install {
    pub const CARD: i32 = -1;
    /// Damaged, not a package, or made for a newer system.
    pub const NOT_A_PACKAGE: i32 = -2;
    /// This version or a newer one is installed.
    pub const HAVE_NEWER: i32 = -3;
}

/// Results of `SysApi::net_get` and `net_poll`.
pub mod net {
    /// The whole page has been handed over.
    pub const END: i32 = -1;
    /// The bytes handed over are not a page but the address where it is now; it may be relative.
    pub const MOVED: i32 = -2;
    /// The connection broke, or the server speaks no TLS 1.3 that we know.
    pub const BROKEN: i32 = -3;
    /// The date of the phone is not set, or the certificate is not valid on it.
    pub const DATE: i32 = -4;
    /// The server did not prove who it is.
    pub const UNTRUSTED: i32 = -5;
    pub const BAD_ADDRESS: i32 = -6;
    pub const OFF: i32 = -7;
    pub const DENIED: i32 = -8;
    /// This phone cannot do it.
    pub const UNSUPPORTED: i32 = -9;
    /// Minus the answer of the server: `ANSWER - 404`; 0 = one that makes no sense, 415 = not a text.
    pub const ANSWER: i32 = -1000;

    /// Until the phone turns to it.
    pub const STEP_ASKED: u32 = 1;
    /// Getting into the packet network.
    pub const STEP_NETWORK: u32 = 2;
    /// Opening the way into the internet.
    pub const STEP_WAY: u32 = 3;
    /// Asking for the address of the server.
    pub const STEP_NAME: u32 = 4;
    pub const STEP_CONNECT: u32 = 5;
    /// Checking the server and agreeing on keys.
    pub const STEP_SECURE: u32 = 6;
    /// For the first of the page.
    pub const STEP_ANSWER: u32 = 7;
    /// The page is coming.
    pub const STEP_DATA: u32 = 8;
}

/// Text entry: `SysApi::input_*`.
pub mod text_entry {
    /// `input_open`: a capital at the start of every word, not only of the text.
    pub const NAMES: u32 = 1;
    pub const UNUSED: i32 = 0;
    pub const USED: i32 = 1;
    /// The dictionary has no word with these keys; the key was not taken.
    pub const NO_WORD: i32 = 2;
    pub const CASE_AUTO: u32 = 0;
    pub const CASE_LOWER: u32 = 1;
    pub const CASE_UPPER: u32 = 2;
    pub const CASE_DIGITS: u32 = 3;
}

/// Results of `SysApi::bt_send` and `SysApi::bt_send_status`.
pub mod bt_send {
    pub const DONE: i32 = 101;
    // bt_send_status
    /// The device cannot receive files.
    pub const NO_SERVICE: i32 = -2;
    pub const REFUSED: i32 = -5;
    // bt_send
    pub const DENIED: i32 = -101;
    /// The phone or the OS has no Bluetooth.
    pub const UNSUPPORTED: i32 = -102;
    pub const OFF: i32 = -103;
    pub const NOT_PAIRED: i32 = -104;
    /// Another transfer is running.
    pub const BUSY: i32 = -105;
    /// Not there, empty, or not of the size given.
    pub const BAD_FILE: i32 = -106;
    pub const IDLE: i32 = -107;
}

pub const RADIO_VOLUME_MAX: u8 = 10;
/// `mixer_level`.
pub const VOLUME_MAX: u8 = 16;

/// What `radio_status` tells.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct RadioStatus {
    /// Where the receiver is.
    pub khz: u32,
    /// Signal strength, 0..=512 (weak signals are below about 80).
    pub level: u32,
    /// Bit 0: there is a station. Bit 1: the last tune or seek succeeded. Bit 2: it can be heard.
    pub flags: u32,
    /// Raw signal and frequency error registers, for diagnostics.
    pub rssi: u32,
    pub offset: u32,
}

impl RadioStatus {
    pub const STATION: u32 = 1;
    pub const SOUND: u32 = 4;
}

/// What `camera_open` tells about the sensor.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct CameraInfo {
    /// Native size in pixels.
    pub width: u16,
    pub height: u16,
    /// Bit 0: a flash/torch LED can be fired with the shot. Others reserved.
    pub flags: u32,
    /// Sensor name, NUL padded.
    pub name: [u8; 12],
}

pub type DirEachFn = extern "C" fn(user: *mut c_void, name: *const u8, name_len: usize, size: u32, flags: u32);

/// A widget owned by the OS. Opaque to apps.
pub type UiObj = *mut c_void;

pub mod font {
    pub const S12: u32 = 0;
    pub const S14: u32 = 1;
    pub const S16: u32 = 2;
    pub const S18: u32 = 3;
    pub const S28: u32 = 4;
    pub const S48: u32 = 5;
}

pub mod align {
    pub const LEFT: u32 = 0;
    pub const CENTER: u32 = 1;
    pub const RIGHT: u32 = 2;
}

/// Widgets for apps (experimental: provided by the OS shell). Append-only, like [`SysApi`].
/// Colours are 0xRRGGBB, text is UTF-8 with an explicit length. Objects are drawn by the OS while the app waits in
/// `poll_event`, and all of them are deleted when the app returns.
#[repr(C)]
pub struct UiApi {
    /// size_of::<UiApi>() as built by the OS.
    pub size: u32,
    /// The app's own full-screen root object; created and shown on first call.
    pub screen: extern "C" fn() -> UiObj,
    /// Delete all children of `o`.
    pub clear: extern "C" fn(o: UiObj),
    /// New transparent rectangle inside `parent`.
    pub rect: extern "C" fn(parent: UiObj, x: i32, y: i32, w: i32, h: i32) -> UiObj,
    pub fill: extern "C" fn(o: UiObj, rgb: u32, opa: u32, radius: i32),
    /// Vertical gradient from the fill colour to `rgb`.
    pub gradient: extern "C" fn(o: UiObj, rgb: u32),
    pub border: extern "C" fn(o: UiObj, rgb: u32, width: i32),
    pub scrollable: extern "C" fn(o: UiObj),
    pub scroll_to: extern "C" fn(o: UiObj, y: i32, animated: u32),
    pub label: extern "C" fn(parent: UiObj, x: i32, y: i32, w: i32, font: u32, rgb: u32, align: u32, text: *const u8, len: usize) -> UiObj,
    pub set_text: extern "C" fn(label: UiObj, text: *const u8, len: usize),
    /// Limit a label to height `h` and end text that does not fit with "...".
    pub ellipsis: extern "C" fn(label: UiObj, h: i32),
    /// Draw the standard page into `root`: background, status bar, title and soft-key labels.
    pub page: extern "C" fn(root: UiObj, title: *const u8, title_len: usize, left: *const u8, left_len: usize, right: *const u8, right_len: usize),

    // ---- appended; check `size` first ----
    /// Wall-clock time in seconds since 2000-01-01 00:00, or <0 if the user has not set the clock.
    pub wall_clock: extern "C" fn() -> i64,

    // ---- appended; check `size` first ----
    /// An image of `w * h` little-endian RGB565 pixels at (x, y). The pixels stay in the app's memory (they must outlive the
    /// object). Several images can exist at once.
    pub image: extern "C" fn(parent: UiObj, x: i32, y: i32, w: i32, h: i32, px: *const u16) -> UiObj,
    /// Change the size of an object (a progress bar's filled part, say).
    pub resize: extern "C" fn(o: UiObj, w: i32, h: i32),
    /// Move an object inside its parent.
    pub set_pos: extern "C" fn(o: UiObj, x: i32, y: i32),

    // ---- appended; check `size` first ----
    /// Draw only the status bar (clock, battery) into `root`, for apps that draw their own page.
    pub status_bar: extern "C" fn(root: UiObj),

    // ---- appended (OS 0.9.5); check `size` first ----
    /// The size of `text` as one line of a label in `font`, at the text size the user chose: width in the low 16 bits, height of a line in
    /// the high ones.
    pub text_size: extern "C" fn(font: u32, text: *const u8, len: usize) -> u32,
}

/// Sample rates every audio backend must accept (the hardware DAC supports more).
/// Rates `mic_open` accepts.
pub const MIC_RATES: [u32; 6] = [8000, 12000, 16000, 24000, 32000, 48000];
pub const AUDIO_RATES: [u32; 9] = [8000, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000];

/// Signature of an app entry point. Return value is the exit code.
/// `launch_uri` is a NUL-terminated intent URI (`""` when started from the menu). Apps written against the
/// one-argument form keep working: the extra register is ignored under the C ABI.
pub type AppEntry = extern "C" fn(api: *const SysApi, launch_uri: *const u8) -> i32;
