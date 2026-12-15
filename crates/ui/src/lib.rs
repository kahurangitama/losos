//! The launcher: a grid of discovered apps. Contains no application logic.
#![no_std]

use sc_abi::{key, EV_KEY_DOWN, ICON_SIZE};
use sc_appmgr::AppManager;
use sc_gfx::{draw_mono, draw_text, fill_rect, rgb, text_width, FONT_H, WHITE};
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::System;

const BG: u16 = rgb(16, 24, 48);
const FG: u16 = WHITE;
const SEL: u16 = rgb(255, 176, 0);
const CELL_W: u16 = 80;
const CELL_H: u16 = ICON_SIZE as u16 + FONT_H + 14;
const TOP: u16 = 20;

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

fn draw_cell<D: Display>(d: &mut D, l: &Layout, mgr: &AppManager, i: usize, first_row: usize, selected: bool) {
    let w = d.width();
    let (x, y) = cell_origin(l, w, i, first_row);
    let app = &mgr.apps()[i];
    let bg = if selected { SEL } else { BG };
    fill_rect(d, x + 1, y, CELL_W - 2, CELL_H - 2, bg);
    let fg = if selected { BG } else { FG };
    draw_mono(d, x + (CELL_W - ICON_SIZE as u16) / 2, y + 3, ICON_SIZE as u16, &app.icon, fg, bg);
    // Name, truncated to the cell, centred.
    let chars = (CELL_W / sc_gfx::FONT_W) as usize;
    let name = app.name().as_bytes();
    let name = &name[..name.len().min(chars)];
    draw_text(d, x + (CELL_W - text_width(name.len())) / 2, y + 3 + ICON_SIZE as u16 + 3, name, fg, bg);
}

fn draw_all<D: Display>(d: &mut D, l: &Layout, mgr: &AppManager, sel: usize, first_row: usize) {
    let (w, h) = (d.width(), d.height());
    fill_rect(d, 0, 0, w, h, BG);
    draw_text(d, 4, 6, b"Menu", FG, BG);
    if mgr.apps().is_empty() {
        draw_text(d, 4, TOP + 8, b"No apps in /apps", FG, BG);
        return;
    }
    let last = ((first_row + l.rows_visible) * l.cols).min(mgr.apps().len());
    for i in first_row * l.cols..last {
        draw_cell(d, l, mgr, i, first_row, i == sel);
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
            draw_all(&mut sys.display, &l, &mgr, sel, first_row);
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
            draw_cell(&mut sys.display, &l, &mgr, old_sel, first_row, false);
            draw_cell(&mut sys.display, &l, &mgr, sel, first_row, true);
        }
    }
}
