#![no_std]

use sc_sdk::*;

const BG: u16 = rgb(0, 0, 0);
const FG: u16 = rgb(255, 255, 255);

fn draw(sys: &Sys, n: u32) {
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, BG);
    sys.text(8, 8, "Counter", FG, BG);
    let mut b = [0u8; 10];
    sys.text(8, 40, fmt_u32(n, &mut b), rgb(255, 176, 0), BG);
    sys.text(8, s.height - 12, "Up/Dn  End=exit", FG, BG);
}

/// App entry point. On target this is the `.app` entry; in the simulator it is called natively.
#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let mut n = 0u32;
    draw(&sys, n);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        match (ev.kind, ev.key) {
            (EV_QUIT, _) => break,
            (EV_KEY_DOWN, key::UP | key::OK) => n = n.wrapping_add(1),
            (EV_KEY_DOWN, key::DOWN) => n = n.saturating_sub(1),
            _ => continue,
        }
        draw(&sys, n);
    }
    0
}
