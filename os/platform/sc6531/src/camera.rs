//! Camera bring-up, first stage: do exactly what the stock firmware does to identify its sensor, then see what answers.
//!
//! Sequence traced from the stock image running in the emulator (`emu/sc6531`, flash.bin, boot, t = 9.35 s; docs/CAMERA.md):
//!
//! 1. Pads are left as the stock boot pinmap sets them: CCIRMCK `0x8c00_0124` = 0x2008 (function 0, the clock output driven by
//!    the chip, not GPIO), SCL0 `…0134` = 0x2002, SDA0 `…0138` = 0x2014 (function 1), CCIRPD0 `…0130` = 0x2074. No pull-ups
//!    (they are on the board). The reset/power-down pins are not driven by GPIO at all.
//! 2. I2C0 (`0x8600_0000`): `+0x10` = 1 (reset), `+0x18` = 0, CONTROL = 0x1001 then 0x1801, `+8` = 0x004a_0032 (dividers),
//!    `+0xc` = 0, CONTROL = 0x1819 (enable; we leave the interrupt enable off), COMMAND = 1 (clear the interrupt). The module
//!    is reset and configured again before every transfer.
//! 3. Supplies (analog die, via ADI): CAMA REG1 `0x8200_143c` = 0xa0 (2.8 V) then REG0 `…1438` = 0 (on); CAMD REG1 `…1488` =
//!    0x3c then REG0 `…1484` = 0 (on).
//! 4. Master clock: `0x8d20_0038`: clear bits 2:0, set the source (2), clear bits 10:8, set the divider (1); then GLB
//!    `0x8b00_0040` bit 12 = clock output enable.
//! 5. Identify: write 0xdc (8-bit, BF30A2), register 0xfc, STOP; START, 0xdd, read with NACK and STOP; the same for 0xfd.
//!    The stock loop tries each sensor in turn, powering the supplies off and on (about 100 ms apart) between them.
//!
//! Only the identification probe is read-only. Preview uses the experimental DCAM path below.
use crate::board::gpio_out;
use crate::hw::{adi_read, adi_write, adi_write_or, delay_ms, millis, rd, wr};
use crate::bf30a2::{BF30A2_INIT, BF30A2_MODE, BF30A2_PREVIEW};
use sc_hal::camera::{BusDevice, CameraProbe, CaptureProbe, ID_REGS, SRC_H, TEST_H, TEST_W};

const LDO_CAMA_REG0: u32 = 0x8200_1438;
const LDO_CAMA_REG1: u32 = 0x8200_143c;
const LDO_CAMD_REG0: u32 = 0x8200_1484;
const LDO_CAMD_REG1: u32 = 0x8200_1488;

const MCLK_CFG: usize = 0x8d20_0038;
const GLB_CLK_EN: usize = 0x8b00_0040;
const MCLK_EN_BIT: u32 = 1 << 12;

const I2C0: usize = 0x8600_0000;
const CTRL: usize = I2C0;
const CMD: usize = I2C0 + 4;
const DIV0: usize = I2C0 + 8;
const DIV1: usize = I2C0 + 0xc;
const RST: usize = I2C0 + 0x10;
const CMD_BUF_CTRL: usize = I2C0 + 0x18;
const APB_EB: usize = 0x8b00_00a8;
const APB_EB_SET: usize = 0x8b00_10a8;
const APB_EB_CLR: usize = 0x8b00_20a8;

const START: u32 = 0x20;
const STOP: u32 = 0x10;
const READ: u32 = 0x08;
const WRITE: u32 = 0x04;
const NACK: u32 = 0x02;
const INT_ACK: u32 = 0x01;

fn wait(ms: u32, mut f: impl FnMut() -> bool) -> bool {
    let t = millis();
    loop {
        if f() {
            return true;
        }
        if millis().wrapping_sub(t) > ms {
            return false;
        }
    }
}

fn revision_ok() -> bool {
    rd(CTRL) >> 16 == 0x0700
}

/// The I2C0 block answers once its clock is on (it already is after boot on the E281). Returns how: 254 = already on,
/// 255 = not at all, else the APB enable bit that did it.
fn bus_clock_on() -> u8 {
    if revision_ok() {
        return 254;
    }
    let before = rd(APB_EB);
    for bit in 0..32u32 {
        if before & (1 << bit) != 0 {
            continue;
        }
        wr(APB_EB_SET, 1 << bit);
        delay_ms(1);
        if revision_ok() {
            return bit as u8;
        }
        wr(APB_EB_CLR, 1 << bit);
    }
    255
}

/// Reset and configure the controller the way the stock driver does before a transfer.
fn bus_init() {
    wr(RST, 1);
    wr(CMD_BUF_CTRL, 0);
    wr(CTRL, 0x0001);
    wr(CTRL, 0x1001);
    wr(CTRL, 0x1801);
    wr(DIV0, 0x004a_0032);
    wr(DIV1, 0);
    wr(CTRL, 0x1811); // enable (stock also sets bit 3, the interrupt enable)
    wr(CMD, INT_ACK);
}

fn bus_off() {
    wr(CTRL, rd(CTRL) & !0x10);
}

/// One I2C command, as the stock driver runs it: wait until the controller is idle (COMMAND bit 7 clear), write the command,
/// wait for the interrupt flag (CONTROL bit 0), wait for idle again, read the result, then set the acknowledge bit (COMMAND |= 1).
/// Returns (acknowledged, received byte).
fn cmd(data: u8, flags: u32) -> Option<(bool, u8)> {
    if !wait(3, || rd(CMD) & 0x80 == 0) {
        return None;
    }
    wr(CMD, (data as u32) << 8 | flags);
    if !wait(3, || rd(CTRL) & 1 != 0) || !wait(3, || rd(CMD) & 0x80 == 0) {
        return None;
    }
    let c = rd(CMD);
    wr(CMD, c | INT_ACK);
    Some((c & 0x40 == 0, (c >> 8) as u8))
}

