//! Hardware abstraction traits. No implementations of real hardware live here.
#![no_std]

use sc_abi::{Header, SysApi};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotFound,
    Io,
    Unsupported,
    TooLarge,
    /// Not now; the same call works a little later.
    Busy,
}

/// A set of screen rows (up to 320), used to tell a display which parts of a frame changed.
#[derive(Clone, Copy, Default)]
pub struct Rows([u32; 10]);

impl Rows {
    pub const NONE: Rows = Rows([0; 10]);
    pub const ALL: Rows = Rows([u32::MAX; 10]);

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

/// How pixels travel to the panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorMode {
    /// 16 bits per pixel (panel COLMOD 0x05): the normal, fast path (LCDC DMA).
    #[default]
    Rgb565,
    /// 18 bits per pixel (panel COLMOD 0x06): 262k colours, the most the panel can show. Costs bus time.
    Rgb666,
}

impl ColorMode {
    pub fn name(self) -> &'static str {
        match self {
            ColorMode::Rgb565 => "RGB565",
            ColorMode::Rgb666 => "RGB666",
        }
    }
}

/// Ramp channels for [`Display::color_ramp`].
pub const RAMP_GREY: u8 = 0;
pub const RAMP_RED: u8 = 1;
pub const RAMP_GREEN: u8 = 2;
pub const RAMP_BLUE: u8 = 3;

/// Pixel `x` of a `w` pixel wide left-to-right ramp as 6-bit `[r, g, b]` (0..=63 spans the whole width).
pub fn ramp_rgb666(x: u16, w: u16, channel: u8) -> [u8; 3] {
    let v = (x as u32 * 63 / (w.max(2) - 1) as u32) as u8;
    match channel {
        RAMP_RED => [v, 0, 0],
        RAMP_GREEN => [0, v, 0],
        RAMP_BLUE => [0, 0, v],
        _ => [v, v, v],
    }
}

/// The same ramp pixel as RGB565: red and blue keep their top 5 bits, so they have half the steps of 666.
pub fn ramp_rgb565(x: u16, w: u16, channel: u8) -> u16 {
    let [r, g, b] = ramp_rgb666(x, w, channel);
    (r as u16 >> 1) << 11 | (g as u16) << 5 | b as u16 >> 1
}

/// How the panel turns levels into light, as the user set it. Zeros = as the maker of the phone set it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Picture {
    /// Another set of voltages and curves instead of the maker's.
    pub soft: bool,
    /// Swing of the voltage on the crystals, `-STEPS..=STEPS`.
    pub contrast: i8,
    /// Middle tones darker or lighter, `-STEPS..=STEPS`.
    pub tones: i8,
}

impl Picture {
    pub const STEPS: i8 = 4;
}

/// Pixel sink for an LCD. RGB565, no framebuffer required (saves RAM).
pub trait Display {
    /// Status when the lab console owns the USB controller.
    fn debug_status(&self) -> Option<&str> { None }

    /// Service the optional tethered console while the current frame is stable.
    fn debug_poll(&mut self) -> Option<KeyEvent> { None }

