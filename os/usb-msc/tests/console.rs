//! Exercise the firmware command handler using a simulated endpoint pair.
extern crate self as sc_hal;

pub struct KeyEvent {
    pub key: u16,
    pub pressed: bool,
}

use sc_usb_msc::PKT;
use std::cell::RefCell;

#[path = "../../platform/sc6531/src/usb/debug.rs"]
mod debug;

const CFG_VALUE: usize = 1;
const USB_STS: usize = 2;
const USB_CTRL: usize = 3;
const ENDP_RST: usize = 4;
const INT_STS: usize = 5;
const INT_STS_ENDP0: usize = 6;
const INT_STS_ENDP2: usize = 7;
const REQ_SETUP_LOW: usize = 8;
const REQ_SETUP_HIGH: usize = 9;
const ENDP0_CTRL: usize = 10;
const INT_CLR_ENDP0: usize = 11;
const INT_CLR_ENDP2: usize = 12;
const INT_CLR: usize = 13;
const LDO_USB_REG0: usize = 14;
const STALL: u32 = 1 << 29;

#[derive(Default)]
struct Bus {
    now: u32,
    setup: bool,
    request: [u8; 16],
    sent: Vec<u8>,
}

thread_local! {
    static BUS: RefCell<Bus> = RefCell::new(Bus::default());
}

fn r(addr: usize) -> u32 {
    match addr {
        CFG_VALUE | INT_STS_ENDP2 => 1,
        INT_STS if BUS.with(|b| b.borrow().setup) => 1 << 8,
        INT_STS => 1 << 10,
        INT_STS_ENDP0 => 1 << 8,
        REQ_SETUP_LOW => 0x02000680,
        REQ_SETUP_HIGH => 32 << 16,
        _ => 0,
    }
}
fn w(_: usize, _: u32) {}
fn setup_endpoints() {}
fn adi_write_clr(_: u32, _: u32) {}
fn rd(addr: usize) -> u32 {
    assert_eq!(addr, 0x8b00004c);
    0x12345678
}
fn millis() -> u32 {
    BUS.with(|b| b.borrow().now)
}
fn delay_ms(ms: u32) {
    BUS.with(|b| b.borrow_mut().now += ms)
}
fn ep2_recv(data: &mut [u8; PKT]) -> usize {
    BUS.with(|b| data[..16].copy_from_slice(&b.borrow().request));
    16
}
fn ep0_send(data: &[u8]) {
    BUS.with(|b| b.borrow_mut().sent.extend_from_slice(data));
}
fn ep3_send(data: &[u8]) -> bool {
    ep0_send(data);
    true
}
mod watchdog {
    pub const PERIOD_S: u32 = 20;
    pub fn arm_debug_reset() -> bool {
        true
    }
}

fn request(op: u8, arg: u32) {
    BUS.with(|b| {
        let mut b = b.borrow_mut();
        b.sent.clear();
        b.request[..8].copy_from_slice(b"EDB1\x00\x00\x34\x12");
        b.request[4] = op;
        b.request[8..12].copy_from_slice(&arg.to_le_bytes());
        b.request[12..].copy_from_slice(&120u32.to_le_bytes());
    })
}
fn reply() -> Vec<u8> {
    BUS.with(|b| b.borrow().sent.clone())
}

#[test]
fn vendor_interface() {
    let mut console = debug::Console::default();
    BUS.with(|b| b.borrow_mut().setup = true);
    console.poll(&[], 0, 0);
    assert_eq!(&reply()[14..17], &[0xff, 0x65, 1]);
    assert_eq!(debug::status(), "USB debug configured");
}

#[test]
fn screen_and_info() {
    let mut console = debug::Console::default();
    let pixels = vec![0xf800; 240 * 320];
    request(1, 0);
    console.poll(&pixels, 240, 320);
    assert_eq!(&reply()[12..16], &[240, 0, 64, 1]);
    request(4, 0);
    console.poll(&pixels, 240, 320);
    let data = reply();
    assert_eq!(&data[..8], b"EDB1\x04\x00\x34\x12");
    assert_eq!(&data[8..12], &153600u32.to_le_bytes());
    assert_eq!(data.len(), 153664);
    assert!(data[64..].chunks_exact(2).all(|p| p == [0, 0xf8]));
}

#[test]
fn press_busy_release() {
    let mut console = debug::Console::default();
    request(2, 5);
    let event = console.poll(&[], 0, 0).unwrap();
    assert!(event.pressed && event.key == 5);
    request(2, 1);
    assert!(console.poll(&[], 0, 0).is_none());
    assert_eq!(reply()[5], 2);
    delay_ms(120);
    let event = console.poll(&[], 0, 0).unwrap();
    assert!(!event.pressed && event.key == 5);
}

#[test]
fn allowed_registers_and_reset_guard() {
    let mut console = debug::Console::default();
    request(3, 0x8b00004c);
    console.poll(&[], 0, 0);
    assert_eq!(&reply()[8..12], &0x12345678u32.to_le_bytes());
    for (op, arg) in [(3, 0), (3, 0x8c000101), (5, 0), (2, 14), (9, 0)] {
        request(op, arg);
        console.poll(&[], 0, 0);
        assert_eq!(reply()[5], 1);
    }
    assert_eq!(millis(), 2);
    request(5, 0x52535431);
    console.poll(&[], 0, 0);
    assert_eq!(reply()[5], 1);
    request(5, 0x52535432);
    console.poll(&[], 0, 0);
    assert_eq!(millis(), 22002);
}
