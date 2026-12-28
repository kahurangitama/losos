//! The host side of the service menu (`tests.rs`): runs a test on the real hardware and fills the shell's table with what it measured.
//! Every number comes from `Platform::millis` around real operations; nothing is an estimate.
use crate::tests::{tenths, Table, TESTS};
use crate::{Action, Shell};
use core::fmt::Write;
use sc_hal::dsp::Job;
use sc_hal::{BusMode, ColorMode, Display, Keypad, Platform, Storage};
use sc_kernel::System;

/// SD bus modes in the order of the "SD bus mode" switch and of the speed table.
pub const SD_MODES: [(&str, BusMode); 6] = [
    ("1-bit (old)", BusMode { four_bit: false, dma: false, high_speed: false }),
    ("4-bit", BusMode { four_bit: true, dma: false, high_speed: false }),
    ("1-bit DMA", BusMode { four_bit: false, dma: true, high_speed: false }),
    ("4-bit DMA", BusMode { four_bit: true, dma: true, high_speed: false }),
    ("4-bit HS", BusMode { four_bit: true, dma: false, high_speed: true }),
    ("4-bit HS DMA", BusMode { four_bit: true, dma: true, high_speed: true }),
];

fn index_of(name: &str) -> usize {
    TESTS.iter().position(|t| t.0 == name).unwrap_or(0)
}

/// Make the list's switch rows show the real state.
pub fn refresh_switches<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell) {
    shell.set_test_value(index_of("Light sleep"), if sys.platform.sleep_on() { "On" } else { "Off" });
    shell.set_test_value(index_of("Loudspeaker"), if shell.speaker_off { "Off" } else { "On" });
    shell.set_test_value(index_of("Torch"), if sys.platform.torch_on() { "On" } else { "Off" });
    shell.set_test_value(index_of("Keypad light"), if sys.platform.keypad_light_on() { "On" } else { "Off" });
    #[cfg(feature = "watchdog")]
    shell.set_test_value(index_of("Watchdog"), if sys.platform.watchdog_on() { "On, 20 s" } else { "Off" });
    let mode = sys.storage.raw_device().map(|d| d.bus_mode()).unwrap_or_default();
    shell.set_test_value(index_of("SD bus mode"), SD_MODES.iter().find(|m| m.1 == mode).map(|m| m.0).unwrap_or("Custom"));
}

/// Run entry `i` of the list. Tests that make a table fill it and return `Action::None` with `true`; the others return the
/// action that starts them. The bool says whether a table is ready to show.
pub fn run<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, shell: &mut Shell, i: usize) -> (Action, bool) {
    let mut t = core::mem::replace(&mut shell.table, Table::new());
    let table = match TESTS[i].0 {
        "SD card speed" => {
            sd_speed(sys, &mut t);
            true
        }
        "Flash speed" => {
            flash_speed(sys, &mut t);
            true
        }
        "Colour depth" => {
            colour_depth(sys, &mut t);
            true
        }
        "Display speed" => {
            display_speed(sys, &mut t);
            true
        }
        "Idle and sleep" => {
            idle_sleep(sys, &mut t);
            true
        }
        "Camera probe" => {
            camera_probe(sys, &mut t);
            true
        }
        "Camera frame" => {
            camera_frame(sys, &mut t);
            true
        }
        "SIM card 1" => {
            sim_card(sys, &mut t, 0, &mut shell.pin);
            true
        }
        "SIM card 2" => {
            sim_card(sys, &mut t, 1, &mut shell.pin);
            true
        }
        name @ ("Network" | "Network off") => {
            stay(sys, &mut t, name, &mut shell.pin);
            true
        }
        "Internet" => {
            t.reset("Internet", ["Result", "", ""]);
            // the page of its own shows the rest
            shell.online_asked = sys.platform.gsm_internet();
            shell.set_online(sys.platform.gsm_online(), sys.platform.gsm_net().level);
            if !shell.online_asked {
                let _ = t.add("Asked for")[0].write_str("no");
                let _ = t.note[0].write_str("Start \"Network\" first and wait for it");
            }
            !shell.online_asked
        }
        "Own network" => {
            network(sys, &mut t, "Own network", Job::Listen, &mut shell.pin);
            true
        }
        "Register" => {
            network(sys, &mut t, "Register", Job::Register, &mut shell.pin);
            true
        }
        "Receive SMS" => {
            network(sys, &mut t, "Receive SMS", Job::Receive, &mut shell.pin);
            true
        }
        "Send SMS" => {
            // forgotten at once: "Again" asks for the number anew instead of sending twice
            let (digits, n) = core::mem::replace(&mut shell.sms_to, ([0; 15], 0));
            // a service number of the network goes without the +
            let short = (3..=5).contains(&n);
            if n < 11 && !short {
                t.reset("Send SMS", ["", "", ""]);
                t.number = true;
                let _ = t.note[0].write_str("Number with country code, then OK");
            } else {
                let mut to = [b'+'; 16];
                to[1..=n].copy_from_slice(&digits[..n]);
                let to = core::str::from_utf8(&to[short as usize..=n]).unwrap_or("");
                // lifecell 123 answers this word with its settings, free of charge
                let text = if short { "INTERNET" } else { "E281: test message" };
                network(sys, &mut t, "Send SMS", Job::Send { to, text }, &mut shell.pin);
            }
            true
        }
        "Channel request" => {
            channel_request(sys, &mut t);
            true
        }
        "Modem DSP" => {
            modem_dsp(sys, &mut t);
            true
        }
        "Interrupts" => {
            interrupts(sys, &mut t);
            true
        }
        #[cfg(feature = "sleep-test")]
        "Deep sleep" => {
            deep_sleep(sys, &mut t, shell.backlight_percent());
            true
        }
        #[cfg(feature = "lzma-test")]
        "LZMA unpacker" => {
            lzma_unpacker(sys, &mut t);
            true
        }
        "JPEG decoder" => {
            jpeg_decoder(sys, &mut t);
            true
        }
        "Screen layers" => {
            screen_layers(sys, &mut t);
            true
        }
        "Light sleep" => {
            let want = !sys.platform.sleep_on();
            sys.platform.set_sleep(want);
            false
        }
        "Loudspeaker" => {
            shell.speaker_off = !shell.speaker_off;
            false
        }
        "Torch" => {
            let want = !sys.platform.torch_on();
            sys.platform.set_torch(want);
            false
        }
        "Keypad light" => {
            let want = !sys.platform.keypad_light_on();
            sys.platform.set_keypad_light(want);
            false
        }
        "Vibrator" => {
            sys.platform.vibrate(300);
            false
        }
        #[cfg(feature = "watchdog")]
        "Watchdog" => {
            let want = !sys.platform.watchdog_on();
            sys.platform.set_watchdog(want);
            false
        }
        "SD bus mode" => {
            let cur = sys.storage.raw_device().map(|d| d.bus_mode()).unwrap_or_default();
            let at = SD_MODES.iter().position(|m| m.1 == cur).unwrap_or(0);
            // next mode the card really does; a mode that fails is skipped (the card is back in the plain one then)
            for step in 1..=SD_MODES.len() {
                let m = SD_MODES[(at + step) % SD_MODES.len()].1;
                if sys.storage.raw_device().map(|d| d.set_bus_mode(m)).unwrap_or(false) {
                    break;
                }
            }
            false
        }
        _ => false,
    };
    shell.table = t;
    let action = match TESTS[i].0 {
        "Audio test" => Action::AudioTest,
        "UI benchmark" => Action::Benchmark,
        "Display test" => Action::DisplayTest,
        "Colour gradients" => Action::ColorTest,
        #[cfg(feature = "watchdog")]
        "Watchdog reset test" => {
            watchdog_reset(sys);
            Action::None
        }
        "Idle hold (power meter)" => {
            idle_hold(sys, shell.backlight_percent());
            Action::None
        }
        _ => Action::None,
    };
    refresh_switches(sys, shell);
    (action, table)
}

