//! SC6531E peripheral drivers: platform services, keypad, SD host.
//!
//! Register facts come from the `sc6531efm` emulator (which boots the real vendor firmware) and
//! from the hardware-proven fpdoom project (Unlicense), whose init sequences are mirrored here.
//!
//! | block            | address      | used for |
//! |------------------|--------------|----------|
//! | keypad           | 0x8700_0000  | event slots, matrix idx = col*5+row |
//! | system timer     | 0x8100_3000  | +0x0c: free-running 1 ms counter |
//! | SD host (SDHCI)  | 0x2070_0000  | SDIO0, standard layout + SPRD clock/reset bits |
//! | UART0            | 0x8300_0000  | debug TX |
//! | EIC (analog die) | 0x8200_1200  | bit 1 = power key (the red/END key) |
//! | RTC (analog die) | 0x8200_1180  | second, minute, hour, day counters |
//! | AUXADC (ana. die)| 0x8200_1300  | channel 2 = battery voltage |
use crate::hw::*;
use sc_hal::phone::Part;
use sc_hal::{Battery, BlockDevice, Error, KeyEvent, Keypad, Platform};

const UART0_TX: usize = 0x8300_0000;

pub use crate::hw::{delay_ms, millis};

#[derive(Default)]
pub struct Sc6531ePlatform {
    preview: Option<crate::camera::Preview>,
    /// Lives in the camera's memory: gone before a camera opens.
    #[cfg(feature = "https")]
    load: Option<crate::net::Load>,
    #[cfg(feature = "https")]
    talk: Option<crate::net::Talk>,
}
static mut TORCH: bool = false;
static mut USB: crate::usb::UsbMsc = crate::usb::UsbMsc::new();
/// Debug builds: when the current USB storage session started; 0 once a computer connected.
static mut USB_OPEN: bool = false;
#[cfg(feature = "usb-debug")]
static mut USB_SESSION_AT: u32 = 0;
impl Sc6531ePlatform {
    /// Open the camera again after a stop that restarting the DCAM did not cure. The caller has had its answer "no picture yet".
    fn revive_camera(&mut self) {
        if self.preview.as_ref().is_some_and(|p| p.stopped) {
            self.preview = None; // switches the sensor off first
            self.preview = crate::camera::Preview::open();
        }
    }
}

