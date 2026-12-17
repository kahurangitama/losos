//! Connects the shell to a real [`System`]: keys, display, app launching, the benchmark.
use crate::{Action, BenchRow, Host, Screen, Shell};
use sc_abi::{key, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};
use sc_appmgr::AppManager;
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::System;
use sc_lvgl::Ui;

struct Board<'a> {
    apps: &'a AppManager,
    backlight: fn(u32),
}

impl Host for Board<'_> {
    fn app_count(&self) -> usize {
        self.apps.apps().len()
    }
    fn app_name(&self, index: usize) -> &str {
        self.apps.apps()[index].name()
    }
    fn set_backlight(&mut self, percent: u32) {
        (self.backlight)(percent)
    }
}

const REPEAT_DELAY_MS: u32 = 400;
const REPEAT_MS: u32 = 110;

/// Home screen loop. Never returns. `backlight` takes a percentage.
pub fn run<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, backlight: fn(u32)) -> ! {
    let mut mgr = AppManager::new();
    mgr.scan(&mut sys.storage);
    // SAFETY: `run` is entered once and never returns.
    let mut ui = unsafe { Ui::init() };
    let mut shell = Shell::new();
    shell.show(&mut ui, &Board { apps: &mgr, backlight }, Screen::Home, 0);
    // (key, time of the next auto-repeat)
    let mut held: Option<(u16, u32)> = None;
    loop {
        let now = sys.platform.millis();
        shell.tick(&mut ui, &Board { apps: &mgr, backlight }, now);
        ui.run(&mut sys.display, now);
        // `next_event` presents what was just drawn.
        let ev = sys.next_event(if ui.animating() || held.is_some() { 4 } else { 30 });
        let now = sys.platform.millis();
        let mut pressed = None;
        match ev {
            Some(e) if e.kind == EV_QUIT => {
                held = None;
                shell.show(&mut ui, &Board { apps: &mgr, backlight }, Screen::Home, 0);
            }
            Some(e) if e.kind == EV_KEY_DOWN => {
                pressed = Some(e.key);
                held = matches!(e.key, key::UP | key::DOWN).then_some((e.key, now.wrapping_add(REPEAT_DELAY_MS)));
            }
            Some(e) if e.kind == EV_KEY_UP => {
                if held.is_some_and(|h| h.0 == e.key) {
                    held = None;
                }
            }
            _ => {
                if let Some((k, at)) = held {
                    if now.wrapping_sub(at) < u32::MAX / 2 {
                        pressed = Some(k);
                        held = Some((k, now.wrapping_add(REPEAT_MS)));
                    }
                }
            }
        }
        let Some(k) = pressed else { continue };
        let action = shell.key(&mut ui, &mut Board { apps: &mgr, backlight }, k);
        match action {
            Action::None => {}
            Action::Launch(i) => {
                held = None;
                if mgr.launch(sys, i).is_err() {
                    sys.log("launch failed");
                }
                ui.invalidate();
            }
            Action::Benchmark => {
                held = None;
                benchmark(sys, &mut ui, &mut shell, &Board { apps: &mgr, backlight });
            }
        }
    }
}

fn benchmark<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, shell: &mut Shell, host: &Board) {
    // (label, screen, draw buffer lines, frames, scroll pixels per frame; 0 = full-screen redraw)
    let runs: [(&'static str, Screen, usize, u32, i32); crate::BENCH_ROWS] = [
        ("Scroll, 10-line buffer", Screen::Contacts, 10, 120, 6),
        ("Scroll, 40-line buffer", Screen::Contacts, 40, 120, 6),
        ("Scroll, full buffer", Screen::Contacts, 320, 120, 6),
        ("Menu, full redraw", Screen::Menu, 40, 30, 0),
        ("Home, full redraw", Screen::Home, 40, 30, 0),
    ];
    let mut best = (40usize, u32::MAX);
    for (i, (name, screen, lines, frames, px)) in runs.into_iter().enumerate() {
        ui.set_buffer_lines(lines);
        shell.show(ui, host, screen, 0);
        ui.refresh_now(&mut sys.display, sys.platform.millis());
        sys.display.flush();
        let t0 = sys.platform.millis();
        for f in 1..=frames {
            match shell.list {
                Some(l) if px > 0 => l.scroll_to(f as i32 * px, false),
                _ => ui.invalidate(),
            }
            ui.refresh_now(&mut sys.display, sys.platform.millis());
            sys.display.flush();
        }
        let ms = sys.platform.millis().wrapping_sub(t0);
        shell.bench[i] = BenchRow { name, frames, ms };
        if px > 0 && ms < best.1 {
            best = (lines, ms);
        }
    }
    // keep whichever buffer size scrolled fastest
    ui.set_buffer_lines(best.0);
    shell.show(ui, host, Screen::Results, 0);
}
