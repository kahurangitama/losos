//! Hardware abstraction traits. No implementations of real hardware live here.
#![no_std]

use sc_abi::{Header, SysApi};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotFound,
    Io,
    Unsupported,
    TooLarge,
}

/// A set of screen rows (up to 320), used to tell a display which parts of a frame changed.
#[derive(Clone, Copy, Default)]
pub struct Rows([u32; 10]);

impl Rows {
    pub const NONE: Rows = Rows([0; 10]);

    /// Add rows `y0..=y1`.
    pub fn add(&mut self, y0: u16, y1: u16) {
        for y in y0..=y1.min(319) {
            self.0[y as usize / 32] |= 1 << (y % 32);
        }
    }

    pub fn contains(&self, y: u16) -> bool {
        self.0.get(y as usize / 32).is_some_and(|w| w & 1 << (y % 32) != 0)
    }
}

/// Pixel sink for an LCD. RGB565, no framebuffer required (saves RAM).
pub trait Display {
    fn width(&self) -> u16;
    fn height(&self) -> u16;
    /// Set the inclusive write window; subsequent pixels fill it row-major.
    fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16);
    fn write_pixels(&mut self, px: &[u16]);
    fn set_backlight(&mut self, level: u8);
    /// Audio lab: change how the panel itself runs (0 = normal, 1 = display off, 2 = column inversion, 3 = faster frame rate),
    /// to find out whether the panel's refresh is heard in the speaker. Panels without such a switch ignore it.
    fn panel_test(&mut self, _mode: u8) {}
    /// Present pending drawing. Immediate-mode displays (and the simulator) need nothing here;
    /// framebuffer-backed displays DMA the frame to the panel.
    fn flush(&mut self) {}
    /// Block until the panel has received everything sent to it so far.
    fn wait_idle(&mut self) {}
    /// The display's own full-screen framebuffer, if it has one and can show caller-owned frames with [`Self::present`].
    fn framebuffer(&mut self) -> Option<*mut u16> {
        None
    }
    /// Show `frame`, a complete `width * height` image of which only `changed` differs from what is on the panel.
    /// May return while the transfer is still running: `frame` must not be modified until the next `present` or
    /// [`Self::wait_idle`] has returned. `frame` also becomes the target of `write_pixels`.
    ///
    /// # Safety
    /// `frame` must point to `width * height` pixels, 4-byte aligned, that stay valid while it is the current frame.
    unsafe fn present(&mut self, _frame: *mut u16, _changed: &Rows) {}
    /// Allow transferring only the changed rows of a frame (on by default; off is for benchmarks).
    fn set_partial_updates(&mut self, _on: bool) {}
    /// Enable workarounds for transfer glitches, if the display has any (on by default; off is for diagnostics).
    fn set_transfer_guard(&mut self, _on: bool) {}

    /// Fill the current window with `count` pixels of one colour.
    fn fill(&mut self, color: u16, mut count: u32) {
        let buf = [color; 64];
        while count > 0 {
            let n = count.min(buf.len() as u32) as usize;
            self.write_pixels(&buf[..n]);
            count -= n as u32;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyEvent {
    /// One of `sc_abi::key::*`
    pub key: u16,
    pub pressed: bool,
}

pub trait Keypad {
    /// Non-blocking; returns the next debounced key transition, if any.
    fn poll(&mut self) -> Option<KeyEvent>;
}

/// Read-only view of the SD card filesystem (the OS never writes apps).
pub trait Storage {
    /// Call `f(name, size)` for each regular file in `dir`.
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error>;
    fn read(&mut self, path: &str, offset: u32, buf: &mut [u8]) -> Result<usize, Error>;
    /// Like `list` but also reports sub-directories: `f(name, size, is_dir)`.
    fn list_ex(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        self.list(dir, &mut |n, s| f(n, s, false))
    }
    /// Like `list_ex`, with long file names where the filesystem has them. Every reported name must be openable.
    fn list_long(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        self.list_ex(dir, f)
    }
    /// Capacity of the volume that holds `path`, as `(total, free)` in KiB. `free` is `None` where counting it would
    /// be slow.
    fn space(&mut self, _path: &str) -> Option<(u32, Option<u32>)> {
        None
    }
    /// Create or replace the file at `path` (its folder must exist) with `data`.
    /// Like `write_file` for the contents `head` followed by `data`.
    fn write_file_parts(&mut self, _path: &str, _head: &[u8], _data: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    fn write_file(&mut self, _path: &str, _data: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Delete a file or an empty folder.
    fn remove(&mut self, _path: &str) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    fn mkdir(&mut self, _path: &str) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// The card itself, for handing it to a USB host. While someone else writes to it the OS must not use the
    /// filesystem; call [`Storage::remount`] afterwards.
    fn raw_device(&mut self) -> Option<&mut dyn BlockDevice> {
        None
    }
    /// Forget everything cached about the volume (it was changed behind our back).
    fn remount(&mut self) {}
}

/// Command/data bus an LCD controller is attached to (SPI, 8080 parallel, SoC LCM block...).
/// Panel drivers are written against this so they work on any SoC bus. Pixels do not travel
/// through here: the SoC's display DMA moves the framebuffer.
pub trait LcdBus {
    fn write_cmd(&mut self, cmd: u8);
    fn write_data(&mut self, data: &[u8]);
    /// Send `cmd`, then read `n` (1..=4) bytes of response, first byte most significant.
    fn read(&mut self, cmd: u8, n: u8) -> u32;
    fn delay_ms(&mut self, ms: u32);
}

/// Panel read/write cycle timings in nanoseconds (from the controller datasheet).
#[derive(Clone, Copy)]
pub struct McuTiming {
    pub rcss: u16,
    pub rlpw: u16,
    pub rhpw: u16,
    pub wcss: u16,
    pub wlpw: u16,
    pub whpw: u16,
}

/// 512-byte-sector block device (SD card).
pub trait BlockDevice {
    fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error>;
    /// Read `out.len() / 512` consecutive blocks (a whole number of them). Devices with a multi-block command override this;
    /// one command per run is much faster on SD cards than one per block.
    fn read_blocks(&mut self, lba: u32, out: &mut [u8]) -> Result<(), Error> {
        for (i, b) in out.chunks_exact_mut(512).enumerate() {
            self.read_block(lba + i as u32, b.try_into().map_err(|_| Error::Io)?)?;
        }
        Ok(())
    }
    /// Write one 512-byte block. Read-only devices keep this default.
    fn write_block(&mut self, _lba: u32, _buf: &[u8; 512]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Number of 512-byte blocks, if the device can tell.
    fn block_count(&mut self) -> Option<u32> {
        None
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Battery {
    /// 0..=100
    pub percent: u8,
    pub millivolts: u16,
    /// raw converter reading behind `millivolts`, for diagnostics
    pub raw: u16,
    /// what the converter reads at 4200 mV and at 3600 mV, also for diagnostics
    pub calibration: (u16, u16),
    /// a charger or USB power is connected
    pub charging: bool,
    /// the charger status register as read (CHGR_STATUS), shown on the Hardware page
    pub charger: u16,
}

/// Misc CPU / board services.
/// What [`Platform::usb_poll`] saw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UsbState {
    Unavailable,
    /// No host is talking to us (no cable, or it is only a charger).
    Idle,
    /// A host reset and addressed us, but has not selected the configuration yet.
    Enumerating,
    /// The host has the disk.
    Ready,
}

pub trait Platform {
    /// Read the OS's saved record `slot` (see [`records`]) into `buf` and return its length, 0 if nothing has been
    /// saved yet. `Error::Unsupported` means there is nowhere to save to.
    fn load_record(&mut self, _slot: usize, _buf: &mut [u8]) -> Result<usize, Error> {
        Err(Error::Unsupported)
    }
    /// Replace the OS's saved record `slot`. After a failure or a power cut the previous contents are still there.
    fn save_record(&mut self, _slot: usize, _data: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Talk to the flash chip the records are kept on, without changing anything.
    fn probe_flash(&mut self) -> Option<FlashProbe> {
        None
    }
    /// Live tuning of the audio output chain, for the Audio test page: number of knobs.
    fn audio_tune_count(&self) -> usize {
        0
    }
    /// Name, largest value and current value of knob `i`.
    fn audio_tune_info(&self, _i: usize) -> Option<(&'static str, u8, u8)> {
        None
    }
    fn audio_tune_set(&mut self, _i: usize, _v: u8) {}
    /// Allow or forbid the loudspeaker amplifier (a phone with a broken speaker plays on the headset only).
    fn audio_speaker(&mut self, _on: bool) {}
    /// How many times the output queue ran dry while playing since the last `audio_open` (diagnostics).
    fn audio_dry(&self) -> u32 {
        0
    }
    /// Start acting as a USB mass-storage device. False if there is no USB device controller.
    fn usb_open(&mut self) -> bool {
        false
    }
    /// Serve the host for a moment (call often). `disk` is the card.
    fn usb_poll(&mut self, _disk: &mut dyn BlockDevice) -> UsbState {
        UsbState::Unavailable
    }
    /// Stop being a USB device.
    fn usb_close(&mut self) {}
    /// Whether the board has a switch for the USB type A output (power bank mode).
    fn power_bank_supported(&self) -> bool {
        false
    }
    /// Switch the USB type A output. Returns false if it cannot. The caller has already checked the battery.
    fn power_bank_set(&mut self, _on: bool) -> bool {
        false
    }
    fn millis(&self) -> u32;
    /// Sleep the core until an interrupt or `max_ms` elapses.
    fn idle(&mut self, max_ms: u32);
    fn log(&mut self, msg: &str);
    /// Seconds counted by a clock that keeps running while the device is off. Its origin is arbitrary.
    fn rtc_seconds(&self) -> Option<u32> {
        None
    }
    /// Measure the battery. `None` if the board cannot.
    fn battery(&mut self) -> Option<Battery> {
        None
    }
    /// The ADC reading stock uses to pick the speaker amplifier (above 3071 = amplifier B).
    fn speaker_select_reading(&mut self) -> Option<u16> {
        None
    }
    /// Which DMA channels (bit `n - 1` for channel `n`) have the link-list registers of a "full" channel. Probed
    /// without starting anything; `None` if the board cannot tell.
    fn dma_full_channels(&mut self) -> Option<u32> {
        None
    }
    /// The jack and charger inputs as the chip sees them: [pad inputs 0..=3, analog-die inputs 16..=23] read with the input
    /// sampling enabled, then the same two read with it disabled (what the data register shows depends on the mask register).
    /// In the analog bytes bit 5 is the headset detector, bit 4 the headset button, bit 2 the charger interrupt. `None` if the
    /// board cannot tell.
    fn jack_raw(&mut self) -> Option<[u8; 4]> {
        None
    }
    /// Raw registers of the battery measurement, to show when [`Platform::battery`] fails.
    fn battery_registers(&mut self) -> Option<[u16; 4]> {
        None
    }
    /// Make freshly written code visible to the instruction stream (ARM926: clean D-cache, invalidate I-cache).
    fn sync_code(&mut self, _start: *const u8, _len: usize) {}
    /// Open the audio output: mono signed 16-bit PCM at `rate_hz` (see `sc_abi::AUDIO_RATES`). Returns false if the
    /// board has no audio backend or the rate is unsupported. Default: no audio.
    fn audio_open(&mut self, _rate_hz: u32) -> bool {
        false
    }
    /// Queue samples for playback without blocking; returns how many were taken. The backend drains its queue by
    /// itself (DMA/interrupt, or from `idle`/polling), so callers only need to keep it topped up.
    fn audio_write(&mut self, _pcm: &[i16]) -> usize {
        0
    }
    /// Free space in the queue, in samples.
    fn audio_space(&self) -> usize {
        0
    }
    /// 0 = mute ..= 255 = full scale.
    fn audio_set_volume(&mut self, _volume: u8) {}
    /// Stop playback and drop queued samples. Must be harmless when audio is not open.
    fn audio_close(&mut self) {}
    /// Transfer control to a loaded app. Default: jump to `base + entry_offset`.
    ///
    /// # Safety
    /// `base` must point to a fully relocated, synced image for `hdr`; `uri` is NUL-terminated.
    /// Deliberately has no `self`: the app re-enters the OS through `api.ctx`, so no
    /// `&mut` borrow of the platform may be live across the call.
    unsafe fn call_app(base: *mut u8, hdr: &Header, api: *const SysApi, uri: *const u8) -> i32
    where
        Self: Sized,
    {
        let f: sc_abi::AppEntry = core::mem::transmute(base as usize + hdr.entry_offset as usize);
        f(api, uri)
    }
}

pub mod records;

/// What [`Platform::probe_flash`] found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FlashProbe {
    /// JEDEC id: manufacturer, type, capacity.
    pub id: u32,
    pub status: u8,
    /// Why the chip will not be written to, `None` if all checks passed.
    pub problem: Option<&'static str>,
}