fn sum(b: &[u8]) -> u32 {
    b.chunks_exact(4).fold(0u32, |a, w| a.rotate_left(5) ^ u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
}

fn sd_speed<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    t.reset("SD card speed", ["Read", "Write", "Check"]);
    const READ_KIB: usize = 128;
    const WRITE_KIB: usize = 64;
    const CHUNK: usize = 16384;
    let (ptr, len) = {
        let (_, arena) = sys.storage_and_scratch();
        (arena.as_mut_ptr() as *mut u8, arena.len() * 4)
    };
    let off = ptr.align_offset(CHUNK);
    if len < off + (READ_KIB + 2 * WRITE_KIB) * 1024 {
        let _ = t.note[0].write_str("Not enough scratch memory");
        return;
    }
    // SAFETY: the idle app arena; no app runs while the OS shows this page.
    let buf = unsafe { core::slice::from_raw_parts_mut(ptr.add(off), (READ_KIB + 2 * WRITE_KIB) * 1024) };
    let (rd_area, rest) = buf.split_at_mut(READ_KIB * 1024);
    let (wr_src, wr_back) = rest.split_at_mut(WRITE_KIB * 1024);
    let before = sys.storage.raw_device().map(|d| d.bus_mode()).unwrap_or_default();
    let lba = match sys.storage.raw_device().and_then(|d| d.block_count()) {
        Some(n) if n > 16384 + 256 => 8192,
        _ => 0,
    };
    let mut reference = None;
    let mut size_kb = 0u32;
    for (name, mode) in SD_MODES {
        let row = t.add(name);
        let ok = sys.storage.raw_device().map(|d| d.set_bus_mode(mode)).unwrap_or(false);
        if !ok {
            for (c, v) in ["n/a", "n/a", "no"].into_iter().enumerate() {
                let _ = row[c].write_str(v);
            }
            continue;
        }
        let mut good = true;
        let t0 = sys.platform.millis();
        for c in 0..READ_KIB * 1024 / CHUNK {
            let dev = sys.storage.raw_device();
            if dev.map(|d| d.read_blocks(lba + (c * CHUNK / 512) as u32, &mut rd_area[c * CHUNK..(c + 1) * CHUNK]).is_err()).unwrap_or(true) {
                good = false;
                break;
            }
        }
        let ms = sys.platform.millis().wrapping_sub(t0).max(1);
        let s = sum(rd_area);
        let same = *reference.get_or_insert(s) == s;
        let row = t.add_last();
        let _ = write!(row[0], "{}", READ_KIB as u32 * 1000 / ms);
        // write a file through the file system in this mode, then read it back
        wr_src.copy_from_slice(&rd_area[..WRITE_KIB * 1024]);
        let t0 = sys.platform.millis();
        let w = sys.storage.write_file("/SDTEST.TMP", wr_src);
        let ms = sys.platform.millis().wrapping_sub(t0).max(1);
        let back = w.is_ok() && matches!(sys.storage.read("/SDTEST.TMP", 0, wr_back), Ok(n) if n == wr_back.len()) && wr_back[..] == wr_src[..];
        if w.is_ok() {
            let _ = write!(row[1], "{}", WRITE_KIB as u32 * 1000 / ms);
        } else {
            let _ = row[1].write_str("fail");
        }
        let _ = row[2].write_str(match (good && same, back) {
            (true, true) => "OK",
            (false, _) => "BAD rd",
            (true, false) => "BAD wr",
        });
        size_kb = READ_KIB as u32;
    }
    let _ = sys.storage.remove("/SDTEST.TMP");
    // one command per block, in the mode the loop ended in: shows what a command costs by itself
    {
        const BLOCKS: usize = 64;
        let row = t.add("1 blk/cmd");
        let mut one = [0u8; 512];
        let t0 = sys.platform.millis();
        let good = (0..BLOCKS as u32).all(|i| sys.storage.raw_device().map(|d| d.read_block(lba + i, &mut one).is_ok()).unwrap_or(false));
        let ms = sys.platform.millis().wrapping_sub(t0).max(1);
        if good {
            let _ = write!(row[0], "{}", BLOCKS as u32 * 512 / ms * 1000 / 1024);
            let _ = write!(row[1], "{}us", ms * 1000 / BLOCKS as u32);
        } else {
            let _ = row[0].write_str("fail");
        }
        let _ = row[2].write_str("per blk");
        let dg = sys.storage.raw_device().map(|d| d.diag()).unwrap_or_default();
        let row = t.add("Diag");
        let _ = write!(row[0], "m{} f{}", dg[0] & 1, dg[0] >> 8);
        let _ = write!(row[1], "e{:x}", dg[1] & 0xffff);
        let _ = write!(row[2], "d{:x} c{:x}", dg[3], dg[2] & 0xff);
    }
    if let Some(d) = sys.storage.raw_device() {
        if !d.set_bus_mode(before) {
            d.set_bus_mode(BusMode::default());
        }
    }
    let _ = write!(t.note[0], "Rd {} KiB @blk {}, wr {} KiB. KB/s", size_kb, lba, WRITE_KIB);
    let _ = t.note[1].write_str("n/a: not possible. DMA: read only");
}

fn colour_depth<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    use sc_gfx::{fill_rect, rgb};
    t.reset("Colour depth", ["Bits", "KB", "ms"]);
    let (w, h) = (sys.display.width(), sys.display.height());
    let mut fps = [0u32; 2];
    for (n, (mode, levels, bytes)) in [(ColorMode::Rgb565, "5/6/5", 2u32), (ColorMode::Rgb666, "6/6/6", 3u32)].into_iter().enumerate() {
        let d = &mut sys.display;
        d.set_color_mode(mode);
        d.flush();
        d.wait_idle();
        const FRAMES: u32 = 8;
        let t0 = sys.platform.millis();
        for f in 0..FRAMES {
            fill_rect(d, 0, 0, w, h, if f % 2 == 0 { rgb(20, 150, 144) } else { rgb(70, 80, 190) });
            d.flush();
            d.wait_idle();
        }
        let ms10 = sys.platform.millis().wrapping_sub(t0) * 10 / FRAMES;
        let row = t.add(mode.name());
        let _ = row[0].write_str(levels);
        let _ = write!(row[1], "{}", w as u32 * h as u32 * bytes / 1024);
        let _ = &row[0];
        tenths(&mut row[2], ms10);
        fps[n] = if ms10 > 0 { 10_000 / ms10 } else { 0 };
    }
    sys.display.set_color_mode(ColorMode::Rgb565);
    let _ = write!(t.note[0], "{}x{}: {} fps 565, {} fps 666", w, h, fps[0], fps[1]);
    let _ = t.note[1].write_str("Bits R/G/B, KB and ms per frame");
}

fn display_speed<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    use sc_gfx::{fill_rect, rgb};
    t.reset("Display speed", ["565", "666", "565 raw"]);
    let (w, h) = (sys.display.width(), sys.display.height());
    let rows: [(&str, u16); 4] = [("Full frame", h), ("Half", h / 2), ("1/8", h / 8), ("1/32", h / 32)];
    for (name, band) in rows {
        let row = t.add(name);
        for (c, (mode, guard)) in [(ColorMode::Rgb565, true), (ColorMode::Rgb666, true), (ColorMode::Rgb565, false)].into_iter().enumerate() {
            let d = &mut sys.display;
            d.set_transfer_guard(guard);
            d.set_color_mode(mode);
            d.flush();
            d.wait_idle();
            const FRAMES: u32 = 10;
            let t0 = sys.platform.millis();
            for f in 0..FRAMES {
                fill_rect(d, 0, 0, w, band, if f % 2 == 0 { rgb(20, 150, 144) } else { rgb(70, 80, 190) });
                d.flush();
                d.wait_idle();
            }
            tenths(&mut row[c], sys.platform.millis().wrapping_sub(t0) * 10 / FRAMES);
        }
    }
    sys.display.set_transfer_guard(true);
    sys.display.set_color_mode(ColorMode::Rgb565);
    let _ = t.note[0].write_str("ms per flush of changed rows");
    let _ = t.note[1].write_str("raw: transfer fix off, 565");
}

fn idle_sleep<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    t.reset("Idle and sleep", ["Asked", "Got ms", "Mode"]);
    let prev = sys.platform.sleep_on();
    let mut probe_ok = true;
    for (name, sleep, ask, n) in [("Busy-wait", false, 10u32, 20u32), ("Sleep", true, 10, 20), ("Sleep", true, 50, 10)] {
        let row = t.add(name);
        let _ = write!(row[0], "{} ms", ask);
        if sleep && !sys.platform.set_sleep(true) {
            probe_ok = false;
            let _ = row[1].write_str("-");
            let _ = row[2].write_str("no timer");
            continue;
        }
        if !sleep {
            sys.platform.set_sleep(false);
        }
        let t0 = sys.platform.millis();
        for _ in 0..n {
            sys.platform.idle(ask);
        }
        tenths(&mut row[1], sys.platform.millis().wrapping_sub(t0) * 10 / n);
        let _ = row[2].write_str(if !sleep { "spin" } else if sys.platform.sleep_diag()[7] == 2 { "WFI sys" } else { "WFI gp" });
    }
    sys.platform.set_sleep(prev);
    let row = t.add("Watchdog");
    let _ = row[2].write_str(if sys.platform.watchdog_on() { "on" } else { "off" });
    let g = sys.platform.sleep_diag();
    let row = t.add("GP timer");
    let _ = write!(row[0], "ld{}", g[0]);
    let _ = write!(row[1], "{:x}", g[1] & 0xffff);
    let _ = write!(row[2], "{:x}", g[2] & 0xffff);
    let row = t.add("GP int/ctl");
    let _ = write!(row[0], "{:x}", g[3] & 0xffff);
    let _ = write!(row[1], "{:x}", g[4] & 0xffff);
    let row = t.add("Wake src");
    let _ = write!(row[0], "alm{}", g[6]);
    let _ = row[2].write_str(["none", "GP tmr", "sys alm"][(g[7] as usize).min(2)]);
    let _ = t.note[0].write_str(if probe_ok { "Got: ms per idle call" } else { "No wake-up source works" });
    let _ = t.note[1].write_str("GP: load, VALUE 1st/2nd, INT, CTL");
}

/// Hold the phone idle with the screen dark, in the current sleep setting, until a key is pressed: a steady state to read a USB
/// power meter in. (The battery voltage cannot show the difference: an idle current change of 10 mA moves it by about 1 mV.)
fn idle_hold<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, backlight_percent: u32) {
    sys.display.set_backlight(0);
    let t0 = sys.platform.millis();
    loop {
        sys.platform.watchdog_feed();
        sys.platform.idle(200);
        // the first second belongs to the key that started the test
        if sys.keypad.poll().map(|e| e.pressed).unwrap_or(false) && sys.platform.millis().wrapping_sub(t0) > 1000 {
            break;
        }
    }
    sys.display.set_backlight((backlight_percent * 255 / 100) as u8);
}

