//! Camera types shared by the HAL, the kernel shims and the platform drivers, and the pure part of sensor identification.
//!
//! What is known (see docs/CAMERA.md): the stock firmware has drivers for three small SPI-interface sensors, `bf3a01`,
//! `GC6153` and `bf30a2` (all about 0.3 MP). The sensor is controlled over I2C0 (SCL0/SDA0) and powered by the VCAM LDOs.
//! Which one is fitted to a given phone is not known; the probe reads what answers on the bus.

/// A working sensor, as the OS describes it to apps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraInfo {
    pub width: u16,
    pub height: u16,
    pub name: [u8; 12],
    /// The torch LED can serve as flash.
    pub flash: bool,
}

impl CameraInfo {
    pub fn named(width: u16, height: u16, name: &str, flash: bool) -> CameraInfo {
        let mut n = [0u8; 12];
        let b = name.as_bytes();
        n[..b.len().min(12)].copy_from_slice(&b[..b.len().min(12)]);
        CameraInfo { width, height, name: n, flash }
    }

    pub fn name_str(&self) -> &str {
        let end = self.name.iter().position(|&c| c == 0).unwrap_or(12);
        core::str::from_utf8(&self.name[..end]).unwrap_or("")
    }
}

/// Sensors the stock firmware knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sensor {
    Unknown,
    Bf30a2,
    Gc6153,
    Bf3a01,
}

impl Sensor {
    pub fn name(self) -> &'static str {
        match self {
            Sensor::Unknown => "unknown",
            Sensor::Bf30a2 => "BF30A2",
            Sensor::Gc6153 => "GC6153",
            Sensor::Bf3a01 => "BF3A01",
        }
    }
}

/// Registers the probe reads from every device that answers: the two ID pairs vendors of these sensors use.
pub const ID_REGS: [u8; 4] = [0xf0, 0xf1, 0xfc, 0xfd];

/// Identify the sensor from the bytes read at `ID_REGS` (`f0`, `f1`, `fc`, `fd`). BF30A2: fc = 0x3b, fd = 0x02 (the stock
/// sensor table at ps.bin 0xa6124, and read back on an E281 at I2C address 0x6e: f0 f1 fc fd = d3 00 3b 02). The other two
/// patterns are guesses, not verified on hardware.
pub fn identify(id: [u8; 4]) -> Sensor {
    match id {
        [0x61, 0x53, _, _] => Sensor::Gc6153,
        [_, _, 0x3b, 0x02] => Sensor::Bf30a2,
        [_, _, 0x3a, 0x01] => Sensor::Bf3a01,
        _ => Sensor::Unknown,
    }
}

/// One device that answered on the sensor I2C bus.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BusDevice {
    /// 7-bit address.
    pub addr: u8,
    /// Bytes read at `ID_REGS`; `ok` bit i says byte i was read.
    pub id: [u8; 4],
    pub ok: u8,
}

/// Result of `Platform::camera_probe`, for the Tests page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraProbe {
    /// The platform can probe at all.
    pub supported: bool,
    /// Sensor supply (VCAM LDOs) was switched on for the probe.
    pub powered: bool,
    /// Sensor power-down pin released, master clock running.
    pub released: bool,
    /// I2C controller worked (bus not stuck).
    pub bus_ok: bool,
    pub devices: [BusDevice; 4],
    pub n_devices: u8,
    /// Raw state of SCL and SDA before any transfer (bit 0 SCL, bit 1 SDA): both 1 = pulled up and idle.
    pub lines: u8,
    /// How the I2C0 block's clock came on: 255 = not at all, 254 = it already was, else the APB enable bit that did it.
    pub bus_clock: u8,
    /// Times the sensor master clock was toggled by software while waiting for the bus (0 = not done).
    pub mclk_toggles: u32,
    /// SCL0/SDA0 pad registers as set for the first try.
    pub pads: [u32; 2],
    /// Levels of SCL0/SDA0 as GPIO inputs: bit 0 SCL, bit 1 SDA without pull-up; bit 2 SCL, bit 3 SDA with it.
    pub gpio_lv: u8,
    /// I2C0 CONTROL register before and after enabling the module.
    pub ctrl: [u32; 2],
    /// Which pad function pair answered: index into (0,0) (0,1) (1,1) (1,0) for (SCL, SDA); 255 = none.
    pub fn_hit: u8,
}