/// Address only: does a device at 7-bit `addr` answer? One command per step, as the stock driver does.
fn ping(addr: u8) -> Option<bool> {
    cmd(0, START)?;
    let r = cmd(addr << 1, WRITE);
    let _ = cmd(0, STOP);
    r.map(|(ack, _)| ack)
}

/// Read one register: START, addr+W, reg, STOP, START, addr+R, READ with NACK, STOP (each its own command).
fn read_reg(addr: u8, reg: u8) -> Option<u8> {
    let mut v = None;
    let ok = (|| {
        cmd(0, START)?;
        if !cmd(addr << 1, WRITE)?.0 {
            return None;
        }
        if !cmd(reg, WRITE)?.0 {
            return None;
        }
        cmd(0, STOP)?;
        cmd(0, START)?;
        if !cmd(addr << 1 | 1, WRITE)?.0 {
            return None;
        }
        v = Some(cmd(0, READ | NACK)?.1);
        Some(())
    })();
    let _ = cmd(0, STOP);
    ok.and(v)
}

/// Sensor power-down and reset lines (E-012): GPIO_52 = CAM_PD (ball A6, active high), GPIO_53 = sensor reset (ball B6,
/// active low). The stock boot makes both outputs with PD = 1, RST = 0 (emulator, 0.068 s, pc 0x31316), and before the
/// preview runs: RST 1, 20 ms RST 0, 20 ms RST 1, 100 ms PD 1, 10 ms PD 0 (20.0428..20.1931 s), then the sensor table.
/// The pad register 0x8c00_0128 stays as the boot left it, like in the stock: after a switch to GPIO there the whole flash
/// reads as ffffffff until the next reset.
const CAM_PD: usize = 52;
const CAM_RST: usize = 53;

fn sensor_pins_on() {
    gpio_out(CAM_PD, false);
    gpio_out(CAM_RST, true);
    delay_ms(20);
    gpio_out(CAM_RST, false);
    delay_ms(20);
    gpio_out(CAM_RST, true);
    delay_ms(100);
    gpio_out(CAM_PD, true);
    delay_ms(10);
    gpio_out(CAM_PD, false);
}

/// The stock idle state: powered down and in reset.
fn sensor_pins_off() {
    gpio_out(CAM_PD, true);
    gpio_out(CAM_RST, false);
}

fn power(on: bool) {
    if on {
        adi_write(LDO_CAMA_REG1, 0xa0);
        adi_write(LDO_CAMA_REG0, 0);
        adi_write(LDO_CAMD_REG1, 0x3c);
        adi_write(LDO_CAMD_REG0, 0);
    } else {
        adi_write_or(LDO_CAMD_REG0, 1);
        adi_write_or(LDO_CAMA_REG0, 1);
    }
}

pub fn powered() -> bool {
    adi_read(LDO_CAMA_REG0) & 1 == 0 && adi_read(LDO_CAMD_REG0) & 1 == 0
}

/// Start the sensor master clock from the chip's clock tree: source 2, divider 1 (what the stock identify uses).
fn mclk(on: bool) -> u32 {
    let old = rd(MCLK_CFG);
    if on {
        let mut v = rd(MCLK_CFG) & !7;
        wr(MCLK_CFG, v);
        v |= 2;
        wr(MCLK_CFG, v);
        v &= !0x700;
        wr(MCLK_CFG, v);
        v |= 1 << 8;
        wr(MCLK_CFG, v);
        wr(GLB_CLK_EN, rd(GLB_CLK_EN) | MCLK_EN_BIT);
    } else {
        wr(GLB_CLK_EN, rd(GLB_CLK_EN) & !MCLK_EN_BIT);
    }
    old
}

/// Ping every address, read the ID registers of the first four that answer.
fn scan(p: &mut CameraProbe) {
    let mut found = 0;
    let mut stalls = 0;
    for addr in 0x08u8..0x78 {
        if found >= p.devices.len() || stalls >= 6 {
            break; // enough found, or the bus is stuck
        }
        bus_init();
        match ping(addr) {
            None => stalls += 1,
            Some(false) => stalls = 0,
            Some(true) => {
                stalls = 0;
                let mut d = BusDevice { addr, ..BusDevice::default() };
                for (i, &reg) in ID_REGS.iter().enumerate() {
                    bus_init();
                    if let Some(v) = read_reg(addr, reg) {
                        d.id[i] = v;
                        d.ok |= 1 << i;
                    }
                }
                p.devices[found] = d;
                found += 1;
            }
        }
    }
    p.n_devices = found as u8;
}

/// Power up, clock, scan the bus, read the ID registers of whatever answers, power down. `step(n)` is called after each part.
pub fn probe(_stage: u8, step: &mut dyn FnMut(u8)) -> CameraProbe {
    let mut p = CameraProbe { supported: true, bus_clock: 255, fn_hit: 255, ..CameraProbe::default() };
    step(0);
    p.bus_clock = bus_clock_on();
    step(1);
    if p.bus_clock != 255 {
        p.ctrl[0] = rd(CTRL);
        power(true);
        p.powered = powered();
        step(2);
        let old = mclk(true);
        p.mclk_toggles = old; // the clock configuration register as found
        delay_ms(20);
        p.released = true;
        step(3);
        bus_init();
        p.ctrl[1] = rd(CTRL);
        p.lines = ((p.ctrl[1] >> 5) & 1) as u8 | ((p.ctrl[1] >> 5) & 2) as u8; // bit 5 = SCL, bit 6 = SDA
        p.bus_ok = true;
        step(4);
        scan(&mut p);
        step(5);
        bus_off();
        mclk(false);
        wr(MCLK_CFG, old);
        power(false);
        step(6);
    }
    p
}

// ------------------------------------------------------------------------------------------------ one test frame

const DCAM: usize = 0x2020_0000;
const GLB_SOFT_RST_SET: usize = 0x8b00_1068;
const GLB_SOFT_RST_CLR: usize = 0x8b00_2068;
const DCAM_RST_BIT: u32 = 1 << 18;
const MCLK_AUX: usize = 0x8d20_0040;

