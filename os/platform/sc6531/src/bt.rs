//! Bluetooth controller (a separate Cortex-M4) start test, reproducing what the stock "Bluetooth ON" does
//! (`ps.bin 0x3c23a` -> `0x3bd00`, see docs/BLUETOOTH.md). Run only on request from the Hardware page; never at boot.
//!
//! E281 hardware observations and inferred register meanings are in docs/BLUETOOTH.md.
use crate::hw::{clr, delay_ms, millis, rd, wr};

/// The controller's code, cut from the phone's own stock firmware (tools/bt_extract.py). All zeros when not extracted.
static IMAGE_A: [u8; 0x37d4] = *include_bytes!(concat!(env!("OUT_DIR"), "/blob_a.bin"));
/// Linked at the controller's window (vendor/ergo/e281/layout.x): in the running firmware it already is where the
/// controller executes it. The processor never uses this address itself, see `fresh`.
#[link_section = ".bt_image"]
static IMAGE_B: [u8; IMAGE_B_LEN] = *include_bytes!(concat!(env!("OUT_DIR"), "/blob_b.bin"));
const IMAGE_B_LEN: usize = 0x326c8;

const APB_STATUS: usize = 0x8b00_00a8; // read: clock enables
const APB_ON: usize = 0x8b00_10a8; // write 1 = set
const APB_OFF: usize = 0x8b00_20a8; // write 1 = clear
const RESET_SET: usize = 0x8b00_1068;
const RESET_CLEAR: usize = 0x8b00_2068;
const M4_RESET: u32 = 1 << 26;
const PD_A: usize = 0x8b00_0274; // bit 25
const PD_B: usize = 0x8b00_022c; // bits 18, 16
const PD_STATUS: usize = 0x8b00_0278; // bits 14:10, 0 = settled
const WIN_ENABLE: usize = 0x8b00_02a0;
const WIN_OFFSET: usize = 0x8b00_02a8;
const WIN_SIZE: usize = 0x8b00_02b0;
const GLB_CTRL: usize = 0x8b00_0280;
const IRAM_DST: usize = 0x4000_2800; // blob A (vector table + tables), ARM9 view of the shared IRAM
const WIN_BASE: usize = 0x0437_4000; // blob B, 240 KB left out of the firmware by its layout
const WIN_LEN: u32 = 0x3c000;
const SHARED: usize = 0x3010_0000; // 1 KB dual-port memory shared with the M4

fn copy(dst: usize, src: &[u8]) {
    for (i, w) in src.chunks(4).enumerate() {
        let mut b = [0u8; 4];
        b[..w.len()].copy_from_slice(w);
        wr(dst + i * 4, u32::from_le_bytes(b));
    }
}

/// Where the flash holds byte `at` of blob B. The firmware's own megabyte shows the copy in RAM, so it is read past that.
#[cfg(not(feature = "ram-trial"))]
fn stored(at: usize) -> usize {
    core::ptr::addr_of!(IMAGE_B) as usize - 0x0010_0000 + crate::cpu::NOR_ALIAS + at
}

/// Put a part of blob B back to what it was before the controller ran. Result: its last word.
#[cfg(not(feature = "ram-trial"))]
fn fresh(part: core::ops::Range<usize>) -> Result<u32, u32> {
    let last = WIN_BASE + part.end - 4;
    for at in part.step_by(4) {
        wr(WIN_BASE + at, rd(stored(at)));
    }
    Ok(rd(last))
}