/// Result of `Platform::camera_capture_test`: one frame requested the way the stock firmware starts its preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CaptureProbe {
    /// The platform can try.
    pub supported: bool,
    /// Sensor register table written without a bus error.
    pub sensor_ok: bool,
    /// DCAM interrupt status values seen while waiting (first changes), 0 = none.
    pub status: [u32; 4],
    /// Union of status bits observed during the full polling window, before acknowledgement.
    pub status_seen: u32,
    /// Total status reads during the polling window.
    pub polls: u32,
    /// DCAM registers read back after the configuration: 0x00, 0x04, 0x20, 0x64.
    pub regs: [u32; 4],
    pub dma: DmaReport,
    /// Bytes of the Y plane that are not zero, of 76800.
    pub nonzero: u32,
    /// Mean of the Y plane.
    pub mean: u32,
    /// Frame size register retained a test value after AHB enable.
    pub alive: bool,
    /// MCLK configuration, auxiliary clock, AHB route and MCLK enable mask.
    pub clocks: [u32; 4],
    /// IIS0DI, MTDI, IIS0CLK and separate master clock pad.
    pub pads: [u32; 3],
    pub mck_pad: u32,
    /// Global register at 0x8b00_01c4 read at entry.
    pub apb: u32,
    /// DCAM registers 0x00..0x7c that changed between right after the start and the end of the wait.
    pub changed: u8,
    /// GPIO 32..47 and 48..63 bits that toggled for 100 ms while the sensor ran: pads as the stock leaves them, then
    /// the CCIR pads switched to GPIO.
    pub toggled: [u16; 4],
    /// Table registers that read back differently from what was just written, and the first one: reg, wrote, read.
    pub mismatches: u8,
    pub first_mismatch: [u8; 3],
    /// Offset and value of the first one that changed.
    pub first_change: [u32; 2],
    /// Sensor page probe, read after the table: 0xfe as left, then with page 0 selected: 0xfe, 0xfc, 0xfd, 0xe0;
    /// with page 1 selected: 0xfe, 0xfc, 0xfd, 0xe0 is `page1`. 0xee = read failed.
    pub page0: [u8; 4],
    pub page1: [u8; 4],
    pub page_left: u8,
    /// Registers 0x00..=0xff that read differently on page 1 than on page 0, and the first: reg, page 0, page 1.
    pub page_diff: u16,
    pub page_first: [u8; 3],
    /// Register 0x30: wrote 5a on page 0 and read (a), selected page 1 and read (b), wrote a5 and read (c), selected
    /// page 0 and read (d). No paging: 5a 5a a5 a5. Readable page 1: 5a ?? a5 5a. Write-only page 1: 5a 5a 5a 5a.
    pub page_rw: [u8; 4],
    /// Registers differing from page 0 with 0xfe = 2 and with 0xfe = 0x80.
    pub page_alt: [u16; 2],
    /// GPIO banks 0..3 bits that toggled for 100 ms with the three sensor pads (IIS0DI, MTDI, IIS0CLK) switched to GPIO.
    pub spi_toggle: [u16; 4],
    /// Input levels of GPIO banks 0..3 at the start of that window (proves GPIODATA reads work).
    pub spi_level: [u16; 4],
    /// Sensor registers that changed between two full reads 300 ms apart after the table, and the first: reg, old, new.
    pub live_diff: u16,
    pub live_first: [u8; 3],
    /// Union over the wait of the raw interrupt controller 1 status (0x8000_1004, channel 38 = DCAM = bit 6) and of
    /// the masked one (0x8000_1000). Raw set with +0x20 zero means the line rises but DCAM's own flag is elsewhere.
    pub intc_raw: u32,
    pub intc_masked: u32,
}