/// DMA target: Y plane (320 x 240) then the interleaved Cb/Cr plane (same size), 32-byte aligned for the cache maintenance.
#[repr(C, align(32))]
struct FrameBuf([u8; TEST_W * TEST_H * 2 + 64]);
static mut FRAME: FrameBuf = FrameBuf([0; TEST_W * TEST_H * 2 + 64]);

/// The picture buffer for another use of `len` bytes, while no camera is open.
#[cfg(feature = "https")]
pub(crate) fn spare(len: usize) -> *mut u8 {
    assert!(len <= size_of::<FrameBuf>());
    (&raw mut FRAME).cast()
}

pub fn test_frame() -> &'static [u8] {
    // SAFETY: only read after the capture has finished and the DMA is stopped.
    unsafe { core::slice::from_raw_parts(core::ptr::addr_of!(FRAME) as *const u8, TEST_W * TEST_H) }
}

fn mclk_config(div: u32) {
    let mut v = rd(MCLK_CFG) & !7;
    wr(MCLK_CFG, v);
    v |= 2;
    wr(MCLK_CFG, v);
    v &= !0x700;
    wr(MCLK_CFG, v);
    v |= div << 8;
    wr(MCLK_CFG, v);
    wr(GLB_CLK_EN, rd(GLB_CLK_EN) | MCLK_EN_BIT);
}

fn sensor_write(reg: u8, val: u8) -> bool {
    bus_init();
    let ok = (|| {
        cmd(0, START)?;
        if !cmd(0xdc, WRITE)?.0 || !cmd(reg, WRITE)?.0 || !cmd(val, WRITE)?.0 {
            return None;
        }
        Some(())
    })()
    .is_some();
    let _ = cmd(0, STOP);
    ok
}

/// Send the stock Camera app's BF30A2 init and mode settings (E-013). Records read-back mismatches in `probe`.
fn configure_sensor(mut probe: Option<&mut CaptureProbe>) -> bool {
    wr(MCLK_AUX, 0);
    wr(MCLK_AUX, 3);
    for &(reg, val) in BF30A2_INIT.iter().chain(BF30A2_MODE.iter()) {
        if !sensor_write(reg, val) {
            return false;
        }
        if let Some(c) = probe.as_deref_mut() {
            let back = read_reg(0x6e, reg).unwrap_or(0xee);
            if back != val {
                if c.mismatches == 0 {
                    c.first_mismatch = [reg, val, back];
                }
                c.mismatches = c.mismatches.saturating_add(1);
            }
        }
    }
    true
}

/// The paged table traced from the stock Chip Test in the emulator (E-005); not what the Camera app sends.
#[allow(dead_code)]
fn configure_sensor_chiptest(mut probe: Option<&mut CaptureProbe>) -> bool {
    for (index, &(reg, val, wait_ms)) in BF30A2_PREVIEW.iter().enumerate() {
        if wait_ms > 0 {
            delay_ms(wait_ms as u32);
        }
        // Stock 20.246755 s, after the 30 ms pause before write 120.
        if index == 119 {
            debug_assert_eq!((reg, val, wait_ms), (0xfe, 1, 30));
            wr(MCLK_AUX, 0);
            wr(MCLK_AUX, 3);
        }
        if !sensor_write(reg, val) {
            return false;
        }
        if let Some(c) = probe.as_deref_mut() {
            if reg == 0xfe {
                continue;
            }
            let back = read_reg(0x6e, reg).unwrap_or(0xee);
            if back != val {
                if c.mismatches == 0 {
                    c.first_mismatch = [reg, val, back];
                }
                c.mismatches = c.mismatches.saturating_add(1);
            }
        }
    }
    true
}

const INTC1_MASKED: usize = 0x8000_1000; // channels 32..63, DCAM = 38 = bit 6
const INTC1_RAW: usize = 0x8000_1004;

/// Read-only sensor check after the table: all 256 registers twice, 300 ms apart. A running pipeline changes its
/// exposure and statistics registers. The first dump goes into the record. (The E-009 page tests wrote 0xfe and 0x30
/// and are gone: the Camera app's init has no pages.)
fn page_probe(c: &mut CaptureProbe) {
    let rd8 = |r: u8| read_reg(0x6e, r).unwrap_or(0xee);
    let first: [u8; 256] = core::array::from_fn(|r| rd8(r as u8));
    if RECORDS {
        unsafe { *core::ptr::addr_of_mut!(SENSOR_DUMP) = first };
    }
    delay_ms(300);
    for r in 0..=255u8 {
        let v = rd8(r);
        if v != first[r as usize] {
            if c.live_diff == 0 {
                c.live_first = [r, first[r as usize], v];
            }
            c.live_diff += 1;
        }
    }
}

/// The Camera frame record (camrec layout) plus the preview statistics, served by debug console opcode 8.
/// Only the debug console reads the records; without it they are not made.
const RECORDS: bool = cfg!(feature = "usb-debug");
pub const SNAP_WORDS: usize = crate::camrec::WORDS + STATS_WORDS + DUMP_WORDS;
/// DCAM registers 0x000..0x180 at the third good frame and at the first stall, then the 256 sensor registers at the
/// stall (4 per word, little-endian). Addresses 0xcd00_0000.. in the snapshot.
const DCAM_DUMP: usize = 96;
const DUMP_WORDS: usize = 2 * DCAM_DUMP + 64;
static mut DUMP: [u32; DUMP_WORDS] = [0; DUMP_WORDS];

fn dump() -> &'static mut [u32; DUMP_WORDS] {
    // SAFETY: single-threaded; the console only reads.
    unsafe { &mut *core::ptr::addr_of_mut!(DUMP) }
}

fn dump_dcam(slot: usize) {
    if !RECORDS {
        return;
    }
    for k in 0..DCAM_DUMP {
        dump()[slot * DCAM_DUMP + k] = rd(DCAM + 4 * k);
    }
}
static mut SNAP: [u32; crate::camrec::WORDS] = [0; crate::camrec::WORDS];
static mut SNAP_TAKEN: bool = false;
/// Sensor registers read right after the table (page 0 as left), for the record.
static mut SENSOR_DUMP: [u8; 256] = [0; 256];

