//! Calculator on the OS widget toolkit: a display card, and the four operators as chips with the pending one lit.
use crate::calc::{format_value, Calc, Op};
use crate::map;
use sc_sdk::ui::{align, font, Ui};
use sc_sdk::*;

const TEXT: u32 = 0xf1f5f9;
const SUB: u32 = 0x93a4b5;
const ACCENT: u32 = 0x2dd4bf;
const CARD: u32 = 0x1a2938;
const CHIP: u32 = 0x243648;

fn draw(ui: Ui, c: &Calc) {
    let page = ui.page("Calculator", "Delete", "Clear");
    let card = page.rect(10, 58, 220, 96).fill(CARD, 12);
    if let Some((acc, op)) = c.pending() {
        let mut b = [0u8; 24];
        let n = format_value(acc, &mut b).len();
        let mut line = [0u8; 30];
        line[..n].copy_from_slice(&b[..n]);
        line[n] = b' ';
        line[n + 1] = op.symbol().as_bytes()[0];
        card.label(10, 12, 200, font::S14, SUB, align::RIGHT, core::str::from_utf8(&line[..n + 2]).unwrap_or(""));
    }
    let mut b = [0u8; 24];
    let t = c.display(&mut b);
    // the big font holds about 11 digits
    let (f, y) = if t.len() <= 11 { (font::S28, 44) } else { (font::S18, 52) };
    card.label(10, y, 200, f, TEXT, align::RIGHT, t);

    let lit = c.pending().map(|p| p.1);
    for (i, (op, glyph, key)) in [(Op::Add, "+", "Up"), (Op::Sub, "-", "Down"), (Op::Mul, "x", "Left"), (Op::Div, "/", "Right")].into_iter().enumerate() {
        let on = lit == Some(op);
        let x = 10 + i as i32 * 56;
        let chip = page.rect(x, 168, 51, 56).fill(if on { ACCENT } else { CHIP }, 10);
        chip.label(0, 8, 51, font::S28, if on { 0x06201f } else { TEXT }, align::CENTER, glyph);
        chip.label(0, 38, 51, font::S12, if on { 0x06201f } else { SUB }, align::CENTER, key);
    }
    page.rect(10, 236, 220, 36).fill(CHIP, 10).label(0, 9, 220, font::S14, TEXT, align::CENTER, "OK  =");
    page.label(0, 276, 240, font::S12, SUB, align::CENTER, "* point    # +/-");
}

pub fn run(sys: &Sys, ui: Ui) -> i32 {
    let mut c = Calc::new();
    draw(ui, &c);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_QUIT {
            break;
        }
        if ev.kind != EV_KEY_DOWN {
            continue;
        }
        if ev.key == key::END {
            break;
        }
        if let Some(i) = map(ev.key) {
            c.press(i);
            draw(ui, &c);
        }
    }
    0
}
