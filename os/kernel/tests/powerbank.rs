//! The power bank's cut-off, as an app that waits for keys meets it.
use sc_hal::{Battery, Display, Error, KeyEvent, Keypad, Platform, Storage};
use sc_kernel::System;
use std::{cell::Cell, rc::Rc};

struct Screen;
impl Display for Screen {
    fn width(&self) -> u16 {
        1
    }
    fn height(&self) -> u16 {
        1
    }
    fn set_window(&mut self, _: u16, _: u16, _: u16, _: u16) {}
    fn write_pixels(&mut self, _: &[u16]) {}
    fn set_backlight(&mut self, _: u8) {}
}
struct Keys;
impl Keypad for Keys {
    fn poll(&mut self) -> Option<KeyEvent> {
        None
    }
}
struct Card;
impl Storage for Card {
    fn list(&mut self, _: &str, _: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        Ok(())
    }
    fn read(&mut self, _: &str, _: u32, _: &mut [u8]) -> Result<usize, Error> {
        Err(Error::NotFound)
    }
}

/// Millivolts, percent, charger; the pin.
#[derive(Clone, Default)]
struct Board {
    now: Rc<Cell<u32>>,
    cell: Rc<Cell<Option<(u16, u8, bool)>>>,
    pin: Rc<Cell<bool>>,
    dead: bool,
}
impl Platform for Board {
    fn millis(&self) -> u32 {
        self.now.get()
    }
    fn idle(&mut self, ms: u32) {
        self.now.set(self.now.get() + ms.max(1));
    }
    fn log(&mut self, _: &str) {}
    unsafe fn call_app(_: *mut u8, _: &sc_abi::Header, _: *const sc_abi::SysApi, _: *const u8) -> i32 {
        0
    }
    fn power_bank_set(&mut self, on: bool) -> bool {
        if !self.dead {
            self.pin.set(on);
        }
        !self.dead
    }
    fn battery(&mut self) -> Option<Battery> {
        let (millivolts, percent, charging) = self.cell.get()?;
        Some(Battery { percent, millivolts, raw: 0, calibration: (0, 0), charging, charger: 0, detect: 0, present: true })
    }
}

fn phone(cell: Option<(u16, u8, bool)>) -> (Board, System<Screen, Keys, Card, Board>) {
    let board = Board::default();
    board.cell.set(cell);
    (board.clone(), System::new(Screen, Keys, Card, board, Box::leak(vec![0; 64].into_boxed_slice())))
}

const GOOD: Option<(u16, u8, bool)> = Some((3900, 60, false));

#[test]
fn waiting_for_keys_watches_the_battery() {
    for (bad, why) in [(Some((3300, 40, false)), "Battery low"), (Some((3600, 8, false)), "Battery low"), (Some((3900, 60, true)), "Charger connected"), (None, "Battery unknown")] {
        let (board, mut sys) = phone(GOOD);
        assert_eq!(sys.set_power_bank(true), Ok(()));
        sys.next_event(10_000);
        assert!(board.pin.get() && sys.power_bank_on());
        assert_eq!(sys.take_power_bank_stop(), None);
        board.cell.set(bad);
        sys.next_event(2_100);
        assert!(!board.pin.get() && !sys.power_bank_on());
        assert_eq!((sys.take_power_bank_stop(), sys.take_power_bank_stop()), (Some(why), None));
        // it stays off when the battery recovers without the load
        board.cell.set(GOOD);
        sys.next_event(10_000);
        assert!(!board.pin.get());
    }
}

/// A game only polls, with a timeout of 0.
#[test]
fn polling_watches_the_battery_too() {
    let (board, mut sys) = phone(GOOD);
    sys.set_power_bank(true).unwrap();
    board.cell.set(Some((3300, 5, false)));
    for _ in 0..150 {
        board.now.set(board.now.get() + 16);
        sys.next_event(0);
    }
    assert!(!board.pin.get());
}

#[test]
fn a_refused_start_never_touches_the_pin() {
    for cell in [None, Some((3600, 60, false)), Some((3900, 60, true))] {
        let (board, mut sys) = phone(cell);
        assert!(sys.set_power_bank(true).is_err());
        assert!(!board.pin.get() && !sys.power_bank_on());
    }
    let (mut board, _) = phone(GOOD);
    board.dead = true;
    let mut sys = System::new(Screen, Keys, Card, board, Box::leak(vec![0; 64].into_boxed_slice()));
    assert_eq!(sys.set_power_bank(true), Err("Power bank failed"));
    assert!(!sys.power_bank_on());
}

#[test]
fn switching_off_needs_no_battery() {
    let (board, mut sys) = phone(GOOD);
    sys.set_power_bank(true).unwrap();
    board.cell.set(None);
    assert_eq!(sys.set_power_bank(false), Ok(()));
    assert!(!board.pin.get());
}
