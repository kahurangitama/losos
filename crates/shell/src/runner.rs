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
    render_fast(sys, &mut ui);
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
                // the app may have drawn into either frame
                sys.display.flush();
                sys.display.wait_idle();
                ui.invalidate();
            }
            Action::Benchmark => {
                held = None;
                benchmark(sys, &mut ui, &mut shell, &mut Board { apps: &mgr, backlight }, hooks);
            }
            Action::DisplayTest => {
                held = None;
                display_test(sys);
                render_fast(sys, &mut ui);
            }
        }
    }
}

/// How the shell normally renders: straight into framebuffers when the display has one, else through a full buffer.
fn render_fast<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui) {
    sys.display.set_partial_updates(true);
    sys.display.wait_idle();
    match sys.display.framebuffer() {
        // SAFETY: it is the display's framebuffer, and nothing is being transferred.
        Some(fb) => unsafe { ui.render_direct(fb) },
        None => ui.set_buffer_lines(sc_lvgl::MAX_LINES),
    }
}

/// How it rendered before direct mode and partial updates: copy into the display's framebuffer.
fn render_copy<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, partial: bool) {
    sys.display.set_partial_updates(partial);
    sys.display.wait_idle();
    if let Some(fb) = sys.display.framebuffer() {
        // SAFETY: the display's own framebuffer; this makes it the target of `write_pixels` again.
        unsafe { sys.display.present(fb, &sc_hal::Rows::NONE) };
    }
    ui.set_buffer_lines(sc_lvgl::MAX_LINES);
    ui.invalidate();
}

/// Times real interactions under three configurations: full-screen transfers of a copied frame, the same with only the
/// changed rows transferred, and direct rendering on top of that. All rows but "per frame" are latency: from the key
/// press until the panel has the last pixel. "Scroll: per frame" is throughput: frames back to back, where drawing may
/// overlap with the transfer of the previous frame.
fn benchmark<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui, shell: &mut Shell, host: &mut Board, hooks: Hooks) {
    fn present<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, ui: &mut Ui) {
        ui.refresh_now(&mut sys.display, sys.platform.millis());
        sys.display.flush();
        sys.display.wait_idle();
    }
    // (label, screen to start from, key to time, repetitions, wait for the panel after each); key 0 = redraw everything
    let tests: [(&'static str, Screen, u16, u32, bool); crate::BENCH_ROWS] = [
        ("Menu: move", Screen::Menu, key::RIGHT, 18, true),
        ("Open menu", Screen::Home, key::SOFT_L, 6, true),
        ("Open contacts", Screen::Home, key::SOFT_R, 6, true),
        ("List: scroll", Screen::Contacts, key::DOWN, 25, true),
        ("Scroll: per frame", Screen::Contacts, key::DOWN, 30, false),
        ("Home redraw", Screen::Home, 0, 8, true),
    ];
    let mut b = Bench { ram_ok: (hooks.ram_exec)(true), ..Bench::default() };
    shell.animate = false;
    for cfg in 0..BENCH_CONFIGS {
        for (row, &(name, screen, k, reps, wait)) in tests.iter().enumerate() {
            match cfg {
                2 => render_fast(sys, ui),
                _ => render_copy(sys, ui, cfg == 1),
            }
            // for scrolling, start where every Down moves the list
            let sel = if screen == Screen::Contacts { 4 } else { 0 };
            let mut total = 0;
            shell.show(ui, host, screen, sel);
            present(sys, ui);
            let start = sys.platform.millis();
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
                if wait {
                    present(sys, ui);
                    total += sys.platform.millis().wrapping_sub(t0);
                } else {
                    ui.refresh_now(&mut sys.display, sys.platform.millis());
                    sys.display.flush();
                }
            }
            if !wait {
                sys.display.wait_idle();
                total = sys.platform.millis().wrapping_sub(start);
            }
            b.rows[row].0 = name;
            b.rows[row].1[cfg] = (total + reps / 2) / reps;
        }
    }
    render_fast(sys, ui);
    b.cpu = (hooks.cpu_info)();
    shell.animate = true;
    shell.bench = b;
    shell.show(ui, host, Screen::Results, 0);
}

/// Provokes partial-transfer glitches: many bands sent back to back, each one a separate transfer. A healthy display
/// shows clean stripes; lost or garbled transfer tails show up as dots or notches at the right end of the stripes.
/// Left toggles the driver's workarounds, OK runs again, right soft key leaves.
fn display_test<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) {
    use sc_gfx::{draw_text, fill_rect, rgb};
    let (bg, fg) = (rgb(8, 16, 28), rgb(240, 240, 240));
    let mut guard = true;
    loop {
        let d = &mut sys.display;
        d.set_transfer_guard(guard);
        fill_rect(d, 0, 0, sc_lvgl::W, sc_lvgl::H, bg);
        draw_text(d, 8, 8, b"Display test", fg, bg);
        if guard {
            draw_text(d, 8, 28, b"Fix: ON", rgb(60, 230, 120), bg);
        } else {
            draw_text(d, 8, 28, b"Fix: OFF", rgb(255, 90, 90), bg);
        }
        draw_text(d, 8, 290, b"Left: fix on/off", fg, bg);
        draw_text(d, 8, 304, b"OK: again   Back: exit", fg, bg);
        d.flush();
        d.wait_idle();
        for pass in 0..12u16 {
            let color = if pass % 2 == 0 { rgb(20, 150, 144) } else { rgb(70, 80, 190) };
            // bands are far enough apart that the driver does not merge them
            for band in 0..6u16 {
                fill_rect(d, 0, 52 + band * 39, sc_lvgl::W, 8, color);
                d.flush();
            }
        }
        d.wait_idle();
        loop {
            let Some(e) = sys.next_event(u32::MAX) else { continue };
            match (e.kind, e.key) {
                (EV_QUIT, _) | (EV_KEY_DOWN, key::SOFT_R) => {
                    sys.display.set_transfer_guard(true);
                    return;
                }
                (EV_KEY_DOWN, key::LEFT) => guard = !guard,
                (EV_KEY_DOWN, key::OK) => {}
                _ => continue,
            }
            break;
        }
    }
}
