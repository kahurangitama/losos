//! The launcher: a grid of discovered apps. Contains no application logic.
#![no_std]

use sc_abi::{icon_bytes, key, EV_KEY_DOWN};

/// This launcher draws the 32x32 icon.
const ICON_SIZE: usize = 32;
use sc_appmgr::AppManager;
use sc_gfx::{draw_text, fill_rect, glyph, rgb, text_width, FONT_H, FONT_W, WHITE};
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::System;

const BG: u16 = rgb(16, 24, 48);
const FG: u16 = WHITE;
const SEL: u16 = rgb(255, 176, 0);
const CELL_W: u16 = 80;
const CELL_H: u16 = ICON_SIZE as u16 + FONT_H + 14;
const TOP: u16 = 20;
/// Cell content (inside the 1 px side gutter), in cell-local pixels.
const CW: usize = CELL_W as usize - 2;
const CH: usize = CELL_H as usize - 2;
const ICON_Y: usize = 3;
const LABEL_Y: usize = ICON_Y + ICON_SIZE + 3;
const FRAME: usize = 2;

struct Layout {
    cols: usize,
    rows_visible: usize,
}

fn layout(w: u16, h: u16) -> Layout {
    Layout { cols: ((w / CELL_W) as usize).max(1), rows_visible: (((h - TOP) / CELL_H) as usize).max(1) }
}

fn cell_origin(l: &Layout, w: u16, i: usize, first_row: usize) -> (u16, u16) {
    let (row, col) = (i / l.cols - first_row, i % l.cols);
    let margin = (w - l.cols as u16 * CELL_W) / 2;
    (margin + col as u16 * CELL_W, TOP + row as u16 * CELL_H)
}

/// `a` blended towards `b` by `k`/8.
fn mix(a: u16, b: u16, k: u16) -> u16 {
    let ch = |sh: u32, m: u16| {
        let (x, y) = ((a >> sh) & m, (b >> sh) & m);
        (((x * (8 - k) + y * k) / 8) & m) << sh
    };
    ch(11, 31) | ch(5, 63) | ch(0, 31)
}

/// Draw glyph row `gy` (0..8) of `text` into `row` (which starts at screen column `row_x0`), text origin at screen column `x`.
fn overlay_text(row: &mut [u16], row_x0: usize, x: usize, gy: usize, text: &[u8], color: u16) {
    for (k, &c) in text.iter().enumerate() {
        let bits = glyph(c)[gy];
        for col in 0..FONT_W as usize {
            let px = x + k * FONT_W as usize + col;
            if bits >> col & 1 != 0 && px >= row_x0 && px - row_x0 < row.len() {
                row[px - row_x0] = color;
            }
        }
    }
}

/// `fg` over `bg` with opacity `a` (0..=255), per RGB565 channel.
fn blend565(bg: u16, fg: u16, a: u8) -> u16 {
    let a = a as u32;
    let mix = |b: u32, f: u32| ((f * a + b * (255 - a)) / 255) as u16;
    let (b, f) = (bg as u32, fg as u32);
    mix(b >> 11, f >> 11) << 11 | mix((b >> 5) & 63, (f >> 5) & 63) << 5 | mix(b & 31, f & 31)
}

fn draw_background<D: Display>(d: &mut D, empty: bool) {
    let (w, h) = (d.width(), d.height());
    fill_rect(d, 0, 0, w, h, BG);
    draw_text(d, 4, 6, b"Menu", FG, BG);
    if empty {
        draw_text(d, 4, TOP + 8, b"No apps in /apps", FG, BG);
    }
}