/// The same for a firmware loaded into RAM, which has only the copy the controller executes. The controller writes to the
/// first [`WRITTEN`] pages (measured, docs/BLUETOOTH.md): those with contents are kept from before the first start, the
/// others are zeros. Any other page that changed is an error.
#[cfg(feature = "ram-trial")]
fn fresh(part: core::ops::Range<usize>) -> Result<u32, u32> {
    crate::cpu::flush_inval_dcache(WIN_BASE as *const u8, WIN_LEN as usize);
    // SAFETY: single-threaded, only called from the UI loop.
    let (kept, sums, first) = unsafe { (&mut *core::ptr::addr_of_mut!(KEPT), &mut *core::ptr::addr_of_mut!(SUMS), FIRST_LOAD) };
    let last = part.end == IMAGE_B_LEN;
    for at in part.step_by(PAGE) {
        let page = at / PAGE;
        let words = || (at..(at + PAGE).min(IMAGE_B_LEN)).step_by(4).map(|i| WIN_BASE + i).enumerate();
        if page < WRITTEN {
            let slot = KEPT_PAGES.iter().position(|&k| k == page);
            for (n, addr) in words() {
                match slot {
                    Some(k) if first => kept[k][n] = rd(addr),
                    Some(k) => wr(addr, kept[k][n]),
                    None => wr(addr, 0),
                }
            }
            continue;
        }
        let sum = words().fold(0u32, |a, (_, addr)| a.rotate_left(5) ^ rd(addr));
        if first {
            sums[page] = sum;
        } else if sums[page] != sum {
            return Err(page as u32);
        }
    }
    if last {
        unsafe { FIRST_LOAD = false };
    }
    Ok(0)
}
#[cfg(feature = "ram-trial")]
const PAGE: usize = 4096;
#[cfg(feature = "ram-trial")]
const WRITTEN: usize = 10;
#[cfg(feature = "ram-trial")]
const KEPT_PAGES: [usize; 4] = [0, 1, 8, 9];
#[cfg(feature = "ram-trial")]
static mut KEPT: [[u32; PAGE / 4]; KEPT_PAGES.len()] = [[0; PAGE / 4]; KEPT_PAGES.len()];
#[cfg(feature = "ram-trial")]
static mut SUMS: [u32; IMAGE_B_LEN.div_ceil(PAGE)] = [0; IMAGE_B_LEN.div_ceil(PAGE)];
#[cfg(feature = "ram-trial")]
static mut FIRST_LOAD: bool = true;

static mut STEP: u32 = 0;
static mut FIRST_START: bool = true;
/// Shared memory 300 ms after the stage 11 probe starts.
static mut LIVE: [u32; 256] = [0; 256];

static mut LINK: [u32; 24 + 1280] = [0; 24 + 1280];

static mut RF: [u32; 4] = [0; 4];

/// Compare the M4's radio startup writes without changing those registers.
fn rf_snapshot(at: usize) {
    let ldo = crate::hw::adi_read_checked(0x8200_146c).map_or(2, |v| v & 1);
    let glb_bit = (rd(0x8b00_02c8) >> 11) & 1;
    unsafe { RF[at] = ldo | glb_bit << 2 };
}

/// UART2 snapshots before release and at the two mailbox samples.
/// No TXD/RXD FIFO access, control writes or IRQ acknowledgements.
fn link_snapshot(stage: usize) {
    for (i, offset) in [8, 12, 16, 24, 28, 32, 36, 44].into_iter().enumerate() {
        unsafe { LINK[stage * 8 + i] = rd(0x8500_0000 + offset) };
    }
    if stage == 2 && rd(SHARED + 0x3dc) == 0x043a_6000 && rd(SHARED + 0x3e0) == 0x1400 {
        // Fixed range inside the reserved window. Never dereference a device-supplied pointer.
        crate::cpu::flush_inval_dcache(0x043a_6000 as *const u8, 0x1400);
        for i in 0..1280 {
            unsafe { LINK[24 + i] = rd(0x043a_6000 + 4 * i) };
        }
    }
}

/// Expose only the saved samples, never direct host-selected MMIO.
pub fn sample(index: u32) -> Option<u32> {
    // SAFETY: Hardware page and console are serialized by the main loop.
    unsafe {
        match index {
            0..=255 if STEP >= 10 => Some(SNAP[index as usize]),
            256..=511 if STEP >= 11 => Some(LIVE[index as usize - 256]),
            512..=1815 if STEP >= 11 => Some(LINK[index as usize - 512]),
            1816..=1848 if STEP >= 12 => Some(mailbox::TRACE[index as usize - 1816]),
            1849..=1852 if STEP >= 13 => Some(mailbox::RESULT[index as usize - 1849]),
            1853..=1860 if STEP >= 13 => Some(mailbox::STATS[index as usize - 1853]),
            1861..=1864 if STEP >= 13 => Some(RF[index as usize - 1861]),
            1865..=1928 => Some(pairing::sample(index as usize - 1865)),
            1929..=1932 => Some(LAST_RUN[index as usize - 1929]),
            1933..=1936 => Some(sound::sample(index - 1933)),
            _ => None,
        }
    }
}

static mut SNAP: [u32; 256] = [0; 256];
/// IRAM above blob A (where the M4's stack would be, SP = 0x47d8 in its view = ARM9 0x40006fd8) and the parameter block, before the release.
static mut SNAP_IRAM: [u32; 1024] = [0; 1024];
static mut SNAP_PARAM: [u32; 68] = [0; 68];
const IRAM_TOP: usize = 0x4000_6000;
static mut WAS_OFF: bool = false;

