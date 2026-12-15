#![no_std]

use sc_sdk::*;

const BG: u16 = rgb(0, 24, 0);
const FG: u16 = rgb(255, 255, 255);

/// Pointer table: forces `R_ARM_RELATIVE` relocations into the `.app`.
static NAMES: [&str; 14] = [
    "?", "UP", "DOWN", "LEFT", "RIGHT", "OK", "SOFT-L", "SOFT-R", "CALL", "END", "STAR", "POUND", "EXT-A", "EXT-B",
];

/// Lives in .bss: proves the loader zero-fills `mem_size - image_size`.
static mut EVENTS: u32 = 0;

fn name_of(k: u16) -> &'static str {
    if (key::DIGIT0..key::DIGIT0 + 10).contains(&k) {
        const D: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
        return D[(k - key::DIGIT0) as usize];
    }
    NAMES.get(k as usize).copied().unwrap_or("?")
}

fn draw(sys: &Sys, last: u16, n: u32) {
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, BG);
    sys.text(8, 8, "Key test", FG, BG);
    sys.text(8, 32, "Last key:", FG, BG);
    sys.text(88, 32, name_of(last), rgb(255, 176, 0), BG);
    let mut b = [0u8; 10];
    sys.text(8, 48, "Events:", FG, BG);
    sys.text(72, 48, fmt_u32(n, &mut b), rgb(255, 176, 0), BG);
    sys.text(8, s.height - 12, "End = exit", FG, BG);
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    let mut last = 0;
    draw(&sys, last, unsafe { EVENTS });
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_QUIT {
            break;
        }
        if ev.kind == EV_KEY_DOWN {
            last = ev.key;
            unsafe { EVENTS += 1 };
            draw(&sys, last, unsafe { EVENTS });
        }
    }
    0
}