impl Platform for Sc6531ePlatform {
    fn millis(&self) -> u32 {
        millis()
    }
    /// With light sleep on (`set_sleep`): halts the core until the timer-0 interrupt (see `sleep`); otherwise, or when the timer
    /// failed its probe, busy-waits on the 1 ms counter.
    fn idle(&mut self, max_ms: u32) {
        // wake in time to end a vibration pulse
        let max_ms = crate::vibra::limit(max_ms);
        {
            crate::fm::sound_poll();
            crate::bt::sound_poll();
        }
        if !(crate::sleep::enabled() && crate::sleep::light_sleep(max_ms)) {
            delay_ms(max_ms.max(1));
        }
        crate::vibra::service();
    }
    fn set_vibrator(&mut self, on: bool) -> bool {
        crate::vibra::set(on);
        true
    }
    fn vibrator_on(&self) -> bool {
        crate::vibra::is_on()
    }
    fn vibrate(&mut self, ms: u32) -> bool {
        crate::vibra::pulse(ms);
        true
    }
    fn watchdog_feed(&mut self) {
        crate::cpu::mark(5);
        if crate::watchdog::enabled() {
            crate::watchdog::feed();
        }
    }
    fn nap_ms(&self) -> u32 {
        // sound and radio links are fed from the event loop
        let usb = unsafe { USB_OPEN };
        let busy = usb || crate::audio::active() || crate::audio::voice::active() || crate::fm::status().is_some() || crate::vibra::is_on() || self.preview.is_some();
        let busy = busy || crate::bt::indicator().is_some();
        #[cfg(feature = "https")]
        let busy = busy || self.load.is_some();
        if busy || !crate::sleep::enabled() { 4 } else { 30 }
    }
    fn rtc_alarm(&mut self, at: Option<u32>) {
        crate::power::rtc_alarm(at)
    }
    fn power_off(&mut self) {
        crate::dsp::service::finish();
        crate::power::power_off()
    }
    fn set_keypad_light(&mut self, on: bool) {
        crate::power::keypad_light(on)
    }
    fn keypad_light_on(&self) -> bool {
        crate::power::keypad_light_on()
    }
    fn set_sleep(&mut self, on: bool) -> bool {
        crate::sleep::set_enabled(on)
    }
    fn sleep_diag(&self) -> [u32; 8] {
        crate::sleep::diag()
    }
    fn sleep_on(&self) -> bool {
        crate::sleep::enabled()
    }
    /// The torch LED is GPIO 1 (bank 0, bit 1), active high: the stock firmware's board table entry 89 is
    /// `{type GPIO, active high, pin 1}` and its `Torchlight` code calls the driver with id 89 (docs/TORCH.md).
    fn set_torch(&mut self, on: bool) -> bool {
        let Some(line) = crate::phone().map_or(Some(crate::board::TORCH_GPIO), |p| p.torch()) else { return false };
        crate::board::gpio_out(line, on);
        unsafe { TORCH = on };
        true
    }
    fn torch_on(&self) -> bool {
        unsafe { TORCH }
    }
    fn camera_open(&mut self) -> Option<sc_hal::camera::CameraInfo> {
        use sc_hal::camera::{CameraInfo, SRC_H, SRC_W};
        self.http_stop();
        self.camera_close();
        if !crate::allowed(Part::Camera) {
            return None;
        }
        self.preview = Some(crate::camera::Preview::open()?);
        // the sensor's portrait frame; `camera_frame` also gives 4:3 views cut from its middle
        Some(CameraInfo::named(SRC_W as u16, SRC_H as u16, "BF30A2", false))
    }
    fn camera_frame(&mut self, dst: &mut [u16], w: usize, h: usize) -> i32 {
        let r = self.preview.as_mut().map_or(-1, |p| p.frame(dst, w, h));
        self.revive_camera();
        r
    }
    fn camera_film(&mut self, preview: Option<(&mut [u16], usize, usize)>, quant: &[[u8; 64]; 2], work: &mut [u8], out: &mut [u8]) -> Option<usize> {
        let r = self.preview.as_mut()?.film(preview, quant, work, out);
        self.revive_camera();
        r
    }
    fn camera_close(&mut self) {
        self.preview = None;
    }
    fn irq_test(&mut self) -> Option<[u32; 6]> {
        crate::irq::self_test()
    }
    fn jpeg_encode(&mut self, width: usize, height: usize, quant: &[[u8; 64]; 2], work: &mut [u8], rows: &mut sc_hal::jpeg::Rows, out: &mut [u8]) -> Result<usize, u32> {
        crate::jpeg::encode(width, height, quant, work, rows, out)
    }
    fn jpeg_decode(&mut self, job: &sc_hal::jpeg::Job, shrink: u8, work: &mut [u8], source: &mut sc_hal::jpeg::Source, sink: &mut sc_hal::jpeg::Sink) -> Result<(), u32> {
        // the decoder writes through the camera's memory interface
        self.camera_close();
        crate::jpeg::decode(job, shrink, work, source, sink)
    }
    fn lzma_unpack(&mut self, packed: &[u8], out: &mut [u8]) -> Result<usize, u32> {
        crate::lzma::unpack(packed, out)
    }
    fn deep_sleep(&mut self, stage: u8, ms: u32) -> Result<sc_hal::DeepSleep, u32> {
        // SAFETY: as in `usb_open`.
        if unsafe { USB_OPEN } || self.preview.is_some() {
            return Err(9);
        }
        crate::deep::sleep(stage, ms)
    }
    fn sim_probe(&mut self, slot: u8, pin: &str) -> sc_hal::sim::SimProbe {
        if crate::task::running() || !crate::allowed(Part::Modem) {
            return Default::default();
        }
        crate::sim::probe(slot as usize, pin)
    }
    fn dsp_probe(&mut self, ask: bool) -> sc_hal::dsp::DspProbe {
        if !crate::allowed(Part::Modem) {
            return Default::default();
        }
        if crate::task::running() {
            return if !ask { crate::dsp::service::rehearse() } else { Default::default() };
        }
        crate::audio::voice::follow(true, false);
        let p = crate::dsp::probe(ask);
        crate::audio::voice::follow(false, false);
        p
    }
    fn gsm_attach(&mut self, slot: u8, pin: &str, job: sc_hal::dsp::Job) -> sc_hal::dsp::Attach {
        if crate::task::running() || !crate::allowed(Part::Modem) {
            return Default::default();
        }
        crate::dsp::attach::attach(slot as usize, pin, job)
    }
    fn gsm_on(&mut self, slot: u8, pin: &str) -> bool {
        if !crate::allowed(Part::Modem) {
            return false;
        }
        if !crate::task::running() {
            crate::audio::voice::prepare();
        }
        crate::dsp::service::on(slot, pin)
    }
    fn gsm_off(&mut self) {
        crate::dsp::service::off()
    }
    fn gsm_internet(&mut self) -> bool {
        crate::dsp::service::internet()
    }
    fn gsm_online(&self) -> sc_hal::dsp::Online {
        crate::dsp::online()
    }
    #[cfg(feature = "https")]
    fn http_get(&mut self, url: &str, from: u32) -> bool {
        self.http_stop();
        if self.preview.is_none() {
            self.load = crate::net::Load::file(url, from);
        }
        self.load.is_some()
    }
    #[cfg(feature = "https")]
    fn http_page(&mut self, url: &str, want: sc_hal::Want) -> bool {
        self.http_stop();
        if self.preview.is_none() {
            self.load = crate::net::Load::page(url, want);
        }
        self.load.is_some()
    }
    #[cfg(feature = "https")]
    fn http_poll(&mut self, buf: &mut [u8]) -> sc_hal::Http {
        use sc_hal::{Http, HttpProblem};
        let r = self.load.as_mut().map_or(Http::Failed(HttpProblem::Network), |l| l.poll(buf));
        if matches!(r, Http::End | Http::Failed(_)) {
            self.load = None;
        }
        r
    }
    #[cfg(feature = "https")]
    fn http_step(&self) -> u32 {
        if self.load.is_some() || self.talk.is_some() { crate::net::step() } else { 0 }
    }
    #[cfg(feature = "https")]
    fn http_stop(&mut self) {
        (self.load, self.talk) = (None, None);
    }
    #[cfg(feature = "https")]
    fn secure_open(&mut self, host: &str, port: u16) -> bool {
        self.http_stop();
        if self.preview.is_none() {
            self.talk = crate::net::Talk::to(host, port);
        }
        self.talk.is_some()
    }
    #[cfg(feature = "https")]
    fn secure_send(&mut self, data: &[u8]) -> usize {
        self.talk.as_mut().map_or(0, |t| t.send(data))
    }
    #[cfg(feature = "https")]
    fn secure_recv(&mut self, buf: &mut [u8]) -> sc_hal::Http {
        use sc_hal::{Http, HttpProblem};
        let r = self.talk.as_mut().map_or(Http::Failed(HttpProblem::Network), |t| t.recv(buf));
        if matches!(r, Http::End | Http::Failed(_)) {
            self.talk = None;
        }
        r
    }
    #[cfg(feature = "https")]
    fn new_key(&mut self) -> Option<[u8; 32]> {
        Some(crate::net::new_key())
    }
    #[cfg(feature = "https")]
    fn seal(&mut self, key: &[u8; 32], whose: &[u8], data: &mut [u8], len: usize) -> Option<usize> {
        crate::net::seal(key, whose, data, len)
    }
    #[cfg(feature = "https")]
    fn unseal(&mut self, key: &[u8; 32], whose: &[u8], data: &mut [u8], len: usize) -> Option<usize> {
        sc_https::open(key, whose, data, len)
    }
    #[cfg(feature = "https")]
    fn tell_time(&mut self, seconds: u64) {
        crate::net::tell_time(seconds)
    }
    fn gsm_net(&self) -> sc_hal::dsp::Net {
        let mut net = crate::dsp::service::net();
        // asked for all the time: the place where the codec follows the call
        crate::audio::voice::follow(net.call.alive() && net.call.state != sc_hal::dsp::CallState::Incoming, net.call.speaker);
        (net.sound, net.heard) = crate::audio::voice::seen();
        net
    }
    fn gsm_send(&mut self, to: &str, text: &str) -> bool {
        crate::dsp::service::send(to, text)
    }
    fn gsm_dial(&mut self, to: &str) -> bool {
        crate::dsp::service::dial(to)
    }
    fn gsm_call(&mut self, order: sc_hal::dsp::Order) {
        // switched off in the settings
        if order != sc_hal::dsp::Order::Speaker(true) || crate::audio::speaker_allowed() {
            crate::dsp::service::command(order)
        }
    }
    fn gsm_ussd(&mut self, text: &str) -> bool {
        crate::dsp::service::ussd(text)
    }
    fn gsm_ussd_stop(&mut self) {
        crate::dsp::service::ussd_stop()
    }
    fn gsm_ussd_text(&self, to: &mut [u8; sc_hal::dsp::Ussd::TEXT]) -> usize {
        crate::dsp::service::ussd_text(to)
    }
    fn gsm_message(&mut self) -> Option<sc_hal::dsp::Tpdu> {
        crate::dsp::service::message()
    }
    fn camera_probe(&mut self) -> sc_hal::camera::CameraProbe {
        if !crate::allowed(Part::Camera) {
            return Default::default();
        }
        self.camera_close();
        crate::camera::probe(0, &mut |_| {})
    }
    fn camera_capture_test(&mut self, step: &mut dyn FnMut(u8)) -> sc_hal::camera::CaptureProbe {
        if !crate::allowed(Part::Camera) {
            return Default::default();
        }
        self.camera_close();
        crate::camera::capture(step)
    }
    fn camera_test_frame(&self) -> &[u8] {
        crate::camera::test_frame()
    }
    fn camera_probe_stage(&mut self, stage: u8, step: &mut dyn FnMut(u8)) -> sc_hal::camera::CameraProbe {
        if !crate::allowed(Part::Camera) {
            return Default::default();
        }
        self.camera_close();
        crate::camera::probe(stage, step)
    }
    #[cfg(feature = "watchdog")]
    fn set_watchdog(&mut self, on: bool) -> bool {
        crate::watchdog::set_enabled(on)
    }
    fn watchdog_on(&self) -> bool {
        crate::watchdog::enabled()
    }
    /// To the serial port, in a debug build.
    fn log(&mut self, msg: &str) {
        if !cfg!(feature = "usb-debug") {
            return;
        }
        for b in msg.bytes().chain(core::iter::once(b'\n')) {
            wr(UART0_TX, b as u32);
        }
    }
    fn load_record(&mut self, slot: usize, buf: &mut [u8]) -> Result<usize, Error> {
        sc_hal::records::load(&mut crate::nor::Records, slot, buf)
    }
    fn save_record(&mut self, slot: usize, data: &[u8]) -> Result<(), Error> {
        if crate::cpu::trial() {
            return Err(Error::Unsupported);
        }
        crate::dsp::service::quiet(|| sc_hal::records::save(&mut crate::nor::Records, slot, data)).unwrap_or(Err(Error::Busy))
    }
    fn probe_flash(&mut self) -> Option<sc_hal::FlashProbe> {
        Some(crate::nor::probe())
    }
    #[cfg(not(any(feature = "adcfind", feature = "camhook")))]
    fn flash_speed(&mut self, index: usize) -> Option<sc_hal::FlashSpeed> {
        crate::nor::speed::measure(index)
    }
    fn rtc_seconds(&self) -> Option<u32> {
        crate::power::rtc_seconds()
    }
    fn jack_raw(&mut self) -> Option<[u8; 4]> {
        Some(crate::power::jack_raw())
    }
    fn bt_start(&mut self) -> Option<[u32; 4]> {
        crate::allowed(Part::Bluetooth).then(crate::bt::start)
    }
    fn bt_status(&mut self) -> Option<sc_hal::BtStatus> {
        Some(crate::bt::status())
    }
    fn bt_indicator(&mut self) -> Option<bool> {
        crate::bt::indicator()
    }
    fn bt_button(&mut self) -> Option<u16> {
        crate::bt::button()
    }
    fn bt_visible(&mut self, on: bool) -> Option<Result<(), u16>> {
        Some(crate::bt::visible(on))
    }
    fn bt_pair_laptop(&mut self, addr: [u8; 6]) -> Option<Result<(), u16>> {
        Some(crate::bt::pair_laptop(addr))
    }
    fn bt_pair_poll(&mut self) -> Option<sc_hal::BtPair> {
        crate::bt::pair_poll()
    }
    fn bt_file(&mut self) -> Option<sc_hal::BtPart<'_>> {
        crate::bt::file()
    }
    fn bt_bond(&mut self) -> Option<([u8; 6], [u8; 16], bool)> {
        crate::bt::bond()
    }
    fn bt_restore(&mut self, addr: [u8; 6], key: [u8; 16], audio: bool) -> bool {
        crate::bt::restore(addr, key, audio)
    }
    fn bt_send_want(&mut self) -> Option<(u32, &mut [u8])> {
        crate::bt::send_want().map(|(at, b)| (at, b))
    }
    fn bt_send_loaded(&mut self, ok: bool) {
        crate::bt::send_loaded(ok)
    }
    fn bt_send_start(&mut self, name: &[u8], size: usize) -> bool {
        crate::bt::send_start(name, size)
    }
    fn bt_send_poll(&mut self) -> sc_hal::BtSend {
        use sc_bluetooth::opp_client::Progress;
        match crate::bt::send_progress() {
            None => sc_hal::BtSend::Idle,
            Some(Progress::Working(p)) => sc_hal::BtSend::Busy(p),
            Some(Progress::Done) => sc_hal::BtSend::Done,
            Some(Progress::Failed(c)) => sc_hal::BtSend::Failed(c),
        }
    }
    fn bt_send_cancel(&mut self) {
        crate::bt::send_cancel()
    }
    fn bt_file_offer(&mut self) -> Option<(&[u8], Option<u32>)> {
        crate::bt::file_offer()
    }
    fn bt_file_answer(&mut self, accept: bool) {
        crate::bt::file_answer(accept);
    }
    fn bt_file_done(&mut self, stored: bool) {
        crate::bt::file_done(stored);
    }
    fn bt_pair_confirm(&mut self, accept: bool) {
        crate::bt::pair_confirm(accept);
    }
    fn bt_search(&mut self) -> Option<[u32; 4]> {
        crate::bt::search()
    }
    fn bt_off(&mut self) {
        crate::bt::off();
    }
    fn bt_probe(&mut self) -> Option<[u32; 4]> {
        Some(crate::hw::bt_probe())
    }
    fn battery_registers(&mut self) -> Option<[u16; 4]> {
        Some(crate::power::battery_registers())
    }
    fn speaker_select_reading(&mut self) -> Option<u16> {
        crate::power::speaker_select_reading()
    }
    fn dma_full_channels(&mut self) -> Option<u32> {
        Some(crate::audio::probe_dma_full())
    }
    fn audio_tune_count(&self) -> usize {
        crate::audio::tune_count()
    }
    fn audio_tune_info(&self, i: usize) -> Option<(&'static str, u8, u8)> {
        crate::audio::tune_info(i)
    }
    fn audio_tune_set(&mut self, i: usize, v: u8) {
        crate::audio::tune_set(i, v)
    }
    fn power_bank_supported(&self) -> bool {
        crate::phone().is_none_or(|p| p.power_bank().is_some())
    }
    fn power_bank_set(&mut self, on: bool) -> bool {
        let Some(line) = crate::phone().map_or(Some(crate::board::POWER_BANK_GPIO), |p| p.power_bank()) else { return false };
        crate::board::gpio_out(line, on);
        true
    }
    fn charger_stop(&mut self, stop: bool) -> bool {
        crate::power::charger_stop(stop)
    }
    fn battery(&mut self) -> Option<Battery> {
        crate::power::battery()
    }
    fn usb_open(&mut self) -> bool {
        // Debug builds: take the controller from the debug console for the session (it comes back on close).
        #[cfg(feature = "usb-debug")]
        {
            // SAFETY: single-threaded.
            unsafe {
                *core::ptr::addr_of_mut!(crate::usb::MSC_OWNS_USB) = true;
                *core::ptr::addr_of_mut!(USB_SESSION_AT) = crate::hw::millis();
            }
            crate::usb::detach();
        }
        // SAFETY: single-threaded; only the platform touches it.
        unsafe {
            USB_OPEN = true;
            (*core::ptr::addr_of_mut!(USB)).open()
        };
        true
    }
    fn usb_poll(&mut self, disk: &mut dyn BlockDevice) -> sc_hal::UsbState {
        // SAFETY: as above.
        let st = unsafe { (*core::ptr::addr_of_mut!(USB)).poll(disk) };
        // Debug builds: a session no computer picked up ends by itself after 20 s and gives USB back to the console,
        // so a handset driven remotely is never stranded on this screen.
        #[cfg(feature = "usb-debug")]
        unsafe {
            let at = core::ptr::addr_of_mut!(USB_SESSION_AT);
            if st == sc_hal::UsbState::Ready {
                *at = 0;
            } else if *at != 0 && crate::hw::millis().wrapping_sub(*at) > 20_000 {
                return sc_hal::UsbState::Unavailable;
            }
        }
        st
    }
    fn usb_close(&mut self) {
        // SAFETY: as above.
        unsafe {
            USB_OPEN = false;
            (*core::ptr::addr_of_mut!(USB)).close()
        }
        #[cfg(feature = "usb-debug")]
        {
            crate::usb::restart();
            // SAFETY: single-threaded.
            unsafe { *core::ptr::addr_of_mut!(crate::usb::MSC_OWNS_USB) = false };
        }
    }
    fn sync_code(&mut self, start: *const u8, len: usize) {
        crate::cpu::sync_code(start, len)
    }
    fn radio_open(&mut self) -> bool {
        crate::allowed(Part::Sound) && crate::fm::open()
    }
    fn radio_start(&mut self, khz: u32, seek: i32) -> bool {
        crate::fm::start(khz, seek)
    }
    fn radio_status(&mut self) -> Option<sc_abi::RadioStatus> {
        crate::fm::status()
    }
    fn radio_close(&mut self) {
        crate::fm::close()
    }
    fn radio_volume(&mut self, level: u8) -> bool {
        crate::fm::volume(level)
    }
    fn mic_open(&mut self, rate_hz: u32, gain: u8) -> bool {
        self.audio_close();
        crate::allowed(Part::Sound) && crate::audio::mic::open(rate_hz, gain)
    }
    fn mic_read(&mut self, pcm: &mut [i16]) -> Option<usize> {
        crate::audio::mic::read(pcm)
    }
    fn mic_gain(&mut self, gain: u8) {
        crate::audio::mic::set_gain(gain)
    }
    fn mic_close(&mut self) {
        crate::audio::mic::close()
    }
    fn audio_open(&mut self, rate_hz: u32) -> bool {
        crate::audio::mic::close();
        if !crate::allowed(Part::Sound) {
            return false;
        }
        if crate::bt::sound::open(rate_hz) {
            return true;
        }
        crate::audio::open(rate_hz)
    }
    fn audio_write(&mut self, pcm: &[i16]) -> usize {
        if crate::bt::sound::active() {
            let n = crate::bt::sound::write(pcm);
            crate::bt::sound_poll();
            return n;
        }
        crate::audio::write(pcm)
    }
    fn audio_space(&self) -> usize {
        if crate::bt::sound::active() {
            crate::bt::sound_poll();
            return crate::bt::sound::space();
        }
        crate::audio::space()
    }
    fn audio_set_volume(&mut self, volume: u8) {
        crate::bt::sound::set_volume(volume);
        crate::audio::set_volume(volume)
    }
    fn audio_close(&mut self) {
        crate::bt::sound::close();
        crate::audio::close()
    }
    fn audio_dry(&self) -> u32 {
        if crate::bt::sound::active() {
            return crate::bt::sound::dry();
        }
        crate::audio::dry()
    }
    fn call_volume(&mut self, level: u8) {
        crate::dsp::service::set_volume(level)
    }
    fn audio_speaker(&mut self, on: bool) {
        crate::audio::set_speaker_allowed(on)
    }
}

