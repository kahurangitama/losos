//! Staged bring-up firmware for the Ergo E281. Flash this FIRST (see docs/BRINGUP.md): it proves
//! each hardware block separately and reports with the backlight even if the screen stays dark.
//!
//! Backlight codes (200 ms blinks, then a pause):
//!   1 blink  = our code runs (hook works, ADI works)
//!   2 blinks = pin-mux applied
//!   then the panel id is blinked digit by digit (hex digit n = n blinks, 0 = one long blink,
//!   a-f = 10..15 blinks): expected 009307 (ST7789 858552 also accepted). Other id => halts here (no init is sent).
//!   3 blinks = LCDC up; the screen then shows the same colour bars three times, 6 s each:
//!   A = panel as the vendor ps left it, B = our default init, C = alternative GC9307 init.
//!   Note which looks right (colours, no noise); then the diagnostics page follows.
#![no_std]
#![no_main]

use drv_lcd_gc9307 as gc9307;
use sc_fat::Fat;
use sc_gfx::{draw_text, fill_rect, rgb};
use sc_hal::{BlockDevice, Display, Storage};
use soc_sc6531e::hw;
use soc_sc6531e::lcd::{set_backlight_percent, Lcm, LcdcDisplay};
use soc_sc6531e::periph::SdCard;

#[path = "../panel.rs"]
mod panel;
#[path = "../pinmap.rs"]
mod pinmap;

static mut FRAMEBUF: [u16; 240 * 320] = [0; 240 * 320];

fn blinks(n: u32) {
    for _ in 0..n {
        set_backlight_percent(0);
        hw::delay_ms(180);
        set_backlight_percent(100);
        hw::delay_ms(180);
    }
    hw::delay_ms(900);
}

fn long_blink() {
    set_backlight_percent(0);
    hw::delay_ms(700);
    set_backlight_percent(100);
    hw::delay_ms(900);
}

fn blink_id(id: u32) {
    for i in (0..6).rev() {
        match id >> (i * 4) & 0xf {
            0 => long_blink(),
            n => blinks(n),
        }
        hw::delay_ms(800);
    }
}

fn show_variant<D: Display>(d: &mut D, label: &[u8]) {
    fill_rect(d, 0, 0, 240, 320, rgb(0, 0, 0));
    for (i, c) in [rgb(255, 0, 0), rgb(0, 255, 0), rgb(0, 0, 255), rgb(255, 255, 255)].iter().enumerate() {
        fill_rect(d, i as u16 * 60, 40, 60, 120, *c);
    }
    draw_text(d, 4, 4, b"init variant:", rgb(255, 255, 0), rgb(0, 0, 0));
    draw_text(d, 4, 16, label, rgb(255, 255, 255), rgb(0, 0, 0));
    draw_text(d, 4, 170, b"bars: red green blue white", rgb(200, 200, 200), rgb(0, 0, 0));
    d.flush();
}

fn hex(v: u32, digits: usize, out: &mut [u8]) {
    for i in 0..digits {
        out[i] = b"0123456789abcdef"[(v >> ((digits - 1 - i) * 4) & 0xf) as usize];
    }
}

struct Lines {
    y: u16,
}
impl Lines {
    fn put<D: Display>(&mut self, d: &mut D, s: &[u8], fg: u16) {
        fill_rect(d, 0, self.y, 240, 10, rgb(0, 0, 0));
        draw_text(d, 4, self.y, s, fg, rgb(0, 0, 0));
        self.y += 10;
        d.flush();
    }
}

fn line_hex<D: Display>(l: &mut Lines, d: &mut D, label: &[u8], v: u32, fg: u16) {
    let mut b = [b' '; 40];
    b[..label.len()].copy_from_slice(label);
    hex(v, 8, &mut b[label.len()..]);
    l.put(d, &b[..label.len() + 8], fg);
}

static mut PROBE: [u32; 16384] = [1; 16384]; // 64 KB

/// (ms to read 64 KB x 16, ms to copy 32 KB x 32) from PSRAM.
fn mem_probe() -> (u32, u32) {
    let buf = unsafe { &mut *core::ptr::addr_of_mut!(PROBE) };
    let t = hw::millis();
    let mut acc = 0u32;
    for _ in 0..16 {
        for i in 0..buf.len() {
            acc = acc.wrapping_add(unsafe { core::ptr::read_volatile(&buf[i]) });
        }
    }
    let r = hw::millis().wrapping_sub(t) + (acc & 0);
    let t = hw::millis();
    for _ in 0..32 {
        let (a, b) = buf.split_at_mut(8192);
        b.copy_from_slice(core::hint::black_box(a));
    }
    (r, hw::millis().wrapping_sub(t))
}