fn record() -> &'static mut [u32; crate::camrec::WORDS] {
    // SAFETY: single-threaded; the console only reads it between frames.
    unsafe { &mut *core::ptr::addr_of_mut!(SNAP) }
}

fn take_snapshot() {
    if !RECORDS {
        return;
    }
    crate::camrec::collect_regs(&mut record()[crate::camrec::HEADER..crate::camrec::HEADER + crate::camrec::REG_WORDS]);
}

/// Word `i` of the last record as (address, value); None before the first Camera frame or past the end.
pub fn snapshot_word(i: u32) -> Option<(u32, u32)> {
    // SAFETY: plain reads of statics written only on the same thread.
    let i = i as usize;
    if i >= crate::camrec::WORDS {
        let k = i - crate::camrec::WORDS;
        if k >= STATS_WORDS {
            let d = k - STATS_WORDS;
            return dump().get(d).map(|&v| (0xcd00_0000 + 4 * d as u32, v));
        }
        return stats().get(k).map(|&v| (0xcc00_0000 + 4 * k as u32, v));
    }
    // Zeros until the first Camera frame test, so the preview statistics stay readable.
    let v = if unsafe { *core::ptr::addr_of!(SNAP_TAKEN) } { record()[i] } else { 0 };
    Some((crate::camrec::word_address(i), v))
}

/// All 256 sensor registers (page as currently selected); 0xee where a read fails. Initialises the I2C controller.
pub fn sensor_regs() -> [u8; 256] {
    bus_init();
    core::array::from_fn(|r| read_reg(0x6e, r as u8).unwrap_or(0xee))
}

fn dcam_rmw(off: usize, f: impl FnOnce(u32) -> u32) {
    wr(DCAM + off, f(rd(DCAM + off)));
}

/// The stock firmware's DCAM set-up for a 320x240 preview (trace of ps.bin 0x6b2xx..0x6afxx at 20.8 s), buffers ours.
fn dcam_start(y: u32, uv: u32) {
    wr(DCAM, 0);
    // state the stock firmware had from the JPEG engine when it ran this: 0x14, 0x60, 0x64
    wr(DCAM + 0x14, 0xffff);
    wr(DCAM + 0x60, 3);
    wr(DCAM + 0x64, 0x0004_b000);
    dcam_rmw(0, |v| v | 4);
    dcam_rmw(0x100, |v| v | 0x600);
    dcam_rmw(0x100, |v| v | 1);
    dcam_rmw(0x104, |v| v | 2);
    wr(DCAM + 0x124, 0x1df);
    wr(DCAM + 0x108, 0);
    wr(DCAM + 0x10c, 0x013f_01df);
    dcam_rmw(0x104, |v| v | 0x0040_0000);
    wr(DCAM + 0x110, 0);
    wr(DCAM + 0x0c, 0x0140_00f0);
    wr(DCAM + 0x134, 0);
    wr(DCAM + 0x138, 0x0140_00f0);
    wr(DCAM + 0x10, 0x0140_00f0);
    wr(DCAM + 0x08, 0);
    wr(DCAM + 0x40, y);
    wr(DCAM + 0x44, uv);
    dcam_rmw(0x130, |v| v | 2);
    wr(DCAM + 0x24, 0xffff); // clear the interrupt flags
    dcam_rmw(0x64, |v| v | 4);
    dcam_rmw(0x04, |v| v | 1);
    dcam_rmw(0x04, |v| v & !1);
    dcam_rmw(0x04, |v| v | 2);
    dcam_rmw(0, |v| v | 0x20); // start
}

// AHB control block (0x2050_0000); `+0x1000` = set alias, `+0x2000` = clear alias. Stock trace of the preview open
// (ps.bin 0x6a690 enable, 0x6a710 reset pulse, 0x6a76c/0x6a7b8 clock select): AHB_EB |= 2, reset 6 pulsed, +0x160 = 1 then 2.
const AHB_EB_SET: usize = 0x2050_1080;
const AHB_RST_SET: usize = 0x2050_1040;
const AHB_RST_CLR: usize = 0x2050_2040;
const AHB_CAM_CLK: usize = 0x2050_0160;

/// Start the DCAM again while the sensor keeps running.
fn dcam_restart(base: *mut u8) {
    dcam_ahb_on();
    dcam_start(base as u32, base.wrapping_add(PLANE) as u32);
    // The reset leaves 15 in the low bits, the number of frames passed over before the first one is stored (1 s).
    dcam_rmw(0x104, |v| v & !0xf);
}

/// Switch the DCAM's AHB clock on and pulse its reset, as the stock open does right before the DCAM set-up.
fn dcam_ahb_on() {
    wr(AHB_EB_SET, 2);
    wr(AHB_RST_SET, 6);
    wr(AHB_RST_CLR, 6);
    // stock (ps.bin 0x6a744/0x6a76c/0x6a7b8, same moment): pads IIS0DI 0x15c, MTDI 0x170 and IIS0CLK 0x164 are put on
    // function 2 (fun_sel bits 5:4 = 2), each after clearing the field; the meaning is not known
    let v = rd(AHB_CAM_CLK) & !3;
    wr(0x8c00_015c, rd(0x8c00_015c) & !0x30);
    wr(0x8c00_015c, rd(0x8c00_015c) | 0x20);
    wr(AHB_CAM_CLK, v);
    wr(0x8c00_0170, rd(0x8c00_0170) & !0x30);
    wr(0x8c00_0170, rd(0x8c00_0170) | 0x20);
    wr(AHB_CAM_CLK, v | 1);
    wr(0x8c00_0164, rd(0x8c00_0164) & !0x30);
    wr(0x8c00_0164, rd(0x8c00_0164) | 0x20);
    wr(AHB_CAM_CLK, v | 2);
}

/// Does the DCAM keep what is written to a plain register (0x0c, the frame-size register)?
fn dcam_alive() -> bool {
    wr(DCAM + 0x0c, 0x0140_00f0);
    let a = rd(DCAM + 0x0c) == 0x0140_00f0;
    wr(DCAM + 0x0c, 0x0000_0000);
    let b = rd(DCAM + 0x0c) == 0;
    a && b
}

