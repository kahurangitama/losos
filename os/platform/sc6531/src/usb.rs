//! USB device controller as a mass-storage disk. **DRAFT: never run on hardware.**
//!
//! Register map: datasheet 6.1 (`0x9000_0000`). The sequences (endpoint set-up, FIFO word order, which interrupt bit
//! belongs to which endpoint, 8-byte reads from the OUT FIFO) follow the vendor download loader's polling driver
//! (`spreadtrum_flash/custom_fdl/usbio.c`), which is known to work on this chip after the ROM enumerated it. What is
//! NOT known is what the ROM did before: USB LDO / power-on-reset (`PIN_CTRL_REG0` bit 0, `LDO_USB_REG0`) and the
//! AHB clock enable. `power_on` tries the documented ones; compare with a stock takeover trace if the PC sees nothing.
//!
//! Plan for the first test (see docs/HARDWARE_RESEARCH.md): bring-up binary prints `INT_STS`/`USB_STS` while the
//! cable is plugged in; first goal is `STATE_CURRENT` becoming Address (1) and then Configured (2).
#[cfg(feature = "usb-debug")]
pub(crate) mod debug;
#[cfg(feature = "ram-resident")]
mod ram;
#[cfg(feature = "ram-resident")]
pub use ram::ram_boot;
#[cfg(any(feature = "ram-resident", feature = "ram-trial"))]
const RAM_PUBLIC: &[u8; 32] = include_bytes!(concat!(env!("OUT_DIR"), "/ram.pub"));
use crate::hw::*;
use sc_hal::{BlockDevice, UsbState};
use sc_usb_msc::{BlockStore, Control, Msc, BLOCK, PKT};

const BASE: usize = 0x9000_0000;

/// Debug builds: Settings → USB storage borrows the controller from the debug console while the session runs. Set:
/// the console leaves USB alone. Bumped generation: the console starts over (the host must enumerate it again).
/// Single-threaded: plain statics, read and written only from the main loop.
#[cfg(feature = "usb-debug")]
pub(crate) static mut MSC_OWNS_USB: bool = false;
#[cfg(feature = "usb-debug")]
pub(crate) static mut USB_GENERATION: u32 = 0;

/// Debug builds: what the last USB storage session did, as (tag, value) pairs, read with console opcode 9.
/// Tags: 1 CBW (value = opcode << 24 | data length), 2 bulk-IN packet not taken by the host within 500 ms (value =
/// its length), 3 card size in blocks, 4 bus reset, 5 control request (value = setup bytes 0..4).
#[cfg(feature = "usb-debug")]
pub(crate) static mut MSC_LOG: [(u8, u32); 64] = [(0, 0); 64];
#[cfg(feature = "usb-debug")]
pub(crate) static mut MSC_LOG_N: usize = 0;

#[allow(unused_variables)]
fn msc_log(tag: u8, value: u32) {
    #[cfg(feature = "usb-debug")]
    // SAFETY: single-threaded.
    unsafe {
        let n = *core::ptr::addr_of!(MSC_LOG_N);
        if n < 64 {
            (*core::ptr::addr_of_mut!(MSC_LOG))[n] = (tag, value);
            *core::ptr::addr_of_mut!(MSC_LOG_N) = n + 1;
        }
    }
}

/// Drop off the bus long enough for the host to notice, so it enumerates whatever comes next. Neither USB_EN off nor
/// the PHY reset (`PIN_CTRL_REG0` bit 0) did it on the E281 (macOS kept the old device); the USB LDO off does: the
/// D+ pull-up hangs on it. ADI writes, as the console's start-up uses.
#[cfg(feature = "usb-debug")]
pub(crate) fn detach() {
    w(USB_CTRL, r(USB_CTRL) & !1);
    adi_write_or(LDO_USB_REG0 as u32, 1);
    delay_ms(500);
    adi_write_clr(LDO_USB_REG0 as u32, 1);
    delay_ms(2);
}

/// Drop off the bus and let the console start over.
#[cfg(feature = "usb-debug")]
pub(crate) fn restart() {
    detach();
    // SAFETY: single-threaded.
    unsafe {
        let g = core::ptr::addr_of_mut!(USB_GENERATION);
        *g = (*g).wrapping_add(1);
    }
}

