//! Writing to the SPI NOR flash the firmware boots from, for the OS's saved records.
//!
//! The serial-flash controller sequences are those of the hardware-proven fpdoom project (`sfc.c`, Unlicense). While a
//! command is running the flash is not memory-mapped, so this only works when the firmware executes from its copy in
//! RAM (`in_ram`); it refuses otherwise. Interrupts are masked for the whole session, so nothing else can run meanwhile.
//!
//! Everything else on the chip (bootloader, this firmware, calibration, the stock user disk) must never change, so:
//! * erase and program take offsets into [`REGION`] and reject anything outside it;
//! * before every operation the chip must identify as a 4 MiB part and return, over the command interface, the same
//!   bytes that the memory mapping shows. A controller or chip that behaves unexpectedly fails this first;
//! * the status register (write protection) is only read.
use crate::cpu;
use crate::hw::{millis, rd, set, wr};
use sc_hal::records::{Nor, SECTOR, SIZE};
use sc_hal::{Error, FlashProbe};

#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
pub mod speed;
#[cfg(not(any(feature = "adcfind", feature = "camhook")))]
mod early;
#[cfg(feature = "installer-write")]
pub mod whole;

/// Flash offset of the records. Inside the stock resource area, which nothing reads once this OS has replaced the
/// stock firmware; below the calibration data at 0x3a8000 and the stock user disk.
pub const REGION: usize = 0x39_0000;
const _: () = assert!(REGION % SECTOR == 0 && REGION + SIZE <= 0x3a_0000);

/// Whether this code can go on while the flash cannot be read.
fn in_ram() -> bool {
    // the hooks run from a copy of the fourth megabyte, shown at its own address
    #[cfg(any(feature = "adcfind", feature = "camhook"))]
    return cpu::runs_from(0x0030_0000, 0x0430_0000);
    #[cfg(not(any(feature = "adcfind", feature = "camhook")))]
    cpu::in_ram(run as *const () as usize)
}

const SFC: usize = 0x20a0_0000;
const CMD_SET: usize = SFC;
const SOFT_REQ: usize = SFC + 0x04;
const TBUF_CLR: usize = SFC + 0x08;
const INT_CLR: usize = SFC + 0x0c;
const STATUS: usize = SFC + 0x10;
const CMD: usize = SFC + 0x40;
const TYPE: usize = SFC + 0x70;
/// The stock firmware zeroes this before every command and leaves it at 0.
const AUX: usize = SFC + 0x20;
const CLOCK: usize = SFC + 0x1c;
const IEN: usize = SFC + 0x204;

const WIP: u8 = 1;
const WEL: u8 = 2;

/// One transfer of `n` (1..=4) bytes through command buffer `slot`.
fn part(slot: usize, n: usize, read: bool, msb_first: bool) {
    let info = 1 | (n as u32 - 1) << 3 | (read as u32) << 5 | (msb_first as u32) << 7;
    set(TYPE + slot / 4 * 4, info << (slot % 4 * 8));
}

fn begin(opcode: u8) {
    wr(TBUF_CLR, 1);
    wr(AUX, 0);
    for i in 0..3 {
        wr(TYPE + i * 4, 0);
    }
    wr(CMD_SET, wr_mode(rd(CMD_SET)));
    wr(CMD, opcode as u32);
    part(0, 1, false, false);
}

fn wr_mode(v: u32) -> u32 {
    v & !0x1f
}

fn address(addr: usize) {
    wr(CMD + 4, addr as u32);
    part(1, 3, false, true);
}

type Result<T> = core::result::Result<T, &'static str>;

fn run() -> Result<()> {
    wr(INT_CLR, 1);
    set(SOFT_REQ, 1);
    let t = millis();
    while rd(STATUS) & 1 == 0 {
        if millis().wrapping_sub(t) > 200 {
            return Err("controller timeout");
        }
    }
    Ok(())
}

fn read_id() -> Result<u32> {
    wr(CMD + 28, 0);
    begin(0x9f);
    part(7, 3, true, false);
    run()?;
    Ok(rd(CMD + 28) >> 8)
}

fn read_status() -> Result<u8> {
    wr(CMD + 28, 0);
    begin(0x05);
    part(7, 1, true, false);
    run()?;
    Ok((rd(CMD + 28) >> 24) as u8)
}

fn read_word(addr: usize) -> Result<[u8; 4]> {
    wr(CMD + 28, 0);
    begin(0x03);
    address(addr);
    part(7, 4, true, false);
    run()?;
    Ok(rd(CMD + 28).to_be_bytes())
}