// SAFETY: base must point at the exclusive, aligned FRAME before DMA starts.
unsafe fn seed_dma(base: *mut u8) {
    unsafe {
        for offset in (TEST_W..=PLANE * 2).step_by(TEST_W) {
            base.add(offset - 4).cast::<u32>().write_volatile(MARK);
        }
        base.add(PLANE * 2).write_bytes(0xa5, 64);
    }
}

/// Open the sensor the way the stock preview does, start the DCAM and see whether a frame arrives. `step(n)` after each part.
pub fn capture(step: &mut dyn FnMut(u8)) -> CaptureProbe {
    // A failed test must not redisplay an earlier app or diagnostic frame.
    // SAFETY: the platform closes preview before starting this exclusive probe.
    unsafe { core::ptr::addr_of_mut!(FRAME).write_bytes(0, 1) };
    let mut c = CaptureProbe { supported: true, ..CaptureProbe::default() };
    step(0);
    if bus_clock_on() == 255 {
        return c;
    }
    c.apb = rd(0x8b00_01c4);
    let pads = PADS.map(rd);
    let clk = rd(AHB_CAM_CLK);
    let ahb = rd(0x2050_0080);
    // reset pulse of the camera block, then the clocks and supplies
    wr(GLB_SOFT_RST_SET, DCAM_RST_BIT);
    wr(GLB_SOFT_RST_CLR, DCAM_RST_BIT);
    step(1);
    power(true);
    mclk_config(3);
    sensor_pins_on(); // 150 ms
    delay_ms(10); // stock: div 3 at 20.043 s, div 1 at 20.2035 s, first sensor write right after
    mclk_config(1);
    delay_ms(20);
    step(2);
    let aux = rd(MCLK_AUX);
    step(3);
    let ok = configure_sensor(Some(&mut c));
    if ok {
        page_probe(&mut c);
    }
    bus_off();
    c.sensor_ok = ok;
    delay_ms(100); // stock: the DCAM set-up starts ~100 ms after the last sensor write
    step(4);
    // DMA target
    // SAFETY: single-threaded; the buffer is ours and not read while the DMA runs.
    let base = core::ptr::addr_of_mut!(FRAME).cast::<u8>();
    let (y, len) = (base as usize, PLANE * 2 + 64);
    unsafe { seed_dma(base) };
    cpu_flush(y, len);
    // Stock t=20.817 s: enable AHB and route the inputs after programming the sensor.
    dcam_ahb_on();
    c.alive = dcam_alive();
    if !c.alive {
        sensor_pins_off();
        mclk(false);
        power(false);
        wr(MCLK_AUX, aux);
        restore_route(pads, clk, ahb);
        return c;
    }
    dcam_start(y as u32, (y + TEST_W * TEST_H) as u32);
    c.clocks = [rd(MCLK_CFG), rd(MCLK_AUX), rd(AHB_CAM_CLK), rd(GLB_CLK_EN) & MCLK_EN_BIT];
    c.pads = PADS.map(rd);
    c.mck_pad = rd(0x8c00_0124);
    take_snapshot();
    let y_sum0 = crate::camrec::checksum(y as u32);
    step(5);
    // enable the interrupt sources the stock ISR uses, then look for any sign of life for 800 ms
    wr(DCAM + 0x28, 0x47f);
    let mut snap = [0u32; 32];
    for (i, v) in snap.iter_mut().enumerate() {
        *v = rd(DCAM + i * 4);
    }
    let t = millis();
    let mut n = 0;
    // The first hardware frame can take several seconds after the sensor table is sent.
    while millis().wrapping_sub(t) < 5000 {
        c.polls += 1;
        let s = rd(DCAM + 0x20);
        c.status_seen |= s;
        c.intc_raw |= rd(INTC1_RAW);
        c.intc_masked |= rd(INTC1_MASKED);
        if s != 0 && n < 4 && (n == 0 || c.status[n - 1] != s) {
            c.status[n] = s;
            n += 1;
            wr(DCAM + 0x24, s); // acknowledge what we saw
        }
    }
    for (i, &old) in snap.iter().enumerate() {
        let now = rd(DCAM + i * 4);
        if now != old && i != 0x24 / 4 {
            if c.changed == 0 {
                c.first_change = [(i * 4) as u32, now];
            }
            c.changed += 1;
        }
    }
    crate::hw::apb_power_on(0x80_0080);
    let a = gpio_activity();
    let mut saved = [0u32; 13];
    ccir_pads_to_gpio(true, &mut saved);
    let b = gpio_activity();
    ccir_pads_to_gpio(false, &mut saved);
    c.toggled = [a[0], a[1], b[0], b[1]];
    (c.spi_toggle, c.spi_level) = sensor_pads_activity();
    c.regs = [rd(DCAM), rd(DCAM + 4), rd(DCAM + 0x20), rd(DCAM + 0x64)];
    step(6);
    // stop, make the frame visible to the CPU
    dcam_rmw(0, |v| v & !0x20);
    dcam_rmw(0x04, |v| v & !2);
    delay_ms(1);
    cpu_flush(y, len);
    if RECORDS {
        use crate::camrec::*;
        let r = record();
        r[..HEADER].copy_from_slice(&[MAGIC, 1, c.status_seen, c.intc_raw, y_sum0, checksum(y as u32), c.live_diff as u32, y as u32]);
        pack_sensor(unsafe { &*core::ptr::addr_of!(SENSOR_DUMP) }, &mut r[HEADER + REG_WORDS..]);
        unsafe { *core::ptr::addr_of_mut!(SNAP_TAKEN) = true };
    }
    wr(DCAM + 0x28, 0);
    wr(DCAM + 0x24, 0xffff);
    // SAFETY: exclusive probe, DMA stopped, CPU cache synchronized.
    c.dma = unsafe { sc_hal::camera::inspect_dma(core::slice::from_raw_parts_mut(base, len), MARK) };
    let f = test_frame();
    let mut sum = 0u32;
    for &b in f {
        sum += b as u32;
        c.nonzero += (b != 0) as u32;
    }
    c.mean = sum / f.len() as u32;
    sensor_pins_off();
    mclk(false);
    power(false);
    wr(MCLK_AUX, aux);
    restore_route(pads, clk, ahb);
    step(7);
    c
}