/// Every way to read the flash, compared with the slowest one, which always works.
fn flash_speed<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    use sc_hal::FlashState;
    t.reset("Flash speed", ["MB/s", "Gain", "Check"]);
    let mut found = [None; crate::tests::ROWS];
    for (i, f) in found.iter_mut().enumerate() {
        *f = sys.platform.flash_speed(i);
        sys.platform.watchdog_feed();
    }
    let Some(slowest) = found.iter().flatten().last().map(|f| f.kib_s.max(1)) else {
        let _ = t.note[0].write_str("Not on this phone");
        return;
    };
    for f in found.iter().flatten() {
        let row = t.add(f.name);
        if f.state == FlashState::Unsupported {
            let _ = row[2].write_str("no");
            continue;
        }
        tenths(&mut row[0], f.kib_s * 10 / 1024);
        tenths(&mut row[1], f.kib_s * 10 / slowest);
        let _ = row[1].write_str("x");
        let _ = row[2].write_str(if f.state == FlashState::Good { "ok" } else { "errors" });
        if f.active {
            let _ = write!(t.note[0], "In use: {}", f.name);
        }
    }
    let _ = t.note[1].write_str("no: the flash chip cannot do it");
}

/// Stop feeding the watchdog and wait for it to reset the phone. Gives up after 40 s so a watchdog that does nothing cannot
/// freeze the phone for good.
#[cfg(feature = "watchdog")]
fn watchdog_reset<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) {
    use sc_gfx::{draw_text, fill_rect, rgb};
    let (bg, fg) = (rgb(8, 16, 28), rgb(240, 240, 240));
    let d = &mut sys.display;
    fill_rect(d, 0, 0, sc_nui::W, sc_nui::H, bg);
    if !sys.platform.set_watchdog(true) {
        draw_text(d, 8, 8, b"No watchdog on this phone", fg, bg);
        d.flush();
        d.wait_idle();
        sys.platform.idle(2000);
        return;
    }
    draw_text(d, 8, 8, b"Watchdog reset test", fg, bg);
    draw_text(d, 8, 28, b"Stopped feeding it. The phone", fg, bg);
    draw_text(d, 8, 42, b"should restart in about 20 s.", fg, bg);
    d.flush();
    d.wait_idle();
    let t0 = sys.platform.millis();
    while sys.platform.millis().wrapping_sub(t0) < 40_000 {}
    fill_rect(&mut sys.display, 0, 0, sc_nui::W, sc_nui::H, bg);
    draw_text(&mut sys.display, 8, 8, b"Watchdog did NOT reset the phone", rgb(255, 90, 90), bg);
    sys.display.flush();
    sys.display.wait_idle();
    sys.platform.set_watchdog(false);
    sys.platform.idle(3000);
}

/// Take a few interrupts of each kind (os/platform irq.rs).
fn interrupts<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    t.reset("Interrupts", ["Result", "", ""]);
    let Some([soft, timer, ms, a, b, alarm]) = sys.platform.irq_test() else {
        let _ = t.note[0].write_str("This board has no interrupt driver");
        return;
    };
    let _ = write!(t.add("Software")[0], "{soft} of 3");
    let _ = write!(t.add("Timer")[0], "{timer} of 5");
    let _ = write!(t.add("5 x 10 ms")[0], "{ms} ms");
    let _ = if alarm == 0 { t.add("RTC alarm")[0].write_str("FAILED") } else { write!(t.add("RTC alarm")[0], "{alarm} ms") };
    let _ = write!(t.add("Stray lines")[0], "{a:x} {b:x}");
}

/// The made-up picture of the JPEG test.
fn drawn(x: usize, y: usize) -> u16 {
    use sc_image::{H, W};
    let ring = if (x as i32 - 120).pow(2) + (y as i32 - 100).pow(2) < 3600 { 31 } else { 0 };
    ((x * 31 / W) << 11 | (y * 63 / H) << 5 | ring) as u16
}

/// One more stage of deep sleep for each press: whichever stage does not come back, the rows before it are not in doubt.
#[cfg(feature = "sleep-test")]
fn deep_sleep<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table, backlight_percent: u32) {
    const TITLE: &str = "Deep sleep";
    const STAGES: [&str; 4] = ["1 Halt", "2 Clocks", "3 Deep", "4 Analog"];
    const MS: u32 = 3000;
    if t.title != TITLE || t.len >= STAGES.len() {
        t.reset(TITLE, ["ms / s", "Bus ms", "Woke"]);
    }
    sys.display.set_backlight(0);
    sys.display.flush();
    sys.display.wait_idle();
    // the release of the key that started this must not end the sleep
    let t0 = sys.platform.millis();
    while sys.platform.millis().wrapping_sub(t0) < 700 {
        sys.keypad.poll();
        sys.platform.idle(4);
    }
    sys.platform.watchdog_feed();
    let r = sys.platform.deep_sleep(t.len as u8 + 1, MS);
    sys.platform.watchdog_feed();
    sys.display.set_backlight((backlight_percent * 255 / 100) as u8);
    t.note = Table::new().note;
    let s = match r {
        Ok(s) => s,
        Err(why) => {
            let _ = write!(t.note[0], "Not possible now: {why}");
            return;
        }
    };
    let row = t.add(STAGES[t.len]);
    let _ = write!(row[0], "{} / ", s.ms);
    let _ = match s.seconds {
        Some(n) => write!(row[0], "{n}"),
        None => row[0].write_str("-"),
    };
    let _ = write!(row[1], "{}", s.bus_ms);
    let _ = row[2].write_str(match (s.timer, s.key) {
        (true, _) => "timer",
        (_, true) => "key",
        _ => "other",
    });
    let _ = write!(t.note[0], "{:x} {:x}", s.asleep[0], s.asleep[1]);
    let _ = write!(t.note[1], "{:x} {:x}", s.asleep[2], s.asleep[3]);
}

/// Pack made-up data and the built-in icons, unpack them in software and in hardware, and compare.
#[cfg(feature = "lzma-test")]
fn lzma_unpacker<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    const DATA: usize = 128 * 1024;
    const PACKED: usize = DATA + 16 * 1024;
    const GUARD: usize = 64;
    /// One run of the hardware is too short for the clock.
    const RUNS: u32 = 10;
    t.reset("LZMA unpacker", ["Soft", "Chip", "Size"]);
    let (_, arena) = sys.storage_and_scratch();
    // SAFETY: the app arena is idle while a test runs, and the platform touches only what it is given.
    let arena = unsafe { core::slice::from_raw_parts_mut(arena.as_mut_ptr(), arena.len()) };
    let start = arena.as_ptr().align_offset(32);
    let words = |bytes: usize| bytes / 4;
    if arena.len() < start + words(2 * DATA + PACKED + GUARD) + 4096 + 65536 {
        let _ = t.note[0].write_str("Not enough memory");
        return;
    }
    let (data, rest) = arena[start..].split_at_mut(words(DATA));
    let (packed, rest) = rest.split_at_mut(words(PACKED));
    let (out, rest) = rest.split_at_mut(words(DATA + GUARD));
    let (head, chain) = rest.split_at_mut(4096);
    let chain = &mut chain[..65536];
    // SAFETY: plain integers of a smaller size and alignment over the same memory.
    let (data, packed, out) = unsafe { (data.align_to_mut::<u8>().1, packed.align_to_mut::<u8>().1, out.align_to_mut::<u8>().1) };
    let mut seed = 1u32;
    let mut noise = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        (seed >> 9) as u8
    };
    for (name, damage) in [("Picture", false), ("Icons", false), ("Mixed", false), ("Zeros", false), ("Random", false), ("Damaged", true)] {
        let mut len = DATA;
        match name {
            "Zeros" => data.fill(0),
            // packs about as well as program code
            "Mixed" => data.iter_mut().enumerate().for_each(|(i, b)| *b = if i & 7 < 4 { noise() } else { (i >> 9) as u8 }),
            "Random" => data.iter_mut().for_each(|b| *b = noise()),
            "Icons" => {
                len = 0;
                for icon in crate::launcher::BUILTIN_ICONS.iter().flatten() {
                    let n = icon.len().min(DATA - len);
                    data[len..len + n].copy_from_slice(&icon[..n]);
                    len += n;
                }
            }
            _ => data.chunks_exact_mut(2).enumerate().for_each(|(i, p)| p.copy_from_slice(&drawn(i % 240, i / 240).to_le_bytes())),
        }
        let data = &data[..len];
        let row = t.add(name);
        sys.platform.watchdog_feed();
        let Some(n) = sc_lzma::pack(data, packed, head, chain, 8) else {
            let _ = row[0].write_str("no room");
            continue;
        };
        if damage {
            // the chip has to notice, or at least to end and to stay inside its output
            packed[n / 2] ^= 0x41;
        }
        let packed = &packed[..n];
        out.fill(0xa5);
        let platform = &mut sys.platform;
        platform.watchdog_feed();
        let t0 = platform.millis();
        let soft = sc_lzma::unpack(packed, &mut out[..DATA]);
        let ms = platform.millis().wrapping_sub(t0);
        let _ = match soft == Some(len) && out[..len] == *data {
            true => write!(row[0], "{ms}"),
            false => row[0].write_str(if damage { "seen" } else { "WRONG" }),
        };
        let _ = write!(row[2], "{}", n * 100 / len);
        out.fill(0xa5);
        let t0 = platform.millis();
        let mut chip = Ok(0);
        for _ in 0..if damage { 1 } else { RUNS } {
            chip = platform.lzma_unpack(packed, &mut out[..DATA]);
            if chip.is_err() {
                break;
            }
        }
        let ms = platform.millis().wrapping_sub(t0);
        let beyond = out[len..].iter().any(|b| *b != 0xa5);
        let _ = match chip {
            _ if beyond => row[1].write_str("BEYOND"),
            Err(0) => row[1].write_str("none"),
            Err(e) => write!(row[1], "ERR {e:x}"),
            Ok(_) if out[..len] == *data => {
                tenths(&mut row[1], ms * 10 / RUNS);
                Ok(())
            }
            Ok(_) => row[1].write_str(if damage { "missed" } else { "WRONG" }),
        };
    }
    let _ = t.note[0].write_str("Time in ms, size in %");
}

