//! Exercise the firmware command handler using a simulated endpoint pair.
extern crate self as sc_hal;

pub struct KeyEvent {
    pub key: u16,
    pub pressed: bool,
}

use sc_usb_msc::PKT;
use std::cell::RefCell;

#[allow(unexpected_cfgs)] // Board-only RAM features are absent in the host mock.
#[path = "../../platform/sc6531/src/usb/debug.rs"]
mod debug;

// usb.rs: the USB storage session flags the console checks.
static mut MSC_OWNS_USB: bool = false;
static mut USB_GENERATION: u32 = 0;
static mut MSC_LOG: [(u8, u32); 64] = [(0, 0); 64];
static mut MSC_LOG_N: usize = 0;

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
    offline: bool,
    enabled: bool,
    writes: Vec<(usize, u32)>,
    request: [u8; 16],
    sent: Vec<u8>,
}

thread_local! {
    static BUS: RefCell<Bus> = RefCell::new(Bus::default());
}

fn r(addr: usize) -> u32 {
    match addr {
        CFG_VALUE if BUS.with(|b| b.borrow().offline) => 0,
        USB_CTRL => BUS.with(|b| b.borrow().enabled as u32),
        CFG_VALUE | INT_STS_ENDP2 => 1,
        INT_STS if BUS.with(|b| b.borrow().setup) => 1 << 8,
        INT_STS => 1 << 10,
        INT_STS_ENDP0 => 1 << 8,
        REQ_SETUP_LOW => 0x02000680,
        REQ_SETUP_HIGH => 32 << 16,
        _ => 0,
    }
}
fn w(addr: usize, value: u32) {
    if addr == USB_CTRL {
        BUS.with(|b| b.borrow_mut().writes.push((addr, value)));
    }
}
fn ahb_power_on(bits: u32) {
    BUS.with(|b| b.borrow_mut().writes.push((0x20501080, bits)));
}
fn set(addr: usize, bits: u32) {
    BUS.with(|b| b.borrow_mut().writes.push((addr, bits)));
}
fn setup_endpoints() {}
fn adi_write_clr(_: u32, _: u32) {}
fn adi_read(addr: u32) -> u32 {
    addr & 0xffff
}
fn adi_write(addr: u32, val: u32) {
    assert_eq!(addr, 0x8200157c);
    assert!(val <= 0xff);
}
const BOOT_PADS: [usize; 11] = [
    0x205000e0, 0x8b000228, 0x8c000004, 0x8c000008, 0x8c00013c, 0x8c000148,
    0x8c00019c, 0x8c0001a0, 0x8c0001b4, 0x8c0001b8, 0x8c0001bc,
];

/// Some of what the start sets up.
const START: [usize; 8] = [
    0x20000000, 0x20000038, 0x200000a0, 0x20500168, 0x20a0001c, 0x20a00040, 0x20a00070, 0x8d200030,
];

fn rd(addr: usize) -> u32 {
    if BOOT_PADS.contains(&addr) || START.contains(&addr) {
        return addr as u32;
    }
    if addr == 0x20500080 {
        return 16;
    }
    if addr == 0x8b000220 {
        return 32;
    }
    if addr == 0x8c000000 {
        return 1;
    }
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
mod camera {
    pub const SNAP_WORDS: usize = 2;
    pub fn snapshot_word(i: u32) -> Option<(u32, u32)> {
        [(0x8b00_0000, 0x11), (0x8b00_0004, 0x22)].get(i as usize).copied()
    }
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
    assert_eq!(console.status(), "USB debug configured");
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
    let initialized = millis();
    assert_eq!(initialized, 4);
    request(5, 0x52535431);
    console.poll(&[], 0, 0);
    assert_eq!(reply()[5], 1);
    request(5, 0x52535432);
    console.poll(&[], 0, 0);
    assert_eq!(millis() - initialized, 22000);
}

#[test]
fn retry_disabled_controller_once() {
    let mut console = debug::Console::default();
    BUS.with(|b| b.borrow_mut().offline = true);
    console.poll(&[], 0, 0);
    assert_eq!(console.status(), "USB 000/--- 11");
    delay_ms(1000);
    console.poll(&[], 0, 0);
    assert_eq!(millis(), 1008);
    assert_eq!(console.status(), "USB 000/000 11");
    let sequence = [
        (0x20501080, 16),
        (0x8b000220, 32),
        (0x8c000000, 1),
        (USB_CTRL, 2),
        (USB_CTRL, 1),
    ];
    BUS.with(|b| assert_eq!(b.borrow().writes, sequence.repeat(2)));
    delay_ms(1000);
    console.poll(&[], 0, 0);
    assert_eq!(millis(), 2008);
}

#[test]
fn distinguish_lost_enable() {
    let mut console = debug::Console::default();
    BUS.with(|b| {
        b.borrow_mut().offline = true;
        b.borrow_mut().enabled = true;
    });
    console.poll(&[], 0, 0);
    BUS.with(|b| b.borrow_mut().enabled = false);
    assert_eq!(console.status(), "USB 111/--- 11");
}

#[test]
fn hwrst_rtc_write_needs_magic() {
    let mut console = debug::Console::default();
    request(6, 0xa5);
    console.poll(&[], 0, 0);
    assert_eq!(reply()[5], 1);
    request(6, 0x0052_5443_00 | 0xa5);
    console.poll(&[], 0, 0);
    assert_eq!(reply()[5], 0);
}


#[test]
fn boot_pad_samples_are_limited_to_reviewed_words() {
    let mut console = debug::Console::default();
    for addr in BOOT_PADS.into_iter().chain(START) {
        request(3, addr as u32);
        console.poll(&[], 0, 0);
        assert_eq!(reply()[5], 0);
        assert_eq!(&reply()[8..12], &(addr as u32).to_le_bytes());
    }
    for addr in [0x8c0001b9, 0x8c0001b0, 0x205000e4, 0x8b00022c] {
        request(3, addr);
        console.poll(&[], 0, 0);
        assert_eq!(reply()[5], 1);
    }
}

#[test]
fn camera_snapshot_words_from_ram() {
    let mut console = debug::Console::default();
    request(8, 1);
    console.poll(&[], 0, 0);
    assert_eq!(reply()[5], 0);
    assert_eq!(&reply()[8..20], &[0x22, 0, 0, 0, 4, 0, 0, 0x8b, 2, 0, 0, 0]);
    request(8, 2);
    console.poll(&[], 0, 0);
    assert_eq!(reply()[5], 1);
}
