//! USB mass-storage device logic, independent of the USB controller: standard/class control
//! requests, Bulk-Only Transport and the small SCSI subset hosts need for a removable disk.
//! A controller driver feeds it setup packets and bulk-OUT packets and drains bulk-IN packets.
#![no_std]

pub const BLOCK: usize = 512;
/// Bulk packet size (full speed).
pub const PKT: usize = 64;

pub trait BlockStore {
    fn block_count(&self) -> u32;
    fn read_block(&mut self, lba: u32, buf: &mut [u8; BLOCK]) -> bool;
    fn write_block(&mut self, lba: u32, buf: &[u8; BLOCK]) -> bool;
    fn writable(&self) -> bool {
        true
    }
}

// ---------------------------------------------------------------- descriptors

pub const VID: u16 = 0x1209; // pid.codes (open-source / test use)
pub const PID: u16 = 0x0001;

pub const fn device_descriptor() -> [u8; 18] {
    [
        18, 1, 0x00, 0x02, // USB 2.0 (full speed)
        0, 0, 0, 64, // class in interface, ep0 packet size 64
        VID as u8, (VID >> 8) as u8, PID as u8, (PID >> 8) as u8, 0x00, 0x01, // bcdDevice 1.00
        0, 0, 0, // no strings
        1,
    ]
}

/// Configuration: one mass-storage / SCSI / Bulk-Only interface with `in_ep` and `out_ep` (addresses, bit 7 = IN).
pub const fn config_descriptor(in_ep: u8, out_ep: u8) -> [u8; 32] {
    [
        9, 2, 32, 0, 1, 1, 0, 0x80, 50, // configuration, bus powered, 100 mA
        9, 4, 0, 0, 2, 0x08, 0x06, 0x50, 0, // interface: MSC, SCSI transparent, BOT
        7, 5, in_ep, 2, PKT as u8, 0, 0, // bulk IN
        7, 5, out_ep, 2, PKT as u8, 0, 0, // bulk OUT
    ]
}

#[derive(Debug, PartialEq, Eq)]
pub enum Control<'a> {
    /// Send these bytes (already truncated to wLength), then the status stage.
    Data(&'a [u8]),
    /// Zero-length status only.
    Ack,
    Stall,
}

// ---------------------------------------------------------------- device

#[derive(Clone, Copy, PartialEq, Eq)]
enum St {
    Idle,
    SmallIn,
    BlocksIn,
    BlocksOut,
    Csw,
}

pub struct Msc {
    st: St,
    tag: u32,
    host_len: u32,
    residue: u32,
    status: u8,
    lba: u32,
    left: u32, // blocks still to move
    buf: [u8; BLOCK],
    pos: usize,
    small: [u8; 64],
    small_len: usize,
    small_pos: usize,
    sense: [u8; 3], // key, asc, ascq
    pub configured: bool,
    dev: [u8; 18],
    cfg: [u8; 32],
    scratch: [u8; 2],
    removed: bool,
    /// The host sent START STOP UNIT with "eject": it is done with the disk.
    pub ejected: bool,
}

const CBW_SIG: u32 = 0x4342_5355;
const CSW_SIG: u32 = 0x5342_5355;

impl Msc {
    pub const fn new(in_ep: u8, out_ep: u8) -> Msc {
        Msc {
            st: St::Idle,
            tag: 0,
            host_len: 0,
            residue: 0,
            status: 0,
            lba: 0,
            left: 0,
            buf: [0; BLOCK],
            pos: 0,
            small: [0; 64],
            small_len: 0,
            small_pos: 0,
            sense: [0; 3],
            configured: false,
            dev: device_descriptor(),
            cfg: config_descriptor(in_ep, out_ep),
            scratch: [0; 2],
            removed: false,
            ejected: false,
        }
    }

    /// Bus reset or Bulk-Only Mass Storage Reset: forget any command in flight.
    pub fn reset(&mut self) {
        self.st = St::Idle;
    }