/// Decode one made-up picture in software and in hardware, and compare. The rows name how the hardware lays the result out.
fn jpeg_decoder<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    use sc_image::{Frame, Mode, Scratch, H, W};
    const N: usize = W * H;
    const FILE: usize = 160 * 1024;
    t.reset("JPEG decoder", ["Time", "Green", "R, B"]);
    let base = {
        let (_, arena) = sys.storage_and_scratch();
        let start = (arena.as_mut_ptr() as usize + 255) & !255;
        let room = arena.as_ptr() as usize + arena.len() * 4 - start;
        if room < N * 2 * 3 + FILE + core::mem::size_of::<Scratch>() {
            let _ = t.note[0].write_str("Not enough memory");
            return;
        }
        start as *mut u8
    };
    // SAFETY: the parts do not overlap and lie inside the idle app arena (checked above); any contents are valid for them.
    let (out, file, reference, work) = unsafe {
        (
            core::slice::from_raw_parts_mut(base as *mut u16, N),
            core::slice::from_raw_parts_mut(base.add(N * 2), FILE),
            &mut *(base.add(N * 2 + FILE) as *mut Frame),
            base.add(N * 4 + FILE),
        )
    };
    let (picture, scratch) = unsafe { (&mut *(work as *mut Frame), &mut *(work.add(N * 2) as *mut Scratch)) };
    for (i, p) in picture.iter_mut().enumerate() {
        *p = drawn(i % W, i / W);
    }
    let Some(len) = sc_image::encode::encode_rgb565(picture, W, H, 90, file) else { return };
    let t0 = sys.platform.millis();
    let soft = sc_image::decode(&mut &file[..len], Mode::Contain, reference, scratch);
    let _ = write!(t.add("Software")[0], "{} ms{}", sys.platform.millis().wrapping_sub(t0), if soft { "" } else { ", failed" });
    let Some(job) = sc_hal::jpeg::parse(&file[..len]) else {
        let _ = t.note[0].write_str("Header not understood");
        return;
    };
    // the last one gets so little memory that the bitstream buffers have to be filled again and again
    for (name, shrink, memory) in [("Full size", 0, 65536), ("Half", 1, 65536), ("Quarter", 2, 65536), ("Small buffers", 0, 20 * 1024)] {
        let (w, h) = (W >> shrink, H >> shrink);
        let Some(mut planar) = sc_image::Planar::new(W, H, Mode::Contain, w, h, out) else { return };
        let mut rest = &file[job.scan..len];
        let mut source = |buf: &mut [u8]| {
            let n = rest.len().min(buf.len());
            buf[..n].copy_from_slice(&rest[..n]);
            rest = &rest[n..];
            n
        };
        let t0 = sys.platform.millis();
        let r = sys.platform.jpeg_decode(&job, planar.shrink, &mut scratch.bytes()[..memory], &mut source, &mut |s| planar.rows(s.y, s.stride, s.luma, s.chroma, s.chroma_halved));
        let ms = sys.platform.millis().wrapping_sub(t0);
        let row = t.add(name);
        if let Err(step) = r {
            let _ = write!(row[0], "FAILED {step:x}");
            continue;
        }
        let _ = write!(row[0], "{ms} ms");
        // mean difference from the software's picture, of 255
        let mut e = [0u32; 3];
        for (i, p) in out[..w * h].iter().enumerate() {
            let half = (1 << shrink) >> 1;
            let q = reference[((i / w << shrink) + half) * W + (i % w << shrink) + half];
            for (e, (at, max)) in e.iter_mut().zip([(5, 63), (11, 31), (0, 31)]) {
                *e += ((p >> at & max).abs_diff(q >> at & max) as u32) * 255 / max as u32;
            }
        }
        let e = e.map(|e| e / (w * h) as u32);
        let _ = write!(row[1], "{}", e[0]);
        let _ = write!(row[2], "{} {}", e[1], e[2]);
    }
    let _ = write!(t.note[0], "{} x {}, {} bytes", W, H, len);

    // the same picture encoded by the hardware, read back by the software
    // SAFETY: `out` is N u16, any bytes are valid in it, and it is used as pixels again only when this is done with
    let planes = unsafe { core::slice::from_raw_parts_mut(out.as_mut_ptr() as *mut u8, N * 2) };
    for (y, both) in planes.chunks_exact_mut(W * 2).enumerate() {
        let mut row = [0u16; W];
        row.iter_mut().enumerate().for_each(|(x, p)| *p = drawn(x, y));
        let (luma, chroma) = both.split_at_mut(W);
        sc_image::encode::to_planes(&row, luma, chroma);
    }
    let mut lines = planes.chunks_exact(W * 2);
    let Some((head, quant)) = sc_image::encode::header(W, H, 90, sc_image::encode::S422, 256, file) else { return };
    let t0 = sys.platform.millis();
    let r = sys.platform.jpeg_encode(W, H, &quant, &mut scratch.bytes()[..16 * 1024], &mut |l, c| {
        for ((l, c), line) in l.chunks_exact_mut(W).zip(c.chunks_exact_mut(W)).zip(&mut lines) {
            l.copy_from_slice(&line[..W]);
            c.copy_from_slice(&line[W..]);
        }
    }, &mut file[head..]);
    let ms = sys.platform.millis().wrapping_sub(t0);
    let row = t.add("Encoder");
    match r {
        Err(step) => {
            let _ = write!(row[0], "FAILED {step:x}");
            for (k, row) in ["State", "", ""].iter().enumerate() {
                let row = t.add(row);
                for (i, cell) in row.iter_mut().enumerate() {
                    let at = head + (3 * k + i) * 4;
                    if 3 * k + i < 8 {
                        let _ = write!(cell, "{:x}", u32::from_le_bytes([file[at], file[at + 1], file[at + 2], file[at + 3]]));
                    }
                }
            }
        }
        Ok(n) => {
            let whole = sc_image::decode_to(&mut &file[..head + n], Mode::Contain, W, H, out, scratch);
            let mut e = [0u32; 3];
            for (p, q) in out.iter().zip(reference.iter()) {
                for (e, (at, max)) in e.iter_mut().zip([(5, 63), (11, 31), (0, 31)]) {
                    *e += ((p >> at & max).abs_diff(q >> at & max) as u32) * 255 / max as u32;
                }
            }
            let e = e.map(|e| e / N as u32);
            let _ = write!(row[0], "{ms} ms");
            let _ = write!(row[1], "{}{}", e[0], if whole { "" } else { " BAD" });
            let _ = write!(row[2], "{} {}", e[1], e[2]);
            let _ = write!(t.add("Its bytes")[0], "{}", head + n);
        }
    }
}