/// Which of GPIO 32..63 change level during 100 ms: `[bank 2, bank 3]` (16 bits each).
fn gpio_activity() -> [u16; 2] {
    let (b2, b3) = (0x8a00_0000 + 2 * 0x80, 0x8a00_0000 + 3 * 0x80);
    let mut prev = [rd(b2) as u16, rd(b3) as u16];
    let mut t = [0u16; 2];
    let t0 = millis();
    while millis().wrapping_sub(t0) < 100 {
        let now = [rd(b2) as u16, rd(b3) as u16];
        t[0] |= now[0] ^ prev[0];
        t[1] |= now[1] ^ prev[1];
        prev = now;
    }
    t
}

/// The pads the stock sets for this sensor (function 2) switched to GPIO (function 3), then every GPIO bank sampled.
/// GPIODATA reads only bits whose GPIODMSK is set (datasheet 5.17.4.2.2), so the mask is opened for input pins (DIR 0)
/// only, never for outputs, and restored afterwards.
fn sensor_pads_activity() -> ([u16; 4], [u16; 4]) {
    let saved = PADS.map(rd);
    for (&a, &v) in PADS.iter().zip(&saved) {
        wr(a, v | 0x30);
    }
    let t = sample_inputs(100);
    for (&a, &v) in PADS.iter().zip(&saved) {
        wr(a, v);
    }
    t
}

/// Bits of GPIO banks 0..3 configured as inputs that changed within `ms`.
fn sample_inputs(ms: u32) -> ([u16; 4], [u16; 4]) {
    let base = |i: usize| 0x8a00_0000 + i * 0x80;
    // GPIOINEN (+0x28, datasheet 5.17.4.2) is 0 after reset: an input reads 0 until it is enabled.
    let mut mask = [0u32; 4];
    let mut inen = [0u32; 4];
    for i in 0..4 {
        mask[i] = rd(base(i) + 4);
        inen[i] = rd(base(i) + 0x28);
        let inputs = !rd(base(i) + 8) & 0xffff;
        wr(base(i) + 0x28, inen[i] | inputs);
        wr(base(i) + 4, mask[i] | inputs);
    }
    let bank = |i: usize| (rd(base(i)) & !rd(base(i) + 8)) as u16;
    let mut prev = [bank(0), bank(1), bank(2), bank(3)];
    let first = prev;
    let mut t = [0u16; 4];
    let t0 = millis();
    while millis().wrapping_sub(t0) < ms {
        for i in 0..4 {
            let now = bank(i);
            t[i] |= now ^ prev[i];
            prev[i] = now;
        }
    }
    for i in 0..4 {
        wr(base(i) + 4, mask[i]);
        wr(base(i) + 0x28, inen[i]);
    }
    (t, first)
}

/// CCIR pad registers 0x8c00_0100..=0x8c00_0130 except the master clock output.
fn ccir_pads_to_gpio(on: bool, saved: &mut [u32; 13]) {
    for (i, a) in (0x8c00_0100usize..=0x8c00_0130).step_by(4).enumerate() {
        if a == 0x8c00_0124 {
            continue;
        }
        if on {
            saved[i] = rd(a);
            wr(a, saved[i] | 0x30);
        } else {
            wr(a, saved[i]);
        }
    }
}

fn cpu_flush(addr: usize, len: usize) {
    crate::cpu::flush_inval_dcache(addr as *const u8, len);
}

// Preview uses only the gates observed on the E281. Keep the diagnostic gate sweep out of the app.
const PADS: [usize; 3] = [0x8c00_015c, 0x8c00_0170, 0x8c00_0164];
const PLANE: usize = TEST_W * TEST_H;
const MARK: u32 = 0x5ac3_a53c;

pub(crate) struct Preview {
    pads: [u32; 3],
    ahb: u32,
    cam_clk: u32,
    apb: u32,
    aux: u32,
    mclk: u32,
    enabled: u32,
    /// The picture stopped and a restart of the DCAM did not bring it back: only opening the camera again does.
    pub(crate) stopped: bool,
    /// Output size the sampling maps were made for.
    map_wh: (usize, usize),
    xs: [u16; TEST_W],
    ys: [u16; SRC_H],
}

/// Preview timing, read over the debug console (opcode 8, words after the record, addresses 0xcc00_0000..):
/// 0 frames, 1 timeouts, 2 sum ms waiting for the frame end, 3 max wait ms, 4 frames found already overwritten (late
/// caller), 5 times opened, 6 sum RGB565 conversion ms, 7 sum interval between frame() calls ms,
/// 8 sensor INT_STEP, 9 GLB_GAIN0 | Y_AVER << 16 (both every AE_LOG_EVERY frames), 10 sum cache invalidate ms, 11 DCAM restarts,
/// 12 DCAM status OR seen at frame ends, 13 first time DCAM status bit 6 was seen, in ms after the previous frame
/// end (0x8000_0000 | ms if it was already set when frame() was called).
/// 14..=21 first stall: DCAM +0x00, +0x04, +0x20, INTC1 raw, Y_AVER twice 150 ms apart (| read ok << 16),
/// line ends rewritten in 150 ms with the DCAM untouched << 16 | in 300 ms after the restart, DCAM +0x24.
pub const STATS_WORDS: usize = 22;
static mut LAST_FRAME_END: u32 = 0;
static mut STATS: [u32; STATS_WORDS] = [0; STATS_WORDS];
static mut LAST_FRAME_CALL: u32 = 0;

fn stats() -> &'static mut [u32; STATS_WORDS] {
    // SAFETY: single-threaded; the console only reads.
    unsafe { &mut *core::ptr::addr_of_mut!(STATS) }
}