#[no_mangle]
pub extern "C" fn __main() -> ! {
    blinks(1);
    hw::apply_pinmap(&pinmap::PINMAP);
    blinks(2);

    let mut lcm = Lcm::new(0);
    let id = panel::read_id(&mut lcm);
    blink_id(id);
    let Some(kind) = panel::identify(id) else {
        loop {
            hw::delay_ms(1000); // unknown panel: never send it an init sequence
        }
    };
    // Variant A: panel exactly as the vendor ps left it (bus timing only, no init sequence).
    panel::timing_only(&mut lcm, kind);
    let fb: &'static mut [u16] = unsafe { &mut *core::ptr::addr_of_mut!(FRAMEBUF) };
    let mut lcd = LcdcDisplay::new(&lcm, fb, 240, 320);
    blinks(3);
    show_variant(&mut lcd, b"A: no init (as left by ps)");
    hw::delay_ms(6000);
    // Variant B: default init for this controller.
    lcm.command_mode();
    panel::init(&mut lcm, kind);
    lcm.pixel_mode();
    show_variant(&mut lcd, b"B: default init");
    hw::delay_ms(6000);
    // Variant C (GC9307 only): the alternative module's init.
    if kind == panel::Panel::Gc9307 {
        lcm.command_mode();
        gc9307::init_alt(&mut lcm, gc9307::MADCTL);
        lcm.pixel_mode();
        show_variant(&mut lcd, b"C: alternative init");
        hw::delay_ms(6000);
        // continue with the default, the one the OS uses
        lcm.command_mode();
        panel::init(&mut lcm, kind);
        lcm.pixel_mode();
    }

    // colour bars: red, green, blue, white (checks RGB order / byte order)
    for (i, c) in [rgb(255, 0, 0), rgb(0, 255, 0), rgb(0, 0, 255), rgb(255, 255, 255)].iter().enumerate() {
        fill_rect(&mut lcd, i as u16 * 60, 0, 60, 40, *c);
    }
    let (ok, bad, dim) = (rgb(80, 255, 80), rgb(255, 80, 80), rgb(200, 200, 200));
    let mut l = Lines { y: 48 };
    l.put(&mut lcd, b"E281 bring-up", dim);
    line_hex(&mut l, &mut lcd, b"panel id  ", id, ok);
    line_hex(&mut l, &mut lcd, b"chip id   ", hw::chip_id(), dim);

    l.put(&mut lcd, b"SD: init...", dim);
    let mut sd = SdCard::new();
    let mut sect = [0u8; 512];
    match sd.read_block(0, &mut sect) {
        Ok(()) => {
            line_hex(&mut l, &mut lcd, b"sd sig55AA ", (sect[510] as u32) << 8 | sect[511] as u32, ok);
            let mut n = 0u32;
            let r = match Fat::new(sd) {
                Ok(mut f) => f.list("/apps", &mut |_, _| n += 1).map(|_| ()),
                Err(e) => Err(e),
            };
            match r {
                Ok(()) => line_hex(&mut l, &mut lcd, b"apps found ", n, ok),
                Err(_) => l.put(&mut lcd, b"FAT32 /apps: FAILED", bad),
            }
        }
        Err(_) => l.put(&mut lcd, b"SD read: FAILED", bad),
    }

    // Memory probe before/after enabling the MMU + data cache.
    let (r0, c0) = mem_probe();
    unsafe { soc_sc6531e::cpu::enable_caches() };
    let (r1, c1) = mem_probe();
    l.put(&mut lcd, b"RAM ms off->on: read / copy", dim);
    line_hex(&mut l, &mut lcd, b"read off ", r0, ok);
    line_hex(&mut l, &mut lcd, b"read on  ", r1, ok);
    line_hex(&mut l, &mut lcd, b"copy off ", c0, ok);
    line_hex(&mut l, &mut lcd, b"copy on  ", c1, ok);

    // Performance probe (latency tuning): CPU clock select, ALU loop, framebuffer fill, panel DMA.
    line_hex(&mut l, &mut lcd, b"clk sel   ", hw::rd(0x8b00_004c), dim);
    let t = hw::millis();
    let mut acc = 0u32;
    for i in 0..1_000_000u32 {
        acc = core::hint::black_box(acc.wrapping_add(i));
    }
    let t_loop = hw::millis().wrapping_sub(t) + (acc & 0);
    let t = hw::millis();
    for _ in 0..16 {
        fill_rect(&mut lcd, 0, 240, 240, 80, rgb(10, 10, 10)); // a quarter screen, x16 = 4 screens
    }
    let t_fill = hw::millis().wrapping_sub(t) / 4; // ms per full screen
    let t = hw::millis();
    lcd.flush(); // starts the DMA
    lcd.flush(); // waits for it
    let t_dma = hw::millis().wrapping_sub(t);
    fill_rect(&mut lcd, 0, 240, 240, 80, rgb(0, 0, 0));
    l.put(&mut lcd, b"ms: 1M loop / fill / dma", dim);
    line_hex(&mut l, &mut lcd, b"loop ms   ", t_loop, ok);
    line_hex(&mut l, &mut lcd, b"fill ms   ", t_fill, ok);
    line_hex(&mut l, &mut lcd, b"dma ms    ", t_dma, ok);

    l.put(&mut lcd, b"Press keys. raw/status/pwr:", dim);
    let ykeys = l.y;
    let mut last = (0u32, 0u32);
    let mut shown = (u32::MAX, u32::MAX, u32::MAX);
    loop {
        let raw = hw::rd(0x8700_0008) & 0xff;
        let st = hw::rd(0x8700_002c);
        let pwr = hw::adi_read(0x8200_1200) >> 1 & 1;
        if raw != 0 {
            last = (raw, st);
            hw::wr(0x8700_0010, 0xfff);
        }
        if shown == (last.0, last.1, pwr) {
            hw::delay_ms(20);
            continue;
        }
        shown = (last.0, last.1, pwr);
        l.y = ykeys;
        line_hex(&mut l, &mut lcd, b"raw    ", last.0, ok);
        line_hex(&mut l, &mut lcd, b"status ", last.1, ok);
        line_hex(&mut l, &mut lcd, b"pwrkey ", pwr, ok);
        hw::delay_ms(20);
    }
}