/// Let the display controller put pictures together into memory (nothing of it is seen, except the last row's), and compare.
fn screen_layers<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    use sc_hal::layer::{Blend, Layer, Pixels};
    const W: usize = 240;
    const H: usize = 320;
    const N: usize = W * H;
    t.reset("Screen layers", ["", "", ""]);
    let (_, arena) = sys.storage_and_scratch();
    // SAFETY: the app arena is idle while a test runs, and neither the display nor the platform touches it.
    let arena = unsafe { core::slice::from_raw_parts_mut(arena.as_mut_ptr(), arena.len()) };
    let start = arena.as_ptr().align_offset(32);
    if arena.len() < start + N * 2 {
        let _ = t.note[0].write_str("Not enough memory");
        return;
    }
    let (out, rest) = arena[start..].split_at_mut(N / 2);
    let (over, rest) = rest.split_at_mut(N / 2);
    let (rgb, rest) = rest.split_at_mut(N / 2);
    let (luma, chroma) = rest.split_at_mut(N / 4);
    // SAFETY: plain integers of a smaller size and alignment over the same memory.
    let (out, over, rgb) = unsafe { (out.align_to_mut::<u16>().1, over.align_to_mut::<u16>().1, rgb.align_to_mut::<u16>().1) };
    let (luma, chroma) = unsafe { (luma.align_to_mut::<u8>().1, &mut chroma.align_to_mut::<u8>().1[..N]) };
    let rgb565 = |r: i32, g: i32, b: i32| ((r.clamp(0, 255) >> 3) << 11 | (g.clamp(0, 255) >> 2) << 5 | b.clamp(0, 255) >> 3) as u16;
    let (display, platform) = (&mut sys.display, &mut sys.platform);

    // every pixel different, as far as 16 bits go
    for (i, p) in rgb.iter_mut().enumerate() {
        *p = i as u16;
    }
    fn whole(pixels: Pixels) -> Layer {
        Layer { pixels, stride: W as u16, w: W as u16, h: H as u16, x: 0, y: 0, turn: 0, dither: false }
    }
    let all = (0, H as u16);
    out.fill(0xdead);
    let t0 = platform.millis();
    let r = display.compose(&whole(Pixels::Rgb565(rgb)), None, all, Some(out));
    let ms = platform.millis().wrapping_sub(t0);
    let row = t.add("RGB565");
    if let Err(e) = r {
        let _ = write!(row[0], "ERR {e:x}");
        return;
    }
    let _ = write!(row[0], "{}", out.iter().zip(rgb.iter()).filter(|(a, b)| a != b).count());
    let _ = write!(row[1], "{:x}", out[1]);
    let _ = write!(row[2], "{ms} ms");

    for (name, halved) in [("YUV 4:2:0", true), ("YUV 4:2:2", false)] {
        // brighter to the right, bluer to the right, redder to the bottom
        for y in 0..H {
            for x in 0..W {
                luma[y * W + x] = (40 + x * 170 / W) as u8;
                let c = if x % 2 == 0 { 90 + x * 70 / W } else { 90 + y * 70 / H };
                chroma[y * W + x] = c as u8;
            }
        }
        if halved {
            for y in 0..H / 2 {
                chroma.copy_within(y * 2 * W..(y * 2 + 1) * W, y * W);
            }
        }
        let t0 = platform.millis();
        let r = display.compose(&whole(Pixels::Yuv { luma, chroma, halved }), None, all, Some(out));
        let ms = platform.millis().wrapping_sub(t0);
        // mean difference from the software's conversion, of 255
        let (mut sum, mut n) = (0, 0);
        for i in (0..N).step_by(37) {
            let (x, y) = (i % W, i / W);
            let (l, cb, cr) = ((40 + x * 170 / W) as i32, (90 + (x & !1) * 70 / W) as i32 - 128, (90 + y * 70 / H) as i32 - 128);
            let q = rgb565(l + cr * 359 / 256, l - (cb * 88 + cr * 183) / 256, l + cb * 454 / 256);
            for (at, max) in [(11, 31), (5, 63), (0, 31)] {
                sum += ((out[i] >> at & max) as u32).abs_diff((q >> at & max) as u32) * 255 / max as u32;
                n += 1;
            }
        }
        let row = t.add(name);
        if let Err(e) = r {
            let _ = write!(row[0], "ERR {e:x}");
            continue;
        }
        tenths(&mut row[0], sum * 10 / n);
        let _ = write!(row[2], "{ms} ms");
    }

    // a frame of the key colour with one square of another over a plain picture
    rgb.fill(0x07e0);
    const KEY: u16 = 0xf81f;
    for (i, p) in over.iter_mut().enumerate() {
        *p = if (60..120).contains(&(i % W)) && (100..200).contains(&(i / W)) { 0xffff } else { KEY };
    }
    let base = whole(Pixels::Rgb565(rgb));
    let r = display.compose(&base, Some((&whole(Pixels::Rgb565(over)), Blend { alpha: 255, key: Some(KEY) })), all, Some(out));
    let wrong = out.iter().zip(over.iter()).filter(|(o, k)| **o != if **k == KEY { 0x07e0 } else { **k }).count();
    let row = t.add("Colour key");
    let _ = write!(row[0], "{}", if r.is_ok() { wrong as i32 } else { -1 });
    let _ = write!(row[1], "{:x}", out[0]);
    let _ = write!(row[2], "{:x}", out[150 * W + 90]);
    // white over green: how much red comes through, of 31
    let row = t.add("Alpha");
    for (i, alpha) in [0, 64, 128].into_iter().enumerate() {
        let r = display.compose(&base, Some((&whole(Pixels::Rgb565(over)), Blend { alpha, key: Some(KEY) })), all, Some(out));
        let _ = write!(row[i], "{}", if r.is_ok() { (out[150 * W + 90] >> 11) as i32 } else { -1 });
    }

    // where a small picture's pixels go when it is turned: the one in the corner, and the step to the right of it
    const SW: usize = 64;
    for (i, p) in rgb[..SW * 40].iter_mut().enumerate() {
        *p = i as u16 + 1;
    }
    for turn in 1..4 {
        let small = Layer { pixels: Pixels::Rgb565(&rgb[..SW * 40]), stride: SW as u16, w: SW as u16, h: 40, x: 10, y: 20, turn, dither: false };
        let r = display.compose(&small, None, all, Some(out));
        let row = t.add(["", "Turn 1", "Turn 2", "Turn 3"][turn as usize]);
        let at = 20 * W + 10;
        let (a, b, c) = (out[at] as i32 - 1, out[at + 1] as i32 - 1, out[at + W] as i32 - 1);
        let _ = if r.is_ok() { write!(row[0], "{},{}", a % SW as i32, a / SW as i32) } else { write!(row[0], "ERR") };
        let _ = write!(row[1], "{}", b - a);
        let _ = write!(row[2], "{}", c - a);
    }

    // a gentle grey slope: how far the mean of 8 x 8 pixels is from what was asked, of 255, plain and dithered. The note
    // says how many pixels are unlike the one above them.
    for (i, p) in luma[..N].iter_mut().enumerate() {
        *p = (64 + i % W * 48 / W) as u8;
    }
    chroma.fill(128);
    let row = t.add("Slope, dither");
    let mut unlike = [0; 2];
    for dither in [false, true] {
        let i = dither as usize;
        let t0 = platform.millis();
        let r = display.compose(&Layer { dither, ..whole(Pixels::Yuv { luma, chroma, halved: false }) }, None, all, Some(out));
        let ms = platform.millis().wrapping_sub(t0);
        if let Err(e) = r {
            let _ = write!(row[i], "ERR {e:x}");
            continue;
        }
        let mut sum = 0;
        for block in 0..W / 8 * (H / 8) {
            let (x, y) = (block % (W / 8) * 8, block / (W / 8) * 8);
            let (mut got, mut asked) = (0, 0);
            for i in (0..64).map(|k| (y + k / 8) * W + x + k % 8) {
                got += (out[i] >> 5 & 63) as u32 * 255 / 63;
                asked += luma[i] as u32;
            }
            sum += got.abs_diff(asked);
        }
        tenths(&mut row[i], sum * 10 / N as u32);
        unlike[i] = (W..N).filter(|&k| out[k] != out[k - W]).count();
        row[2] = crate::draw::Text::new();
        let _ = write!(row[2], "{ms} ms");
    }
    let _ = write!(t.note[1], "Unlike the one above: {}, {}", unlike[0], unlike[1]);

    // a 240 x 180 film picture straight to the panel
    let film = Layer { h: 180, y: 60, ..whole(Pixels::Yuv { luma: &luma[..W * 180], chroma: &chroma[..W * 180], halved: false }) };
    let t0 = platform.millis();
    let r = display.compose(&film, None, (60, 180), None);
    let ms = platform.millis().wrapping_sub(t0);
    let _ = match r {
        Ok(()) => write!(t.note[0], "240 x 180 to the panel: {ms} ms"),
        Err(e) => write!(t.note[0], "To the panel: ERR {e:x}"),
    };
}

/// Read the SIM card in a slot and show what it is (docs/GSM.md). Identities are cut short, so a photo of the screen gives nothing away.
fn sim_card<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table, slot: u8, pin: &mut ([u8; 8], usize)) {
    use sc_hal::sim::SimState;
    t.reset(if slot == 0 { "SIM card 1" } else { "SIM card 2" }, ["Result", "", ""]);
    let s = sys.platform.sim_probe(slot, core::str::from_utf8(&pin.0[..pin.1]).unwrap_or(""));
    if s.state != SimState::Ready {
        *pin = ([0; 8], 0);
    }
    t.pin = s.state == SimState::PinNeeded || s.state == SimState::PinWrong;
    if s.state == SimState::Unsupported {
        let _ = t.note[0].write_str("This board has no SIM driver");
        return;
    }
    let _ = t.add("Card")[0].write_str(card_state(s.state));
    if s.atr_len > 0 {
        let _ = write!(t.add("Supply, line")[0], "{} mV  {}", s.mv, s.line);
        let _ = write!(t.add("Serial")[0], "...{}", core::str::from_utf8(&s.iccid_tail).unwrap_or(""));
        let _ = write!(t.add("Network")[0], "{}", core::str::from_utf8(&s.network).unwrap_or(""));
        let _ = t.add("Name")[0].write_str(s.name());
        let _ = write!(t.add("PIN tries")[0], "{}", s.tries);
        let _ = write!(t.add("SMS slots")[0], "{}  {}", s.sms_slots, if s.has_centre { "centre ok" } else { "no centre" });
        let _ = write!(t.add("Status word")[0], "{:04x}", s.sw);
    }
    for b in &s.atr[..(s.atr_len as usize).min(20)] {
        let _ = write!(t.note[0], "{b:02x}");
    }
    let [a, b, c, d] = s.regs;
    let _ = write!(t.note[1], "{a:x} {b:x} {c:x} {d:x}");
}

fn card_state(s: sc_hal::sim::SimState) -> &'static str {
    use sc_hal::sim::SimState;
    match s {
        SimState::Unsupported => "no driver",
        SimState::NoAnswer => "no answer",
        SimState::BadAnswer => "bad answer",
        SimState::Failed => "FAILED",
        SimState::PinNeeded => "PIN needed",
        SimState::PinWrong => "wrong PIN",
        SimState::Blocked => "PIN blocked",
        SimState::Ready => "ready",
    }
}

