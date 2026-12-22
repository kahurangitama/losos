//! Bluetooth controller (a separate Cortex-M4) start test, reproducing what the stock "Bluetooth ON" does
//! (`ps.bin 0x3c23a` -> `0x3bd00`, see docs/BLUETOOTH.md). Run only on request from the Hardware page; never at boot.
//!
//! E281 hardware observations and inferred register meanings are in docs/BLUETOOTH.md.
use crate::hw::{clr, delay_ms, millis, rd, wr};

#[cfg(not(feature = "bt-trial"))]
static BLOB_A: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/blob_a.bin"));
#[cfg(feature = "bt-trial")]
#[link_section = ".bt_image"]
static IMAGE_A: [u8; 0x37d4] = *include_bytes!(concat!(env!("OUT_DIR"), "/blob_a.bin"));
#[cfg(feature = "bt-trial")]
static BLOB_A: &[u8] = &IMAGE_A;
#[cfg(not(feature = "bt-trial"))]
static BLOB_B: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/blob_b.bin"));
#[cfg(feature = "bt-trial")]
#[link_section = ".bt_image"]
static IMAGE_B: [u8; 0x326c8] = *include_bytes!(concat!(env!("OUT_DIR"), "/blob_b.bin"));
#[cfg(feature = "bt-trial")]
static BLOB_B: &[u8] = &IMAGE_B;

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
const WIN_BASE: usize = 0x0437_4000; // blob B, 240 KB reserved at the top of the PSRAM
const WIN_LEN: u32 = 0x3c000;
const SHARED: usize = 0x3010_0000; // 1 KB dual-port memory shared with the M4

fn copy(dst: usize, src: &[u8]) {
    for (i, w) in src.chunks(4).enumerate() {
        let mut b = [0u8; 4];
        b[..w.len()].copy_from_slice(w);
        wr(dst + i * 4, u32::from_le_bytes(b));
    }
}

static mut STEP: u32 = 0;
#[cfg(feature = "bt-trial")]
static mut FIRST_START: bool = true;
/// Shared memory 300 ms after the stage 11 probe starts.
#[cfg(feature = "bt-trial")]
static mut LIVE: [u32; 256] = [0; 256];

#[cfg(feature = "bt-trial")]
static mut LINK: [u32; 24 + 1280] = [0; 24 + 1280];

#[cfg(feature = "bt-trial")]
static mut RF: [u32; 4] = [0; 4];

/// Compare the M4's radio startup writes without changing those registers.
#[cfg(feature = "bt-trial")]
fn rf_snapshot(at: usize) {
    let ldo = crate::hw::adi_read_checked(0x8200_146c).map_or(2, |v| v & 1);
    let glb_bit = (rd(0x8b00_02c8) >> 11) & 1;
    unsafe { RF[at] = ldo | glb_bit << 2 };
}

/// UART2 snapshots before release and at the two mailbox samples.
/// No TXD/RXD FIFO access, control writes or IRQ acknowledgements.
#[cfg(feature = "bt-trial")]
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
#[cfg(feature = "bt-trial")]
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
static mut WALK: usize = 0;
#[cfg(not(feature = "bt-trial"))]
static mut WALK_P: usize = 0;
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
///   3 execute in place from flash (the RAM copy of the firmware overlaps the window)
///   4 two test words in the window   5 first 64 KB of blob B   6 rest of blob B
///   7 install parameter block + cache clean + verify   8 window registers   9 control bits + clock bit 0
///   10 release the M4 reset, wait 300 ms, read the shared memory
pub fn start() -> [u32; 4] {
    #[cfg(feature = "bt-trial")]
    if pairing::active() {
        return unsafe { LAST_RUN };
    }
    let r = start_step();
    // SAFETY: single-threaded, only called from the UI loop.
    unsafe { LAST_RUN = r };
    r
}

#[cfg(feature = "bt-trial")]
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

#[cfg(feature = "bt-trial")]
pub fn pair_laptop(addr: [u8; 6]) -> Result<(), u16> {
    start_pairing(Some(addr))
}

#[cfg(feature = "bt-trial")]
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

#[cfg(feature = "bt-trial")]
fn stop_pairing() {
    wr(RESET_SET, M4_RESET);
    // Restore IRAM access and power off in the stock shutdown order.
    crate::hw::set(GLB_CTRL, 0x0008_0000 | 0x1c);
    wr(APB_OFF, 0x21);
    crate::hw::set(PD_B, 1 << 18);
    crate::hw::set(PD_B, 1 << 16);
    crate::hw::set(PD_A, 1 << 25);
    let start = millis();
    while (rd(PD_STATUS) >> 10) & 0x1f != 7 && millis().wrapping_sub(start) < 100 {}
    pairing::stop();
    unsafe {
        STEP = 0;
        // The next start reloads the original controller image and its RAM tables.
        FIRST_START = true;
    }
}

/// A headset is connected.
#[cfg(feature = "bt-trial")]
pub fn headset() -> bool {
    pairing::headset()
}