    fn width(&self) -> u16;
    fn height(&self) -> u16;
    /// Set the inclusive write window; subsequent pixels fill it row-major.
    fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16);
    fn write_pixels(&mut self, px: &[u16]);
    fn set_backlight(&mut self, level: u8);
    /// Audio lab: change how the panel itself runs (0 = normal, 1 = display off, 2 = column inversion, 3 = faster frame rate),
    /// to find out whether the panel's refresh is heard in the speaker. Panels without such a switch ignore it.
    fn panel_test(&mut self, _mode: u8) {}
    /// Choose how the panel is fed from now on and resend the whole frame in it. A display that has only one format ignores this.
    fn set_color_mode(&mut self, _mode: ColorMode) {}
    /// Set the panel's voltages and curves. Shows at once, nothing is redrawn. Panels without it ignore this.
    fn set_picture(&mut self, _picture: Picture) {}
    /// Colour test: paint rows `y0..y0 + h` straight to the panel (not through the frame buffer, so call it after the last
    /// `flush`) with a horizontal ramp of `channel` (`RAMP_*`) in `mode`. The default can only show 565.
    fn color_ramp(&mut self, y0: u16, h: u16, channel: u8, _mode: ColorMode) {
        let w = self.width().min(240);
        let mut row = [0u16; 240];
        for (x, p) in row[..w as usize].iter_mut().enumerate() {
            *p = ramp_rgb565(x as u16, w, channel);
        }
        self.set_window(0, y0, w - 1, y0 + h - 1);
        for _ in 0..h {
            self.write_pixels(&row[..w as usize]);
        }
    }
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
    /// Let the controller put `image` and the picture over it together, and send rows `rows.0..rows.0 + rows.1` of the screen
    /// (black where there is no picture) to the panel, or with `out` into memory as RGB565, `width` pixels a row. Returns when
    /// it is done; the next `flush` or `present` paints over it. `Err(0)` = this display cannot; else a status for the tests.
    fn compose(&mut self, _image: &layer::Layer, _over: Option<(&layer::Layer, layer::Blend)>, _rows: (u16, u16), _out: Option<&mut [u16]>) -> Result<(), u32> {
        Err(0)
    }
    /// Allow transferring only the changed rows of a frame (on by default; off is for benchmarks).
    fn set_partial_updates(&mut self, _on: bool) {}
    /// Enable workarounds for transfer glitches, if the display has any (on by default; off is for diagnostics).
    fn set_transfer_guard(&mut self, _on: bool) {}

    /// Direct access to the pixels of the rectangle `(x, y, w, h)` (inside the screen) of the frame the next `flush` sends:
    /// a pointer to its top-left pixel and the distance between rows in pixels. The caller writes the rectangle and then calls
    /// [`Self::direct_end`]. `None` if the display has no frame buffer to hand out.
    fn direct(&mut self, _x: u16, _y: u16, _w: u16, _h: u16) -> Option<(*mut u16, usize)> {
        None
    }
    /// The rectangle given to [`Self::direct`] was written: send it with the next `flush`.
    fn direct_end(&mut self, _x: u16, _y: u16, _w: u16, _h: u16) {}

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
/// A part of a file received over Bluetooth.
pub struct BtPart<'a> {
    pub name: &'a [u8],
    pub data: &'a [u8],
    pub first: bool,
    /// The file ends here: complete, or broken off (then what is stored is to be deleted).
    pub end: Option<bool>,
}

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
    /// Like `list`: `f(name, size, mark)`. A file with the same name, size and mark has not been written since.
    fn list_marked(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, u32)) -> Result<(), Error> {
        self.list(dir, &mut |n, s| f(n, s, 0))
    }
    /// Capacity of the volume that holds `path`, as `(total, free)` in KiB. `free` is `None` where counting it would
    /// be slow.
    fn space(&mut self, _path: &str) -> Option<(u32, Option<u32>)> {
        None
    }
    /// Like `write_file` for the contents `head` followed by `data`.
    fn write_file_parts(&mut self, _path: &str, _head: &[u8], _data: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Create or replace the file at `path` (its folder must exist) with `data`.
    fn write_file(&mut self, _path: &str, _data: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Add `data` to the end of an existing file.
    fn append(&mut self, _path: &str, _data: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Overwrite part of an existing file, which does not grow.
    fn patch(&mut self, _path: &str, _offset: u32, _data: &[u8]) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Give a file or folder a new (long) name in the same folder.
    fn rename(&mut self, _path: &str, _name: &str) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
    /// Move a file to the path `to`, which names it as well; its folder must exist, and nothing is replaced. The data is not copied.
    fn relocate(&mut self, _path: &str, _to: &str) -> Result<(), Error> {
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
    /// A removable volume (the SD card) is not mounted at the moment: there is no card, or it is not readable. The OS
    /// works without it; its folders are then simply empty.
    fn card_missing(&self) -> bool {
        false
    }
    /// Try to mount a missing removable volume. The implementation limits how often it really tries, because looking for a
    /// card that is not there takes about a second. True if a volume has just appeared.
    fn retry_mount(&mut self) -> bool {
        false
    }
}

/// What `Platform::http_page` may bring; anything else is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Page,
    Picture,
}

/// What has come of a download since the last look at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Http {
    Waiting,
    /// This many bytes were put into the buffer.
    Data(usize),
    /// Everything the server announced has been handed over.
    End,
    Failed(HttpProblem),
}

/// Why there is no file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpProblem {
    /// No network, the connection broke, or the server speaks no TLS 1.3 that we know.
    Network,
    /// The server's certificate is not valid today: most likely the date of the phone is wrong.
    Date,
    /// The server did not prove that it is the one we asked for.
    Untrusted,
    /// Answer of the server: 404 and others, or 0 if it makes no sense.
    Answer(u16),
    /// Not an address that we can use.
    Address,
    /// Only of `Platform::http_page`: the data was the address where the page is now.
    Moved,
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

pub fn mode_is_plain(m: BusMode) -> bool {
    m == BusMode::default()
}

/// How a block device is clocked and fed. All off is the plain mode every card can do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct BusMode {
    /// four data lines instead of one
    pub four_bit: bool,
    /// the controller's own DMA moves the data instead of the CPU
    pub dma: bool,
    /// the card's high-speed mode (48 MHz instead of 24 MHz)
    pub high_speed: bool,
}

