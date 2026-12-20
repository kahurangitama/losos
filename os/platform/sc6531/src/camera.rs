//! Camera bring-up, first stage: do exactly what the stock firmware does to identify its sensor, then see what answers.
//!
//! Sequence traced from the stock image running in the emulator (`~/sc6531efm`, flash.bin, boot, t = 9.35 s; docs/CAMERA.md):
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
//! Not known: the DCAM block's picture path. Everything here is read-only towards the sensor.
use crate::hw::{adi_read, adi_write, adi_write_or, delay_ms, millis, rd, wr};
use crate::bf30a2::BF30A2_PREVIEW;
use sc_hal::camera::{BusDevice, CameraProbe, CaptureProbe, ID_REGS, TEST_H, TEST_W};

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

/// Open the sensor the way the stock preview does, start the DCAM and see whether a frame arrives. `step(n)` after each part.
pub fn capture(step: &mut dyn FnMut(u8)) -> CaptureProbe {
    let mut c = CaptureProbe { supported: true, ..CaptureProbe::default() };
    step(0);
    if bus_clock_on() == 255 {
        return c;
    }
    // reset pulse of the camera block, then the clocks and supplies
    wr(GLB_SOFT_RST_SET, DCAM_RST_BIT);
    wr(GLB_SOFT_RST_CLR, DCAM_RST_BIT);
    step(1);
    power(true);
    mclk_config(3);
    delay_ms(10);
    mclk_config(1);
    delay_ms(20);
    step(2);
    // pulse of the second clock-control register, as the stock open does before the sensor writes
    let aux = rd(MCLK_AUX);
    wr(MCLK_AUX, 0);
    wr(MCLK_AUX, 3);
    let _ = aux;
    step(3);
    // sensor register table
    let mut ok = true;
    for (i, &(reg, val, wait_ms)) in BF30A2_PREVIEW.iter().enumerate() {
        let _ = i;
        if wait_ms > 0 {
            delay_ms(wait_ms as u32);
        }
        ok &= sensor_write(reg, val);
    }
    bus_off();
    c.sensor_ok = ok;
    step(4);
    // DMA target
    // SAFETY: single-threaded; the buffer is ours and not read while the DMA runs.
    let (y, len) = unsafe {
        let b = core::ptr::addr_of_mut!(FRAME) as *mut u8;
        (b as usize, TEST_W * TEST_H * 2)
    };
    cpu_flush(y, len);
    dcam_start(y as u32, (y + TEST_W * TEST_H) as u32);
    step(5);
    // wait for the first interrupt flags, record the first values seen
    let t = millis();
    let mut n = 0;
    while millis().wrapping_sub(t) < 600 && n < 4 {
        c.polls += 1;
        let s = rd(DCAM + 0x20);
        if s != 0 && (n == 0 || c.status[n - 1] != s) {
            c.status[n] = s;
            n += 1;
            wr(DCAM + 0x24, s); // acknowledge what we saw
        }
        if c.polls > 200_000 {
            break;
        }
    }
    delay_ms(100);
    c.regs = [rd(DCAM), rd(DCAM + 4), rd(DCAM + 0x20), rd(DCAM + 0x64)];
    step(6);
    // stop, make the frame visible to the CPU
    dcam_rmw(0, |v| v & !0x20);
    dcam_rmw(0x04, |v| v & !2);
    cpu_flush(y, len);
    let f = test_frame();
    let mut sum = 0u32;
    for &b in f {
        sum += b as u32;
        c.nonzero += (b != 0) as u32;
    }
    c.mean = sum / f.len() as u32;
    mclk(false);
    power(false);
    step(7);
    c
}

fn cpu_flush(addr: usize, len: usize) {
    crate::cpu::flush_inval_dcache(addr as *const u8, len);
}
