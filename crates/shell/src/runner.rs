//! Connects the shell to a real [`System`]: keys, display, app launching, the benchmark.
use crate::{Action, Bench, Host, Screen, Shell, BENCH_CONFIGS};
use sc_abi::{key, EV_KEY_DOWN, EV_KEY_UP, EV_QUIT};
use sc_appmgr::AppManager;
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::System;
use sc_lvgl::Ui;

/// Board-specific functions the shell uses.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// Set the backlight, in percent.
    pub backlight: fn(u32),
    /// Run the firmware from RAM (true) or in place from flash (false). Returns whether it now runs from RAM.
    pub ram_exec: fn(bool) -> bool,
    /// Clock select register, CP15 control, CP15 cache type: shown with the benchmark results.
    pub cpu_info: fn() -> [u32; 3],
}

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

/// Home screen loop. Never returns.
pub fn run<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, hooks: Hooks) -> ! {
    let backlight = hooks.backlight;
    let mut mgr = AppManager::new();
    mgr.scan(&mut sys.storage);
    // SAFETY: `run` is entered once and never returns.
    let mut ui = unsafe { Ui::init() };
    ui.set_buffer_lines(TUNED_LINES);
    let mut shell = Shell::new();
    sys.ui = Some(crate::appui::provider());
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
                benchmark(sys, &mut ui, &mut shell, &mut Board { apps: &mgr, backlight }, hooks);
            }
        }
    }
}

/// Draw lines per LVGL render pass when not benchmarking.
const DEFAULT_LINES: usize = 40;
const TUNED_LINES: usize = 320;

/// Times real interactions, from the key press until the panel has received the last pixel, under three
/// configurations: executing from flash, from RAM, and from RAM with the tuned renderer settings.
fn benchmark<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, shell: &mut Shell, host: &mut Board, hooks: Hooks) {
    fn present<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui) {
        ui.refresh_now(&mut sys.display, sys.platform.millis());
        sys.display.flush(); // starts the transfer to the panel
        sys.display.flush(); // nothing new to send, so this only waits for that transfer
    }
    // (label, screen to start from, key to time, repetitions); key 0 = redraw the whole screen
    let tests: [(&'static str, Screen, u16, u32); crate::BENCH_ROWS - 1] = [
        ("Menu: move", Screen::Menu, key::RIGHT, 8),
        ("Open menu", Screen::Home, key::SOFT_L, 3),
        ("Open contacts", Screen::Home, key::SOFT_R, 2),
        ("List: scroll", Screen::Contacts, key::DOWN, 10),
        ("Home redraw", Screen::Home, 0, 3),
    ];
    let mut b = Bench { ram_ok: true, ..Bench::default() };
    shell.animate = false;
    for cfg in 0..BENCH_CONFIGS {
        let ram = (hooks.ram_exec)(cfg > 0);
        b.ram_ok &= ram == (cfg > 0);
        ui.set_buffer_lines(if cfg == 2 { TUNED_LINES } else { DEFAULT_LINES });
        shell.recycle = cfg == 2;
        for (row, &(name, screen, k, reps)) in tests.iter().enumerate() {
            // for scrolling, start where every Down moves the list
            let sel = if name == "List: scroll" { 4 } else { 0 };
            let mut total = 0;
            shell.show(ui, host, screen, sel);
            present(sys, ui);
            for _ in 0..reps {
                if screen == Screen::Home && k != 0 {
                    shell.show(ui, host, screen, 0);
                    present(sys, ui);
                }
                let t0 = sys.platform.millis();
                if k == 0 {
                    ui.invalidate();
                } else {
                    shell.key(ui, host, k);
                }
                present(sys, ui);
                total += sys.platform.millis().wrapping_sub(t0);
            }
            b.rows[row].0 = name;
            b.rows[row].1[cfg] = total / reps;
        }
        // the part no amount of CPU work can remove: sending one full frame to the panel
        ui.invalidate();
        ui.refresh_now(&mut sys.display, sys.platform.millis());
        let t0 = sys.platform.millis();
        sys.display.flush();
        sys.display.flush();
        let row = crate::BENCH_ROWS - 1;
        b.rows[row].0 = "Panel transfer";
        b.rows[row].1[cfg] = sys.platform.millis().wrapping_sub(t0);
    }
    (hooks.ram_exec)(true);
    ui.set_buffer_lines(TUNED_LINES);
    b.cpu = (hooks.cpu_info)();
    shell.animate = true;
    shell.bench = b;
    shell.show(ui, host, Screen::Results, 0);
}