/// One stage of the start per call (a hang then shows which stage it was: the page is redrawn between calls).
/// Result: [stage just done, a value read back, shared memory word 0, word 1]. Stage `0xe0` = no image, `0xe1` = power domain did not settle,
/// `0xe2` = copy verify failed (the sequence restarts from stage 1 on the next call).
///   1 clock bit 29 on + power domain on (waits for the status to settle)
///   2 blob A to the shared IRAM
///   3 check that the layout keeps the firmware out of the window
///   4 two test words in the window   5 first 64 KB of blob B   6 rest of blob B
///   7 install parameter block + cache clean + verify   8 window registers   9 control bits + clock bit 0
///   10 release the M4 reset, wait 300 ms, read the shared memory
pub fn start() -> [u32; 4] {
    if pairing::active() {
        return unsafe { LAST_RUN };
    }
    let r = start_step();
    // SAFETY: single-threaded, only called from the UI loop.
    unsafe { LAST_RUN = r };
    r
}

pub fn visible(on: bool) -> Result<(), u16> {
    if !on {
        if pairing::active() {
            pairing::hang_up();
            stop_pairing();
        }
        return Ok(());
    }
    start_pairing(None)
}

pub fn pair_laptop(addr: [u8; 6]) -> Result<(), u16> {
    start_pairing(Some(addr))
}

fn start_pairing(peer: Option<[u8; 6]>) -> Result<(), u16> {
    if unsafe { STEP < 12 } || pairing::active() {
        return Err(0x0c1a);
    }
    let found = unsafe { (*core::ptr::addr_of!(mailbox::LAST)).as_ref() };
    // Major device class 4: audio.
    let audio = found.is_some_and(|s| {
        s.devices[..s.found as usize].iter().any(|d| Some(d.addr) == peer && d.class[1] & 0x1f == 4)
    });
    let scan = if peer.is_some() { 0 } else { 3 };
    match mailbox::pairing_setup(scan) {
        Ok(()) => {
            pairing::begin(peer, audio);
            let c = status().controller.unwrap_or_default();
            pairing::set_acl(c.acl_bytes, c.acl_packets);
            Ok(())
        }
        Err(op) => {
            stop_pairing();
            Err(op)
        }
    }
}

/// The state of the controller's power domain: 0 on, 7 off.
fn power_state() -> u32 {
    (rd(PD_STATUS) >> 10) & 0x1f
}

/// Wait at most 100 ms for a state of the power domain. Result: the state reached.
fn power_wait(state: u32) -> u32 {
    let start = millis();
    while power_state() != state && millis().wrapping_sub(start) < 100 {}
    power_state()
}

/// The controller stays in reset. Result: 0 when the domain is on.
fn power_up() -> u32 {
    wr(RESET_SET, M4_RESET);
    clr(PD_A, 1 << 25);
    clr(PD_B, 1 << 18);
    clr(PD_B, 1 << 16);
    power_wait(0)
}

fn power_down() {
    crate::hw::set(PD_B, 1 << 18);
    crate::hw::set(PD_B, 1 << 16);
    crate::hw::set(PD_A, 1 << 25);
    power_wait(7);
}

fn stop_pairing() {
    wr(RESET_SET, M4_RESET);
    // Restore IRAM access and power off in the stock shutdown order.
    crate::hw::set(GLB_CTRL, 0x0008_0000 | 0x1c);
    wr(APB_OFF, 0x21);
    power_down();
    pairing::stop();
    unsafe {
        STEP = 0;
        // The next start reloads the original controller image and its RAM tables.
        FIRST_START = true;
    }
}

/// A headset is connected.
pub fn headset() -> bool {
    pairing::headset()
}

/// Serve the headset while an application plays.
pub fn sound_poll() {
    if sound::active() {
        pairing::sound_step();
    }
}

pub fn pair_poll() -> Option<sc_hal::BtPair> {
    let result = pairing::poll();
    if matches!(result, Some(sc_hal::BtPair::Failed(_))) {
        stop_pairing();
    }
    result
}