// BF30A2 exposure registers (datasheet WI-D06F09-H-0046 table 7).
const GLB_GAIN0: u8 = 0x87;
const Y_AVER: u8 = 0x88;
const INT_STEP: u8 = 0x8b; // integration time in 50 Hz steps of INT_STEP_50 rows (0x33 rows = 10 ms)
/// Bits 5:0 = the most INT_STEPs the sensor's AE may use. The stock mode table sets 0x95 (21 steps), which stretches
/// the frame in dim light to 4.8 fps (measured).
const INT_MAX_I2C: u8 = 0xf0;
/// 6 steps = 60 ms fits in one 66.7 ms frame (15 fps at 24 MHz, the sensor's maximum in YUV); below that light the AE
/// raises the gain instead. (Changing COM8 or INT_STEP by hand while streaming broke the free-running DCAM: status
/// bit 6, the last line of each plane never written again, and restarts did not recover.)
const MAX_STEPS: u8 = 6;
/// Read the sensor's exposure into the stats every this many frames.
const AE_LOG_EVERY: u32 = 32;

/// Re-arm the end-of-plane markers: the DMA overwrites them when it writes the last line of the next frame.
// SAFETY (callers): FRAME is exclusively held by the open preview.
unsafe fn arm_markers(base: *mut u8) {
    unsafe {
        for end in [PLANE, PLANE * 2] {
            base.add(end - 4).cast::<u32>().write_volatile(MARK);
            cpu_flush(base.add(end - 32) as usize, 32);
        }
    }
}

/// How many line ends of both planes no longer hold the marker `seed_dma` put there.
unsafe fn lines_written(base: *mut u8) -> u32 {
    unsafe {
        cpu_flush(base as usize, PLANE * 2);
        (TEST_W..=PLANE * 2).step_by(TEST_W).filter(|&o| base.add(o - 4).cast::<u32>().read_volatile() != MARK).count() as u32
    }
}

/// One-shot look at the first stall (stats 14..=21): is the DCAM still writing, is the sensor still running?
/// Leaves every line end marked, so the restart's own count (slot 20) starts from zero.
unsafe fn stall_probe(base: *mut u8) {
    dump_dcam(1);
    if RECORDS {
        let regs = sensor_regs();
        for (k, w) in regs.chunks_exact(4).enumerate() {
            dump()[2 * DCAM_DUMP + k] = u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
        }
    }
    let st = stats();
    st[14] = rd(DCAM);
    st[15] = rd(DCAM + 0x04);
    st[16] = rd(DCAM + 0x20);
    st[17] = rd(0x8000_1004);
    st[21] = rd(DCAM + 0x24);
    unsafe {
        seed_dma(base);
        cpu_flush(base as usize, PLANE * 2 + 64);
    }
    let y0 = read_reg(0x6e, Y_AVER);
    delay_ms(150);
    let y1 = read_reg(0x6e, Y_AVER);
    let enc = |v: Option<u8>| v.map_or(0, |b| 0x1_0000 | b as u32);
    st[18] = enc(y0);
    st[19] = enc(y1);
    // SAFETY: as the caller's.
    st[20] = unsafe { lines_written(base) } << 16;
    unsafe {
        seed_dma(base);
        cpu_flush(base as usize, PLANE * 2 + 64);
    }
}

/// Have both planes' last lines been written since the markers were armed?
unsafe fn frame_done(base: *mut u8) -> bool {
    unsafe {
        [PLANE, PLANE * 2].into_iter().all(|end| {
            cpu_flush(base.add(end - 32) as usize, 32);
            base.add(end - 4).cast::<u32>().read_volatile() != MARK
        })
    }
}

impl Preview {
    pub(crate) fn open() -> Option<Self> {
        stats()[5] += 1;
        let apb = rd(APB_EB);
        wr(APB_EB_SET, 8);
        delay_ms(1);
        if !revision_ok() {
            wr(APB_EB_CLR, !apb & 8);
            return None;
        }
        let mut session = Self {
            pads: PADS.map(rd),
            ahb: rd(0x2050_0080),
            cam_clk: rd(AHB_CAM_CLK),
            apb,
            aux: rd(MCLK_AUX),
            mclk: rd(MCLK_CFG),
            enabled: rd(GLB_CLK_EN),
            stopped: false,
            map_wh: (0, 0),
            xs: [0; TEST_W],
            ys: [0; SRC_H],
        };
        wr(GLB_SOFT_RST_SET, DCAM_RST_BIT);
        wr(GLB_SOFT_RST_CLR, DCAM_RST_BIT);
        power(true);
        mclk_config(3);
        sensor_pins_on();
        delay_ms(10);
        mclk_config(1);
        delay_ms(20);
        if !powered() {
            return None;
        }
        bus_init();
        let mut id = [0; 4];
        for (byte, reg) in id.iter_mut().zip(ID_REGS) {
            *byte = read_reg(0x6e, reg)?;
        }
        if sc_hal::camera::identify(id) != sc_hal::camera::Sensor::Bf30a2 {
            return None;
        }
        if !configure_sensor(None) {
            return None;
        }
        // Cap the AE's integration time so the frame rate never drops below 15 fps (keep bits 7:6 as configured).
        let max = read_reg(0x6e, INT_MAX_I2C)?;
        if !sensor_write(INT_MAX_I2C, (max & 0xc0) | MAX_STEPS) {
            return None;
        }
        delay_ms(100);
        dcam_ahb_on();
        if !dcam_alive() {
            return None;
        }
        let base = core::ptr::addr_of_mut!(FRAME).cast::<u8>();
        // SAFETY: aligned static DMA storage, exclusively held by the open preview; the DCAM runs from here until
        // drop and only rewrites FRAME.
        unsafe {
            seed_dma(base);
            cpu_flush(base as usize, PLANE * 2 + 64);
            dcam_start(base as u32, base.add(PLANE) as u32);
            if !wait(5000, || frame_done(base)) {
                return None;
            }
            arm_markers(base);
        }
        Some(session)
    }

    /// Wait for the next complete frame and convert it right away, ahead of the DMA, which only starts on the next
    /// frame after the vertical blank (about 20 ms at 15 fps) and then writes in the order the conversion reads.
    pub(crate) fn frame(&mut self, dst: &mut [u16], w: usize, h: usize) -> i32 {
        self.take(Some((dst, w, h)), &mut |_| {})
    }