/// 512-byte-sector block device (SD card).
pub trait BlockDevice {
    /// The mode in use now.
    fn bus_mode(&self) -> BusMode {
        BusMode::default()
    }
    /// Switch mode. The result is checked by reading block 0 back; false means the device (or its wiring) cannot do it and it is
    /// back in the plain mode.
    fn set_bus_mode(&mut self, _mode: BusMode) -> bool {
        mode_is_plain(_mode)
    }
    /// Diagnostics for the Tests page: [multi-block ok | failures << 8, INT status at the last read failure, CMD12 status,
    /// clock divider byte].
    fn diag(&self) -> [u32; 4] {
        [0; 4]
    }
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
    /// Write `data.len() / 512` consecutive blocks (a whole number of them); see [`BlockDevice::read_blocks`].
    fn write_blocks(&mut self, lba: u32, data: &[u8]) -> Result<(), Error> {
        for (i, b) in data.chunks_exact(512).enumerate() {
            self.write_block(lba + i as u32, b.try_into().map_err(|_| Error::Io)?)?;
        }
        Ok(())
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
    /// the converter reading of the battery detection pin, for the Hardware page
    pub detect: u16,
    /// false = the phone runs from the cable without a battery; `percent` and `millivolts` are the charger's output then
    pub present: bool,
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

/// What one try of [`Platform::deep_sleep`] saw.
#[derive(Clone, Copy, Debug)]
pub struct DeepSleep {
    /// By the 1 ms counter.
    pub ms: u32,
    /// By the calendar clock.
    pub seconds: Option<u32>,
    pub timer: bool,
    pub key: bool,
    /// How long the bus clock ran: much less than `ms` means it was off.
    pub bus_ms: u32,
    /// Supplies off in sleep, and the three registers the vendor's firmware checks before it sleeps deeply.
    pub asleep: [u32; 4],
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
    /// Measure mode `index` of reading the flash, fastest first; `None` past the last one. The mode in use stays.
    fn flash_speed(&mut self, _index: usize) -> Option<FlashSpeed> {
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
    /// How loud the earpiece begins in the next call, 1..=9.
    fn call_volume(&mut self, _level: u8) {}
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
    /// Allow `idle` to halt the core until an interrupt (light sleep). False if the board cannot, or the wake-up timer failed
    /// its check. Off at boot.
    fn set_sleep(&mut self, _on: bool) -> bool {
        false
    }
    /// What the wake-up source probes saw, for the Tests page (see the platform's `sleep` module). All zero if unsupported.
    fn sleep_diag(&self) -> [u32; 8] {
        [0; 8]
    }
    /// Switch the vibration motor on or off (it stays as set: prefer [`Platform::vibrate`]). False if the board has none. Off at boot.
    fn set_vibrator(&mut self, _on: bool) -> bool {
        false
    }
    fn vibrator_on(&self) -> bool {
        false
    }
    /// Vibrate for `ms` milliseconds (the platform caps it at 2 s) and return at once; `idle` ends the pulse. False if the board has no motor.
    fn vibrate(&mut self, _ms: u32) -> bool {
        false
    }
    /// Take a few interrupts and report `[software interrupts (of 3), timer interrupts (of 5), ms the five 10 ms timer periods took, stray lines 0..31, 32..63, ms until an RTC alarm set 3 s ahead came]`. Default: unsupported.
    fn irq_test(&mut self) -> Option<[u32; 6]> {
        None
    }
    /// Decode a baseline JPEG in hardware, each side divided by `1 << shrink` (0..=2). `work` = any memory (64 KiB is plenty), `source`
    /// gives the file from `job.scan` on, `sink` gets the picture. Err = the step that failed (0: unsupported).
    fn jpeg_decode(&mut self, _job: &jpeg::Job, _shrink: u8, _work: &mut [u8], _source: &mut jpeg::Source, _sink: &mut jpeg::Sink) -> Result<(), u32> {
        Err(0)
    }
    /// Encode a 4:2:2 picture (`width` a multiple of 16, `height` of 8) in hardware with the standard codes and the quantisation
    /// tables `quant` (natural order) into `out`, up to and with the end marker; the header is the caller's. `out` starts on a
    /// multiple of 256, `work` holds two strips of 8 rows. Returns the length. Err = the step that failed (0: unsupported).
    fn jpeg_encode(&mut self, _width: usize, _height: usize, _quant: &[[u8; 64]; 2], _work: &mut [u8], _rows: &mut jpeg::Rows, _out: &mut [u8]) -> Result<usize, u32> {
        Err(0)
    }
    /// Unpack data in the chip's own variant of LZMA (`sc-lzma` makes it) in hardware. `packed` and `out` start on a multiple of 32,
    /// and `out` is a multiple of 32 long. Returns the length. Err = the step that failed (0: unsupported).
    fn lzma_unpack(&mut self, _packed: &[u8], _out: &mut [u8]) -> Result<usize, u32> {
        Err(0)
    }
    /// Try deep sleep for `ms` or until a key, up to `stage` (1..=4, see the platform's `deep` module). Err = why not (0: unsupported).
    fn deep_sleep(&mut self, _stage: u8, _ms: u32) -> Result<DeepSleep, u32> {
        Err(0)
    }
    /// Power the SIM card in `slot` (0 or 1), read its network and message store, power it down (Tests page). It writes nothing. `pin` is what the
    /// user typed or empty; it is given to the card once, and only while two tries are left. Default: unsupported.
    fn sim_probe(&mut self, _slot: u8, _pin: &str) -> sim::SimProbe {
        sim::SimProbe::default()
    }
    /// Load the modem's DSP, watch it for a second and stop it again; it only receives. With `ask` it also
    /// **transmits**: a few channel requests to the cell it found, the driver limits how many (Tests page). Default: unsupported.
    fn dsp_probe(&mut self, _ask: bool) -> dsp::DspProbe {
        dsp::DspProbe::default()
    }
    /// Find a cell of the network of the card in `slot` (`pin` as for `sim_probe`). Then do the `job`, once; all but `Job::Listen`
    /// **transmit**, each a few times at most until the phone starts again. Default: unsupported.
    fn gsm_attach(&mut self, _slot: u8, _pin: &str, _job: dsp::Job) -> dsp::Attach {
        dsp::Attach::default()
    }
    /// Register in the network of the card in `slot`, or in the other one if that is silent, and stay there in the background until `gsm_off`. **Transmits.** `pin` as for
    /// `sim_probe`; the other card and DSP functions do nothing meanwhile. False = already on, or unsupported.
    fn gsm_on(&mut self, _slot: u8, _pin: &str) -> bool {
        false
    }
    /// Take leave of the network and stop; `gsm_net` tells when it is `Off`, after some seconds.
    fn gsm_off(&mut self) {}
    /// Connect to the internet once, as soon as the phone is in the network, for a small test; then close. **Transmits, may
    /// cost money**; the driver limits tries and bytes. False = off, or no tries left.
    fn gsm_internet(&mut self) -> bool {
        false
    }
    fn gsm_net(&self) -> dsp::Net {
        dsp::Net::default()
    }
    /// What the connection of `gsm_internet` does now.
    fn gsm_online(&self) -> dsp::Online {
        dsp::Online::NONE
    }
    /// Send one short message, once; `gsm_net().sending` tells what became of it. False = not registered, or one is on its way.
    fn gsm_send(&mut self, _to: &str, _text: &str) -> bool {
        false
    }
    /// Call a number; `gsm_net().call` tells how it goes. False = not registered, a call is there already, or not a number to
    /// call from here: emergency numbers are refused until calls are proven.
    fn gsm_dial(&mut self, _to: &str) -> bool {
        false
    }
    fn gsm_call(&mut self, _order: dsp::Order) {}
    /// Start fetching `url` from byte `from` on; an earlier download is dropped. False = there is no network.
    fn http_get(&mut self, _url: &str, _from: u32) -> bool {
        false
    }
    /// `http_get` for a web page or a picture in one: of any length, also one the server does not know beforehand. The only one that takes
    /// `http://` too: nobody proves then who the server is, and everybody on the way can read and change what comes.
    fn http_page(&mut self, _url: &str, _want: Want) -> bool {
        false
    }
    /// Never waits. After `End` and `Failed` the download is over.
    fn http_poll(&mut self, _buf: &mut [u8]) -> Http {
        Http::Failed(HttpProblem::Network)
    }
    /// Drops a download and a secure connection alike.
    fn http_stop(&mut self) {}
    /// Connect to `host` over TLS, which proves who it is. An earlier download or connection is dropped. False = there is no network.
    fn secure_open(&mut self, _host: &str, _port: u16) -> bool {
        false
    }
    /// How many bytes were taken; they leave with `secure_recv`.
    fn secure_send(&mut self, _data: &[u8]) -> usize {
        0
    }
    /// Never waits. After `End` and `Failed` the connection is over.
    fn secure_recv(&mut self, _buf: &mut [u8]) -> Http {
        Http::Failed(HttpProblem::Network)
    }
    /// A key nobody can guess. `None`: the phone cannot make one.
    fn new_key(&mut self) -> Option<[u8; 32]> {
        None
    }
    /// Seal the first `len` bytes of `data`, which grow; `whose` is needed to open them again. The new length.
    fn seal(&mut self, _key: &[u8; 32], _whose: &[u8], _data: &mut [u8], _len: usize) -> Option<usize> {
        None
    }
    fn unseal(&mut self, _key: &[u8; 32], _whose: &[u8], _data: &mut [u8], _len: usize) -> Option<usize> {
        None
    }
    /// What a download waits for: 0 = not known, else one of `sc_abi::net::STEP_*`.
    fn http_step(&self) -> u32 {
        0
    }
    /// What the clock on the wall says, in seconds since 1970: certificates are only good for some time.
    fn tell_time(&mut self, _seconds: u64) {}
    /// Send a code (USSD) to the network, or the answer to its menu; `gsm_net().ussd` tells how it goes. **Codes may cost money or
    /// change services.** False = not registered, a call or another code is going on, or too long.
    fn gsm_ussd(&mut self, _text: &str) -> bool {
        false
    }
    fn gsm_ussd_stop(&mut self) {}
    /// The last text of the network; its length.
    fn gsm_ussd_text(&self, _to: &mut [u8; dsp::Ussd::TEXT]) -> usize {
        0
    }
    /// The next message that came. The network no longer has it.
    fn gsm_message(&mut self) -> Option<dsp::Tpdu> {
        None
    }
    /// Power up the camera sensor and probe the bus for what answers (read-only; for the Tests page). Default: unsupported.
    fn camera_probe(&mut self) -> camera::CameraProbe {
        camera::CameraProbe::default()
    }
    /// Like `camera_probe`, in stages (0 = the plain probe, 1 = pad levels only, 2 = pad function sweep). `step(n)` is called after each part, so a caller can show how far it got if the hardware hangs.
    fn camera_probe_stage(&mut self, _stage: u8, _step: &mut dyn FnMut(u8)) -> camera::CameraProbe {
        camera::CameraProbe::default()
    }
    /// Run the stock preview start once and capture one 320x240 frame (Tests page; `step(n)` after each part). Default: unsupported.
    fn camera_capture_test(&mut self, _step: &mut dyn FnMut(u8)) -> camera::CaptureProbe {
        camera::CaptureProbe::default()
    }
    /// The Y plane (`TEST_W` x `TEST_H`) of the frame `camera_capture_test` captured.
    fn camera_test_frame(&self) -> &[u8] {
        &[]
    }
    /// Start the camera. None if the board has no usable sensor (or no driver for it yet).
    fn camera_open(&mut self) -> Option<camera::CameraInfo> {
        None
    }
    /// Copy the newest picture, scaled to `w` x `h`, into `dst`. 1 = new picture, 0 = none yet, <0 = error.
    fn camera_frame(&mut self, _dst: &mut [u16], _w: usize, _h: usize) -> i32 {
        -1
    }
    /// `camera_frame` (without `preview`: only the wait for the next frame), and the whole 240x320 picture as the data of a 4:2:2 JPEG:
    /// `quant`, `work` and `out` as for `jpeg_encode`. Returns its length, 0 = none this time, None = no camera, or it cannot do this.
    fn camera_film(&mut self, _preview: Option<(&mut [u16], usize, usize)>, _quant: &[[u8; 64]; 2], _work: &mut [u8], _out: &mut [u8]) -> Option<usize> {
        None
    }
    fn camera_close(&mut self) {}
    /// Power the FM receiver up. False if the board has none or it does not answer.
    fn radio_open(&mut self) -> bool {
        false
    }
    /// Tune to `khz` (`seek` = 0) or start looking for the next station above (> 0) or below (< 0) it.
    fn radio_start(&mut self, _khz: u32, _seek: i32) -> bool {
        false
    }
    /// None while the receiver tunes or seeks.
    fn radio_status(&mut self) -> Option<sc_abi::RadioStatus> {
        None
    }
    fn radio_close(&mut self) {}
    /// 0 (silent) to `RADIO_VOLUME_MAX`.
    fn radio_volume(&mut self, _level: u8) -> bool {
        false
    }
    /// Switch the torch (flashlight) LED. False if the board has none. Off at boot.
    fn set_torch(&mut self, _on: bool) -> bool {
        false
    }
    fn torch_on(&self) -> bool {
        false
    }
    /// Whether light sleep is on.
    fn sleep_on(&self) -> bool {
        false
    }
    /// Start (or stop) the hardware watchdog; the kernel feeds it while it runs. False if the board has none. Off at boot.
    fn set_watchdog(&mut self, _on: bool) -> bool {
        false
    }
    fn watchdog_on(&self) -> bool {
        false
    }
    /// Tell the hardware watchdog (if the board runs one) that the OS is alive. Called by the kernel's event loop, so an app that
    /// stops calling the OS for longer than the watchdog period resets the phone.
    fn watchdog_feed(&mut self) {}
    /// Sleep the core until an interrupt or `max_ms` elapses.
    fn idle(&mut self, max_ms: u32);
    /// The longest `idle` that loses nothing while the screen is dark (a key press ends it early).
    fn nap_ms(&self) -> u32 {
        4
    }
    /// Start the device when `rtc_seconds` reaches `at`, even if it is off then; `None` = never. Cheap to call again with the same time.
    fn rtc_alarm(&mut self, _at: Option<u32>) {}
    /// Switch the device off. Returns only if the board cannot.
    fn power_off(&mut self) {}
    /// Light behind the keys.
    fn set_keypad_light(&mut self, _on: bool) {}
    fn keypad_light_on(&self) -> bool {
        false
    }
    fn log(&mut self, msg: &str);
    /// Seconds counted by a clock that keeps running while the device is off. Its origin is arbitrary.
    fn rtc_seconds(&self) -> Option<u32> {
        None
    }
    /// Stop charging, or let the charger work. False if the board cannot. **Without a battery stopping it switches the phone off**:
    /// the caller knows that there is one.
    fn charger_stop(&mut self, _stop: bool) -> bool {
        false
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
    /// Read-only look at the Bluetooth controller's control words as the stock boot code sees them (nothing is written):
    /// [APB clock enable `0x8b0000a8`, `0x8b0002a0`, window offset `0x8b0002a8`, window size `0x8b0002b0`]. `None` if the board cannot tell.
    fn bt_probe(&mut self) -> Option<[u32; 4]> {
        None
    }
    /// Run the stock "Bluetooth ON" sequence once (load the controller firmware, release its reset) and return
    /// [stage, power status, shared memory word 0, word 1]. Only on explicit request. `None` if the board cannot.
    fn bt_start(&mut self) -> Option<[u32; 4]> {
        None
    }
    /// What the Bluetooth driver knows. `None` if the board has no Bluetooth.
    fn bt_status(&mut self) -> Option<BtStatus> {
        None
    }
    /// For the status bar: `None` = Bluetooth is off, otherwise whether a headset is connected. Cheap, polled all the time.
    fn bt_indicator(&mut self) -> Option<bool> {
        None
    }
    /// The last button pressed on Bluetooth headphones, once: `sc_abi::key::MEDIA_*`. Cheap, polled all the time.
    fn bt_button(&mut self) -> Option<u16> {
        None
    }
    /// Become visible and pairable for a while, or stop that.
    fn bt_visible(&mut self, _on: bool) -> Option<Result<(), u16>> {
        None
    }
    /// Start pairing with a peer selected from the current inquiry result.
    fn bt_pair_laptop(&mut self, _addr: [u8; 6]) -> Option<Result<(), u16>> {
        None
    }
    fn bt_pair_poll(&mut self) -> Option<BtPair> {
        None
    }
    fn bt_pair_confirm(&mut self, _accept: bool) {}
    /// The next part of a file received over Bluetooth. The sender waits until `bt_file_done` says whether it is stored.
    fn bt_file(&mut self) -> Option<BtPart<'_>> {
        None
    }
    fn bt_file_done(&mut self, _stored: bool) {}
    /// A file the sender wants to push, waiting for the user: `(name, size)`.
    fn bt_file_offer(&mut self) -> Option<(&[u8], Option<u32>)> {
        None
    }
    fn bt_file_answer(&mut self, _accept: bool) {}
    /// The link key of the device just paired, once: `(address, key)`. Store it to reconnect without a code.
    fn bt_bond(&mut self) -> Option<([u8; 6], [u8; 16], bool)> {
        None
    }
    /// Wait for a known device (a stored bond) without pairing.
    fn bt_restore(&mut self, _addr: [u8; 6], _key: [u8; 16], _audio: bool) -> bool {
        false
    }
    /// The next part of the file being sent: read it from this file offset, filling the buffer, then call
    /// `bt_send_loaded`.
    fn bt_send_want(&mut self) -> Option<(u32, &mut [u8])> {
        None
    }
    /// The part has been read, or cannot be and the transfer ends.
    fn bt_send_loaded(&mut self, _ok: bool) {}
    /// Send a file of `size` bytes as `name` to the paired device. False while a transfer is in progress or nothing is
    /// paired.
    fn bt_send_start(&mut self, _name: &[u8], _size: usize) -> bool {
        false
    }
    fn bt_send_poll(&mut self) -> BtSend {
        BtSend::Idle
    }
    /// Stop the transfer in progress, if any. This closes the link, so that the peer drops the unfinished file.
    fn bt_send_cancel(&mut self) {}
    /// Extended inquiry (names included) once the controller is up. `None` if it is not up or the board has no Bluetooth.
    fn bt_search(&mut self) -> Option<[u32; 4]> {
        None
    }
    /// Power the controller down; the next `bt_start` begins again at stage 1.
    fn bt_off(&mut self) {}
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
    /// Record the microphone: mono, signed 16-bit, at `rate_hz` (see `sc_abi::MIC_RATES`). Stops playback. `gain`: 0 = quietest ..=
    /// 255 = loudest.
    fn mic_open(&mut self, _rate_hz: u32, _gain: u8) -> bool {
        false
    }
    /// Take the oldest recorded samples, without waiting. `None` if nothing is being recorded, also when other sound ended it.
    /// `pcm` has room for at least 512 samples.
    fn mic_read(&mut self, _pcm: &mut [i16]) -> Option<usize> {
        None
    }
    fn mic_gain(&mut self, _gain: u8) {}
    /// Harmless when nothing is being recorded.
    fn mic_close(&mut self) {}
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

    /// Ask an extension; see `sc_abi::ExtEntry`.
    /// # Safety
    /// As for `call_app`; `arg` is what the kind of extension expects.
    unsafe fn call_ext(base: *mut u8, hdr: &Header, arg: *mut core::ffi::c_void) -> i32
    where
        Self: Sized,
    {
        let f: sc_abi::ExtEntry = core::mem::transmute(base as usize + hdr.entry_offset as usize);
        f(arg)
    }
}

pub mod phone;
pub mod card;
pub mod camera;
pub mod dsp;
pub mod jpeg;
pub mod layer;
pub mod mixer;
pub mod sim;
pub mod vibra;
pub mod records;

/// What the controller answered to the HCI start-up commands.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct BtController {
    /// From Read Buffer Size: ACL payload limit and credits. 0 if not answered.
    pub acl_bytes: u16,
    pub acl_packets: u16,
    /// The local address is set (not all zero, not all ones).
    pub address_ok: bool,
}

/// One device that answered the inquiry. The name comes from its extended inquiry response, if it sent one.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct BtDevice {
    pub addr: [u8; 6],
    /// Class of Device, 24 bits.
    pub class: u32,
    /// dBm, only from RSSI or extended results.
    pub rssi: Option<i8>,
    pub name: [u8; 24],
    pub name_len: u8,
}

/// The last inquiry.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct BtScan {
    pub devices: [BtDevice; 6],
    pub device_count: u8,
}