fn wait_idle(timeout_ms: u32) -> Result<()> {
    let t = millis();
    while read_status()? & WIP != 0 {
        if millis().wrapping_sub(t) > timeout_ms {
            return Err("chip stays busy");
        }
    }
    Ok(())
}

fn write_enable() -> Result<()> {
    begin(0x06);
    run()?;
    if read_status()? & WEL == 0 {
        return Err("write enable refused");
    }
    Ok(())
}

fn mapped(addr: usize) -> [u8; 4] {
    // SAFETY: the flash is identity-mapped from address 0.
    unsafe { core::ptr::read_volatile(addr as *const u32) }.to_le_bytes()
}

/// Addresses used to check that commands reach the same chip the mapping shows: the first sector, which is there on every phone, with the
/// vendor's start or our own. It is not remapped and never changes while we run.
const SAMPLES: [usize; 4] = [0x0, 0x4, 0x20, 0x24];

/// Run `f` with the controller in command mode, after the safety checks, and put the controller back the way it was.
/// Returns the JEDEC id and status register as first read, and the outcome.
fn session(f: impl FnOnce() -> Result<()>) -> (u32, u8, Result<()>) {
    // flash cannot be read meanwhile, and a handler may need it
    crate::irq::masked(|| session_masked(f))
}

fn session_masked(f: impl FnOnce() -> Result<()>) -> (u32, u8, Result<()>) {
    if !in_ram() {
        return (0, 0, Err("not running from RAM"));
    }
    session_at(SAMPLES, f)
}

/// `samples`: words that do not change meanwhile. The caller runs from RAM with interrupts off.
fn session_at(samples: [usize; 4], f: impl FnOnce() -> Result<()>) -> (u32, u8, Result<()>) {
    let expect = samples.map(mapped);
    let saved_cmd_set = rd(CMD_SET);
    let saved_ien = rd(IEN);
    let saved_aux = rd(AUX);
    let saved_clock = rd(CLOCK);
    let mut saved_cmd = [0; 12];
    let mut saved_type = [0; 3];
    for (i, v) in saved_cmd.iter_mut().enumerate() {
        *v = rd(CMD + i * 4);
    }
    for (i, v) in saved_type.iter_mut().enumerate() {
        *v = rd(TYPE + i * 4);
    }

    set(IEN, 3);
    #[cfg(not(any(feature = "adcfind", feature = "camhook", feature = "installer-write")))]
    speed::pause();
    let (mut id, mut status) = (0, 0);
    let mut result = (|| {
        id = read_id()?;
        if id & 0xff != 0x16 || matches!(id >> 16, 0 | 0xff) {
            return Err("unknown chip id");
        }
        status = read_status()?;
        wait_idle(1000)?;
        for (&addr, want) in samples.iter().zip(&expect) {
            if read_word(addr)? != *want {
                return Err("read check failed");
            }
        }
        f()
    })();
    // never hand the chip back to the memory mapping in the middle of an erase or program
    if let Err(e) = wait_idle(3000) {
        result = result.and(Err(e));
    }
    #[cfg(not(any(feature = "adcfind", feature = "camhook", feature = "installer-write")))]
    speed::resume();

    wr(TBUF_CLR, 1);
    for (i, v) in saved_cmd.iter().enumerate() {
        wr(CMD + i * 4, *v);
    }
    for (i, v) in saved_type.iter().enumerate() {
        wr(TYPE + i * 4, *v);
    }
    wr(AUX, saved_aux);
    wr(CLOCK, saved_clock);
    wr(CMD_SET, saved_cmd_set);
    wr(INT_CLR, 1);
    wr(IEN, saved_ien);
    #[cfg(not(feature = "installer-write"))] // that one runs with the caches and the MMU off
    cpu::invalidate_caches();
    if samples.map(mapped) != expect {
        #[cfg(not(any(feature = "adcfind", feature = "camhook", feature = "installer-write")))]
        speed::give_up();
        if samples.map(mapped) != expect {
            result = result.and(Err("mapping not restored"));
        }
    }
    (id, status, result)
}

/// Identify the chip and run all the checks that precede a write, without writing.
pub fn probe() -> FlashProbe {
    let (id, status, result) = session(|| Ok(()));
    FlashProbe { id, status, problem: result.err() }
}

/// Store a diagnostic capture in its own sector, next to the records.
#[cfg(feature = "adc-capture")]
pub fn save_capture(data: &[u8]) -> bool {
    const AT: usize = crate::board::CAPTURE_AT;
    const _: () = assert!(AT % SECTOR == 0 && AT >= REGION && AT + SECTOR <= REGION + SIZE && crate::board::BYTES <= SECTOR);
    let (_, _, result) = session(|| {
        write_enable()?;
        begin(0x20);
        address(AT);
        run()?;
        wait_idle(3000)?;
        program_at(AT, data)
    });
    result.is_ok()
}