// ---------------------------------------------------------------- keypad

const KPD: usize = 0x8700_0000;
const KPD_CTRL: usize = KPD;
const KPD_INT_EN: usize = KPD + 0x04;
const KPD_RAW: usize = KPD + 0x08; // bit s: slot s pressed, bit 4+s: slot s released
const KPD_CLR: usize = KPD + 0x10;
const KPD_POLARITY: usize = KPD + 0x18;
const KPD_DEBOUNCE: usize = KPD + 0x1c;
const KPD_CLKDIV: usize = KPD + 0x28;
const KPD_STATUS: usize = KPD + 0x2c; // byte s: (col | row << 4) of the key in slot s

const EIC_DBNC_DATA: u32 = 0x8200_1200;

/// SC6531E keypad controller: up to 4 simultaneous keys reported through event slots, plus the
/// power key (read through the analog-die EIC), reported as `END`.
pub struct SprdKeypad {
    /// matrix index (col*5+row) -> `sc_abi::key::*` (0 = unmapped)
    map: &'static [u16],
    slot_key: [u16; 4],
    /// event snapshot being drained (bit i<4: press of slot i, i>=4: release of slot i-4)
    pending: u8,
    status: u32,
    pwr_prev: bool,
    end_key: u16,
}

impl SprdKeypad {
    /// `row_mask`/`col_mask`: matrix lines wired on this board (union over mapped keys).
    /// `end_key`: key code reported for the power button.
    pub fn new(map: &'static [u16], row_mask: u32, col_mask: u32, end_key: u16) -> Self {
        apb_power_on(0x80040);
        wr(KPD_CLR, 0xfff);
        wr(KPD_CLKDIV, 1);
        wr(KPD_DEBOUNCE, 16);
        wr(KPD_INT_EN, 0xfff);
        wr(KPD_POLARITY, 0xffff);
        let mut ctrl = rd(KPD_CTRL);
        ctrl |= 1; // enable
        ctrl &= !2; // no sleep
        ctrl |= 4; // long-key
        ctrl &= !0x00ff_ff00;
        ctrl |= row_mask << 16 | col_mask << 8;
        wr(KPD_CTRL, ctrl);
        // power-key sensing through the analog-die external interrupt controller
        adi_write_or(0x8200_1410, 8);
        adi_write_or(0x8200_1408, 8);
        adi_write_or(0x8200_1204, 1 << 1);
        // The key may still be held from the boot press: remember it so only real edges count.
        let pwr_prev = Self::power_key();
        Self { map, slot_key: [0; 4], pending: 0, status: 0, pwr_prev, end_key }
    }