/// Find the network of the card in slot 1 and do the `job` there, once (docs/GSM.md). Shows nothing that identifies the card.
fn network<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table, title: &'static str, job: Job, pin: &mut ([u8; 8], usize)) {
    use sc_hal::dsp::AttachResult;
    use sc_hal::sim::SimState;
    t.reset(title, ["Result", "", ""]);
    let a = sys.platform.gsm_attach(0, core::str::from_utf8(&pin.0[..pin.1]).unwrap_or(""), job);
    if a.card.state != SimState::Ready {
        *pin = ([0; 8], 0);
    }
    t.pin = a.card.state == SimState::PinNeeded || a.card.state == SimState::PinWrong;
    if a.card.state != SimState::Ready || job == Job::Listen {
        let _ = write!(t.add("Card")[0], "{} {}", card_state(a.card.state), core::str::from_utf8(&a.card.network).unwrap_or(""));
    }
    if a.card.state != SimState::Ready {
        return;
    }
    let s = &a.dsp;
    let home = a.home.and_then(|i| a.cells.get(i as usize));
    let _ = match home {
        Some(c) => write!(t.add("Cell")[0], "{}={} of {}{}", c.0, c.1, a.looked, if a.closed { " closed" } else { "" }),
        None => write!(t.add("Cell")[0], "none of {} to {}{}", a.looked, a.weakest, if s.ready { "" } else { ", DSP no" }),
    };
    if job != Job::Listen {
        let _ = write!(t.add("Air")[0], "{}+{}bad in {}", a.air.0, a.air.1, a.air.2);
        let q = &s.asked;
        let (kind, slot, _, advance) = q.channel;
        let _ = write!(t.add("Requests")[0], "{} answer {} p{} {}+{}bad", q.sent, q.answered, q.levels[(q.answered.max(1).min(5) - 1) as usize], s.stay.0, s.stay.1);
        let _ = write!(t.add("Channel")[0], "{kind}.{slot}/{} ta{advance}>{} p{}", a.hops, a.advance, a.power);
        let _ = write!(t.add("Main, slow")[0], "{}+{}bad {}+{}bad", a.main.0, a.main.1, a.slow.0, a.slow.1);
        let _ = write!(t.add("Sent, gaps")[0], "{} {} {} f{} {}A5/{}", a.sent.0, a.sent.1, a.gaps, a.frames, if a.proved { "k" } else { "" }, a.cipher);
        let row = t.add("Result");
        let _ = match a.result {
            AttachResult::None => row[0].write_str("-"),
            AttachResult::Registered => row[0].write_str("REGISTERED"),
            AttachResult::Refused(c) => write!(row[0], "refused {c}"),
            AttachResult::Failed => row[0].write_str("failed"),
            AttachResult::Weak => row[0].write_str("weak, nothing sent"),
            AttachResult::Unknown => row[0].write_str("register first"),
            AttachResult::BadMessage => row[0].write_str("cannot be sent"),
            AttachResult::Sent => row[0].write_str("SENT"),
            AttachResult::Unsure => row[0].write_str("sent, no answer"),
            AttachResult::Silence => row[0].write_str("nobody called"),
            AttachResult::Received => row[0].write_str("RECEIVED"),
            AttachResult::Left => row[0].write_str("left in network"),
        };
        let heard = t.add("Heard");
        for (i, h) in a.heard.iter().enumerate().take_while(|(_, h)| **h != (0, 0, 0)) {
            // the last ones fit
            let n = a.heard.iter().take_while(|h| **h != (0, 0, 0)).count();
            if i + 4 >= n {
                let _ = write!(heard[0], "{:x}.{:x}.{:x} ", h.0, h.1, h.2);
            }
        }
        for (note, talk) in t.note.iter_mut().zip(&a.talk) {
            let from = talk.iter().position(|c| *c != 0).unwrap_or(talk.len());
            let _ = note.write_str(core::str::from_utf8(&talk[from..]).unwrap_or(""));
        }
        if a.part.0 != 0 && a.sender_len > 0 {
            // the message has left the network, so all of it is shown, in place of the figures
            t.reset(title, ["Result", "", ""]);
            let _ = write!(t.add("From")[0], "{}{} {}/{}", if a.result == AttachResult::Received { "" } else { "? " }, core::str::from_utf8(&a.sender[..a.sender_len as usize]).unwrap_or(""), a.part.0, a.part.1);
            if a.data_len > 0 {
                let _ = write!(t.add("Data")[0], "{} B", a.data_len);
            }
            let text = core::str::from_utf8(&a.text.as_flattened()[..a.text_len as usize]).unwrap_or("");
            let mut letters = text.chars().map(|c| if c < ' ' { ' ' } else { c });
            while t.len < 9 {
                let row = t.add("");
                letters.by_ref().take(18).for_each(|c| { let _ = row[0].write_char(c); });
            }
            for note in t.note.iter_mut() {
                letters.by_ref().take(33).for_each(|c| { let _ = note.write_char(c); });
            }
        }
    } else {
        for w in s.watch.iter().filter(|w| w.good + w.bad > 0) {
            let _ = write!(t.add(if s.follow { "f" } else { "-" })[0], "{}b {}-{} {}/{} {} {:x} {:x}", w.bad, w.level.0, w.level.1, w.sync.0, w.sync.1, w.timing, w.words[1], w.words[2]);
        }
        for c in a.cells.iter().filter(|c| c.0 != 0 && s.stay == (0, 0)) {
            let _ = write!(t.add("Cell")[0], "{}={} {:03}-{:02}", c.0, c.1, c.2, c.3);
        }
        let _ = write!(t.note[0], "{}+{}bad lost {} {:?}", s.stay.0, s.stay.1, s.again.0, s.ways);
        let [g, b, c, d] = s.first_sync;
        let _ = write!(t.note[1], "{g:x} {b:x} {} {d:x}", c as i16);
    }
}

/// What the network said after the attach, the latest first.
fn words(t: &mut Table, d: &sc_hal::dsp::Data) {
    for [a, b, c, d, e] in d.words.iter().rev().filter(|w| w[0] != 0) {
        let _ = write!(t.note[1], "{a:02x}{b:02x}.{c:02x}{d:02x}{e:02x} ");
    }
}

/// The last try to get into the packet network.
fn packet_data(t: &mut Table, d: &sc_hal::dsp::Data) {
    if d.way.step > 0 {
        let w = &d.way;
        let _ = write!(t.add("Internet")[0], "{} e{} c{}", w.step, w.end, w.cause);
        let _ = write!(t.add("Open, name")[0], "{} {} ms", w.ms[0], w.ms[1]);
        let _ = write!(t.add("Echo")[0], "{} {} ms", w.ms[2], w.ms[3]);
        let _ = write!(t.add("File")[0], "{} {} {}", w.status, w.file.0, w.file.1);
        let _ = write!(t.add("In a flow")[0], "{} {}", w.flow.0, w.flow.1);
        let _ = write!(t.add("CS, up")[0], "{:?} {:?}", w.codings, w.up);
        let _ = write!(t.add("Bytes")[0], "{} / {}", w.sent, w.got);
        let _ = write!(t.note[0], "G{:?} L{} r{} f{:?} a{} o{:?} n{} {} D{}", d.grants, w.lost, w.name.0, w.failed, w.agreed, w.other, d.tries, d.asked, d.restarts);
        words(t, d);
        for (b, n) in w.odd.iter().rev().filter(|o| o.1 > 0) {
            let _ = write!(t.note[1], "{:08x}+{} ", u32::from_be_bytes(*b), n);
        }
        for s in d.stays.iter().rev().filter(|s| s.frames > 0) {
            let _ = write!(t.note[1], "{}{}+{}e{} ", if s.up { "u" } else { "d" }, s.good, s.bad, s.end);
        }
        return;
    }
    let _ = write!(t.add("Data")[0], "{}{} e{}.{} c{}", if d.attached { "in " } else { "" }, d.stage, d.end, d.last, d.cause);
    let ((slot, advance, gamma, hops), (_, turn, coding, four)) = (d.channel, d.flow);
    let _ = write!(t.add("Ask")[0], "n{} a{} w{} o{} s{slot} t{advance} g{gamma}{}", d.tries, d.asked, d.wait.unwrap_or(0), d.others, if hops { "h" } else { "" });
    let _ = write!(t.add("Leave")[0], "{} asked {} not {}", d.grants.0, d.grants.2, d.grants.1);
    for two in d.down.1[..d.down.2 as usize].chunks(2) {
        let v = t.add("Began");
        for [n, a, b, c] in two {
            let _ = write!(v[0], "{n}:{a:02x}{b:02x}{c:02x} ");
        }
    }
    for s in d.stays.iter().filter(|s| s.frames > 0 && (!s.up || d.down.2 == 0)) {
        let v = t.add(if s.up { "Up" } else { "Down" });
        let _ = write!(v[0], "{}+{} m{} o{} {}/{} e{}", s.good, s.bad, s.ours, s.others, s.answered, s.asked, s.end);
    }
    let _ = write!(t.add("Sent")[0], "g{} t{}/{} m{} u{turn} c{coding}{} {}", d.given, d.told.1, d.told.0, d.matched, if four { "x" } else { "" }, d.turns);
    for s in d.stays.iter().filter(|s| s.frames > 0) {
        let (arfcn, training, gamma, advance) = s.channel;
        let _ = write!(t.note[0], "{arfcn}.{}.{training}g{gamma}t{advance} ", s.slot);
    }
    if d.down.2 > 0 {
        t.note[0] = crate::draw::Text::new();
        d.down.0.iter().for_each(|b| { let _ = write!(t.note[0], "{b:02x}"); });
    }
    let _ = write!(t.note[0], "h{:x?}", d.heard);
    words(t, d);
    let _ = write!(t.note[1], "{:x?} r{} {:?} ", d.halt, d.restarts, d.last_ask);
    let _ = write!(t.note[1], "R{:x?} k{:x?} p{:?} l{} !{}{}", d.orders, d.kinds, d.place, d.late, d.trouble, if d.stopped { "S" } else { "" });
}