/// Extended inquiry from stage 12 on, as stage 14 of `start` does.
pub fn search() -> Option<[u32; 4]> {
    if pairing::active() || unsafe { STEP < 12 } {
        return None;
    }
    unsafe { RF[3] = u32::MAX };
    let r = mailbox::scan(false);
    unsafe {
        STEP = 14;
        mailbox::RESULT = r;
        LAST_RUN = r;
    }
    Some(r)
}

/// The stock shutdown order of `stop_pairing`; nothing to do before stage 1.
pub fn off() {
    if unsafe { STEP > 0 } || pairing::active() {
        pairing::hang_up();
        stop_pairing();
    }
}

pub fn file() -> Option<sc_hal::BtPart<'static>> {
    pairing::file()
}

pub fn bond() -> Option<([u8; 6], [u8; 16], bool)> {
    pairing::bond()
}

/// Wait for a known device without pairing again.
pub fn restore(addr: [u8; 6], key: [u8; 16], audio: bool) -> bool {
    if unsafe { STEP < 12 } || pairing::active() {
        return false;
    }
    if mailbox::pairing_setup(2).is_err() {
        stop_pairing();
        return false;
    }
    pairing::begin_bonded(addr, key, audio);
    let c = status().controller.unwrap_or_default();
    pairing::set_acl(c.acl_bytes, c.acl_packets);
    true
}

pub fn send_want() -> Option<(u32, &'static mut [u8])> {
    pairing::send_want()
}

pub fn send_loaded(ok: bool) {
    pairing::send_loaded(ok)
}

pub fn send_cancel() {
    pairing::send_cancel()
}

pub fn send_start(name: &[u8], size: usize) -> bool {
    pairing::send_start(name, size)
}

pub fn send_progress() -> Option<sc_bluetooth::opp_client::Progress> {
    pairing::send_progress()
}

pub fn file_offer() -> Option<(&'static [u8], Option<u32>)> {
    pairing::offer()
}

pub fn file_answer(accept: bool) {
    pairing::answer(accept);
}

pub fn file_done(stored: bool) {
    pairing::file_done(stored);
}

pub fn pair_confirm(accept: bool) {
    pairing::confirm(accept);
}

pub fn link_test(addr: [u8; 6]) -> Result<(), u8> {
    if pairing::active() || unsafe { STEP < 13 } {
        return Err(0xff);
    }
    let result = mailbox::link_test(addr);
    // A timeout could leave a pending page or an open link. Reset ends either.
    if matches!(result, Err(0xff)) {
        wr(RESET_SET, M4_RESET);
        unsafe { STEP = 0 };
    }
    result
}

/// Result of the last `start` call, for the Bluetooth page.
static mut LAST_RUN: [u32; 4] = [0; 4];

/// Decode what the test has seen so far. Only saved results, no controller access.
/// `None` = off, otherwise whether the headset's sound channel is up.
pub fn indicator() -> Option<bool> {
    // SAFETY: single-threaded, only called from the UI loop.
    let (step, last) = unsafe { (STEP, LAST_RUN) };
    (step >= 12 && !matches!(last[0], 0xe0..=0xe5 | 0xec)).then(pairing::headset_connected)
}