    pub fn power_key() -> bool {
        adi_read(EIC_DBNC_DATA) >> 1 & 1 != 0
    }

    fn lookup(&self, status: u32, slot: usize) -> u16 {
        // Status byte: bits 2:0 = column, bits 6:4 = row. Bit 7 (and bit 3) are flags that real silicon
        // sets (observed on the E281: without this mask every key came out +8): mask them off like
        // the hardware-proven fpdoom does, `(s & 0x70) >> 1 | (s & 7)`.
        let st = status >> (8 * slot);
        let idx = (st & 7) as usize * 5 + (st >> 4 & 7) as usize;
        self.map.get(idx).copied().unwrap_or(0)
    }
}

impl Keypad for SprdKeypad {
    fn poll(&mut self) -> Option<KeyEvent> {
        if self.pending == 0 {
            let raw = rd(KPD_RAW) & 0xff;
            if raw != 0 {
                let status = rd(KPD_STATUS);
                wr(KPD_CLR, 0xfff);
                if status & 8 == 0 {
                    self.pending = raw as u8;
                    self.status = status;
                }
            }
        }
        while self.pending != 0 {
            let i = self.pending.trailing_zeros() as usize;
            self.pending &= !(1 << i);
            let s = i & 3;
            if i < 4 {
                let key = self.lookup(self.status, s);
                self.slot_key[s] = key;
                if key != 0 {
                    return Some(KeyEvent { key, pressed: true });
                }
            } else {
                let mut key = core::mem::take(&mut self.slot_key[s]);
                if key == 0 {
                    key = self.lookup(self.status, s);
                }
                if key != 0 {
                    return Some(KeyEvent { key, pressed: false });
                }
            }
        }
        let now = Self::power_key();
        if now != self.pwr_prev {
            self.pwr_prev = now;
            return Some(KeyEvent { key: self.end_key, pressed: now });
        }
        None
    }
}

// ---------------------------------------------------------------- SD card (SDIO0, PIO)

const SD: usize = 0x2070_0000;
const SD_BLK: usize = SD + 0x04;
const SD_ARG: usize = SD + 0x08;
const SD_CMD: usize = SD + 0x0c; // 32-bit write: cmd reg << 16 | transfer mode
const SD_RESP: usize = SD + 0x10;
const SD_DATA: usize = SD + 0x20;
const SD_STATE: usize = SD + 0x24;
const SD_CTRL1: usize = SD + 0x28;
const SD_CTRL2: usize = SD + 0x2c; // clock / reset / timeout control
const SD_INT: usize = SD + 0x30;
const SD_INT_EN: usize = SD + 0x34;