/// Switch on the stay in the network, or show how it goes; "Network off" ends it.
fn stay<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table, name: &str, pin: &mut ([u8; 8], usize)) {
    use sc_hal::dsp::NetState;
    use sc_hal::sim::SimState;
    let off = name == "Network off";
    t.reset(if off { "Network off" } else { "Network" }, ["Result", "", ""]);
    let before = sys.platform.gsm_net().state;
    let started = !off && matches!(before, NetState::Off | NetState::NoCard | NetState::Broken | NetState::Refused(_))
        && sys.platform.gsm_on(0, core::str::from_utf8(&pin.0[..pin.1]).unwrap_or(""));
    if off {
        sys.platform.gsm_off();
    }
    let n = sys.platform.gsm_net();
    t.pin = !started && matches!(n.card, SimState::PinNeeded | SimState::PinWrong);
    if t.pin {
        *pin = ([0; 8], 0);
    }
    let _ = write!(t.add("State")[0], "{:?}{}", n.state, if n.left { ", said goodbye" } else { "" });
    if n.state == NetState::NoCard {
        let _ = t.add("Card")[0].write_str(card_state(n.card));
    }
    let _ = write!(t.add("Cell")[0], "{}={} {:03}-{:02}", n.channel, n.level, n.network.0, n.network.1);
    if n.traffic.lasted > 0 {
        return after_a_call(t, &n);
    }
    if n.data.stage > 0 {
        return packet_data(t, &n.data);
    }
    let _ = write!(t.add("Blocks")[0], "{}+{}bad", n.blocks.0, n.blocks.1);
    let _ = write!(t.add("Lost, looked")[0], "{}/{} {}", n.lost.1, n.lost.0, n.searches);
    let _ = write!(t.add("Reports")[0], "{}/{}", n.reports.1, n.reports.0);
    let _ = write!(t.add("Calls, SMS")[0], "{} {} v{}", n.calls, n.messages, n.voice);
    let _ = write!(t.add("Since, next")[0], "{} {}", n.since, n.next.unwrap_or(0));
    let _ = write!(t.add("Gaps")[0], "{}", n.gaps);
    // packet data: mode of the network, routing area, waiting times, how it acknowledges
    let v = &mut t.add("Packet")[0];
    let _ = match sc_gsm::gprs::Packet::from_type13(&n.packet) {
        Some(p) => write!(v, "m{} a{:x} {}/{} {}{}", p.mode, p.routing_area, p.answer_ms, p.linger_ms, p.countdown, if p.block_ack { "b" } else { "" }),
        None => v.write_str(if n.packet[1] == 0 { "-" } else { "?" }),
    };
    let _ = write!(t.note[0], "longest {} ms, stack free {}", n.longest, n.stack);
    let f = &n.failed;
    if f.count > 0 {
        t.note[0] = crate::Text::new();
        let _ = write!(t.note[0], "{}+{} ", f.blocks.0, f.blocks.1);
        let [kind, slot, training, hops, order, offset, all, format] = f.channel;
        let _ = write!(t.note[0], "{kind}.{slot} t{training} h{hops}/{all} {order}.{offset} {format:x} ");
        t.note[1] = crate::Text::new();
        let _ = write!(t.note[1], "{}|", core::str::from_utf8(&f.start).unwrap_or("").trim_end_matches('\0'));
    }
    if n.sound != [0; 4] {
        let _ = write!(t.note[1], "{:x?} ", n.sound);
    }
    for c in n.trail.iter().filter(|c| c.at > 0) {
        let _ = write!(t.note[1], "{}{}", if c.paged { "P" } else { "" }, c.at);
        let _ = if c.failed { write!(t.note[1], "!{}.{}/{} ", c.stage.0, c.stage.2, c.stage.1) } else { write!(t.note[1], ":{:x}/{} ", c.call, c.cause) };
    }
    let _ = write!(t.note[1], "{:?} {}x s{} r{}/{} {}+{} ", n.ways, f.count, f.stage, f.requests.1, f.requests.0, f.blocks.0, f.blocks.1);
    for talk in f.talk.iter().filter(|_| f.count > 0) {
        let from = talk.iter().position(|c| *c != 0).unwrap_or(talk.len()).max(12);
        let _ = write!(t.note[1], "{}|", core::str::from_utf8(&talk[from..]).unwrap_or(""));
    }
}

/// The figures of the last call's own channel instead of those of the stay.
fn after_a_call(t: &mut Table, n: &sc_hal::dsp::Net) {
    let c = &n.traffic;
    let v = &mut t.add("Call")[0];
    tenths(v, c.answered as u32);
    let _ = v.write_str(" of ");
    tenths(v, c.lasted as u32);
    let _ = write!(v, " e{} r{:x} o{}/{}", c.why, c.release, c.orders, c.refused);
    let [main, slow] = c.blocks;
    let _ = write!(t.add("Blocks")[0], "{}+{} {}+{}", main.0, main.1, slow.0, slow.1);
    let _ = write!(t.add("Channel")[0], "{} s{} t{} m{:x} a{}", c.radio, c.slot, c.training, c.mode, c.cipher.0);
    let v = &mut t.add("Frames")[0];
    let _ = write!(v, "{} p{}+{} ", c.frames, c.power, c.advance);
    for (on, name) in [(c.hops, "h"), (c.cipher.1, "c"), (c.linked, "L"), (c.back, "B"), (c.deaf, "D")] {
        let _ = v.write_str(if on { name } else { "" });
    }
    let [asked, mic, ear] = n.exchange;
    let _ = write!(t.add("Voice")[0], "v{} {asked} {mic} {ear}", n.voice);
    // the loudest look at the microphone and at the earpiece, then the maxima of all
    let top = |l: &[i16; 20]| l.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
    for (name, looks) in ["Mic", "Ear"].into_iter().zip(n.heard.chunks(4)) {
        let Some(l) = looks.iter().max_by_key(|l| top(l)) else { continue };
        let row = t.add(name);
        for v in l {
            let _ = write!(row[0], "{}", (b'n' as i32 + *v as i32 * 12 / top(l).max(1) as i32) as u8 as char);
        }
    }
    for l in &n.heard {
        let _ = write!(t.note[0], "{} ", top(l));
    }
    for m in c.messages.iter().filter(|m| **m != (0, 0)) {
        let _ = write!(t.note[0], "{:x}.{:x} ", m.0, m.1);
    }
    let _ = write!(t.note[1], "{} ", core::str::from_utf8(&c.course).unwrap_or("").trim_start_matches('\0'));
    for s in n.sound {
        let _ = write!(t.note[1], "{s:x} ");
    }
    let _ = write!(t.note[1], "g{} s{}/{} ", n.gaps, n.stopped.0, n.stopped.1);
    for e in n.events {
        let _ = write!(t.note[1], "{:x}:{:x} ", e.0, e.1);
    }
    for (kind, good, bad) in c.kinds.iter().filter(|k| (k.1, k.2) != (0, 0)) {
        let _ = write!(t.note[1], "{kind:x}:{good}+{bad} ");
    }
    let _ = write!(t.note[1], "{}+{} ", c.sent.0, c.sent.1);
    for c in n.trail.iter().filter(|c| c.at > 0).take(2) {
        let _ = write!(t.note[1], "{}{}", if c.paged { "P" } else { "" }, c.at);
        let _ = if c.failed { write!(t.note[1], "!{}.{}/{} ", c.stage.0, c.stage.2, c.stage.1) } else { write!(t.note[1], ":{:x}/{} ", c.call, c.cause) };
    }
}

/// Load the modem's DSP and see whether it lives (docs/GSM.md). The radio stays off.
fn modem_dsp<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    use sc_hal::dsp::DspState;
    t.reset("Modem DSP", ["Result", "", ""]);
    let s = sys.platform.dsp_probe(false);
    if s.live[0].0 > 0 {
        let mut good = [0; 2];
        s.live.iter().for_each(|l| good = [good[0] + l.1, good[1] + l.2]);
        let _ = write!(t.note[0], "{}+{} ", good[0], good[1]);
        let m = &s.interface.1;
        t.note[0] = crate::Text::new();
        for l in &s.played.1 {
            let max = l.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0).max(1) as i32;
            let _ = write!(t.note[0], "{max} ");
            let row = t.add("");
            for v in l {
                let _ = write!(row[0], "{}", (b'n' as i32 + *v as i32 * 12 / max) as u8 as char);
            }
        }
        let _ = write!(t.note[1], "{}/{} half {} ad {} da {} mic {} {}", s.played.0[0], s.played.0[1], m[0], m[1], m[2], m[3], m[4]);
        let _ = write!(t.note[0], "v{} ", s.step);
        let [x, y] = s.exchange;
        let _ = write!(t.note[0], "{}/{}/{} {}/{}/{} ", x[0], x[1], x[2], y[0], y[1], y[2]);
        for e in sys.platform.gsm_net().events {
            let _ = write!(t.note[0], "{:x}:{:x} ", e.0, e.1);
        }
        return;
    }
    let _ = t.add("DSP")[0].write_str(match s.state {
        DspState::Unsupported => "no driver",
        DspState::NoImage => "no image",
        DspState::SpeakerOn => "speaker is on",
        DspState::NoMemory => "no memory",
        DspState::NoBoot => "no boot",
        DspState::Stopped => "stopped",
        DspState::Started => "started",
    });
    let _ = write!(t.add("Set-up")[0], "{}/{} {}/{} {} v{}/{}", s.fixes.1, s.fixes.0, s.tables.1, s.tables.0, if s.ready { "ok" } else { "no" }, s.voice.0, s.voice.1);
    let arfcn = |c: u16| match c {
        0..=124 => c,
        125..=498 => c + 387,
        _ => c + 476,
    };
    for (name, [a, b, c, d]) in ["Codec", "in a call"].into_iter().zip(s.vbc) {
        let _ = write!(t.add(name)[0], "{a:x} {b:x} {c:x} {d:x}");
    }
    let [a, b, ..] = s.strongest.map(|(c, l)| (arfcn(c), l / 16));
    let _ = write!(t.add("Strongest")[0], "{}={} {}={}", a.0, a.1, b.0, b.1);
    let seen = s.system.map(|b| if b[2] == 0 { '-' } else { '+' });
    let _ = write!(t.add("Broadcast")[0], "{}/{} {}bad {}{}{}{}", s.blocks.0, s.blocks_asked, s.blocks.1, seen[0], seen[1], seen[2], seen[3]);
    // tries/spread, strongest level, weakest reception, patience, hours between reports
    let _ = match sc_gsm::register::Access::from_type3(&s.system[2]) {
        Some(c) => write!(
            t.add("Access")[0],
            "{}/{} p{} w{} {} {}h {:x}{}{}{}",
            c.tries,
            c.spread,
            c.power,
            c.weakest,
            c.patience,
            c.again.unwrap_or(0) / 3600,
            c.closed,
            if c.barred { " barred" } else { "" },
            if c.combined { " comb" } else { "" },
            if c.fine { " fine" } else { "" }
        ),
        None => t.add("Access")[0].write_str("-"),
    };
    let network = t.add("Network");
    match sc_gsm::system::Cell::from_type3(&s.system[2]) {
        Some(c) => {
            let width = if c.long_network { 3 } else { 2 };
            let _ = write!(network[0], "{:03}-{:0width$} {:x}/{:x}", c.country, c.network, c.area, c.id);
        }
        None => {
            let _ = network[0].write_str("-");
        }
    }
    let [asked, bad, empty, pages, given, other] = s.common;
    let _ = write!(t.note[0], "CCCH {asked}: {bad}bad {empty}- {pages}page {given}ch {other}?");
    let _ = write!(t.note[1], "stay {}+{}bad page {}.{}/{} sync {}/{} {:+} {:x}:{:x}", s.stay.0, s.stay.1, s.paging.0, s.paging.1, s.paging.2, s.checks.1, s.checks.0, s.drift, s.message.0, s.message.1);
}