const USB_CTRL: usize = 0x00;
const USB_STS: usize = 0x04;
const ENDP_RST: usize = 0x0c;
const INT_STS: usize = 0x18;
const INT_CLR: usize = 0x1c;
const TIMEOUT_LMT: usize = 0x28;
const TR_SIZE_IN_ENDP0: usize = 0x40;
const CFG_VALUE: usize = 0x54;
const REQ_SETUP_LOW: usize = 0x5c;
const REQ_SETUP_HIGH: usize = 0x60;
const ENDP0_CTRL: usize = 0x64;
const INT_CTRL_ENDP0: usize = 0x68;
const INT_STS_ENDP0: usize = 0x6c;
const INT_CLR_ENDP0: usize = 0x70;
const ENDP2_CTRL: usize = 0x100;
const RCV_DATA_ENDP2: usize = 0x108; // TRANS_SIZE_ENDP2
const INT_CTRL_ENDP2: usize = 0x10c;
const INT_STS_ENDP2: usize = 0x110;
const INT_CLR_ENDP2: usize = 0x114;
const ENDP3_CTRL: usize = 0x140;
const TRANS_SIZE_ENDP3: usize = 0x148;
const INT_CTRL_ENDP3: usize = 0x14c;
const INT_STS_ENDP3: usize = 0x150;
const INT_CLR_ENDP3: usize = 0x154;

const FIFO_EP0_IN: usize = BASE + 0x80000;
const FIFO_EP3_IN: usize = BASE + 0x80008;
const FIFO_EP2_OUT: usize = BASE + 0x80010; // the vendor loader reads endpoint 2 from `0x8000c + 4`

const BUFF_READY: u32 = 1 << 28;
const DATA_READY: u32 = 1 << 27;
const EP_EN: u32 = 1 << 25;
const STALL: u32 = 1 << 29;

fn r(o: usize) -> u32 {
    rd(BASE + o)
}
fn w(o: usize, v: u32) {
    wr(BASE + o, v)
}
fn max_packet(o: usize, n: u32) {
    w(o, (r(o) & !0x7ff000) | n << 12)
}
fn transfer_size(o: usize, n: u32) {
    w(o, (r(o) & !0x1ffff) | n)
}

/// Pin control block, `PIN_CTRL_REG0` bit 0 is `USB_PORN` (active low reset). Base address from the datasheet's
/// register table is not confirmed; left out of `power_on` until a trace shows it.
const LDO_USB_REG0: usize = 0x8200_147c; // bit 0 = LDO_USB33 power down

/// Switch the transceiver on. See the module comment for what is unconfirmed.
pub fn power_on() {
    clr(LDO_USB_REG0, 1);
    delay_ms(2);
    w(USB_CTRL, r(USB_CTRL) | 1); // USB_EN (SELF_PWR already 1 by default)
}

fn setup_endpoints() {
    // endpoint 0: interrupt on SETUP transaction end only, ready to receive
    max_packet(ENDP0_CTRL, 8);
    w(INT_CLR_ENDP0, 1 << 8);
    w(INT_CTRL_ENDP0, r(INT_CTRL_ENDP0) | 1 << 8);
    w(ENDP0_CTRL, r(ENDP0_CTRL) | BUFF_READY);
    // endpoint 2: bulk OUT (host to device), 64-byte packets, interrupt on transaction end
    max_packet(ENDP2_CTRL, 0x40);
    transfer_size(RCV_DATA_ENDP2, 0x2000);
    w(INT_CLR_ENDP2, 0x3fff);
    w(INT_CTRL_ENDP2, 0);
    w(INT_CLR_ENDP2, 1);
    w(INT_CTRL_ENDP2, 1);
    w(ENDP2_CTRL, r(ENDP2_CTRL) | EP_EN);
    w(ENDP2_CTRL, r(ENDP2_CTRL) | BUFF_READY);
    // endpoint 3: bulk IN (device to host)
    max_packet(ENDP3_CTRL, 0x40);
    transfer_size(TRANS_SIZE_ENDP3, 0x40);
    w(INT_CLR_ENDP3, 0x3fff);
    w(INT_CTRL_ENDP3, 0);
    w(INT_CLR_ENDP3, 1 << 9);
    w(INT_CTRL_ENDP3, 1 << 9);
    w(ENDP3_CTRL, r(ENDP3_CTRL) | EP_EN);
    w(TIMEOUT_LMT, 15); // 12 MHz / 15
}

