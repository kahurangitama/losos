//! App-side SDK. Apps depend only on this crate (and transitively `sc-abi`) — never on the
//! kernel, HAL or any driver.
#![no_std]

pub mod synth;
pub mod ui;

pub use sc_abi::{SEALED, install, bt_send, net, text_entry, key, AUDIO_RATES, MIC_RATES, Event, RadioStatus, ScreenInfo, SysApi, EV_KEY_DOWN, EV_KEY_UP, EV_MEDIA, EV_NONE, EV_QUIT, EV_TIMER, RADIO_VOLUME_MAX, VOLUME_MAX};

pub const fn rgb(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 & 0xF8) << 8) | ((g as u16 & 0xFC) << 3) | (b as u16 >> 3)
}

#[derive(Clone, Copy)]
pub struct Sys<'a>(&'a SysApi);

impl<'a> Sys<'a> {
    /// # Safety
    /// `api` must be the pointer the OS passed to the app entry point.
    pub unsafe fn from_raw(api: *const SysApi) -> Option<Sys<'a>> {
        let api = api.as_ref()?;
        (api.abi_version == sc_abi::ABI_VERSION).then_some(Sys(api))
    }

    pub fn log(&self, msg: &str) {
        (self.0.log)(self.0.ctx, msg.as_ptr(), msg.len());
    }

    pub fn screen(&self) -> ScreenInfo {
        let mut s = ScreenInfo::default();
        (self.0.screen_info)(self.0.ctx, &mut s);
        s
    }

    pub fn fill_rect(&self, x: u16, y: u16, w: u16, h: u16, c: u16) {
        (self.0.fill_rect)(self.0.ctx, x, y, w, h, c);
    }

    pub fn text(&self, x: u16, y: u16, s: &str, fg: u16, bg: u16) {
        (self.0.draw_text)(self.0.ctx, x, y, s.as_ptr(), s.len(), fg, bg);
    }

    /// `timeout_ms`: 0 = poll, `u32::MAX` = block.
    pub fn poll_event(&self, timeout_ms: u32) -> Option<Event> {
        let mut e = Event::default();
        ((self.0.poll_event)(self.0.ctx, &mut e, timeout_ms) == 1).then_some(e)
    }

    pub fn millis(&self) -> u32 {
        (self.0.millis)(self.0.ctx)
    }

    /// True if the OS table is at least big enough to contain `field_end` (offset of a field + its size).
    fn has(&self, field_end: usize) -> bool {
        self.0.size as usize >= field_end
    }

    /// True if the OS provides the calls appended after `file_read` (`blit`, `dir_entry`, `dir_list`).
    pub fn has_extended_api(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, dir_list) + core::mem::size_of::<usize>())
    }

    /// True if the OS provides the audio calls (it may still have no audio hardware: `audio_open` tells).
    pub fn has_audio(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, audio_close) + core::mem::size_of::<usize>())
    }

    /// The widget toolkit, if this firmware has one. Nothing is shown until [`ui::Ui::screen`] is called.
    pub fn ui(&self) -> Option<ui::Ui> {
        if !self.has(core::mem::offset_of!(SysApi, ui) + core::mem::size_of::<usize>()) {
            return None;
        }
        // SAFETY: a non-null pointer from the OS is a `UiApi` that outlives the app.
        let api = unsafe { (self.0.ui)(self.0.ctx).as_ref() }?;
        (api.size as usize >= core::mem::offset_of!(sc_abi::UiApi, set_pos) + core::mem::size_of::<usize>()).then_some(ui::Ui::new(api))
    }

    /// Start mono s16 output at `rate_hz` (one of `AUDIO_RATES`). False if unavailable: carry on silently.
    pub fn audio_open(&self, rate_hz: u32) -> bool {
        if self.system_volume(0).is_none() {
            self.audio_volume(64); // an older OS, where no key of the app could turn it down: its middle
        }
        self.has_audio() && (self.0.audio_open)(self.0.ctx, rate_hz) == 0
    }

    /// Queue samples; returns how many were accepted. Never blocks.
    pub fn audio_write(&self, pcm: &[i16]) -> usize {
        if !self.has_audio() {
            return 0;
        }
        (self.0.audio_write)(self.0.ctx, pcm.as_ptr(), pcm.len()).max(0) as usize
    }

    /// Free space in the output queue (samples).
    pub fn audio_space(&self) -> usize {
        if !self.has_audio() {
            return 0;
        }
        (self.0.audio_space)(self.0.ctx).max(0) as usize
    }

    pub fn audio_volume(&self, volume: u8) {
        if self.has_audio() {
            (self.0.audio_volume)(self.0.ctx, volume);
        }
    }

    /// Move the volume of the phone, the one for all apps, by `change` steps (0: only read it). Returns it, 0 to `VOLUME_MAX`; None:
    /// this OS does not let apps ask.
    pub fn system_volume(&self, change: i32) -> Option<u8> {
        if self.has(core::mem::offset_of!(SysApi, mixer_level) + core::mem::size_of::<usize>()) {
            return Some((self.0.mixer_level)(self.0.ctx, change) as u8);
        }
        // eight steps before OS 0.9.6
        self.has(core::mem::offset_of!(SysApi, system_volume) + core::mem::size_of::<usize>()).then(|| (self.0.system_volume)(self.0.ctx, change.signum()) as u8 * 2)
    }

    pub fn audio_close(&self) {
        if self.has_audio() {
            (self.0.audio_close)(self.0.ctx);
        }
    }

    /// Copy an RGB565 image to the screen (clipped). No-op if the OS lacks the call.
    pub fn blit(&self, x: u16, y: u16, w: u16, h: u16, px: &[u16]) {
        if self.has_extended_api() && px.len() >= w as usize * h as usize {
            (self.0.blit)(self.0.ctx, x, y, w, h, px.as_ptr());
        }
    }

    /// True if the OS has the direct display calls (they still return nothing without the `display.direct` permission).
    pub fn has_direct(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, display_direct_end) + core::mem::size_of::<usize>())
    }

    /// Write straight into the next frame: calls `f(first_pixel, stride)` with a pointer to pixel `(x, y)` of the rectangle and
    /// the distance between rows in pixels, then marks the rectangle changed. `f` must write only inside the rectangle.
    /// Returns false (without calling `f`) if the app has no `display.direct` permission, the OS lacks the call, or the
    /// rectangle is not inside the screen: draw with [`Sys::blit`] then.
    ///
    /// # Safety
    /// `f` gets raw pointers: every write must stay inside `w` pixels of each of the `h` rows.
    pub unsafe fn display_direct(&self, x: u16, y: u16, w: u16, h: u16, f: impl FnOnce(*mut u16, usize)) -> bool {
        if !self.has_direct() {
            return false;
        }
        let mut stride = 0u32;
        let p = (self.0.display_direct)(self.0.ctx, x, y, w, h, &mut stride);
        if p.is_null() {
            return false;
        }
        f(p, stride as usize);
        (self.0.display_direct_end)(self.0.ctx, x, y, w, h);
        true
    }

    /// True if the OS has the camera calls (they still need the `camera` permission and a working sensor).
    pub fn has_camera(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, camera_close) + core::mem::size_of::<usize>())
    }

    /// Start the camera. None if the phone has no usable sensor, the OS lacks the calls or the app lacks the permission.
    pub fn camera_open(&self) -> Option<sc_abi::CameraInfo> {
        if !self.has_camera() {
            return None;
        }
        let mut i = sc_abi::CameraInfo::default();
        ((self.0.camera_open)(self.0.ctx, &mut i) == 1).then_some(i)
    }

    /// Fetch the newest picture scaled to `w` x `h` (even sizes) into `dst`. Some(true) = new, Some(false) = none yet.
    pub fn camera_frame(&self, dst: &mut [u16], w: u16, h: u16) -> Option<bool> {
        if !self.has_camera() || dst.len() < w as usize * h as usize {
            return None;
        }
        match (self.0.camera_frame)(self.0.ctx, dst.as_mut_ptr(), w, h) {
            1 => Some(true),
            0 => Some(false),
            _ => None,
        }
    }

    /// Wait for the next picture: 240x320 as a JPEG file in `out` (see `SysApi::camera_film`), and scaled to `w` x `h` in `view` if there is
    /// one. Some(0): none this time. None: no camera, or it cannot do this.
    pub fn camera_film(&self, view: Option<(&mut [u16], u16, u16)>, quality: u32, out: &mut [u8]) -> Option<usize> {
        if !self.has(core::mem::offset_of!(SysApi, camera_film) + core::mem::size_of::<usize>()) {
            return None;
        }
        let (dst, w, h) = match view {
            Some((v, w, h)) if v.len() >= w as usize * h as usize => (v.as_mut_ptr(), w, h),
            Some(_) => return None,
            None => (core::ptr::null_mut(), 0, 0),
        };
        usize::try_from((self.0.camera_film)(self.0.ctx, dst, w, h, quality, out.as_mut_ptr(), out.len())).ok()
    }

    pub fn camera_close(&self) {
        if self.has_camera() {
            (self.0.camera_close)(self.0.ctx)
        }
    }

    fn has_radio(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, radio_close) + core::mem::size_of::<usize>())
    }

    /// Power the FM receiver up. False if the phone has none, it does not answer or the OS lacks the calls.
    pub fn radio_open(&self) -> bool {
        self.has_radio() && (self.0.radio_open)(self.0.ctx) == 1
    }

    /// Tune to `khz` (`seek` = 0), or look for the next station above (> 0) or below (< 0) it.
    pub fn radio_start(&self, khz: u32, seek: i32) -> bool {
        self.has_radio() && (self.0.radio_start)(self.0.ctx, khz, seek) == 1
    }

    /// None while the receiver tunes or seeks.
    pub fn radio_status(&self) -> Option<RadioStatus> {
        let mut s = RadioStatus::default();
        (self.has_radio() && (self.0.radio_status)(self.0.ctx, &mut s) == 1).then_some(s)
    }

    pub fn radio_close(&self) {
        if self.has_radio() {
            (self.0.radio_close)(self.0.ctx)
        }
    }

    /// Volume of the radio in the headphones, 0 to `RADIO_VOLUME_MAX`. False if the OS cannot play it.
    pub fn radio_volume(&self, level: u8) -> bool {
        self.has(core::mem::offset_of!(SysApi, radio_volume) + core::mem::size_of::<usize>()) && (self.0.radio_volume)(self.0.ctx, level as u32) == 1
    }

    fn has_bt_send(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, bt_send_cancel) + core::mem::size_of::<usize>())
    }

    /// Start sending a file of `size` bytes to the paired Bluetooth device (needs the `bluetooth` permission). It moves while
    /// the app waits in `poll_event`; leaving the app cancels it. `Err` is one of `bt_send::*`.
    pub fn bt_send(&self, path: &str, size: u32) -> Result<(), i32> {
        if !self.has_bt_send() {
            return Err(bt_send::UNSUPPORTED);
        }
        match (self.0.bt_send)(self.0.ctx, path.as_ptr(), path.len(), size) {
            0 => Ok(()),
            e => Err(e),
        }
    }

    /// Percent sent, `bt_send::DONE`, or negative when it failed.
    pub fn bt_send_status(&self) -> i32 {
        if self.has_bt_send() { (self.0.bt_send_status)(self.0.ctx) } else { bt_send::IDLE }
    }

    pub fn bt_send_cancel(&self) {
        if self.has_bt_send() {
            (self.0.bt_send_cancel)(self.0.ctx)
        }
    }

    fn has_input(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, input_state) + core::mem::size_of::<usize>())
    }

    /// Name of text entry layout `index`, copied into `buf`; `None` past the last one.
    pub fn input_name<'b>(&self, index: usize, buf: &'b mut [u8]) -> Option<&'b str> {
        if !self.has_input() {
            return None;
        }
        let n = (self.0.input_name)(self.0.ctx, index as u32, buf.as_mut_ptr(), buf.len());
        core::str::from_utf8(buf.get(..n.max(0) as usize)?).ok().filter(|s| !s.is_empty())
    }

    /// Use layout `index`. False if it cannot be loaded.
    pub fn input_select(&self, index: usize) -> bool {
        self.has_input() && (self.0.input_select)(self.0.ctx, index as u32) == 1
    }

    /// Start with a text field; also call it before the text is used or changed by the app. `names`: a capital at every word.
    pub fn input_open(&self, names: bool) {
        if self.has_input() {
            (self.0.input_open)(self.0.ctx, if names { text_entry::NAMES } else { 0 })
        }
    }

    /// Give a pressed key to the text field `text[..*len]`. Returns `text_entry::UNUSED`, `USED` or `NO_WORD`.
    pub fn input_key(&self, key: u16, text: &mut [u8], len: &mut usize) -> i32 {
        if !self.has_input() {
            return text_entry::UNUSED;
        }
        (self.0.input_key)(self.0.ctx, key as u32, text.as_mut_ptr(), text.len(), len)
    }

    /// `(layout, text_entry::CASE_*, bytes of the unfinished word at the end of the text)`.
    pub fn input_state(&self) -> (usize, u32, usize) {
        let s = if self.has_input() { (self.0.input_state)(self.0.ctx) } else { 0 };
        (s as usize & 0xff, s >> 8 & 0xff, s as usize >> 16)
    }

    /// Name and size of the `index`-th regular file in `dir`. The name is copied into `name`.
    pub fn dir_entry(&self, dir: &str, index: u32, name: &mut [u8]) -> Option<(usize, u32)> {
        if !self.has_extended_api() {
            return None;
        }
        let mut size = 0u32;
        let n = (self.0.dir_entry)(self.0.ctx, dir.as_ptr(), dir.len(), index, name.as_mut_ptr(), name.len(), &mut size);
        (n >= 0).then_some((n as usize, size))
    }

    /// `index`-th entry of `dir` (files and sub-directories): (name length, size, is_dir).
    pub fn dir_list(&self, dir: &str, index: u32, name: &mut [u8]) -> Option<(usize, u32, bool)> {
        if !self.has_extended_api() {
            return None;
        }
        let (mut size, mut flags) = (0u32, 0u32);
        let n = (self.0.dir_list)(self.0.ctx, dir.as_ptr(), dir.len(), index, name.as_mut_ptr(), name.len(), &mut size, &mut flags);
        (n >= 0).then_some((n as usize, size, flags & 1 != 0))
    }

    /// Like `dir_list` with long file names (give it a 256-byte buffer). Falls back to 8.3 names on an older OS.
    pub fn dir_list_long(&self, dir: &str, index: u32, name: &mut [u8]) -> Option<(usize, u32, bool)> {
        if !self.has(core::mem::offset_of!(SysApi, dir_list_long) + core::mem::size_of::<usize>()) {
            return self.dir_list(dir, index, name);
        }
        let (mut size, mut flags) = (0u32, 0u32);
        let n = (self.0.dir_list_long)(self.0.ctx, dir.as_ptr(), dir.len(), index, name.as_mut_ptr(), name.len(), &mut size, &mut flags);
        (n >= 0).then_some((n as usize, size, flags & 1 != 0))
    }

    /// Call `f(name, size, is_dir)` for every entry of `dir`, long names included. Much faster than indexing with
    /// `dir_list_long` on a big folder; falls back to that on an OS without the call.
    pub fn dir_each(&self, dir: &str, mut f: impl FnMut(&[u8], u32, bool)) {
        if !self.has(core::mem::offset_of!(SysApi, dir_each) + core::mem::size_of::<usize>()) {
            let mut name = [0u8; 255];
            for idx in 0.. {
                let Some((n, size, is_dir)) = self.dir_list_long(dir, idx, &mut name) else { return };
                f(&name[..n], size, is_dir);
            }
            return;
        }
        extern "C" fn call<F: FnMut(&[u8], u32, bool)>(user: *mut core::ffi::c_void, name: *const u8, len: usize, size: u32, flags: u32) {
            // SAFETY: `user` is the `&mut F` passed below, and the OS provides `len` bytes at `name`.
            unsafe { (*(user as *mut F))(core::slice::from_raw_parts(name, len), size, flags & 1 != 0) }
        }
        fn thunk<F: FnMut(&[u8], u32, bool)>(_: &F) -> sc_abi::DirEachFn {
            call::<F>
        }
        let cb = thunk(&f);
        (self.0.dir_each)(self.0.ctx, dir.as_ptr(), dir.len(), cb, &mut f as *mut _ as *mut core::ffi::c_void);
    }

    fn has_write(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, dir_make) + core::mem::size_of::<usize>())
    }

    /// Create or replace a file (8.3 name, existing folder). False if the OS or card cannot write.
    pub fn write_file(&self, path: &str, data: &[u8]) -> bool {
        self.has_write() && (self.0.file_write)(self.0.ctx, path.as_ptr(), path.len(), data.as_ptr(), data.len()) == 0
    }

    /// Delete a file or an empty folder.
    pub fn remove_file(&self, path: &str) -> bool {
        self.has_write() && (self.0.file_remove)(self.0.ctx, path.as_ptr(), path.len()) == 0
    }

    pub fn make_dir(&self, path: &str) -> bool {
        self.has_write() && (self.0.dir_make)(self.0.ctx, path.as_ptr(), path.len()) == 0
    }

    fn has_recording(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, card_space) + core::mem::size_of::<usize>())
    }

    /// Add to the end of a file, which is created if missing.
    pub fn append_file(&self, path: &str, data: &[u8]) -> bool {
        self.has_recording() && (self.0.file_append)(self.0.ctx, path.as_ptr(), path.len(), data.as_ptr(), data.len()) == 0
    }

    /// Overwrite part of an existing file; it does not grow.
    pub fn patch_file(&self, path: &str, offset: u32, data: &[u8]) -> bool {
        self.has_recording() && (self.0.file_patch)(self.0.ctx, path.as_ptr(), path.len(), offset, data.as_ptr(), data.len()) == 0
    }

    /// Give a file or folder a new name in its folder; any letters. False if the name is taken.
    pub fn rename_file(&self, path: &str, name: &str) -> bool {
        self.has_recording() && (self.0.file_rename)(self.0.ctx, path.as_ptr(), path.len(), name.as_ptr(), name.len()) == 0
    }

    /// The OS can move files and install packages.
    pub fn has_move(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, package_install) + core::mem::size_of::<usize>())
    }

    /// Move a file or folder to the path `to`, which ends in its name there. Nothing is replaced.
    pub fn move_file(&self, path: &str, to: &str) -> bool {
        self.has_move() && (self.0.file_move)(self.0.ctx, path.as_ptr(), path.len(), to.as_ptr(), to.len()) == 0
    }

    /// Install a package: its kind, or one of `sc_abi::install::*`.
    pub fn install(&self, path: &str) -> i32 {
        if self.has_move() { (self.0.package_install)(self.0.ctx, path.as_ptr(), path.len()) } else { sc_abi::install::CARD }
    }

    /// Size of the card and, if known, free space on it, in KiB.
    pub fn card_space(&self) -> Option<(u32, Option<u32>)> {
        let mut out = [0; 2];
        let ok = self.has_recording() && (self.0.card_space)(self.0.ctx, out.as_mut_ptr()) == 0;
        ok.then_some((out[0], (out[1] != u32::MAX).then_some(out[1])))
    }

    /// Decode a JPEG in hardware into `w` x `h` pixels, filling them (`cover`) or fitting inside. `work`: any 64 KiB. False: decode
    /// it in software (no such hardware, or not a picture for it).
    pub fn picture_load(&self, path: &str, cover: bool, w: usize, h: usize, out: &mut [u16], work: &mut [u8]) -> bool {
        self.has(core::mem::offset_of!(SysApi, picture_load) + core::mem::size_of::<usize>())
            && out.len() >= w * h
            && (self.0.picture_load)(self.0.ctx, path.as_ptr(), path.len(), cover as u32, w, h, out.as_mut_ptr(), work.as_mut_ptr(), work.len()) == 0
    }

    /// Show a frame of a film, the JPEG at `offset` of a file, in rows `y..y + h` of the screen; `sideways`: turned clockwise. `work`: any
    /// 64 KiB. False: decode it in software.
    pub fn film_frame(&self, path: &str, (offset, size): (u32, u32), (y, h): (u16, u16), sideways: bool, work: &mut [u8]) -> bool {
        self.has(core::mem::offset_of!(SysApi, film_frame) + core::mem::size_of::<usize>())
            && (self.0.film_frame)(self.0.ctx, path.as_ptr(), path.len(), offset, size, y as u32, h as u32, sideways as u32, work.as_mut_ptr(), work.len()) == 0
    }

    /// Record the microphone at one of `MIC_RATES` (needs the `microphone` permission). Stops playback. `gain`: 0..=255.
    pub fn mic_open(&self, rate_hz: u32, gain: u8) -> bool {
        self.has_recording() && (self.0.mic_open)(self.0.ctx, rate_hz, gain as u32) == 0
    }

    /// Recorded samples so far, without waiting; `None` once nothing is being recorded. `pcm`: at least 512 samples.
    pub fn mic_read(&self, pcm: &mut [i16]) -> Option<usize> {
        if !self.has_recording() {
            return None;
        }
        usize::try_from((self.0.mic_read)(self.0.ctx, pcm.as_mut_ptr(), pcm.len())).ok()
    }

    pub fn mic_gain(&self, gain: u8) {
        if self.has_recording() {
            (self.0.mic_gain)(self.0.ctx, gain as u32);
        }
    }

    pub fn mic_close(&self) {
        if self.has_recording() {
            (self.0.mic_close)(self.0.ctx);
        }
    }

    fn has_net(&self) -> bool {
        self.has(core::mem::offset_of!(SysApi, net_stop) + core::mem::size_of::<usize>())
    }

    /// Start fetching the page at `url`. `Err`: one of `net::*`. Needs the `internet` permission.
    pub fn net_get(&self, url: &str) -> Result<(), i32> {
        if !self.has_net() {
            return Err(net::UNSUPPORTED);
        }
        match (self.0.net_get)(self.0.ctx, url.as_ptr(), url.len()) {
            0 => Ok(()),
            e => Err(e),
        }
    }

    /// More of the page, 0 bytes = nothing yet. `Err`: it is over, see `net::*`.
    pub fn net_poll(&self, buf: &mut [u8]) -> Result<usize, i32> {
        if !self.has_net() {
            return Err(net::UNSUPPORTED);
        }
        let n = (self.0.net_poll)(self.0.ctx, buf.as_mut_ptr(), buf.len());
        usize::try_from(n).map_err(|_| n)
    }

    /// Start a download of a picture (`net_get` is for pages); `http://` works too.
    pub fn net_picture(&self, url: &str) -> Result<(), i32> {
        if !self.has(core::mem::offset_of!(SysApi, net_picture) + core::mem::size_of::<usize>()) {
            return Err(net::UNSUPPORTED);
        }
        match (self.0.net_picture)(self.0.ctx, url.as_ptr(), url.len()) {
            0 => Ok(()),
            e => Err(e),
        }
    }

    /// What the download waits for, `net::STEP_*`; 0 = this system does not say.
    pub fn net_step(&self) -> u32 {
        if self.has(core::mem::offset_of!(SysApi, net_step) + core::mem::size_of::<usize>()) { (self.0.net_step)(self.0.ctx) } else { 0 }
    }

    /// Code of the language to speak, for example `b"uk\0\0"`; English on a system that does not say. List the languages in
    /// `metadata.json`: then it is always one of them.
    pub fn language(&self) -> [u8; 4] {
        if self.has(core::mem::offset_of!(SysApi, language) + core::mem::size_of::<usize>()) { (self.0.language)(self.0.ctx).to_le_bytes() } else { *b"en\0\0" }
    }

    pub fn net_stop(&self) {
        if self.has_net() {
            (self.0.net_stop)(self.0.ctx)
        }
    }

    /// Connect to `host` over TLS; it must prove who it is. `Err`: one of `net::*`. Needs the `internet` permission.
    pub fn secure_open(&self, host: &str, port: u16) -> Result<(), i32> {
        if !self.has(core::mem::offset_of!(SysApi, secure_recv) + core::mem::size_of::<usize>()) {
            return Err(net::UNSUPPORTED);
        }
        match (self.0.secure_open)(self.0.ctx, host.as_ptr(), host.len(), port as u32) {
            0 => Ok(()),
            e => Err(e),
        }
    }

    /// How many bytes were taken; 0 = no room yet. They leave with the next `secure_recv`. Only after `secure_open`.
    pub fn secure_send(&self, data: &[u8]) -> Result<usize, i32> {
        let n = (self.0.secure_send)(self.0.ctx, data.as_ptr(), data.len());
        usize::try_from(n).map_err(|_| n)
    }

    /// What the server says, 0 bytes = nothing yet. Only when it is its turn. `Err`: it is over, `net::END` = closed by the server.
    pub fn secure_recv(&self, buf: &mut [u8]) -> Result<usize, i32> {
        let n = (self.0.secure_recv)(self.0.ctx, buf.as_mut_ptr(), buf.len());
        usize::try_from(n).map_err(|_| n)
    }

    /// Seal the first `len` bytes of `data` for the card (`SEALED` more). Only this app on this phone opens them. The new length.
    pub fn seal(&self, data: &mut [u8], len: usize) -> Option<usize> {
        if !self.has(core::mem::offset_of!(SysApi, secret_open) + core::mem::size_of::<usize>()) || len > data.len() {
            return None;
        }
        usize::try_from((self.0.secret_seal)(self.0.ctx, data.as_mut_ptr(), len, data.len())).ok()
    }

    /// Open it again. `None`: it cannot be opened any more, ask the user anew.
    pub fn unseal(&self, data: &mut [u8]) -> Option<usize> {
        if !self.has(core::mem::offset_of!(SysApi, secret_open) + core::mem::size_of::<usize>()) {
            return None;
        }
        usize::try_from((self.0.secret_open)(self.0.ctx, data.as_mut_ptr(), data.len())).ok()
    }

    pub fn read_file(&self, path: &str, offset: u32, buf: &mut [u8]) -> Option<usize> {
        let n = (self.0.file_read)(self.0.ctx, path.as_ptr(), path.len(), offset, buf.as_mut_ptr(), buf.len());
        (n >= 0).then_some(n as usize)
    }
}

/// Format a u32 into `buf`, returning the used `&str`.
pub fn fmt_u32(mut n: u32, buf: &mut [u8; 10]) -> &str {
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    core::str::from_utf8(&buf[i..]).unwrap()
}

/// On target an app that panics just spins (a watchdog/End-key policy belongs to the OS).
#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