/// Ask the cell for a channel without using it (docs/GSM.md). This transmits, a few times at most in one start of the phone.
fn channel_request<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    t.reset("Channel request", ["Result", "", ""]);
    let s = sys.platform.dsp_probe(true);
    let q = s.asked;
    let _ = t.add("DSP")[0].write_str(if s.ready { "ready" } else { "no" });
    let _ = write!(t.add("Cell")[0], "{:x} {}={}", s.system[2][3] as u16 * 256 + s.system[2][4] as u16, s.cells[0].0, s.strongest[0].1 / 16);
    let _ = write!(t.add("Sent, taken")[0], "{} {}", q.sent, q.taken);
    let [a, b, c, d, e] = q.levels;
    let _ = write!(t.add("Levels")[0], "{a} {b} {c} {d} {e}");
    let _ = match (q.answered, q.wait) {
        (0, _) => t.add("Answer")[0].write_str("none"),
        (n, None) => write!(t.add("Answer")[0], "to {n}, {:+}", q.off),
        (n, Some(s)) => write!(t.add("Answer")[0], "to {n}, {:+}: wait {s}", q.off),
    };
    let (kind, slot, arfcn, advance) = q.channel;
    let _ = write!(t.add("Channel")[0], "{kind}.{slot} {arfcn} ta{advance}");
    let _ = write!(t.add("Blocks")[0], "{}+{}bad", s.stay.0, s.stay.1);
    let _ = write!(t.add("Message")[0], "{:x}:{:x}", s.message.0, s.message.1);
    let [asked, bad, _, _, given, _] = s.common;
    let _ = write!(t.note[0], "CCCH {asked}: {bad}bad {given}ch");
    let [a, b, c, d] = s.first;
    let _ = write!(t.note[1], "{} {:x}:{:x} {:x}:{:x} {:x}:{:x} {:x}:{:x}", s.events, a.0, a.1, b.0, b.1, c.0, c.1, d.0, d.1);
}

/// Power the camera sensor, scan its I2C bus, show what answered (docs/CAMERA.md).
fn camera_probe<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    t.reset("Camera probe", ["Result", "", ""]);
    // Progress bars drawn straight to the panel: if the phone hangs, the last bar shows how far the probe got.
    let (w, _) = (sys.display.width(), 0);
    let d = &mut sys.display;
    sc_gfx::fill_rect(d, 0, 0, w, 320, sc_gfx::rgb(0, 0, 0));
    let mut count = 0u16;
    let p = sys.platform.camera_probe_stage(0, &mut |_| {
        let w = (30 + count * 14).min(220);
        sc_gfx::fill_rect(d, 10, 20 + count * 17, w, 14, sc_gfx::rgb(40 + (count * 37 % 200) as u8, 220 - (count * 23 % 160) as u8, 80));
        count += 1;
        d.flush();
        d.wait_idle();
    });
    if !p.supported {
        let _ = t.note[0].write_str("This board has no camera driver");
        return;
    }
    let yn = |b: bool| if b { "yes" } else { "NO" };
    let _ = write!(t.add("Power, clock")[0], "{} {}", yn(p.powered), yn(p.released));
    let row = t.add("I2C0 clock");
    let _ = match p.bus_clock {
        255 => row[0].write_str("NO"),
        254 => row[0].write_str("was on"),
        b => write!(row[0], "bit {b}"),
    };
    let _ = write!(t.add("Lines idle")[0], "L{} D{}", p.lines & 1, p.lines >> 1 & 1);
    let n = p.n_devices as usize;
    let _ = write!(t.add("Responders")[0], "{n}");
    if let Some(d) = p.devices[..n].first() {
        let _ = write!(t.add("Address, ok")[0], "{:02x}  {:x}", d.addr, d.ok);
        let _ = write!(t.add("ID f0 f1")[0], "{:02x} {:02x}", d.id[0], d.id[1]);
        let _ = write!(t.add("ID fc fd")[0], "{:02x} {:02x}", d.id[2], d.id[3]);
    }
    if let Some(d) = p.devices[..n].get(1) {
        let _ = write!(t.add("2nd")[0], "{:02x} {:02x}{:02x}{:02x}{:02x}", d.addr, d.id[0], d.id[1], d.id[2], d.id[3]);
    }
    let _ = write!(t.note[0], "Guess: {}  (IDs f0 f1 fc fd)", p.sensor().name());
    let _ = t.note[1].write_str("Use Camera frame for DMA");
}

/// Start the stock preview sequence, capture one frame, show its Y plane (gray) for a few seconds, then the table.
fn camera_frame<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, t: &mut Table) {
    t.reset("Camera frame", ["Result", "", ""]);
    let w = sys.display.width();
    let d = &mut sys.display;
    sc_gfx::fill_rect(d, 0, 0, w, 320, sc_gfx::rgb(0, 0, 0));
    let mut count = 0u16;
    let c = sys.platform.camera_capture_test(&mut |_| {
        let bw = (30 + count * 14).min(220);
        sc_gfx::fill_rect(d, 10, 20 + count * 17, bw, 14, sc_gfx::rgb(40 + (count * 37 % 200) as u8, 220 - (count * 23 % 160) as u8, 80));
        count += 1;
        d.flush();
        d.wait_idle();
    });
    if !c.supported {
        let _ = t.note[0].write_str("This board has no camera driver");
        return;
    }
    let yn = |b: bool| if b { "yes" } else { "NO" };
    let _ = write!(t.add("Write / guard")[0], "{} / {}", yn(c.sensor_ok), yn(c.dma.guard_ok));
    let _ = write!(t.add("Mismatches")[0], "{}", c.mismatches);
    let _ = write!(t.add("DCAM / MCK")[0], "{} {:x}", yn(c.alive), c.mck_pad);
    let [g0, g1, g2, g3] = c.spi_toggle;
    let _ = write!(t.add("Pad GPIO tgl")[0], "{g0:x} {g1:x} {g2:x} {g3:x}");
    let _ = write!(t.add("Y count/avg")[0], "{} / {}", c.nonzero, c.mean);
    let [r, o, n] = c.live_first;
    let _ = write!(t.add("Sensor live")[0], "{} {r:02x}:{o:02x}>{n:02x}", c.live_diff);
    let [l0, l1, l2, l3] = c.spi_level;
    let _ = write!(t.add("GPIO level")[0], "{l0:x} {l1:x} {l2:x} {l3:x}");
    let _ = write!(t.add("INTC raw/msk")[0], "{:x} {:x}", c.intc_raw >> 6 & 1, c.intc_masked >> 6 & 1);
    let f = sys.platform.camera_test_frame();
    if c.dma.guard_ok && c.dma.rows[0] != 0 && f.len() >= 320 * 240 {
        // 240 x 180 gray preview (4 of 3 pixels, 4 of 3 rows), drawn straight to the panel
        let mut row = [0u16; 240];
        let d = &mut sys.display;
        d.set_window(0, 70, 239, 249);
        for y in 0..180usize {
            let src = &f[(y * 4 / 3) * 320..];
            for (x, p) in row.iter_mut().enumerate() {
                let v = src[x * 4 / 3] as u16;
                *p = ((v >> 3) << 11) | ((v >> 2) << 5) | (v >> 3);
            }
            d.write_pixels(&row);
        }
        d.flush();
        d.wait_idle();
        sys.platform.idle(6000);
    }
    let _ = write!(t.note[0], "IRQ seen {:x} first {:x}", c.status_seen, c.status[0]);
    if c.mismatches != 0 {
        let [reg, sent, got] = c.first_mismatch;
        let _ = write!(t.note[1], "Reg {reg:02x} wrote {sent:02x} read {got:02x}");
    } else {
        let _ = write!(t.note[1], "Status reads {}", c.polls);
    }
}