/// Send up to 0x7ff bytes on endpoint 0 (the whole answer in one packet train, as the vendor loader does).
fn ep0_send(data: &[u8]) {
    max_packet(ENDP0_CTRL, data.len() as u32);
    transfer_size(TR_SIZE_IN_ENDP0, data.len() as u32);
    fifo_write(FIFO_EP0_IN, data);
    w(ENDP0_CTRL, r(ENDP0_CTRL) | DATA_READY);
}

/// The FIFOs take 32-bit words with the first byte in the top.
fn fifo_write(fifo: usize, data: &[u8]) {
    for c in data.chunks(4) {
        let mut b = [0u8; 4];
        b[..c.len()].copy_from_slice(c);
        wr(fifo, u32::from_be_bytes(b));
    }
}

fn ep3_send(data: &[u8]) -> bool {
    max_packet(ENDP3_CTRL, data.len() as u32);
    transfer_size(TRANS_SIZE_ENDP3, data.len() as u32);
    fifo_write(FIFO_EP3_IN, data);
    w(ENDP3_CTRL, r(ENDP3_CTRL) | DATA_READY);
    let t = millis();
    while r(INT_STS_ENDP3) & (1 << 9) == 0 {
        if millis().wrapping_sub(t) > 500 {
            return false; // host went away
        }
    }
    w(INT_CLR_ENDP3, 1 << 9);
    true
}

/// The OUT FIFO is read in pairs of words.
fn ep2_recv(out: &mut [u8; PKT]) -> usize {
    let len = ((r(ENDP2_CTRL) & 0x7ff) as usize).min(PKT);
    let mut i = 0;
    while i < len {
        for _ in 0..2 {
            let v = rd(FIFO_EP2_OUT).to_be_bytes();
            if i >= len {
                continue; // consume the paired word even for a short OUT packet
            }
            let n = (len - i).min(4).min(PKT - i);
            out[i..i + n].copy_from_slice(&v[..n]);
            i += 4;
        }
    }
    w(ENDP2_CTRL, r(ENDP2_CTRL) | BUFF_READY);
    len
}

/// Adapter: the card as the `BlockStore` the SCSI logic wants.
struct Disk<'a> {
    dev: &'a mut dyn BlockDevice,
    blocks: u32,
}

impl BlockStore for Disk<'_> {
    fn block_count(&self) -> u32 {
        self.blocks
    }
    fn read_block(&mut self, lba: u32, buf: &mut [u8; BLOCK]) -> bool {
        self.dev.read_block(lba, buf).is_ok()
    }
    fn write_block(&mut self, lba: u32, buf: &[u8; BLOCK]) -> bool {
        self.dev.write_block(lba, buf).is_ok()
    }
}

pub struct UsbMsc {
    msc: Msc,
    blocks: u32,
    state: UsbState,
}

impl UsbMsc {
    pub const fn new() -> UsbMsc {
        // descriptors name the endpoints by address: 0x83 = endpoint 3 IN, 0x02 = endpoint 2 OUT
        UsbMsc { msc: Msc::new(0x83, 0x02), blocks: 0, state: UsbState::Idle }
    }

    pub fn open(&mut self) {
        power_on();
        w(ENDP_RST, 0xfff); // FIFOs and toggles
        w(ENDP_RST, 0);
        setup_endpoints();
        self.msc.reset();
        self.msc.configured = false;
        self.msc.ejected = false;
        self.blocks = 0;
        self.state = UsbState::Idle;
        #[cfg(feature = "usb-debug")]
        // SAFETY: single-threaded.
        unsafe {
            *core::ptr::addr_of_mut!(MSC_LOG_N) = 0
        };
    }

    pub fn close(&mut self) {
        w(USB_CTRL, r(USB_CTRL) & !1);
        set(LDO_USB_REG0, 1);
    }

