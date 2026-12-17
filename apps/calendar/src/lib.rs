#![no_std]

mod date;
mod modern;

use date::{days_in_month, weekday, Date};
use sc_sdk::*;

const BG: u16 = rgb(16, 24, 48);
const FG: u16 = rgb(255, 255, 255);
const DIM: u16 = rgb(150, 160, 190);
const WEEKEND: u16 = rgb(255, 130, 130);
const SEL: u16 = rgb(255, 176, 0);

/// There is no real-time clock in the System API yet, so the calendar opens here.
const START: Date = Date { y: 2026, m: 12, d: 15 };

const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
];
const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

const COL_W: u16 = 32;
const ROW_H: u16 = 30;
const GRID_X: u16 = 8;
const GRID_Y: u16 = 56;

fn centered(sys: &Sys, y: u16, s: &str, fg: u16) {
    let w = sys.screen().width;
    let tw = s.len() as u16 * 8;
    sys.text(w.saturating_sub(tw) / 2, y, s, fg, BG);
}

fn draw(sys: &Sys, cur: Date) {
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, BG);

    // Title: "December 2026"
    let mut title = [0u8; 24];
    let name = MONTHS[cur.m as usize - 1].as_bytes();
    title[..name.len()].copy_from_slice(name);
    let mut n = name.len();
    title[n] = b' ';
    n += 1;
    let mut yb = [0u8; 10];
    let ys = fmt_u32(cur.y as u32, &mut yb);
    title[n..n + ys.len()].copy_from_slice(ys.as_bytes());
    n += ys.len();
    centered(sys, 12, core::str::from_utf8(&title[..n]).unwrap_or(""), FG);

    for (i, w) in WEEKDAYS.iter().enumerate() {
        sys.text(GRID_X + i as u16 * COL_W + 8, GRID_Y - 16, w, if i >= 5 { WEEKEND } else { DIM }, BG);
    }

    let first = weekday(cur.y, cur.m, 1) as u16;
    for day in 1..=days_in_month(cur.y, cur.m) {
        let slot = first + day as u16 - 1;
        let (col, row) = (slot % 7, slot / 7);
        let (x, y) = (GRID_X + col * COL_W, GRID_Y + row * ROW_H);
        let selected = day == cur.d;
        let (fg, bg) = if selected { (BG, SEL) } else { (if col >= 5 { WEEKEND } else { FG }, BG) };
        if selected {
            sys.fill_rect(x + 1, y, COL_W - 2, ROW_H - 4, SEL);
        }
        let mut b = [0u8; 10];
        let t = fmt_u32(day as u32, &mut b);
        sys.text(x + (COL_W - t.len() as u16 * 8) / 2, y + 7, t, fg, bg);
    }

    sys.text(8, s.height - 28, "Arrows: day  */#: year", DIM, BG);
    sys.text(8, s.height - 14, "Soft L/R: month End:exit", DIM, BG);
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    if let Some(ui) = sys.ui() {
        return modern::run(&sys, ui);
    }
    let mut cur = START;
    draw(&sys, cur);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_QUIT {
            break;
        }
        if ev.kind != EV_KEY_DOWN {
            continue;
        }
        cur = match ev.key {
            key::LEFT => cur.add_days(-1),
            key::RIGHT => cur.add_days(1),
            key::UP => cur.add_days(-7),
            key::DOWN => cur.add_days(7),
            key::SOFT_L => cur.add_months(-1),
            key::SOFT_R => cur.add_months(1),
            key::STAR => cur.add_months(-12),
            key::POUND => cur.add_months(12),
            _ => continue,
        };
        draw(&sys, cur);
    }
    0
}
