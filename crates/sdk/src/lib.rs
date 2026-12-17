//! App-side SDK. Apps depend only on this crate (and transitively `sc-abi`) — never on the
//! kernel, HAL or any driver.
#![no_std]

pub use sc_abi::{key, AUDIO_RATES, Event, ScreenInfo, SysApi, EV_KEY_DOWN, EV_KEY_UP, EV_NONE, EV_QUIT, EV_TIMER};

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

    /// Start mono s16 output at `rate_hz` (one of `AUDIO_RATES`). False if unavailable: carry on silently.
    pub fn audio_open(&self, rate_hz: u32) -> bool {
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