const INT_CMD_DONE: u32 = 1 << 0;
const INT_XFER_DONE: u32 = 1 << 1;
const INT_BUF_RD: u32 = 1 << 5;
const INT_ERR: u32 = 1 << 15;
const INT_ALL: u32 = 0x11ff_01ff;

// command register flags (bits 16.. of the command word)
const R_NONE: u32 = 0;
const R_136: u32 = 0x09;
const R_48: u32 = 0x1A;
const R_48_NOCRC: u32 = 0x02;
const R_48_BUSY: u32 = 0x1B;
const DATA: u32 = 1 << 5;

pub struct SdCard {
    ready: bool,
    sdhc: bool,
    rca: u32,
    /// Capacity from the CSD (standard SDHCI layout: the 136-bit response without its CRC byte), 0 = unknown.
    csd_blocks: u32,
    /// CMD18 works (cleared after the first failure)
    multi_ok: bool,
    multi_write: bool,
    /// diagnostics: [CMD18 failures, INT status at the last read failure, CMD12 status, 0]
    dbg: [u32; 4],
    /// How the card is run now (see `set_bus_mode`). `init` always starts in the plain mode.
    mode: sc_hal::BusMode,
    /// The mode to go back to after every (re)identification: the fastest one that read block 0 back correctly.
    preferred: sc_hal::BusMode,
}

fn sw_reset_all() {
    set(SD_CTRL2, 1 << 24);
    spin_until(|| rd(SD_CTRL2) & (1 << 24) == 0);
}

fn intclk_on() {
    set(SD_CTRL2, 1);
    spin_until(|| rd(SD_CTRL2) & 2 != 0);
}

fn spin_until(mut f: impl FnMut() -> bool) -> bool {
    for _ in 0..1_000_000 {
        if f() {
            return true;
        }
    }
    false
}

/// DMA target for reads into memory that is not 32-byte aligned: 4 KiB aligned to 4 KiB, so it is cache-line aligned and never
/// crosses the 512 KiB boundary the controller stops at.
#[repr(align(4096))]
#[allow(dead_code)]
struct Bounce([u8; 4096]);
static mut BOUNCE: Bounce = Bounce([0; 4096]);
/// The controller stops at a 512 KiB boundary (SD_BLK bits 14:12 = 7).
const DMA_WINDOW: usize = 0x80000;

impl SdCard {
    /// Power up and reset the SDIO0 block, route its pins and start the identification clock.
    /// Card initialisation itself is deferred to the first read.
    pub fn new() -> Self {
        wr(0x2050_1080, 0x200); // SDIO0 power/clock enable
        ahb_reset(0x100);
        delay_ms(1);
        clr(0x2050_00b0, 3); // slot 0
        wr(0x8d20_0044, (rd(0x8d20_0044) & !7) | 2); // SDIO0 clock source: 48 MHz
        sw_reset_all();
        intclk_on();
        sw_reset_all();
        ahb_reset(0x100);
        clr(SD_CTRL1, 0x22); // 1-bit bus
        clr(SD_CTRL1, 4); // no high-speed
        for a in (0x8c00_009cusize..=0x8c00_00b0).step_by(4) {
            wr(a, (rd(a) & !0xc0) | 0x80); // SD pin function
        }
        delay_ms(1);
        adi_write(0x8200_1460, adi_read(0x8200_1460) & !1); // SD LDO on
        wr(SD_CTRL2, (rd(SD_CTRL2) & !(0xff << 8)) | 0x40 << 8); // ~400 kHz identification clock
        intclk_on();
        set(SD_CTRL2, 4); // SD clock on
        spin_until(|| rd(SD_CTRL2) & 2 != 0);
        delay_ms(350); // card power-up
        let t = rd(SD_INT_EN);
        wr(SD_INT_EN, t & !(1 << 20));
        wr(SD_CTRL2, (rd(SD_CTRL2) & !(15 << 16)) | 14 << 16); // data timeout
        wr(SD_INT_EN, t);
        SdCard { ready: false, sdhc: false, rca: 0, csd_blocks: 0, multi_ok: true, multi_write: true, dbg: [0; 4], mode: sc_hal::BusMode { four_bit: false, dma: false, high_speed: false }, preferred: sc_hal::BusMode { four_bit: true, dma: true, high_speed: true } }
    }

    /// Run one command. Returns (interrupt status, response word 0).
    fn cmd(idx: u32, arg: u32, flags: u32, trmode: u32) -> (u32, u32) {
        set(SD_CTRL2, 4);
        spin_until(|| rd(SD_CTRL2) & 2 != 0);
        clr(SD_INT_EN, INT_ALL);
        wr(SD_INT, INT_ALL);
        set(SD_INT_EN, INT_ALL & !(1 << 3));
        wr(SD_ARG, arg);
        wr(SD_CMD, ((idx << 8 | flags) << 16) | trmode);
        let t = millis();
        let mut st;
        loop {
            st = rd(SD_INT);
            if st & (INT_CMD_DONE | INT_ERR) != 0 || millis().wrapping_sub(t) > 1000 {
                break;
            }
        }
        set(SD_CTRL2, 3 << 25); // reset DAT + CMD lines
        spin_until(|| rd(SD_CTRL2) & (3 << 25) == 0);
        let resp = rd(SD_RESP);
        clr(SD_CTRL2, 4); // SD clock off between commands
        (st, resp)
    }

    fn ok(r: (u32, u32)) -> Result<u32, Error> {
        if r.0 & INT_ERR == 0 && r.0 & INT_CMD_DONE != 0 {
            Ok(r.1)
        } else {
            Err(Error::Io)
        }
    }

    fn init(&mut self) -> Result<(), Error> {
        clr(SD_CTRL1, 6); // a reset card is 1-bit and default speed again, so is the host
        self.mode = sc_hal::BusMode::default();
        Self::cmd(0, 0, R_NONE, 0);
        // CMD8: card may be slow to wake up; retry while it times out (up to 0.5 s)
        let t = millis();
        let mut v2 = false;
        loop {
            let r = Self::cmd(8, 0x1AA, R_48, 0);
            if r.0 & INT_ERR == 0 && r.0 & INT_CMD_DONE != 0 {
                v2 = r.1 == 0x1AA;
                break;
            }
            if millis().wrapping_sub(t) > 500 {
                break; // v1 card or no card; ACMD41 below decides
            }
            delay_ms(20);
        }
        let t = millis();
        let ocr = loop {
            let r55 = Self::cmd(55, 0, R_48, 0);
            let mut limit = 500;
            if r55.0 & INT_CMD_DONE != 0 && r55.0 & INT_ERR == 0 {
                let r = Self::cmd(41, 0xff_8000 | (v2 as u32) << 30, R_48_NOCRC, 0);
                if r.0 & INT_CMD_DONE != 0 && r.0 & INT_ERR == 0 {
                    if r.1 & (1 << 31) != 0 {
                        break r.1;
                    }
                    limit = 5000; // slow card: still powering up
                }
            }
            if millis().wrapping_sub(t) > limit {
                return Err(Error::Io); // no card, or it never became ready
            }
            delay_ms(20);
        };
        self.sdhc = ocr & (1 << 30) != 0;
        Self::ok(Self::cmd(2, 0, R_136, 0))?; // CID
        let rca = Self::ok(Self::cmd(3, 0, R_48, 0))? >> 16;
        self.rca = rca;
        Self::ok(Self::cmd(9, rca << 16, R_136, 0))?; // CSD
        let csd = [rd(SD_RESP), rd(SD_RESP + 4), rd(SD_RESP + 8), rd(SD_RESP + 12)];
        #[cfg(feature = "usb-debug")]
        // SAFETY: single-threaded.
        unsafe {
            *core::ptr::addr_of_mut!(SD_CSD) = csd
        };
        self.csd_blocks = csd_blocks(csd);
        // 48 MHz / 2 for transfers (clock is off between commands, so the divider can change)
        wr(SD_CTRL2, (rd(SD_CTRL2) & !(0xff << 8)) | 1 << 8);
        Self::ok(Self::cmd(7, rca << 16, R_48_BUSY, 0))?;
        Self::ok(Self::cmd(16, 512, R_48, 0))?;
        self.ready = true;
        Ok(())
    }