    /// `frame`, and the same picture as JPEG data: see `Platform::camera_film`. The encoder takes the DCAM, so the camera is
    /// stopped for it and started again; that fits into the vertical blank, else the camera waits for the frame after.
    pub(crate) fn film(&mut self, dst: Option<(&mut [u16], usize, usize)>, quant: &[[u8; 64]; 2], work: &mut [u8], out: &mut [u8]) -> Option<usize> {
        let mut size = 0;
        let r = self.take(dst, &mut |base| {
            dcam_rmw(0, |v| v & !0x20);
            dcam_rmw(0x04, |v| v & !2);
            // the last burst may still be on its way
            delay_ms(1);
            // SAFETY: `take` hands out FRAME while the DMA rests
            let (mut luma, mut chroma) = unsafe { core::slice::from_raw_parts(base, PLANE * 2) }.split_at(PLANE);
            size = crate::jpeg::encode(sc_hal::camera::SRC_W, SRC_H, quant, work, &mut |l, c| {
                let (a, b);
                (a, luma) = luma.split_at(l.len());
                (b, chroma) = chroma.split_at(c.len());
                l.copy_from_slice(a);
                c.copy_from_slice(b);
            }, out).unwrap_or(0);
            dcam_restart(base);
        });
        (r >= 0).then_some(size)
    }

    /// Wait for a frame, let `between` have it while the DMA rests, and convert it if there is a `dst`.
    fn take(&mut self, dst: Option<(&mut [u16], usize, usize)>, between: &mut dyn FnMut(*mut u8)) -> i32 {
        let (dst, w, h) = dst.unwrap_or((&mut [], 0, 0));
        if w > TEST_W || h > SRC_H || (w == 0) != (h == 0) || (w | h) & 1 != 0 || dst.len() < w * h {
            return -1;
        }
        let now = millis();
        // SAFETY: single-threaded.
        let last = unsafe { core::ptr::addr_of_mut!(LAST_FRAME_CALL).replace(now) };
        if last != 0 && stats()[0] > 0 {
            stats()[7] += now.wrapping_sub(last);
        }
        if w != 0 && self.map_wh != (w, h) {
            sc_hal::camera::preview_map(w, h, &mut self.xs, &mut self.ys);
            self.map_wh = (w, h);
        }
        let base = core::ptr::addr_of_mut!(FRAME).cast::<u8>();
        // SAFETY: FRAME is held by this preview; lines are only read after the DMA finished them (frame_done) and
        // invalidated; the markers are written back at once so no dirty line can overwrite DMA data.
        unsafe {
            if frame_done(base) {
                // Finished while nobody was looking: the DMA may already be inside the next frame. Take the next one.
                stats()[4] += 1;
                arm_markers(base);
            }
            let t0 = millis();
            let prev_end = *core::ptr::addr_of!(LAST_FRAME_END);
            if stats()[13] == 0 && rd(DCAM + 0x20) & 0x40 != 0 {
                stats()[13] = 0x8000_0000 | t0.wrapping_sub(prev_end);
            }
            let seen = |st: &mut [u32; STATS_WORDS]| {
                if st[13] == 0 && rd(DCAM + 0x20) & 0x40 != 0 {
                    st[13] = millis().wrapping_sub(prev_end).max(1);
                }
            };
            // 15 fps = 67 ms; three frame times without one means the DCAM stopped: reset and start it again.
            if !wait(200, || {
                seen(stats());
                frame_done(base)
            }) {
                if stats()[11] == 0 {
                    stall_probe(base);
                }
                stats()[11] += 1;
                dcam_rmw(0, |v| v & !0x20);
                dcam_rmw(0x04, |v| v & !2);
                delay_ms(1);
                arm_markers(base);
                dcam_restart(base);
                if !wait(300, || frame_done(base)) {
                    if stats()[11] == 1 {
                        stats()[20] |= lines_written(base);
                    }
                    stats()[1] += 1;
                    self.stopped = true;
                    return 0;
                }
            }
            let t1 = millis();
            *core::ptr::addr_of_mut!(LAST_FRAME_END) = t1;
            stats()[12] |= rd(DCAM + 0x20);
            cpu_flush(base as usize, PLANE * 2);
            between(base);
            let t2 = millis();
            let data = core::slice::from_raw_parts(base, PLANE * 2);
            let ok = w == 0 || sc_hal::camera::preview_rgb565_fast(data, dst, w, h, &self.xs, &self.ys);
            arm_markers(base);
            let st = stats();
            let wait_ms = t1.wrapping_sub(t0);
            st[2] += wait_ms;
            st[3] = st[3].max(wait_ms);
            st[10] += t2.wrapping_sub(t1);
            st[6] += millis().wrapping_sub(t2);
            st[0] += 1;
            if st[0] == 3 {
                dump_dcam(0);
            }
            if st[0] % AE_LOG_EVERY == 1 {
                bus_init();
                st[8] = read_reg(0x6e, INT_STEP).map_or(0xffff, u32::from);
                st[9] = read_reg(0x6e, GLB_GAIN0).map_or(0xffff, u32::from) | read_reg(0x6e, Y_AVER).map_or(0xffff, u32::from) << 16;
            }
            if ok { 1 } else { -1 }
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        dcam_rmw(0, |v| v & !0x20);
        dcam_rmw(0x04, |v| v & !2);
        delay_ms(1);
        if revision_ok() {
            bus_off();
        }
        sensor_pins_off();
        mclk(false);
        power(false);
        wr(MCLK_AUX, self.aux);
        wr(MCLK_CFG, self.mclk);
        wr(GLB_CLK_EN, rd(GLB_CLK_EN) | (self.enabled & MCLK_EN_BIT));
        restore_route(self.pads, self.cam_clk, self.ahb);
        wr(APB_EB_CLR, !self.apb & 8);
    }
}

fn restore_route(pads: [u32; 3], clk: u32, ahb: u32) {
    for (pad, old) in PADS.into_iter().zip(pads) {
        wr(pad, old);
    }
    wr(AHB_CAM_CLK, clk);
    wr(0x2050_2080, !ahb & 2);
}