    /// Handle a control request on endpoint 0 (`setup` = the 8-byte SETUP packet).
    pub fn control(&mut self, setup: [u8; 8]) -> Control<'_> {
        let (rt, req) = (setup[0], setup[1]);
        let value = u16::from_le_bytes([setup[2], setup[3]]);
        let len = u16::from_le_bytes([setup[6], setup[7]]) as usize;
        match (rt & 0x60, req) {
            (0x00, 6) => match (value >> 8) as u8 {
                1 => Control::Data(&self.dev[..self.dev.len().min(len)]),
                2 => Control::Data(&self.cfg[..self.cfg.len().min(len)]),
                _ => Control::Stall, // qualifier / strings: not provided
            },
            (0x00, 8) => {
                self.scratch[0] = self.configured as u8;
                Control::Data(&self.scratch[..1.min(len)])
            }
            (0x00, 9) => {
                self.configured = value != 0;
                self.reset();
                Control::Ack
            }
            (0x00, 0) => {
                self.scratch = [0, 0];
                Control::Data(&self.scratch[..2.min(len)])
            }
            (0x00, 5) | (0x00, 1) | (0x00, 3) | (0x00, 10) => Control::Ack,
            (0x00, 11) => Control::Ack,
            (0x20, 0xfe) => {
                self.scratch[0] = 0; // max LUN
                Control::Data(&self.scratch[..1.min(len)])
            }
            (0x20, 0xff) => {
                self.reset();
                Control::Ack
            }
            _ => Control::Stall,
        }
    }

    /// The card was removed / re-inserted: report "medium not present" until `media_changed(false)`.
    pub fn set_removed(&mut self, removed: bool) {
        self.removed = removed;
    }

    fn fail(&mut self, key: u8, asc: u8, ascq: u8) {
        self.sense = [key, asc, ascq];
        self.status = 1;
    }

    fn small(&mut self, data: &[u8], alloc: usize) {
        let n = data.len().min(alloc).min(self.small.len());
        self.small[..n].copy_from_slice(&data[..n]);
        self.small_len = n;
        self.small_pos = 0;
        self.st = St::SmallIn;
    }

    /// Bulk-OUT packet from the host (a CBW or data for WRITE).
    pub fn on_out<S: BlockStore>(&mut self, store: &mut S, data: &[u8]) {
        match self.st {
            St::Idle => {
                if data.len() == 31 {
                    self.cbw(store, data);
                }
            }
            St::BlocksOut => {
                for &b in data {
                    if self.left == 0 {
                        break;
                    }
                    self.buf[self.pos] = b;
                    self.pos += 1;
                    if self.pos == BLOCK {
                        self.pos = 0;
                        if self.status == 0 && !store.write_block(self.lba, &self.buf) {
                            self.fail(3, 0x0c, 0); // medium error / write error
                        }
                        self.lba += 1;
                        self.left -= 1;
                        self.residue = self.residue.saturating_sub(BLOCK as u32);
                    }
                }
                if self.left == 0 {
                    self.st = St::Csw;
                }
            }
            _ => {}
        }
    }

    fn cbw<S: BlockStore>(&mut self, store: &mut S, d: &[u8]) {
        let rd = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
        if rd(0) != CBW_SIG {
            return;
        }
        self.tag = rd(4);
        self.host_len = rd(8);
        let dir_in = d[12] & 0x80 != 0;
        let cb = &d[15..31];
        self.status = 0;
        self.residue = self.host_len;
        let alloc = cb[4] as usize;
        let n_blocks = store.block_count();
        if self.removed && !matches!(cb[0], 0x03 | 0x12) {
            self.fail(2, 0x3a, 0); // not ready, medium not present
            self.st = St::Csw;
            return;
        }
        match cb[0] {
            0x1b => {
                // byte 4: bit 1 = load/eject, bit 0 = start; eject = LoEj set, Start clear
                if cb[4] & 3 == 2 {
                    self.ejected = true;
                }
                self.st = St::Csw
            }
            0x00 | 0x1e | 0x2f => self.st = St::Csw,
            0x03 => {
                let s = self.sense;
                let mut r = [0u8; 18];
                r[0] = 0x70;
                r[2] = s[0];
                r[7] = 10;
                r[12] = s[1];
                r[13] = s[2];
                self.sense = [0; 3];
                self.small(&r, self.host_len as usize);
            }
            0x12 => {
                let mut r = [0u8; 36];
                r[1] = 0x80; // removable
                r[2] = 2;
                r[3] = 2;
                r[4] = 31;
                r[8..16].copy_from_slice(b"SC6531E ");
                r[16..32].copy_from_slice(b"SD card         ");
                r[32..36].copy_from_slice(b"0.1 ");
                self.small(&r, alloc.min(self.host_len as usize));
            }
            0x1a => {
                let wp = if store.writable() { 0 } else { 0x80 };
                self.small(&[3, 0, wp, 0], alloc.min(self.host_len as usize));
            }
            0x25 => {
                let last = n_blocks.saturating_sub(1).to_be_bytes();
                let bl = (BLOCK as u32).to_be_bytes();
                self.small(&[last[0], last[1], last[2], last[3], bl[0], bl[1], bl[2], bl[3]], self.host_len as usize);
            }
            0x23 => {
                let c = n_blocks.to_be_bytes();
                self.small(&[0, 0, 0, 8, c[0], c[1], c[2], c[3], 2, 0, 2, 0], self.host_len as usize);
            }
            0x28 | 0x2a => {
                let lba = u32::from_be_bytes([cb[2], cb[3], cb[4], cb[5]]);
                let cnt = u16::from_be_bytes([cb[7], cb[8]]) as u32;
                let writing = cb[0] == 0x2a;
                if lba.checked_add(cnt).is_none_or(|e| e > n_blocks) {
                    self.fail(5, 0x21, 0); // illegal request, LBA out of range
                    self.st = St::Csw;
                } else if writing && !store.writable() {
                    self.fail(7, 0x27, 0); // data protect
                    self.st = if dir_in || self.host_len == 0 { St::Csw } else { St::BlocksOut };
                    if self.st == St::BlocksOut {
                        self.lba = lba;
                        self.left = self.host_len.div_ceil(BLOCK as u32);
                        self.pos = 0;
                    }
                } else if cnt == 0 {
                    self.st = St::Csw;
                } else {
                    self.lba = lba;
                    self.left = cnt;
                    self.pos = if writing { 0 } else { BLOCK }; // BLOCK = "load before sending"
                    self.st = if writing { St::BlocksOut } else { St::BlocksIn };
                }
            }
            _ => {
                self.fail(5, 0x20, 0); // illegal request, invalid opcode
                self.st = St::Csw;
            }
        }
    }

    /// Next bulk-IN packet to send, if any. Returns the length written into `out` (<= PKT).
    pub fn next_in<S: BlockStore>(&mut self, store: &mut S, out: &mut [u8; PKT]) -> Option<usize> {
        match self.st {
            St::Idle | St::BlocksOut => None,
            St::SmallIn => {
                let n = (self.small_len - self.small_pos).min(PKT);
                out[..n].copy_from_slice(&self.small[self.small_pos..self.small_pos + n]);
                self.small_pos += n;
                self.residue = self.residue.saturating_sub(n as u32);
                if self.small_pos == self.small_len {
                    self.st = St::Csw;
                }
                Some(n)
            }
            St::BlocksIn => {
                if self.pos == BLOCK {
                    if self.status == 0 && !store.read_block(self.lba, &mut self.buf) {
                        self.fail(3, 0x11, 0); // unrecovered read error
                    }
                    if self.status != 0 {
                        self.st = St::Csw;
                        return self.next_in(store, out);
                    }
                    self.pos = 0;
                }
                let n = PKT.min(BLOCK - self.pos);
                out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                self.residue = self.residue.saturating_sub(n as u32);
                if self.pos == BLOCK {
                    self.lba += 1;
                    self.left -= 1;
                    if self.left == 0 {
                        self.st = St::Csw;
                    }
                }
                Some(n)
            }
            St::Csw => {
                out[0..4].copy_from_slice(&CSW_SIG.to_le_bytes());
                out[4..8].copy_from_slice(&self.tag.to_le_bytes());
                out[8..12].copy_from_slice(&self.residue.to_le_bytes());
                out[12] = self.status;
                self.st = St::Idle;
                Some(13)
            }
        }
    }

    /// True while a command is being processed (useful for "do not touch the card" logic).
    pub fn busy(&self) -> bool {
        self.st != St::Idle
    }
}
