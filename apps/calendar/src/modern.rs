//! Calendar on the OS widget toolkit: a month grid with the selected day highlighted.
use crate::date::{days_in_month, weekday, Date};
use crate::{MONTHS, START, WEEKDAYS};
use sc_sdk::ui::{align, font, Ui};
use sc_sdk::*;

const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const ON_ACCENT: u32 = 0x06201f;
const WEEKEND: u32 = 0xff8a8a;
const COL_W: i32 = 31;
const ROW_H: i32 = 32;
const GRID_X: i32 = 11;
const GRID_Y: i32 = 82;

fn draw(ui: Ui, cur: Date) {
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
    let page = ui.page(core::str::from_utf8(&title[..n]).unwrap_or(""), "Prev", "Next");

    for (i, w) in WEEKDAYS.iter().enumerate() {
        page.label(GRID_X + i as i32 * COL_W, 60, COL_W, font::S12, if i >= 5 { WEEKEND } else { SUB }, align::CENTER, w);
    }
    page.rect(10, 78, 220, 1).fill(0x243648, 0);
    let first = weekday(cur.y, cur.m, 1) as i32;
    for day in 1..=days_in_month(cur.y, cur.m) {
        let slot = first + day as i32 - 1;
        let (col, row) = (slot % 7, slot / 7);
        let (x, y) = (GRID_X + col * COL_W, GRID_Y + row * ROW_H);
        let selected = day == cur.d;
        if selected {
            page.rect(x + 1, y, COL_W - 2, ROW_H - 4).fill(ACCENT, 8);
        }
        let mut b = [0u8; 10];
        let color = if selected { ON_ACCENT } else if col >= 5 { WEEKEND } else { TEXT };
        page.label(x, y + 5, COL_W, font::S14, color, align::CENTER, fmt_u32(day as u32, &mut b));
    }
    page.label(0, 276, 240, font::S12, SUB, align::CENTER, "Arrows: day    * #: year");
}

pub fn run(sys: &Sys, ui: Ui) -> i32 {
    // today, if the user has set the clock
    let mut cur = ui.wall_time().map_or(START, |t| Date { y: t.year, m: t.month, d: t.day });
    draw(ui, cur);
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
        draw(ui, cur);
    }
    0
}