/// Size of the test frame: 320 x 240, Y plane then an interleaved Cb/Cr plane of the same size.
pub const TEST_W: usize = 320;
pub const TEST_H: usize = 240;

impl CameraProbe {
    /// Best identification among the devices that answered.
    pub fn sensor(&self) -> Sensor {
        self.devices[..self.n_devices as usize]
            .iter()
            .map(|d| if d.ok == 0xf { identify(d.id) } else { Sensor::Unknown })
            .find(|s| *s != Sensor::Unknown)
            .unwrap_or(Sensor::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identify_by_id_bytes() {
        assert_eq!(identify([0x61, 0x53, 0, 0]), Sensor::Gc6153);
        assert_eq!(identify([0xd3, 0, 0x3b, 0x02]), Sensor::Bf30a2);
        assert_eq!(identify([0xff, 0xff, 0x3a, 0x01]), Sensor::Bf3a01);
        assert_eq!(identify([0; 4]), Sensor::Unknown);
        assert_eq!(identify([0xff; 4]), Sensor::Unknown);
    }

    #[test]
    fn probe_picks_the_first_known_sensor_among_devices() {
        let mut p = CameraProbe { n_devices: 2, ..CameraProbe::default() };
        p.devices[0] = BusDevice { addr: 0x50, id: [0xff; 4], ok: 0xf };
        p.devices[1] = BusDevice { addr: 0x20, id: [0x61, 0x53, 0, 0], ok: 0xf };
        assert_eq!(p.sensor(), Sensor::Gc6153);
        p.devices[1].ok = 0x3; // a partial read is not trusted
        assert_eq!(p.sensor(), Sensor::Unknown);
    }

    #[test]
    fn info_names() {
        let i = CameraInfo::named(640, 480, "GC6153", true);
        assert_eq!(i.name_str(), "GC6153");
        assert_eq!(CameraInfo::named(1, 1, "AVERYLONGNAMEHERE", false).name_str().len(), 12);
    }
}

/// The DCAM writes the sensor's 240x320 portrait frame upright: memory line `n` is picture row `n` (E281, stock BF30A2
/// table; a clockwise rotation applied here before showed the scene turned 90 degrees clockwise on the handset).
pub const SRC_W: usize = 240;
pub const SRC_H: usize = 320;
/// An output keeps the frame's full width and takes as many lines from its middle as its aspect needs: 240x320 is the
/// whole frame, a 4:3 view the middle 180 lines (from line 70).
fn crop(w: usize, h: usize) -> (usize, usize) {
    let lines = (SRC_W * h / w).clamp(1, SRC_H);
    ((SRC_H - lines) / 2, lines)
}

fn dcam_index(col: usize, line: usize) -> usize {
    line * SRC_W + col
}

/// Convert the SC6531 DCAM's Y + interleaved CbCr planes to RGB565: the frame (or its middle, see `crop`) scaled to
/// `w` x `h` with nearest-neighbour sampling.
pub fn preview_rgb565(frame: &[u8], dst: &mut [u16], w: usize, h: usize) -> bool {
    if w == 0 || h == 0 || w > u16::MAX as usize || h > u16::MAX as usize
        || dst.len() < w * h || frame.len() != 2 * TEST_W * TEST_H
    {
        return false;
    }
    let (luma, uv) = frame.split_at(TEST_W * TEST_H);
    for (row, out) in dst[..w * h].chunks_exact_mut(w).enumerate() {
        let line = src_line(row, w, h);
        for (col, pixel) in out.iter_mut().enumerate() {
            let i = dcam_index(src_col(col, w), line);
            let l = 298 * (luma[i] as i32 - 16) + 128;
            let u = uv[i & !1] as i32 - 128;
            let v = uv[i | 1] as i32 - 128;
            let channel = |c: i32| ((c >> 8).clamp(0, 255)) as u16;
            let r = channel(l + 409 * v);
            let g = channel(l - 100 * u - 208 * v);
            let b = channel(l + 516 * u);
            *pixel = ((r & 248) << 8) | ((g & 252) << 3) | (b >> 3);
        }
    }
    true
}

/// Source column for output column `col` of `w` (sampled at the pixel centre).
fn src_col(col: usize, w: usize) -> usize {
    (2 * col + 1) * SRC_W / (2 * w)
}

/// Source line for output row `row` of a `w` x `h` output.
fn src_line(row: usize, w: usize, h: usize) -> usize {
    let (y0, lines) = crop(w, h);
    y0 + (2 * row + 1) * lines / (2 * h)
}

#[test]
fn preview_planes_scaling_and_bounds() {
    const N: usize = TEST_W * TEST_H;
    let mut frame = [128; 2 * N];
    // the first output row at 240x180 is source line 70, columns 0..
    for (x, value) in [16, 235, 81, 81].into_iter().enumerate() {
        frame[dcam_index(x, 70)] = value;
    }
    // pixels 2 and 3 share one Cb, Cr pair
    let chroma = N + dcam_index(2, 70);
    frame[chroma] = 90;
    frame[chroma + 1] = 240;
    frame[dcam_index(SRC_W - 1, 70 + 180 - 1)] = 235;
    let mut dst = [0; 4 * N];
    assert!(preview_rgb565(&frame, &mut dst, 240, 180));
    assert_eq!(&dst[..4], &[0, 65535, 0xf800, 0xf800]);
    assert_eq!(dst[240 * 180 - 1], 65535);
    assert!(preview_rgb565(&frame, &mut dst, 480, 360));
    assert_eq!(dst[480 * 360 - 1], 65535);
    assert_eq!(&dst[..4], &[0, 0, 65535, 65535]);
    assert!(preview_rgb565(&frame, &mut dst, 320, 240));
    assert!(!preview_rgb565(&frame[..N], &mut dst, 240, 180));
    assert!(!preview_rgb565(&frame, &mut dst[..1], 2, 2));
    assert!(!preview_rgb565(&frame, &mut dst, 0, 1));
}

#[test]
fn views_keep_the_width_and_cut_the_middle_lines() {
    // 240x320 (full screen): the whole frame, 1:1
    assert_eq!(crop(240, 320), (0, 320));
    for y in [0, 1, 319] {
        assert_eq!(src_line(y, 240, 320), y);
    }
    // 4:3: the middle 180 lines
    assert_eq!(crop(240, 180), (70, 180));
    assert_eq!(crop(320, 240), (70, 180));
    for x in [0, 1, 239] {
        assert_eq!(src_col(x, 240), x);
    }
    for y in [0, 1, 179] {
        assert_eq!(src_line(y, 240, 180), 70 + y);
    }
    assert_eq!(dcam_index(5, 70), 70 * 240 + 5);
    // every size stays inside the frame, taller-than-3:4 outputs included
    for (w, h) in [(2, 2), (320, 240), (480, 360), (240, 320), (120, 320), (2, 320)] {
        let (y0, lines) = crop(w, h);
        assert!(src_col(w - 1, w) < SRC_W);
        assert!(src_line(0, w, h) >= y0 && src_line(h - 1, w, h) < y0 + lines && y0 + lines <= SRC_H);
    }
}

/// Each row ends with a word seeded before DMA. A guard follows the two planes.
/// `(c >> 8).clamp(0, 255)` for every reachable `c >> 8`, offset by CLAMP_OFF (for [`preview_rgb565_fast`]).
const CLAMP_OFF: i32 = 512;
static CLAMP: [u8; 1536] = {
    let mut t = [0u8; 1536];
    let mut i = 0;
    while i < t.len() {
        let v = i as i32 - CLAMP_OFF;
        t[i] = if v < 0 { 0 } else if v > 255 { 255 } else { v as u8 };
        i += 1;
    }
    t
};

/// Source column per output column and source line per output row, exactly as [`preview_rgb565`] samples.
/// `w`, `h` up to the frame size.
pub fn preview_map(w: usize, h: usize, xs: &mut [u16], ys: &mut [u16]) {
    for (col, v) in xs[..w].iter_mut().enumerate() {
        *v = src_col(col, w) as u16;
    }
    for (row, v) in ys[..h].iter_mut().enumerate() {
        *v = src_line(row, w, h) as u16;
    }
}

/// [`preview_rgb565`] with the same result, fast: output rows top to bottom are source lines ascending, i.e. the
/// order the DMA writes them, so it can run right behind the DMA. Every 16 output pixels, one read of `dst` first pulls
/// their cache line in (the ARM926 does not allocate on write), so the stores hit the cache instead of going to PSRAM
/// one halfword at a time. ARM code (not Thumb) and no bounds checks inside: the checks are done once up front.
/// `xs`/`ys` from [`preview_map`].
pub fn preview_rgb565_fast(frame: &[u8], dst: &mut [u16], w: usize, h: usize, xs: &[u16], ys: &[u16]) -> bool {
    if w == 0 || h == 0 || w > TEST_W || h > SRC_H || dst.len() < w * h || frame.len() != 2 * TEST_W * TEST_H
        || xs.len() < w || ys.len() < h
        || xs[..w].iter().any(|&x| x as usize >= SRC_W) || ys[..h].iter().any(|&y| y as usize >= SRC_H)
    {
        return false;
    }
    // SAFETY: every index below is a source line < SRC_H times SRC_W plus a column < SRC_W (checked above), inside
    // each plane; outputs are row * w + col with row < h, col < w, inside dst (checked above).
    unsafe { convert(frame.as_ptr(), dst.as_mut_ptr(), w, h, xs.as_ptr(), ys.as_ptr()) };
    true
}

/// The loop of [`preview_rgb565_fast`]. ARM code with only primitive operations inside (address arithmetic on
/// `usize`, `while`, raw loads/stores): the crate is Thumb, and Thumb helpers such as `ptr::add` or `Range::next` are
/// not inlined into ARM code, so each would cost a call per pixel.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
unsafe fn convert(frame: *const u8, dst: *mut u16, w: usize, h: usize, xs: *const u16, ys: *const u16) {
    const CHUNK: usize = 16;
    let luma = frame as usize;
    let uv = luma + TEST_W * TEST_H;
    let clamp = CLAMP.as_ptr() as usize;
    let (dst, xs, ys) = (dst as usize, xs as usize, ys as usize);
    let off = CLAMP_OFF;
    let mut row = 0;
    while row < h {
        let line = unsafe { *((ys + 2 * row) as *const u16) } as usize * SRC_W;
        let out = dst + 2 * row * w;
        let mut k = 0;
        while k < w {
            let end = if w - k > CHUNK { k + CHUNK } else { w };
            // Pull the output's cache lines in (no write-allocate on the ARM926).
            #[cfg(target_arch = "arm")]
            unsafe {
                core::arch::asm!("ldrh {t}, [{a}]", "ldrh {t}, [{b}]", a = in(reg) out + 2 * k, b = in(reg) out + 2 * (end - 1),
                    t = out(reg) _, options(nostack, readonly, preserves_flags));
            }
            while k < end {
                let i = line + unsafe { *((xs + 2 * k) as *const u16) } as usize;
                unsafe {
                    let l = 298 * (*((luma + i) as *const u8) as i32 - 16) + 128;
                    let u = *((uv + (i & !1)) as *const u8) as i32 - 128;
                    let v = *((uv + (i | 1)) as *const u8) as i32 - 128;
                    let r = *((clamp as isize + (((l + 409 * v) >> 8) + off) as isize) as *const u8) as u16;
                    let g = *((clamp as isize + (((l - 100 * u - 208 * v) >> 8) + off) as isize) as *const u8) as u16;
                    let b = *((clamp as isize + (((l + 516 * u) >> 8) + off) as isize) as *const u8) as u16;
                    *((out + 2 * k) as *mut u16) = ((r & 248) << 8) | ((g & 252) << 3) | (b >> 3);
                }
                k += 1;
            }
        }
        row += 1;
    }
}

#[test]
fn fast_preview_matches_reference() {
    const N: usize = TEST_W * TEST_H;
    static mut FRAME: [u8; 2 * N] = [0; 2 * N];
    static mut A: [u16; N] = [0; N];
    static mut B: [u16; N] = [1; N];
    // SAFETY: only this test touches these statics.
    let (frame, ra, rb) = unsafe {
        (&mut *core::ptr::addr_of_mut!(FRAME), &mut *core::ptr::addr_of_mut!(A), &mut *core::ptr::addr_of_mut!(B))
    };
    let mut seed = 0x1234_5678u32;
    for b in frame.iter_mut() {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        *b = (seed >> 16) as u8;
    }
    for &(w, h) in &[(240usize, 180usize), (320, 240), (160, 120), (2, 2), (240, 176), (240, 320), (120, 160)] {
        let (a, b) = (&mut ra[..w * h], &mut rb[..w * h]);
        b.fill(1);
        let (mut xs, mut ys) = ([0u16; TEST_W], [0u16; SRC_H]);
        preview_map(w, h, &mut xs, &mut ys);
        assert!(preview_rgb565(frame, a, w, h));
        assert!(preview_rgb565_fast(frame, b, w, h, &xs, &ys));
        assert_eq!(a, b, "{w}x{h}");
    }
}

pub fn preview_complete(buf: &[u8], marker: u32) -> bool {
    let bytes = 2 * TEST_W * TEST_H;
    buf.len() == bytes + 64 && buf[bytes..].iter().all(|&b| b == 0xa5)
        && buf[..bytes].chunks_exact(TEST_W).all(|r| r[TEST_W-4..] != marker.to_le_bytes())
}

#[test]
fn preview_rejects_partial_or_overrun_dma() {
    const N: usize = 2 * TEST_W * TEST_H;
    let mut buf = [0; N + 64];
    buf[N..].fill(0xa5);
    assert!(preview_complete(&buf, 1));
    assert!(!preview_complete(&buf[..N], 1));
    buf[N-4] = 1;
    assert!(!preview_complete(&buf, 1));
    buf[N-4] = 0;
    buf[N] = 1;
    assert!(!preview_complete(&buf, 1));
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DmaReport {
    /// Number of changed row tails in Y and UV, respectively.
    pub rows: [u16; 2],
    pub guard_ok: bool,
}

/// Called after stopping DMA. Remove untouched markers before measuring luma.
/// A real pixel sequence equal to the marker is indistinguishable from a gap.
pub fn inspect_dma(buf: &mut [u8], marker: u32) -> DmaReport {
    let mut report = DmaReport::default();
    let plane = TEST_W * TEST_H;
    if buf.len() != 2 * plane + 64 {
        return report;
    }
    let (pixels, guard) = buf.split_at_mut(2 * plane);
    report.guard_ok = guard.iter().all(|&b| b == 0xa5);
    for (i, row) in pixels.chunks_exact_mut(TEST_W).enumerate() {
        let tail = &mut row[TEST_W - 4..];
        if tail == marker.to_le_bytes() {
            tail.fill(0);
        } else {
            report.rows[i / TEST_H] += 1;
        }
    }
    report
}

#[test]
fn diagnostic_distinguishes_black_rows_from_missing_dma() {
    const N: usize = TEST_W * TEST_H;
    let mut buf = [0u8; 2 * N + 64];
    let mark = 0x5ac3_a53cu32;
    for row in buf[..2 * N].chunks_exact_mut(TEST_W) {
        row[TEST_W - 4..].copy_from_slice(&mark.to_le_bytes());
    }
    buf[2 * N..].fill(0xa5);
    buf[..N + N / 2].fill(0);
    let r = inspect_dma(&mut buf, mark);
    assert_eq!(r.rows, [240, 120]);
    assert!(r.guard_ok);
    assert!(buf[..2 * N].iter().all(|&b| b == 0));
    buf[2 * N] = 0;
    assert!(!inspect_dma(&mut buf, mark).guard_ok);
    assert!(!inspect_dma(&mut buf[..N], mark).guard_ok);
}
