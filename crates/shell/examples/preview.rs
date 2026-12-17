//! Render the shell's screens on the host: `cargo run -p sc-shell --example preview -- <outdir>` writes PPM files.
use sc_hal::Display;
use sc_lvgl::Ui;
use sc_shell::{Contacts, Host, Screen, Shell};
use std::{env, fs};

struct Fb {
    px: Vec<u16>,
    win: (u16, u16, u16, u16),
    at: (u16, u16),
}

impl Display for Fb {
    fn width(&self) -> u16 {
        240
    }
    fn height(&self) -> u16 {
        320
    }
    fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16) {
        self.win = (x0, y0, x1, y1);
        self.at = (x0, y0);
    }
    fn write_pixels(&mut self, px: &[u16]) {
        for &p in px {
            self.px[self.at.1 as usize * 240 + self.at.0 as usize] = p;
            if self.at.0 == self.win.2 {
                self.at = (self.win.0, self.at.1 + 1);
            } else {
                self.at.0 += 1;
            }
        }
    }
    fn set_backlight(&mut self, _: u8) {}
}

struct Fake(Box<Contacts>);
impl Host for Fake {
    fn app_count(&self) -> usize {
        7
    }
    fn app_name(&self, i: usize) -> &str {
        ["Calculator", "Calendar", "Counter", "Files", "Keys", "Music", "NES"][i]
    }
    fn contacts(&self) -> &Contacts {
        &self.0
    }
}

fn main() {
    let dir = env::args().nth(1).expect("usage: preview <outdir>");
    let mut ui = unsafe { Ui::init() };
    let mut fb = Fb { px: vec![0; 240 * 320], win: (0, 0, 239, 319), at: (0, 0) };
    let mut fake = Fake(Box::new(Contacts::new()));
    for (name, number) in [("Alex Chen", "5550101"), ("Anna Li", "5550102"), ("Daniel Wu", "5550103"), ("Maria Gomez", "5550104"), ("Support", "5550105")] {
        fake.0.add(name, number);
    }
    let mut sh = Shell::new();
    let mut now = 0u32;
    let shots = [
        ("home", Screen::Home, 0),
        ("menu", Screen::Menu, 0),
        ("contacts", Screen::Contacts, 1),
        ("contact", Screen::Contact, 0),
        ("dial", Screen::Dial, 0),
        ("lock", Screen::Lock, 0),
        ("volume", Screen::Volume, 0),
        ("settings", Screen::Settings, 0),
        ("display", Screen::Display, 0),
        ("brightness", Screen::Brightness, 0),
        ("about", Screen::About, 0),
    ];
    for (name, screen, sel) in shots {
        sh.show(&mut ui, &fake, screen, sel);
        ui.invalidate();
        now += 100;
        ui.refresh_now(&mut fb, now);
        let mut out = b"P6 240 320 255\n".to_vec();
        for p in &fb.px {
            let (r, g, b) = ((p >> 11) as u8, (p >> 5 & 63) as u8, (p & 31) as u8);
            out.extend([r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]);
        }
        fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    }
}