/// The vendor firmware puts Winbond chips into QPI mode, where they only take commands on four lines. Bring the chip
/// back to plain SPI and point the memory mapping at it. For the `adcfind` and `camhook` hooks, which never return to the
/// vendor.
#[cfg(any(feature = "adcfind", feature = "camhook"))]
pub fn leave_qpi() {
    if !in_ram() {
        return;
    }
    set(IEN, 3);
    // exit QPI, sent on four lines; twice, in case the first one only ends a continuous read
    for _ in 0..2 {
        begin(0xff);
        wr(TYPE, 0x05);
        let _ = run();
    }
    // then a software reset, on one line, as the vendor's own init does
    for opcode in [0x66, 0x99] {
        begin(opcode);
        let _ = run();
    }
    crate::hw::delay_ms(2);
    // memory-mapped reads: command 0x03 and a 3-byte address, the vendor's own setting before it enables QPI
    wr(TBUF_CLR, 1);
    for i in 0..3 {
        wr(TYPE + i * 4, 0);
    }
    wr(CMD_SET, 1);
    wr(CMD, 0x03);
    wr(TYPE, 0x9101);
    wr(SFC + 0x1c, 2);
    wr(INT_CLR, 1);
    cpu::invalidate_caches();
}

/// Program erased bytes of the `adcfind` hook's log sector.
#[cfg(feature = "adcfind")]
pub fn log_program(offset: usize, data: &[u8]) -> bool {
    if offset + data.len() > SECTOR {
        return false;
    }
    session(|| program_at(crate::board::LOG_AT + offset, data)).2.is_ok()
}

/// Write the camera record to its own sector of the stock image's free gap (`camrec::FLASH_AT`), erasing it first unless
/// it is still blank. Only that one sector can be touched.
#[cfg(feature = "camhook")]
pub fn camhook_program(data: &[u8]) -> bool {
    const AT: usize = crate::camrec::FLASH_AT;
    const _: () = assert!(AT % SECTOR == 0 && AT + SECTOR <= 0x3a_8000 && AT >= 0x3a_38a0);
    if data.len() > SECTOR {
        return false;
    }
    let blank = (0..SECTOR / 4).all(|i| rd(AT + i * 4) == 0xffff_ffff);
    session(|| {
        if !blank {
            write_enable()?;
            begin(0x20);
            address(AT);
            run()?;
            wait_idle(3000)?;
        }
        program_at(AT, data)
    })
    .2
    .is_ok()
}

fn program_at(mut addr: usize, mut data: &[u8]) -> Result<()> {
    while !data.is_empty() {
        // at most 32 bytes per command, never across a 256-byte page
        let n = data.len().min(32).min(256 - addr % 256);
        write_enable()?;
        begin(0x02);
        address(addr);
        for (i, chunk) in data[..n].chunks(4).enumerate() {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            wr(CMD + (2 + i) * 4, u32::from_le_bytes(word));
            part(2 + i, chunk.len(), false, false);
        }
        run()?;
        wait_idle(1000)?;
        addr += n;
        data = &data[n..];
    }
    Ok(())
}

/// The reserved records area.
pub struct Records;

impl Nor for Records {
    fn read(&mut self, offset: usize, buf: &mut [u8]) {
        assert!(offset + buf.len() <= SIZE);
        for (i, b) in buf.iter_mut().enumerate() {
            // SAFETY: inside the identity-mapped flash.
            *b = unsafe { core::ptr::read_volatile((REGION + offset + i) as *const u8) };
        }
    }

    fn erase(&mut self, offset: usize) -> core::result::Result<(), Error> {
        // a trial leaves the flash alone
        if cpu::trial() || offset % SECTOR != 0 || offset >= SIZE {
            return Err(Error::Unsupported);
        }
        let (_, _, result) = session(|| {
            write_enable()?;
            begin(0x20);
            address(REGION + offset);
            run()?;
            wait_idle(3000)
        });
        result.map_err(|_| Error::Io)
    }

    fn program(&mut self, offset: usize, data: &[u8]) -> core::result::Result<(), Error> {
        if cpu::trial() || offset > SIZE || data.len() > SIZE - offset {
            return Err(Error::Unsupported);
        }
        if data.is_empty() {
            return Ok(());
        }
        let (_, _, result) = session(|| program_at(REGION + offset, data));
        result.map_err(|_| Error::Io)
    }
}