    fn control(&mut self) {
        let low = r(REQ_SETUP_LOW);
        let high = r(REQ_SETUP_HIGH);
        let mut setup = [0u8; 8];
        setup[..4].copy_from_slice(&low.to_le_bytes());
        setup[4..].copy_from_slice(&high.to_le_bytes());
        // set-address, set-configuration & co. are answered by the controller itself
        msc_log(5, low);
        let standard_by_hw = setup[0] & 0x60 == 0 && matches!(setup[1], 5 | 9 | 1 | 3 | 10 | 11);
        if !standard_by_hw {
            match self.msc.control(setup) {
                Control::Data(d) => {
                    // copy: `d` borrows the Msc
                    let mut tmp = [0u8; 40];
                    let n = d.len().min(tmp.len());
                    tmp[..n].copy_from_slice(&d[..n]);
                    ep0_send(&tmp[..n]);
                }
                Control::Ack => {}
                Control::Stall => w(ENDP0_CTRL, r(ENDP0_CTRL) | STALL),
            }
        }
        w(INT_CLR_ENDP0, 0x3fff);
    }

    /// Handle whatever the controller has pending. Cheap when nothing is.
    pub fn poll(&mut self, dev: &mut dyn BlockDevice) -> UsbState {
        let sts = r(INT_STS);
        if sts & 1 << 3 != 0 {
            // bus reset from the host: forget everything
            msc_log(4, 0);
            self.msc.reset();
            self.msc.configured = false;
            setup_endpoints();
        }
        if sts & 1 << 8 != 0 && r(INT_STS_ENDP0) & 1 << 8 != 0 {
            self.control();
        } else if sts & 1 << 8 != 0 {
            w(INT_CLR_ENDP0, 0x3fff);
        }
        let configured = r(CFG_VALUE) & 0xff != 0;
        if configured != self.msc.configured {
            self.msc.configured = configured;
            self.msc.reset();
        }
        if configured {
            if self.blocks == 0 {
                // capacity once per session; an empty or unreadable card reports one block, so the host sees a disk
                #[cfg(feature = "usb-debug")]
                {
                    let mut b = [0u8; BLOCK];
                    let r0 = dev.read_block(0, &mut b).is_ok() as u32;
                    // partition 1 of the MBR, to check the capacity against
                    let le = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
                    msc_log(15, le(454));
                    msc_log(16, le(458));
                    let d = dev.diag();
                    msc_log(6, r0 | (b[510] as u32) << 8 | (b[511] as u32) << 16);
                    msc_log(7, d[0]);
                    msc_log(8, d[1]);
                    let r1 = dev.read_block(1, &mut b).is_ok() as u32;
                    msc_log(9, r1 | dev.diag()[1] & 0xffff_ff00);
                    // SAFETY: single-threaded.
                    let csd = unsafe { *core::ptr::addr_of!(crate::periph::SD_CSD) };
                    for (i, w) in csd.iter().enumerate() {
                        msc_log(10 + i as u8, *w);
                    }
                    msc_log(14, crate::periph::csd_blocks(csd));
                }
                let bc = dev.block_count();
                msc_log(3, bc.unwrap_or(0xffff_ffff));
                self.blocks = bc.unwrap_or(1).max(1);
            }
            let mut disk = Disk { dev, blocks: self.blocks };
            if sts & 1 << 10 != 0 && r(INT_STS_ENDP2) & 1 != 0 {
                let mut pkt = [0u8; PKT];
                let n = ep2_recv(&mut pkt);
                w(INT_CLR_ENDP2, 0x3fff);
                if n == 31 && pkt[..4] == *b"USBC" {
                    msc_log(1, (pkt[15] as u32) << 24 | u32::from_le_bytes([pkt[8], pkt[9], pkt[10], pkt[11]]) & 0xff_ffff);
                }
                self.msc.on_out(&mut disk, &pkt[..n]);
            }
            // drain what the logic wants to send (one packet per call keeps the loop responsive)
            let mut out = [0u8; PKT];
            if let Some(n) = self.msc.next_in(&mut disk, &mut out) {
                if !ep3_send(&out[..n]) {
                    msc_log(2, n as u32);
                }
            }
        }
        w(INT_CLR, 0x7f);
        self.state = match (r(USB_STS) >> 7 & 7, configured) {
            // the host ejected the disk and has its answer: the session is over
            (_, true) if self.msc.ejected && !self.msc.busy() => UsbState::Unavailable,
            (_, true) => UsbState::Ready,
            (1, false) => UsbState::Enumerating,
            _ => UsbState::Idle,
        };
        self.state
    }
}