    fn wait_buf_ready() -> Result<(), Error> {
        let t = millis();
        loop {
            let st = rd(SD_INT);
            if st & INT_ERR != 0 {
                return Err(Error::Io);
            }
            // SPRD real silicon: state bit 11; standard SDHCI status (and the emulator): INT_BUF_RD
            if rd(SD_STATE) & (1 << 11) != 0 || st & INT_BUF_RD != 0 {
                return Ok(());
            }
            if millis().wrapping_sub(t) > 1000 {
                return Err(Error::Io);
            }
        }
    }
}

impl SdCard {
    /// CMD18 for `out.len() / 512` blocks through DMA (block count enabled, no automatic stop), then CMD12 ourselves. False if the
    /// card or the controller does not take it: multi-block is then switched off and the caller goes on with single blocks (a
    /// failed transfer makes `ready` false, so the card is identified again).
    fn read_multi_dma(&mut self, lba: u32, out: &mut [u8]) -> bool {
        let n = out.len() / 512;
        if self.read_run(lba, out, 18, 1 << 5 | 1 << 4 | 1 << 1, n).is_ok() {
            let (st, _) = Self::cmd(12, 0, R_48_BUSY, 0);
            self.dbg[2] = st;
            if st & INT_ERR != 0 || st & INT_CMD_DONE == 0 {
                // the data is good, but the card is in an unknown state: identify it again, singles from now on
                self.ready = false;
                self.multi_ok = false;
            }
            return true;
        }
        self.multi_ok = false;
        self.dbg[0] += 1;
        false
    }

    /// One read command (CMD17 or CMD18), PIO.
    fn read_run(&mut self, lba: u32, buf: &mut [u8], cmd: u32, trmode: u32, blocks: usize) -> Result<(), Error> {
        self.ensure_ready()?;
        if self.mode.dma && Self::dma_fits(buf.as_ptr(), blocks) {
            return self.read_dma(lba, buf, cmd, trmode, blocks);
        }
        wr(SD_BLK, (blocks as u32) << 16 | 7 << 12 | 512);
        let arg = if self.sdhc { lba } else { lba * 512 };
        // Do not use `cmd()`: the data must be drained before the line reset.
        set(SD_CTRL2, 4);
        spin_until(|| rd(SD_CTRL2) & 2 != 0);
        clr(SD_INT_EN, INT_ALL);
        wr(SD_INT, INT_ALL);
        set(SD_INT_EN, INT_ALL & !(1 << 3));
        wr(SD_ARG, arg);
        wr(SD_CMD, ((cmd << 8 | R_48 | DATA) << 16) | trmode);
        let mut res = Ok(());
        for i in 0..blocks * 128 {
            if let Err(e) = Self::wait_buf_ready() {
                res = Err(e);
                break;
            }
            buf[i * 4..i * 4 + 4].copy_from_slice(&rd(SD_DATA).to_le_bytes());
        }
        if res.is_ok() {
            let t = millis();
            while rd(SD_INT) & (INT_XFER_DONE | INT_ERR) == 0 {
                if millis().wrapping_sub(t) > 1000 {
                    res = Err(Error::Io);
                    break;
                }
            }
            if rd(SD_INT) & INT_ERR != 0 {
                res = Err(Error::Io);
            }
        }
        if res.is_err() {
            self.dbg[1] = rd(SD_INT) | 0x8000_0000;
        }
        set(SD_CTRL2, 3 << 25);
        spin_until(|| rd(SD_CTRL2) & (3 << 25) == 0);
        clr(SD_CTRL2, 4);
        if res.is_err() {
            self.ready = false; // re-run identification next time
        }
        res
    }
}

impl SdCard {
    /// Can `blocks` blocks be read by DMA into `ptr`: straight into it if it is cache-line aligned and inside one 512 KiB window,
    /// else through the 4 KiB bounce buffer (up to 8 blocks).
    fn dma_fits(ptr: *const u8, blocks: usize) -> bool {
        Self::direct_ok(ptr, blocks) || blocks <= 8
    }
    fn direct_ok(ptr: *const u8, blocks: usize) -> bool {
        ptr as usize % 32 == 0 && (ptr as usize & (DMA_WINDOW - 1)) + blocks * 512 <= DMA_WINDOW
    }

    /// Read through the controller's SDMA. Same command sequence as the PIO path.
    fn read_dma(&mut self, lba: u32, buf: &mut [u8], cmd: u32, trmode: u32, blocks: usize) -> Result<(), Error> {
        let len = blocks * 512;
        let direct = Self::direct_ok(buf.as_ptr(), blocks);
        let target = if direct { buf.as_mut_ptr() } else { core::ptr::addr_of_mut!(BOUNCE) as *mut u8 };
        crate::cpu::flush_inval_dcache(target, len);
        self.dma(lba, target, cmd, trmode, blocks)?;
        crate::cpu::flush_inval_dcache(target, len); // nothing of it may be served from the cache
        if !direct {
            buf[..len].copy_from_slice(unsafe { core::slice::from_raw_parts(target, len) });
        }
        Ok(())
    }

    /// One data command through the controller's SDMA; the cache is the caller's.
    fn dma(&mut self, lba: u32, target: *const u8, cmd: u32, trmode: u32, blocks: usize) -> Result<(), Error> {
        wr(SD, target as u32); // SDMA system address
        wr(SD_BLK, (blocks as u32) << 16 | 7 << 12 | 512);
        let arg = if self.sdhc { lba } else { lba * 512 };
        set(SD_CTRL2, 4);
        spin_until(|| rd(SD_CTRL2) & 2 != 0);
        clr(SD_INT_EN, INT_ALL);
        wr(SD_INT, INT_ALL);
        set(SD_INT_EN, INT_ALL & !(1 << 3));
        wr(SD_ARG, arg);
        wr(SD_CMD, ((cmd << 8 | R_48 | DATA) << 16) | trmode | 1);
        let t = millis();
        let mut res = Ok(());
        loop {
            let st = rd(SD_INT);
            if st & INT_ERR != 0 || millis().wrapping_sub(t) > 1000 {
                res = Err(Error::Io);
                break;
            }
            if st & INT_XFER_DONE != 0 {
                break;
            }
        }
        set(SD_CTRL2, 3 << 25);
        spin_until(|| rd(SD_CTRL2) & (3 << 25) == 0);
        clr(SD_CTRL2, 4);
        if res.is_err() {
            self.dbg[1] = rd(SD_INT) | 0x8000_0000;
            self.ready = false;
        }
        res
    }