/// Serve the headset while an application plays.
#[cfg(feature = "bt-trial")]
pub fn sound_poll() {
    if sound::active() {
        pairing::sound_step();
    }
}

#[cfg(feature = "bt-trial")]
pub fn pair_poll() -> Option<sc_hal::BtPair> {
    let result = pairing::poll();
    if matches!(result, Some(sc_hal::BtPair::Failed(_))) {
        stop_pairing();
    }
    result
}

/// Extended inquiry from stage 12 on, as stage 14 of `start` does.
#[cfg(feature = "bt-trial")]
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
#[cfg(feature = "bt-trial")]
pub fn off() {
    if unsafe { STEP > 0 } || pairing::active() {
        pairing::hang_up();
        stop_pairing();
    }
}

#[cfg(feature = "bt-trial")]
pub fn file() -> Option<sc_hal::BtPart<'static>> {
    pairing::file()
}

#[cfg(feature = "bt-trial")]
pub fn bond() -> Option<([u8; 6], [u8; 16], bool)> {
    pairing::bond()
}

/// Wait for a known device without pairing again.
#[cfg(feature = "bt-trial")]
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

#[cfg(feature = "bt-trial")]
pub fn send_want() -> Option<(u32, &'static mut [u8])> {
    pairing::send_want()
}

#[cfg(feature = "bt-trial")]
pub fn send_loaded(ok: bool) {
    pairing::send_loaded(ok)
}

#[cfg(feature = "bt-trial")]
pub fn send_cancel() {
    pairing::send_cancel()
}

#[cfg(feature = "bt-trial")]
pub fn send_start(name: &[u8], size: usize) -> bool {
    pairing::send_start(name, size)
}

#[cfg(feature = "bt-trial")]
pub fn send_progress() -> Option<sc_bluetooth::opp_client::Progress> {
    pairing::send_progress()
}

#[cfg(feature = "bt-trial")]
pub fn file_offer() -> Option<(&'static [u8], Option<u32>)> {
    pairing::offer()
}

#[cfg(feature = "bt-trial")]
pub fn file_answer(accept: bool) {
    pairing::answer(accept);
}

#[cfg(feature = "bt-trial")]
pub fn file_done(stored: bool) {
    pairing::file_done(stored);
}

#[cfg(feature = "bt-trial")]
pub fn pair_confirm(accept: bool) {
    pairing::confirm(accept);
}

#[cfg(feature = "bt-trial")]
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
#[cfg(feature = "bt-trial")]
pub fn indicator() -> Option<bool> {
    // SAFETY: single-threaded, only called from the UI loop.
    let (step, last) = unsafe { (STEP, LAST_RUN) };
    (step >= 12 && !matches!(last[0], 0xe0..=0xe5 | 0xec)).then(pairing::headset_connected)
}