fn draw_cell<D: Display, S: Storage>(d: &mut D, st: &mut S, l: &Layout, mgr: &AppManager, i: usize, first_row: usize, selected: bool) {
    let w = d.width();
    let (cx, cy) = {
        let (x, y) = cell_origin(l, w, i, first_row);
        (x + 1, y)
    };
    let app = &mgr.apps()[i];
    // Apps that ship no icon show only their label.
    let mut ib = [0u8; icon_bytes(ICON_SIZE)];
    let has_icon = mgr.read_icon(st, i, ICON_SIZE, &mut ib);

    let name = app.name().as_bytes();
    let name = &name[..name.len().min(CW / FONT_W as usize)];
    let label_x = cx as usize + (CW - text_width(name.len()) as usize) / 2;
    let icon_x = (CW - ICON_SIZE) / 2;

    let mut row = [0u16; CW];
    d.set_window(cx, cy, cx + CW as u16 - 1, cy + CH as u16 - 1);
    for r in 0..CH {
        row.fill(BG);
        if selected {
            row.iter_mut().for_each(|p| *p = mix(*p, SEL, 3));
        }
        if has_icon && (ICON_Y..ICON_Y + ICON_SIZE).contains(&r) {
            // RGB565 plane, then alpha plane: blend each pixel over what the cell shows there
            let (rgb, alpha) = ib.split_at(ICON_SIZE * ICON_SIZE * 2);
            let k = r - ICON_Y;
            for c in 0..ICON_SIZE {
                let i = k * ICON_SIZE + c;
                row[icon_x + c] = blend565(row[icon_x + c], u16::from_le_bytes([rgb[i * 2], rgb[i * 2 + 1]]), alpha[i]);
            }
        }
        if (LABEL_Y..LABEL_Y + FONT_H as usize).contains(&r) {
            overlay_text(&mut row, cx as usize, label_x, r - LABEL_Y, name, FG);
        }
        if selected {
            if r < FRAME || r >= CH - FRAME {
                row.fill(SEL);
            } else {
                row[..FRAME].fill(SEL);
                row[CW - FRAME..].fill(SEL);
            }
        }
        d.write_pixels(&row);
    }
}

fn draw_all<D: Display, S: Storage>(d: &mut D, st: &mut S, l: &Layout, mgr: &AppManager, sel: usize, first_row: usize) {
    draw_background(d, mgr.apps().is_empty());
    let last = ((first_row + l.rows_visible) * l.cols).min(mgr.apps().len());
    for i in first_row * l.cols..last {
        draw_cell(d, st, l, mgr, i, first_row, i == sel);
    }
}

/// Home screen loop. Never returns.
pub fn run<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>) -> ! {
    let mut mgr = AppManager::new();
    let rep = mgr.scan(&mut sys.storage);
    if rep.rejected > 0 || rep.dropped > 0 {
        sys.log("appmgr: some .app files were rejected or dropped");
    }
    let l = layout(sys.display.width(), sys.display.height());
    let (mut sel, mut first_row) = (0usize, 0usize);
    let mut dirty = true;
    loop {
        if dirty {
            draw_all(&mut sys.display, &mut sys.storage, &l, &mgr, sel, first_row);
            dirty = false;
        }
        let Some(ev) = sys.next_event(u32::MAX) else { continue };
        if ev.kind != EV_KEY_DOWN {
            continue;
        }
        let n = mgr.apps().len();
        let old_sel = sel;
        let mut rescanned = false;
        match ev.key {
            key::SOFT_R | key::STAR => {
                rescanned = true;
                // Rescan (e.g. after SD card swap).
                mgr.scan(&mut sys.storage);
                sel = 0;
                first_row = 0;
            }
            _ if n == 0 => {}
            key::LEFT => sel = sel.saturating_sub(1),
            key::RIGHT => sel = (sel + 1).min(n - 1),
            key::UP => sel = sel.saturating_sub(l.cols),
            key::DOWN => sel = (sel + l.cols).min(n - 1),
            key::OK | key::CALL | key::SOFT_L => {
                if mgr.launch(sys, sel).is_err() {
                    sys.log("launch failed");
                }
                dirty = true;
                continue;
            }
            _ => continue,
        }
        let row = sel / l.cols;
        let old_first = first_row;
        if row < first_row {
            first_row = row;
        } else if row >= first_row + l.rows_visible {
            first_row = row + 1 - l.rows_visible;
        }
        if first_row != old_first || rescanned {
            dirty = true;
        } else if sel != old_sel {
            // Only the two cells whose highlight changed need repainting (cheap: keeps input snappy).
            draw_cell(&mut sys.display, &mut sys.storage, &l, &mgr, old_sel, first_row, false);
            draw_cell(&mut sys.display, &mut sys.storage, &l, &mgr, sel, first_row, true);
        }
    }
}