    /// CMD25 for `data` through DMA, then CMD12, and wait until the card has it. After an error the card is identified again.
    fn write_multi_dma(&mut self, lba: u32, data: &[u8]) -> Result<(), Error> {
        let blocks = data.len() / 512;
        let mut target = data.as_ptr();
        if !Self::direct_ok(target, blocks) {
            let bounce = core::ptr::addr_of_mut!(BOUNCE) as *mut u8;
            // SAFETY: the caller sends at most 8 blocks this way; single-threaded.
            unsafe { core::slice::from_raw_parts_mut(bounce, data.len()) }.copy_from_slice(data);
            target = bounce;
        }
        crate::cpu::clean_dcache(target, data.len());
        self.dma(lba, target, 25, 1 << 5 | 1 << 1, blocks)?;
        let stopped = Self::ok(Self::cmd(12, 0, R_48_BUSY, 0)).map(|_| ());
        let res = stopped.and_then(|_| self.wait_programmed());
        self.ready = res.is_ok();
        res
    }

    /// The card is busy programming: poll CMD13 until it is back in the transfer state. Err too if it reports a failed write.
    fn wait_programmed(&mut self) -> Result<(), Error> {
        let t = millis();
        loop {
            if let Ok(r) = Self::ok(Self::cmd(13, self.rca << 16, R_48, 0)) {
                if r & 0xe438_0000 != 0 {
                    return Err(Error::Io);
                }
                if (r >> 9) & 15 == 4 && r & 0x100 != 0 {
                    return Ok(());
                }
            }
            if millis().wrapping_sub(t) > 1000 {
                return Err(Error::Io);
            }
        }
    }

    /// CMD6 (switch function, group 1): 64 bytes of status come back by PIO. True if the card now runs `function`
    /// (0 = default speed, 1 = high speed).
    fn switch_speed(&mut self, function: u32) -> bool {
        wr(SD_BLK, 1 << 16 | 7 << 12 | 64);
        set(SD_CTRL2, 4);
        spin_until(|| rd(SD_CTRL2) & 2 != 0);
        clr(SD_INT_EN, INT_ALL);
        wr(SD_INT, INT_ALL);
        set(SD_INT_EN, INT_ALL & !(1 << 3));
        wr(SD_ARG, 0x80ff_fff0 | function);
        wr(SD_CMD, ((6 << 8 | R_48 | DATA) << 16) | 1 << 4);
        let mut st = [0u8; 64];
        let mut ok = true;
        for i in 0..16 {
            if Self::wait_buf_ready().is_err() {
                ok = false;
                break;
            }
            st[i * 4..i * 4 + 4].copy_from_slice(&rd(SD_DATA).to_le_bytes());
        }
        if ok {
            let t = millis();
            while rd(SD_INT) & (INT_XFER_DONE | INT_ERR) == 0 && millis().wrapping_sub(t) < 1000 {}
            ok = rd(SD_INT) & INT_ERR == 0;
        }
        set(SD_CTRL2, 3 << 25);
        spin_until(|| rd(SD_CTRL2) & (3 << 25) == 0);
        clr(SD_CTRL2, 4);
        // the status block is big-endian bytes; bits 379:376 are the function selected in group 1 = low nibble of byte 16.
        // The word-wise PIO copy above is little-endian per word, so byte 16 is the first byte of word 4.
        ok && st[16] & 0xf == function as u8
    }

    fn set_bus_width(&mut self, four: bool) -> bool {
        let rca = self.rca;
        if Self::ok(Self::cmd(55, rca << 16, R_48, 0)).is_err() || Self::ok(Self::cmd(6, if four { 2 } else { 0 }, R_48, 0)).is_err() {
            return false;
        }
        if four {
            set(SD_CTRL1, 2)
        } else {
            clr(SD_CTRL1, 2)
        }
        self.mode.four_bit = four;
        true
    }

    fn set_clock_high(&mut self, high: bool) {
        // 48 MHz / (2 * N): N = 1 is the 24 MHz used so far, N = 0 is 48 MHz (high-speed cards are good for 50 MHz)
        wr(SD_CTRL2, (rd(SD_CTRL2) & !(0xff << 8)) | (!high as u32) << 8);
        if high {
            set(SD_CTRL1, 4)
        } else {
            clr(SD_CTRL1, 4)
        }
        self.mode.high_speed = high;
    }

    /// Back to one line, default speed, PIO. If a step fails the card is identified again from scratch (which does the same).
    fn plain(&mut self) {
        let m = self.mode;
        self.mode.dma = false;
        if m.high_speed {
            let ok = self.switch_speed(0);
            self.set_clock_high(false);
            if !ok {
                self.ready = false;
            }
        }
        if m.four_bit && !self.set_bus_width(false) {
            self.ready = false;
        }
        self.mode = sc_hal::BusMode::default();
    }
}

impl SdCard {
    /// The card is identified and in the preferred mode. After a (re)identification the card is in the plain mode: try the fast
    /// modes, each proven by reading block 0 back in it; the first that passes stays (and is remembered), else the plain one.
    fn ensure_ready(&mut self) -> Result<(), Error> {
        if self.ready {
            return Ok(());
        }
        self.init()?;
        let want = core::mem::replace(&mut self.preferred, sc_hal::BusMode::default()); // nested reads must not recurse
        let mut best = sc_hal::BusMode::default();
        if !sc_hal::mode_is_plain(want) {
            let ladder = [want, sc_hal::BusMode { high_speed: false, ..want }, sc_hal::BusMode { four_bit: false, high_speed: false, ..want }];
            for (i, m) in ladder.into_iter().enumerate() {
                if i > 0 && m == ladder[i - 1] {
                    continue;
                }
                if self.apply_mode(m) {
                    best = m;
                    break;
                }
                if !self.ready && self.init().is_err() {
                    return Err(Error::Io);
                }
            }
        }
        self.preferred = best;
        Ok(())
    }

    /// Put an identified card into `want` (plain first) and prove it with a block-0 read-back. On failure the card is plain again.
    fn apply_mode(&mut self, want: sc_hal::BusMode) -> bool {
        self.plain();
        if !self.ready && self.init().is_err() {
            return false;
        }
        let mut a = [0u8; 512];
        let mut b = [0u8; 512];
        if self.read_run(0, &mut a, 17, 1 << 4, 1).is_err() {
            return false;
        }
        let mut ok = true;
        if want.four_bit {
            ok = self.set_bus_width(true);
        }
        if ok && want.high_speed {
            ok = self.switch_speed(1);
            if ok {
                self.set_clock_high(true);
            }
        }
        if ok {
            self.mode.dma = want.dma;
            // the proof: block 0 must read back identical in the new mode
            ok = self.read_run(0, &mut b, 17, 1 << 4, 1).is_ok() && a == b;
        }
        if !ok {
            if self.ready {
                self.plain();
            }
            if !self.ready {
                let _ = self.init();
            }
        }
        ok
    }
}

