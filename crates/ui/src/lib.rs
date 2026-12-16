//! The launcher: a grid of discovered apps. Contains no application logic.
#![no_std]

use sc_abi::{key, EV_KEY_DOWN, ICON_BYTES, ICON_KEY, ICON_SIZE};
use sc_appmgr::AppManager;
use sc_assets::{wallpaper_row, DEFAULT_ICON};
use sc_gfx::{glyph, rgb, text_width, FONT_H, FONT_W, WHITE};
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_kernel::System;

/// Shown where the wallpaper does not reach (panels larger than the wallpaper).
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

/// Half brightness (legibility plate under text).
fn dim(p: u16) -> u16 {
    (p >> 1) & 0x7BEF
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

/// Wallpaper over the whole screen, a dimmed title bar, and the title (or an "empty" notice).
fn draw_background<D: Display>(d: &mut D, empty: bool) {
    let (w, h) = (d.width(), d.height());
    let mut row = [0u16; 320];
    let n = (w as usize).min(row.len());
    d.set_window(0, 0, w - 1, h - 1);
    let msg: &[u8] = b"No apps in /apps";
    for y in 0..h {
        wallpaper_row(y, 0, &mut row[..n], BG);
        let notice = empty && (TOP + 4..TOP + 20).contains(&y);
        if y < TOP || notice {
            for p in &mut row[..n] {
                *p = dim(*p);
            }
        }
        if (6..6 + FONT_H).contains(&y) {
            overlay_text(&mut row[..n], 0, 4, (y - 6) as usize, b"Menu", FG);
        }
        if empty && (TOP + 8..TOP + 8 + FONT_H).contains(&y) {
            overlay_text(&mut row[..n], 0, 4, (y - TOP - 8) as usize, msg, FG);
        }
        // Panels wider than the row buffer would need chunking; none exist (max 320 px).
        d.write_pixels(&row[..n]);
        if n < w as usize {
            d.fill(BG, (w as usize - n) as u32);
        }
    }
}

fn draw_cell<D: Display, S: Storage>(d: &mut D, st: &mut S, l: &Layout, mgr: &AppManager, i: usize, first_row: usize, selected: bool) {
    let w = d.width();
    let (cx, cy) = {
        let (x, y) = cell_origin(l, w, i, first_row);
        (x + 1, y)
    };
    let app = &mgr.apps()[i];
    let mut ib = [0u8; ICON_BYTES];
    let icon: &[u8; ICON_BYTES] = if mgr.read_icon(st, i, &mut ib) { &ib } else { &DEFAULT_ICON };

    let name = app.name().as_bytes();
    let name = &name[..name.len().min(CW / FONT_W as usize)];
    let label_x = cx as usize + (CW - text_width(name.len()) as usize) / 2;
    let icon_x = (CW - ICON_SIZE) / 2;

    let mut row = [0u16; CW];
    d.set_window(cx, cy, cx + CW as u16 - 1, cy + CH as u16 - 1);
    for r in 0..CH {
        wallpaper_row(cy + r as u16, cx, &mut row, BG);
        if (LABEL_Y - 2..LABEL_Y + FONT_H as usize + 2).contains(&r) {
            row.iter_mut().for_each(|p| *p = dim(*p)); // text plate
        }
        if selected {
            row.iter_mut().for_each(|p| *p = mix(*p, SEL, 3));
        }
        if (ICON_Y..ICON_Y + ICON_SIZE).contains(&r) {
            let src = &icon[(r - ICON_Y) * ICON_SIZE * 2..][..ICON_SIZE * 2];
            for (c, px) in src.chunks_exact(2).enumerate() {
                let p = u16::from_le_bytes([px[0], px[1]]);
                if p != ICON_KEY {
                    row[icon_x + c] = p;
                }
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