/// See `Platform::bt_status`.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct BtStatus {
    /// Last start stage done (0 = not started, 12 = HCI up, 13 = searched).
    pub stage: u8,
    /// Error code of the last step (0xe0.. as in `bt_start`), 0 if none.
    pub error: u8,
    /// Set from stage 12 on.
    pub controller: Option<BtController>,
    pub scan: Option<BtScan>,
}

/// Progress of a file sent over Bluetooth.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BtSend {
    Idle,
    /// Percent acknowledged.
    Busy(u8),
    Done,
    /// 1 no link, 2 no push service, 3 RFCOMM, 4 OBEX connect, 5 refused, 6 other.
    Failed(u8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BtPair {
    Waiting,
    Connecting,
    Confirm(u32),
    Paired,
    Failed(u8),
}

/// One way to read the flash the firmware is in, see [`Platform::flash_speed`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FlashSpeed {
    pub name: &'static str,
    pub kib_s: u32,
    pub state: FlashState,
    /// The one in use.
    pub active: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FlashState {
    /// The chip or its settings do not allow it.
    Unsupported,
    /// It read something else than the plain mode.
    Wrong,
    Good,
}

/// What [`Platform::probe_flash`] found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FlashProbe {
    /// JEDEC id: manufacturer, type, capacity.
    pub id: u32,
    pub status: u8,
    /// Why the chip will not be written to, `None` if all checks passed.
    pub problem: Option<&'static str>,
}