impl BlockDevice for SdCard {
    fn bus_mode(&self) -> sc_hal::BusMode {
        self.mode
    }
    fn set_bus_mode(&mut self, want: sc_hal::BusMode) -> bool {
        self.multi_ok = true; // every mode tries the multi-block commands again
        self.multi_write = true;
        if !self.ready && self.init().is_err() {
            return false;
        }
        let ok = self.apply_mode(want);
        // what a later re-identification goes back to: this mode if it passed, else the plain one
        self.preferred = if ok { want } else { sc_hal::BusMode::default() };
        ok
    }

    fn diag(&self) -> [u32; 4] {
        [self.multi_ok as u32 | self.dbg[0] << 8, self.dbg[1], self.dbg[2], (rd(SD_CTRL2) >> 8) & 0xff]
    }
    fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error> {
        self.read_run(lba, buf, 17, 1 << 4, 1)
    }
    fn read_blocks(&mut self, lba: u32, out: &mut [u8]) -> Result<(), Error> {
        let n = out.len() / 512;
        // Multi-block (CMD18) only through DMA: the PIO version hung on the phone (first test: INT 0x21, no transfer-done)
        // and fell back to one command per block, 1.17 ms each. DMA needs no per-block buffer handshake.
        // A buffer that the DMA cannot use directly (not 32-byte aligned, or across a 512 KB boundary) goes through the
        // bounce buffer, at most 8 blocks per command. (Before, such a run of more than 8 blocks fell back to PIO singles: a
        // 16 KB ROM bank of the Game Boy app took ~40 ms instead of ~3 ms.)
        let mut done = 0;
        while n - done >= 2 && self.multi_ok && self.mode.dma {
            let rest = n - done;
            let chunk = &mut out[done * 512..];
            let take = if Self::direct_ok(chunk.as_ptr(), rest) { rest } else { rest.min(8) };
            if take < 2 || !self.read_multi_dma(lba + done as u32, &mut chunk[..take * 512]) {
                break;
            }
            done += take;
        }
        for (i, b) in out[done * 512..].chunks_exact_mut(512).enumerate() {
            self.read_block(lba + (done + i) as u32, b.try_into().map_err(|_| Error::Io)?)?;
        }
        Ok(())
    }
    fn write_block(&mut self, lba: u32, buf: &[u8; 512]) -> Result<(), Error> {
        self.ensure_ready()?;
        wr(SD_BLK, 1 << 16 | 7 << 12 | 512);
        let arg = if self.sdhc { lba } else { lba * 512 };
        // CMD24, PIO write (same shape as the read path; the data must be pushed before the reset).
        set(SD_CTRL2, 4);
        spin_until(|| rd(SD_CTRL2) & 2 != 0);
        clr(SD_INT_EN, INT_ALL);
        wr(SD_INT, INT_ALL);
        set(SD_INT_EN, INT_ALL & !(1 << 3));
        wr(SD_ARG, arg);
        wr(SD_CMD, (24 << 8 | R_48 | DATA) << 16); // no read-direction bit
        let mut res = Ok(());
        let t = millis();
        loop {
            let st = rd(SD_INT);
            if st & INT_ERR != 0 {
                res = Err(Error::Io);
                break;
            }
            // state bit 10 = write buffer enable; INT bit 4 = buffer write ready (standard SDHCI)
            if rd(SD_STATE) & (1 << 10) != 0 || st & (1 << 4) != 0 {
                break;
            }
            if millis().wrapping_sub(t) > 1000 {
                res = Err(Error::Io);
                break;
            }
        }
        if res.is_ok() {
            for i in 0..128 {
                let w = u32::from_le_bytes([buf[i * 4], buf[i * 4 + 1], buf[i * 4 + 2], buf[i * 4 + 3]]);
                wr(SD_DATA, w);
            }
            let t = millis();
            while rd(SD_INT) & (INT_XFER_DONE | INT_ERR) == 0 {
                if millis().wrapping_sub(t) > 1000 {
                    res = Err(Error::Io);
                    break;
                }
            }
            if rd(SD_INT) & INT_ERR != 0 {
                res = Err(Error::Io);
            }
        }
        set(SD_CTRL2, 3 << 25);
        spin_until(|| rd(SD_CTRL2) & (3 << 25) == 0);
        clr(SD_CTRL2, 4);
        if res.is_ok() {
            res = self.wait_programmed();
        }
        if res.is_err() {
            self.ready = false;
        }
        res
    }

    fn write_blocks(&mut self, lba: u32, data: &[u8]) -> Result<(), Error> {
        self.ensure_ready()?;
        let n = data.len() / 512;
        let mut done = 0;
        while n - done >= 2 && self.multi_write && self.mode.dma {
            let rest = n - done;
            let part = &data[done * 512..];
            let take = if Self::direct_ok(part.as_ptr(), rest) { rest } else { rest.min(8) };
            if self.write_multi_dma(lba + done as u32, &part[..take * 512]).is_err() {
                self.multi_write = false; // the same blocks again, one by one
                break;
            }
            done += take;
        }
        for (i, b) in data[done * 512..].chunks_exact(512).enumerate() {
            self.write_block(lba + (done + i) as u32, b.try_into().map_err(|_| Error::Io)?)?;
        }
        Ok(())
    }

    /// Highest readable block + 1, found by bisection (the CSD is not parsed: its layout on this host is unconfirmed).
    fn block_count(&mut self) -> Option<u32> {
        let mut b = [0u8; 512];
        if self.ready || self.read_block(0, &mut b).is_ok() {
            // trust the CSD if the last block it promises can be read. (Reading past the end does not fail on this host:
            // on the phone, blocks 2^31 and beyond "read" fine, so neither a failing block n nor the search below proves
            // anything there.)
            let n = self.csd_blocks;
            if n > 2048 && self.read_block(n - 1, &mut b).is_ok() {
                return Some(n);
            }
        }
        self.read_block(0, &mut b).ok()?;
        let (mut ok, mut bad) = (0u32, 1u32);
        // grow until a read fails (cards are up to 2^32 blocks; 32 doublings at most)
        while self.read_block(bad, &mut b).is_ok() {
            ok = bad;
            bad = bad.checked_mul(2)?;
        }
        while bad - ok > 1 {
            let mid = ok + (bad - ok) / 2;
            if self.read_block(mid, &mut b).is_ok() {
                ok = mid;
            } else {
                bad = mid;
            }
        }
        Some(ok + 1)
    }
}

/// Blocks announced by a CSD, from the four response words (`r[0]` = bits 31..0 of the response after the CRC byte was
/// dropped, as in SD Host Controller registers). 0 if it does not look like one.
/// The last card's CSD response words (debug builds, for the USB storage log).
#[cfg(feature = "usb-debug")]
pub(crate) static mut SD_CSD: [u32; 4] = [0; 4];

pub(crate) fn csd_blocks(r: [u32; 4]) -> u32 {
    let v: u128 = r[0] as u128 | (r[1] as u128) << 32 | (r[2] as u128) << 64 | (r[3] as u128) << 96;
    let bits = |hi: u32, lo: u32| ((v >> (lo - 8)) & ((1u128 << (hi - lo + 1)) - 1)) as u32;
    match bits(127, 126) {
        1 => (bits(69, 48) + 1).saturating_mul(1024), // CSD v2 (SDHC/SDXC): (C_SIZE + 1) * 512 KiB
        0 => {
            let (c_size, mult, read_bl) = (bits(73, 62), bits(49, 47), bits(83, 80));
            let blocks = (c_size as u64 + 1) << (mult + 2);
            ((blocks << read_bl) / 512).min(u32::MAX as u64) as u32
        }
        _ => 0,
    }
}