pub fn status() -> sc_hal::BtStatus {
    use sc_hal::{BtController, BtDevice, BtScan, BtStatus};
    // SAFETY: single-threaded, only called from the UI loop.
    let (step, last) = unsafe { (STEP, LAST_RUN) };
    let mut out = BtStatus {
        stage: step.min(255) as u8,
        error: if matches!(last[0], 0xe0..=0xe5 | 0xec) { last[0] as u8 } else { 0 },
        ..Default::default()
    };
    if step >= 12 {
        let t = unsafe { mailbox::TRACE };
        // One captured Command Complete: words [.., .., .., length, packet 0..15].
        let event = |at: usize, op: u16, size: usize| -> Option<[u8; 16]> {
            let n = t[at + 3] as usize;
            let mut b = [0u8; 16];
            for i in 0..4 {
                b[4 * i..4 * i + 4].copy_from_slice(&t[at + 4 + i].to_le_bytes());
            }
            let o = op.to_le_bytes();
            (n == size + 7 && b[..3] == [4, 14, size as u8 + 4] && b[3] != 0 && b[4..7] == [o[0], o[1], 0]).then_some(b)
        };
        let mut c = BtController { reset: event(0, 0x0c03, 0).is_some(), ..Default::default() };
        if let Some(b) = event(8, 0x1005, 7) {
            c.acl_bytes = u16::from_le_bytes([b[7], b[8]]);
            c.acl_packets = u16::from_le_bytes([b[10], b[11]]);
        }
        if let Some(b) = event(16, 0x1001, 8) {
            c.hci_version = b[7];
            c.lmp_version = b[10];
        }
        if let Some(b) = event(24, 0x1003, 8) {
            let mut f = [0; 8];
            f.copy_from_slice(&b[7..15]);
            c.features = Some(f);
        }
        c.address_ok = t[32] == 3;
        out.controller = Some(c);
    }
    if step >= 13 {
        let (r, st) = unsafe { (mailbox::RESULT, mailbox::STATS) };
        let mut scan = BtScan {
            mode: st[0] as u8,
            status: r[0] as u8,
            hci_status: r[3] as u8,
            ms: st[1],
            frames: st[3],
            results: st[4],
            ignored: st[5],
            stray: st[6],
            reports: r[1] as u16,
            runs: unsafe { mailbox::RUNS },
            ..Default::default()
        };
        if let Some(s) = unsafe { (*core::ptr::addr_of!(mailbox::LAST)).as_ref() } {
            scan.device_count = s.found;
            scan.dropped = s.dropped;
            for (d, f) in scan.devices.iter_mut().zip(&s.devices[..s.found as usize]) {
                *d = BtDevice {
                    addr: f.addr,
                    class: u32::from_le_bytes([f.class[0], f.class[1], f.class[2], 0]),
                    rssi: f.rssi,
                    name: f.name,
                    name_len: f.name_len,
                    short_name: f.short_name,
                    heard: f.heard,
                    target: f.target,
                };
            }
        }
        out.scan = Some(scan);
    }
    out
}