#[cfg(feature = "bt-trial")]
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
    let fail = |code: u32, v: u32| -> [u32; 4] {
        unsafe { STEP = 0 };
        [code, v, 0, 0]
    };
    if BLOB_A.len() != 0x37d4 || BLOB_B.len() != 0x326c8 {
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
            // Power the domain: assert the reset, drop the power-down bits, wait until the status field reads 0.
            wr(RESET_SET, M4_RESET);
            clr(PD_A, 1 << 25);
            clr(PD_B, 1 << 18);
            clr(PD_B, 1 << 16);
            let t = millis();
            while (rd(PD_STATUS) >> 10) & 0x1f != 0 && millis().wrapping_sub(t) < 100 {}
            info = (rd(PD_STATUS) >> 10) & 0x1f;
            if info != 0 {
                return fail(0xe1, info);
            }
        }
        2 => {
            copy(IRAM_DST, BLOB_A);
            info = rd(IRAM_DST);
            if info != u32::from_le_bytes(BLOB_A[..4].try_into().unwrap()) {
                return fail(0xe2, info);
            }
        }
        #[cfg(feature = "bt-trial")]
        3 => {
            // Linker reserves the physical window. Never remap a running RAM trial.
            info = WIN_BASE as u32;
        }
        #[cfg(not(feature = "bt-trial"))]
        3 => {
            // The firmware normally runs from a copy of itself at 0x0430_0000.. (cpu::set_ram_exec) that reaches well past the window.
            // Go back to executing in place from flash first; settings can not be saved after this until the next boot.
            // SAFETY: only remaps the ROM section; addresses do not change.
            unsafe { crate::cpu::set_ram_exec(false, 0x0010_0000, 0, 0x0430_0000) };
            info = crate::cpu::runs_from(0x0010_0000, 0x0430_0000) as u32;
        }
        4 => {
            // One word in the window and one at its far end.
            wr(WIN_BASE + 0x1000, 0x1234_5678);
            wr(WIN_BASE + WIN_LEN as usize - 4, 0x8765_4321);
            info = rd(WIN_BASE + 0x1000) ^ rd(WIN_BASE + WIN_LEN as usize - 4);
        }
        5 => {
            copy(WIN_BASE, &BLOB_B[..0x10000]);
            info = rd(WIN_BASE + 0xfffc);
        }
        6 => {
            copy(WIN_BASE + 0x10000, &BLOB_B[0x10000..]);
            info = rd(WIN_BASE + BLOB_B.len() - 4);
        }
        7 => {
            #[cfg(feature = "bt-trial")]
            match params::load(unsafe { FIRST_START }) {
                Some(block) => copy(WIN_BASE, &block),
                None => return fail(0xe5, 0),
            }
            #[cfg(not(feature = "bt-trial"))]
            for i in 0..68 {
                wr(WIN_BASE + i * 4, 0);
            }
            // Include stage 4 scratch and invalidate before handing the window to the M4.
            crate::cpu::flush_inval_dcache(WIN_BASE as *const u8, WIN_LEN as usize);
            info = rd(WIN_BASE + 0x1000);
            if info != u32::from_le_bytes(BLOB_B[0x1000..0x1004].try_into().unwrap()) {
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
            #[cfg(feature = "bt-trial")]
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
            #[cfg(feature = "bt-trial")]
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
            unsafe { WALK = 0 };
            #[cfg(feature = "bt-trial")]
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
                #[cfg(feature = "bt-trial")]
                unsafe { LIVE[i] = word };
                changed += (word != unsafe { SNAP[i] }) as u32;
            }
            #[cfg(feature = "bt-trial")]
            {
                rf_snapshot(1);
                link_snapshot(2);
            }
            unsafe { STEP = 11 };
            return [0xc, iram, param, marker << 16 | changed];
        }
        #[cfg(feature = "bt-trial")]
        0 => return fail(0xe0, 0),
        #[cfg(feature = "bt-trial")]
        13.. => {
            unsafe { RF[3] = u32::MAX };
            let r = mailbox::scan(step == 13);
            unsafe {
                STEP = if step == 13 {13} else {14};
                mailbox::RESULT = r;
            }
            return r;
        }
        #[cfg(feature = "bt-trial")]
        12 => {
            // Stock PS 0x3c224..0x3c22c publishes SYSTMR_MS after ready.
            wr(SHARED + 0x32c, millis());
            let result = mailbox::probe();
            rf_snapshot(2);
            if result[0] == 0xec {
                wr(RESET_SET, M4_RESET);
                return fail(0xec, result[1]);
            }
            unsafe { STEP = 12 };
            return result;
        }
        #[cfg(not(feature = "bt-trial"))]
        12 => {
            // Watch: sample the shared memory every 10 ms for 2 s. Row: [0xe, idx | distinct values << 16, first value, last value]
            // of the first word that changes (distinct counts the changes of that word).
            let mut refw = [0u32; 256];
            for i in 0..256 {
                refw[i] = rd(SHARED + i * 4);
            }
            let (mut idx, mut first, mut last, mut distinct) = (usize::MAX, 0u32, 0u32, 0u32);
            let t = millis();
            while millis().wrapping_sub(t) < 2000 {
                if idx == usize::MAX {
                    for i in 0..256 {
                        let v = rd(SHARED + i * 4);
                        if v != refw[i] {
                            idx = i;
                            first = refw[i];
                            last = v;
                            distinct = 1;
                            break;
                        }
                    }
                } else {
                    let v = rd(SHARED + idx * 4);
                    if v != last {
                        last = v;
                        distinct += 1;
                    }
                }
                delay_ms(10);
            }
            unsafe { STEP = 12 };
            return [0xe, if idx == usize::MAX { 0xfff } else { idx as u32 | distinct << 16 }, first, last];
        }
        #[cfg(not(feature = "bt-trial"))]
        _ => {
            // Viewer, part 1: the parameter-block words the controller changed (index, new, old), part 2: shared-memory pairs that are not zero.
            let mut j = unsafe { WALK_P };
            while j < 68 && ((19..=20).contains(&j) || rd(WIN_BASE + j * 4) == unsafe { SNAP_PARAM[j] }) {
                j += 1;
            }
            if j < 68 {
                unsafe { WALK_P = j + 1 };
                unsafe { STEP = 12 };
                return [0xd, j as u32, rd(WIN_BASE + j * 4), unsafe { SNAP_PARAM[j] }];
            }
            unsafe { WALK_P = 0 };
            // Viewer: each press shows the next pair of shared-memory words that are not zero (index, word, word).
            let mut i = unsafe { WALK };
            while i < 256 && rd(SHARED + i * 4) == 0 && rd(SHARED + i * 4 + 4) == 0 {
                i += 2;
            }
            let r = if i < 256 { [0xb, i as u32, rd(SHARED + i * 4), rd(SHARED + i * 4 + 4)] } else { [0xb, 0xfff, 0, 0] };
            unsafe { WALK = if i < 256 { i + 2 } else { 0 } };
            unsafe { STEP = 12 };
            return r;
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

#[cfg(feature = "bt-trial")]
mod mailbox;
#[cfg(feature = "bt-trial")]
mod pairing;
#[cfg(feature = "bt-trial")]
pub mod sound;
#[cfg(feature = "bt-trial")]
mod params;
