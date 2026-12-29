//! The flash for the installer's writer: everything below what belongs to the phone itself (its radio calibration, IMEI, settings, files).
//!
//! That line is not taken on trust: at it must stand the vendor's chain of records, as on every phone looked at (E281, Sigma X-style 281):
//! a word, then `id, length, data` with the data padded to 4. The controller is checked against words behind the line, which never change.
use super::*;

/// Block protection bits of the status register: with one set, the chip quietly does not write there. The vendor sets `0x38`, the lower 2 MiB
/// (W25Q32FV datasheet, 7.1.15).
const PROTECTED: u8 = 0x7c;
/// The status register itself is locked by the WP pin.
const LOCKED: u8 = 0x80;
/// The phones looked at have 60.
const RECORDS: usize = 40;
const IDS: [u16; 3] = [1, 2, 5]; // two of the radio, the IMEI

pub struct Whole {
    line: usize,
}

fn half(at: usize) -> u16 {
    // SAFETY: the flash is mapped from address 0; callers stay below its end.
    unsafe { core::ptr::read_volatile(at as *const u16) }
}

/// Whether a chain of records with the ones that matter begins at `at`.
fn records(at: usize, end: usize) -> bool {
    let (mut o, mut n, mut seen) = (at + 4, 0, 0);
    while o + 4 <= end {
        let (id, len) = (half(o), half(o + 2) as usize);
        if id == 0xffff || len == 0 {
            break;
        }
        seen |= IDS.iter().position(|i| *i == id).map_or(0, |i| 1 << i);
        (o, n) = (o + 4 + len.next_multiple_of(4), n + 1);
    }
    n >= RECORDS && seen == 7 && o < end
}

impl Whole {
    /// `line`: the first byte that is the phone's own. Nothing is written. Gives the chip's id and status too.
    pub fn new(line: usize, size: usize) -> (u32, u8, core::result::Result<Self, &'static str>) {
        if size != 4 << 20 || line % SECTOR != 0 || !(0x20_0000..size).contains(&line) || !records(line, size) {
            return (0, 0, Err("no records there"));
        }
        let w = Whole { line };
        let (id, status, r) = w.session(|| Ok(()));
        (id, status, r.and(if status & LOCKED != 0 { Err("write protected") } else { Ok(w) }))
    }
    fn session(&self, f: impl FnOnce() -> Result<()>) -> (u32, u8, Result<()>) {
        crate::irq::masked(|| session_at([0, 4, 0x20, 0x104].map(|o| self.line + o), f))
    }
    /// Take the protection off until the power goes: the volatile copy of the bits is written (50h before 01h, datasheet 8.2.2 and 8.2.5), the
    /// lasting one stays as the vendor left it and comes back by itself.
    fn open() -> Result<()> {
        let was = read_status()?;
        if was & PROTECTED == 0 {
            return Ok(());
        }
        begin(0x50);
        run()?;
        begin(0x01);
        wr(CMD + 4, (was & !(PROTECTED | WIP | WEL)) as u32);
        part(1, 1, false, false);
        run()?;
        wait_idle(1000)?;
        if read_status()? & PROTECTED != 0 { Err("write protected") } else { Ok(()) }
    }
    /// Make a sector be `data`; only if it is not already. True = it was written. What it holds then was read back.
    pub fn sector(&self, at: usize, data: &[u8; SECTOR]) -> core::result::Result<bool, &'static str> {
        if at % SECTOR != 0 || at >= self.line {
            return Err("not ours to write");
        }
        // without this word the boot ROM would not start the flash
        if at == 0 && data[0x20..0x24] != 0x3635_3632u32.to_le_bytes() {
            return Err("no start");
        }
        let same = || data.chunks_exact(4).enumerate().all(|(i, w)| mapped(at + i * 4) == *w);
        if same() {
            return Ok(false);
        }
        self.session(|| {
            Self::open()?;
            write_enable()?;
            begin(0x20);
            address(at);
            run()?;
            wait_idle(3000)?;
            for (i, page) in data.chunks(256).enumerate() {
                if page.iter().any(|b| *b != 0xff) {
                    program_at(at + i * 256, page)?;
                }
            }
            Ok(())
        }).2?;
        if same() { Ok(true) } else { Err("reads back wrong") }
    }
}