fn start_step() -> [u32; 4] {
    // SAFETY: single-threaded, only called from the UI loop.
    let step = unsafe { STEP } + 1;
    // The whole shutdown: without it the controller keeps the shared IRAM and every later start fails at stage 2.
    let fail = |code: u32, v: u32| -> [u32; 4] {
        stop_pairing();
        [code, v, 0, 0]
    };
    if IMAGE_A[..4] == [0; 4] {
        return fail(0xe0, 0);
    }
    let info;
    match step {
        1 => {
            // The stock code switches APB bit 29 on while it works (and back off after, if it was off).
            let was_off = rd(APB_STATUS) & (1 << 29) == 0;
            unsafe { WAS_OFF = was_off };
            if was_off {
                wr(APB_ON, 1 << 29);
            }
            // Now and then the domain stops half way (status 0x12, cause unknown); switched off and on again it comes up.
            if power_up() != 0 {
                power_down();
                delay_ms(20);
            }
            info = power_up();
            if info != 0 {
                return fail(0xe1, info);
            }
        }
        2 => {
            copy(IRAM_DST, &IMAGE_A);
            info = rd(IRAM_DST);
            if info != u32::from_le_bytes(IMAGE_A[..4].try_into().unwrap()) {
                return fail(0xe2, info);
            }
        }
        3 => {
            // The layout keeps the firmware out of the window: blob B has to be linked exactly there.
            info = core::ptr::addr_of!(IMAGE_B) as u32;
            if info as usize % 0x10_0000 != WIN_BASE % 0x10_0000 {
                return fail(0xe0, info);
            }
        }
        4 => {
            // One word behind the image and one at the far end of the window.
            wr(WIN_BASE + 0x3_3000, 0x1234_5678);
            wr(WIN_BASE + WIN_LEN as usize - 4, 0x8765_4321);
            info = rd(WIN_BASE + 0x3_3000) ^ rd(WIN_BASE + WIN_LEN as usize - 4);
        }
        5 | 6 => match fresh(if step == 5 { 0..0x1_0000 } else { 0x1_0000..IMAGE_B_LEN }) {
            Ok(word) => info = word,
            Err(page) => return fail(0xe2, page),
        },
        7 => {
            match params::load(unsafe { FIRST_START }) {
                Some(block) => copy(WIN_BASE, &block),
                None => return fail(0xe5, 0),
            }
            // Include stage 4 scratch and invalidate before handing the window to the M4.
            crate::cpu::flush_inval_dcache(WIN_BASE as *const u8, WIN_LEN as usize);
            info = rd(WIN_BASE + 0x1000);
            #[cfg(not(feature = "ram-trial"))]
            if info != rd(stored(0x1000)) {
                return fail(0xe2, info);
            }
        }
        8 => {
            wr(APB_ON, 1 << 15);
            wr(WIN_ENABLE, 1);
            wr(WIN_OFFSET, (WIN_BASE as u32).wrapping_sub(0x0400_0000));
            wr(WIN_SIZE, WIN_LEN);
            info = rd(WIN_SIZE);
        }
        9 => {
            clr(GLB_CTRL, 0x0008_0000 | 0x1c);
            wr(APB_ON, 1);
            {
                rf_snapshot(0);
                link_snapshot(0);
            }
            info = rd(GLB_CTRL);
            for i in 0..256 {
                unsafe { SNAP[i] = rd(SHARED + i * 4) };
            }
            for i in 0..1024 {
                unsafe { SNAP_IRAM[i] = rd(IRAM_TOP + i * 4) };
            }
            for i in 0..68 {
                unsafe { SNAP_PARAM[i] = rd(WIN_BASE + i * 4) };
            }
        }
        10 => {
            // Release: stock writes the reset-set and then the reset-clear bit.
            unsafe { FIRST_START = false };
            wr(RESET_SET, M4_RESET);
            wr(RESET_CLEAR, M4_RESET);
            delay_ms(300);
            let mut a = [0u32; 256];
            for i in 0..256 {
                a[i] = rd(SHARED + i * 4);
            }
            let changed = (0..256).filter(|&i| a[i] != unsafe { SNAP[i] }).count() as u32;
            delay_ms(500);
            // words still changing half a second later: a running M4 would keep touching them
            let moving = (0..256).filter(|&i| rd(SHARED + i * 4) != a[i]).count() as u32;
            let nonzero = (0..256).filter(|&i| a[i] != 0).count() as u32;
            for i in 0..256 {
                unsafe { SNAP[i] = rd(SHARED + i * 4) };
            }
            if unsafe { WAS_OFF } {
                wr(APB_OFF, 1 << 29);
            }
            link_snapshot(1);
            unsafe { STEP = 10 };
            return [10, changed, moving, nonzero];
        }
        11 => {
            // Preserve the live mailbox. The stock ARM9 checks +0x3f0 as a halfword.
            let iram = (0..1024).filter(|&i| rd(IRAM_TOP + i * 4) != unsafe { SNAP_IRAM[i] }).count() as u32;
            let param = (0..68).filter(|&i| rd(WIN_BASE + i * 4) != unsafe { SNAP_PARAM[i] }).count() as u32;
            let marker = rd(SHARED + 0x3f0) & 0xffff;
            delay_ms(300);
            let mut changed = 0;
            for i in 0..256 {
                let word = rd(SHARED + i * 4);
                unsafe { LIVE[i] = word };
                changed += (word != unsafe { SNAP[i] }) as u32;
            }
            {
                rf_snapshot(1);
                link_snapshot(2);
            }
            unsafe { STEP = 11 };
            return [0xc, iram, param, marker << 16 | changed];
        }
        0 => return fail(0xe0, 0),
        13.. => {
            unsafe { RF[3] = u32::MAX };
            let r = mailbox::scan(step == 13);
            unsafe {
                STEP = if step == 13 {13} else {14};
                mailbox::RESULT = r;
            }
            return r;
        }
        12 => {
            // Stock PS 0x3c224..0x3c22c publishes SYSTMR_MS after ready.
            wr(SHARED + 0x32c, millis());
            let result = mailbox::probe();
            rf_snapshot(2);
            if result[0] == 0xec {
                return fail(0xec, result[1]);
            }
            unsafe { STEP = 12 };
            return result;
        }
    }
    unsafe { STEP = step };
    [step, info, 0, 0]
}

/// Bytes for `/BTDUMP.BIN`: shared memory (1024), the parameter block at the window start (272), IRAM `0x40002800..0x40007000` (18432).
pub fn dump(out: &mut [u8]) -> usize {
    const PARTS: [(usize, usize); 3] = [(SHARED, 1024), (WIN_BASE, 272), (IRAM_DST, 0x4800)];
    let total: usize = PARTS.iter().map(|p| p.1).sum();
    // Do not access an unpowered controller from the Hardware page.
    if unsafe { STEP } < 10 || out.len() < total {
        return 0;
    }
    let mut at = 0;
    for (base, len) in PARTS {
        for i in 0..len / 4 {
            out[at..at + 4].copy_from_slice(&rd(base + i * 4).to_le_bytes());
            at += 4;
        }
    }
    at
}

mod mailbox;
mod pairing;
pub mod sound;
mod params;
