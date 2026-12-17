#![cfg_attr(not(test), no_std)]

mod calc;
mod modern;

use calc::{format_value, Calc, Input, Op};
use sc_sdk::*;

const BG: u16 = rgb(16, 24, 48);
const FG: u16 = rgb(255, 255, 255);
const DIM: u16 = rgb(150, 160, 190);
const LCD_BG: u16 = rgb(170, 200, 150);
const LCD_FG: u16 = rgb(10, 20, 10);

const BOX_X: u16 = 8;
const BOX_Y: u16 = 28;
const BOX_H: u16 = 52;

fn draw(sys: &Sys, c: &Calc) {
    let s = sys.screen();
    sys.fill_rect(0, 0, s.width, s.height, BG);
    sys.text(8, 10, "Calculator", FG, BG);

    let bw = s.width - 2 * BOX_X;
    sys.fill_rect(BOX_X, BOX_Y, bw, BOX_H, FG);
    sys.fill_rect(BOX_X + 2, BOX_Y + 2, bw - 4, BOX_H - 4, LCD_BG);

    // pending operand + operator, small, top-left of the box
    if let Some((acc, op)) = c.pending() {
        let mut b = [0u8; 24];
        let n = format_value(acc, &mut b).len();
        let mut line = [0u8; 28];
        line[..n].copy_from_slice(&b[..n]);
        line[n] = b' ';
        line[n + 1] = op.symbol().as_bytes()[0];
        sys.text(BOX_X + 8, BOX_Y + 8, core::str::from_utf8(&line[..n + 2]).unwrap_or(""), LCD_FG, LCD_BG);
    }

    // main number, right-aligned
    let mut b = [0u8; 24];
    let t = c.display(&mut b);
    let w = t.len() as u16 * 8;
    sys.text(BOX_X + bw - 8 - w, BOX_Y + 30, t, LCD_FG, LCD_BG);

    let y = BOX_Y + BOX_H + 16;
    sys.text(8, y, "0-9  digits", DIM, BG);
    sys.text(8, y + 16, "*    decimal point", DIM, BG);
    sys.text(8, y + 32, "#    +/-", DIM, BG);
    sys.text(8, y + 56, "Up +    Down -", FG, BG);
    sys.text(8, y + 72, "Left x  Right /", FG, BG);
    sys.text(8, y + 88, "OK   =", FG, BG);
    sys.text(8, y + 112, "Soft L: delete", DIM, BG);
    sys.text(8, y + 128, "Soft R: clear", DIM, BG);
    sys.text(8, s.height - 14, "End: exit", DIM, BG);
}

fn map(k: u16) -> Option<Input> {
    Some(match k {
        key::UP => Input::Op(Op::Add),
        key::DOWN => Input::Op(Op::Sub),
        key::LEFT => Input::Op(Op::Mul),
        key::RIGHT => Input::Op(Op::Div),
        key::OK => Input::Equals,
        key::STAR => Input::Point,
        key::POUND => Input::Neg,
        key::SOFT_L => Input::Back,
        key::SOFT_R => Input::Clear,
        d if (key::DIGIT0..key::DIGIT0 + 10).contains(&d) => Input::Digit((d - key::DIGIT0) as u8),
        _ => return None,
    })
}

#[no_mangle]
pub extern "C" fn app_main(api: *const SysApi) -> i32 {
    let Some(sys) = (unsafe { Sys::from_raw(api) }) else { return -1 };
    if let Some(ui) = sys.ui() {
        return modern::run(&sys, ui);
    }
    let mut c = Calc::new();
    draw(&sys, &c);
    while let Some(ev) = sys.poll_event(u32::MAX) {
        if ev.kind == EV_QUIT {
            break;
        }
        if ev.kind != EV_KEY_DOWN {
            continue;
        }
        if let Some(i) = map(ev.key) {
            c.press(i);
            draw(&sys, &c);
        }
    }
    0
}
