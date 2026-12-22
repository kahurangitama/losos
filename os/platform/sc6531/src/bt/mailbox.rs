use super::{delay_ms, rd, wr, SHARED};
use sc_bluetooth::hci;

// ARM9 mapping from init_042ca4e8.bin + 0x1f40. Only fixed, word-aligned
// transfers. See E-BT-18 for the stock TX/RX notification sequence.
const TX: usize = SHARED + 0x400;
const RX: usize = SHARED + 0x5f4;
const TX_LEN: usize = SHARED + 0x3fc;
const RX_LEN: usize = SHARED + 0x3f8;
const SIGNAL: usize = 0x8b00_0160;
pub(super) static mut TRACE: [u32; 33] = [0; 33];

/// Raw interrupt status, channels 0..32: 29 = packet from the controller, 30 = our packet was taken.
const INTC0_RAW: usize = 0x8000_0004;
/// The last packet is still in the TX area.
static mut TX_BUSY: bool = false;
/// Taken in time, timed out, TX flag left after the ack, longest wait in ms;
/// RX flag there with the length, not there, left after the ack, unused.
pub(super) static mut MAIL_STATS: [u32; 8] = [0; 8];

fn count(index: usize) {
    unsafe { MAIL_STATS[index] += 1 }
}

fn raised(channel: u32) -> bool {
    rd(INTC0_RAW) & (1 << channel) != 0
}

/// Wait until the controller has taken the last packet, as the stock interrupt 30 handler reports it.
fn tx_free() {
    if !unsafe { TX_BUSY } {
        return;
    }
    let t = super::millis();
    while !raised(30) {
        if super::millis().wrapping_sub(t) >= 4 {
            count(1);
            unsafe { TX_BUSY = false };
            return;
        }
    }
    notify(15);
    count(0);
    if raised(30) {
        count(2);
    }
    unsafe { MAIL_STATS[3] = MAIL_STATS[3].max(super::millis().wrapping_sub(t)) };
}

pub(super) fn notify(bit: u32) {
    if bit == 15 {
        unsafe { TX_BUSY = false };
    }
    wr(SIGNAL, rd(SIGNAL) | (1 << bit));
}

fn command(op: &[u8; 3], trace: &mut [u32]) -> bool {
    trace[0] = rd(SIGNAL);
    if rd(RX_LEN) != 0 {
        return false;
    }
    wr(TX_LEN, 4);
    wr(TX, u32::from_le_bytes([1, op[0], op[1], op[2]]));
    if rd(TX_LEN) != 4 || rd(TX).to_le_bytes() != [1, op[0], op[1], op[2]] {
        return false;
    }
    notify(13);
    for _ in 0..1000 {
        delay_ms(1);
        if rd(RX_LEN) != 0 {
            break;
        }
    }
    trace[1] = rd(SIGNAL);
    trace[2] = rd(TX_LEN);
    let n = rd(RX_LEN) as usize;
    trace[3] = n as u32;
    if !(1..=16).contains(&n) {
        return false;
    }
    let mut packet = [0u8; 16];
    for i in 0..n.div_ceil(4) {
        let v = rd(RX + 4 * i);
        trace[4 + i] = v;
        packet[4 * i..4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
    if n != rd(RX_LEN) as usize || packet[0] != 4 {
        return false;
    }
    let Ok((credits, data)) = hci::complete(op, &packet[1..n]) else {
        return false;
    };
    let expected = match *op {
        hci::RESET => 0,
        hci::READ_BUFFER_SIZE => 7,
        hci::READ_LOCAL_VERSION | hci::READ_LOCAL_FEATURES => 8,
        hci::READ_BD_ADDR => 6,
        _ => return false,
    };
    if data.len() != expected {
        return false;
    }
    // TX consumed, then RX received. The length is a latch: the first
    // hardware run retained 7 even after RX acknowledgement. Clear our
    // polling sentinel before releasing the RX buffer to the controller.
    notify(15);
    notify(14);
    wr(RX_LEN, 0);
    notify(12);
    credits != 0
}

pub(super) fn probe() -> [u32; 4] {
    if rd(SHARED + 0x3dc) != 0x043a6000 || rd(SHARED + 0x3e0) != 0x1400 {
        return [0xe3, 0, 0, 0];
    }
    // The stock driver addresses an additional KiB beyond the documented
    // mailbox. Stop on a mirrored descriptor. Only initialize lengths,
    // never clear a full buffer for a four-byte command.
    if rd(TX + 0x3dc) == 0x043a6000 && rd(TX + 0x3e0) == 0x1400 {
        return [0xe4, 0, 0, 0];
    }
    wr(TX_LEN, 0);
    wr(RX_LEN, 0);
    // The stock host supplies this 13-byte block via PS 0x3c2e2 and sends
    // 0xfca1 before HCI Reset (user.bin VA 0x083768f0, E-BT-30).
    let mut startup = [0; 13];
    startup[11..].fill(0xff);
    for (i, byte) in startup.into_iter().enumerate() {
        // SAFETY: fixed, byte-addressable range in the shared mailbox.
        unsafe { core::ptr::write_volatile((SHARED + 0x335 + i) as *mut u8, byte) };
    }
    let mut response = [0; 500];
    if !send(&[1, 0xa1, 0xfc, 3, 0, 0, 1]) {
        return [0xec, 0, 0, 0];
    }
    let Some(n) = receive(&mut response, 1000) else {
        return [0xec, 0, 0, 0];
    };
    notify(15);
    if response[..n] != [4, 0x0e, 6, 1, 0xa1, 0xfc, 0, 0, 1] {
        return [0xec, n as u32, 0, 0];
    }
    delay_ms(20);
    let mut t = [0; 33];
    let ok = command(&hci::RESET, &mut t[..8]);
    let mut size = false;
    if ok {
        delay_ms(20);
        size = command(&hci::READ_BUFFER_SIZE, &mut t[8..]);
    }
    if size {
        delay_ms(20);
        if command(&hci::READ_LOCAL_VERSION, &mut t[16..24]) {
            delay_ms(20);
            if command(&hci::READ_LOCAL_FEATURES, &mut t[24..32]) {
                delay_ms(20);
                // Never export the local device address over the console.
                let mut private = [0; 8];
                if command(&hci::READ_BD_ADDR, &mut private) {
                    let a = private[5].to_le_bytes();
                    let b = private[6].to_le_bytes();
                    let c = private[7].to_le_bytes();
                    t[32] = match [a[3], b[0], b[1], b[2], b[3], c[0]] {
                        [0, 0, 0, 0, 0, 0] => 1,
                        [255, 255, 255, 255, 255, 255] => 2,
                        _ => 3,
                    };
                }
            }
        }
    }
    unsafe { TRACE = t };
    [0x10, ok as u32, size as u32, t[3]]
}

/// One explicit GIAC inquiry. No connection or pairing request.
pub(super) static mut RESULT: [u32; 4] = [0; 4];

pub(super) fn send(bytes: &[u8]) -> bool {
    if rd(RX_LEN) != 0 || bytes.len() > 500 {
        return false;
    }
    tx_free();
    wr(TX_LEN, bytes.len() as u32);
    super::copy(TX, bytes);
    unsafe { TX_BUSY = true };
    notify(13);
    true
}

pub(super) fn receive(buf: &mut [u8; 500], timeout: u32) -> Option<usize> {
    let t = super::millis();
    while rd(RX_LEN) == 0 {
        if super::millis().wrapping_sub(t) >= timeout {
            return None;
        }
    }
    // The producer publishes the length before copying the payload.
    count(if raised(29) { 4 } else { 5 });
    delay_ms(1);
    let n = rd(RX_LEN) as usize;
    if !(1..=buf.len()).contains(&n) {
        return None;
    }
    for (i, chunk) in buf[..n].chunks_mut(4).enumerate() {
        chunk.copy_from_slice(&rd(RX + i * 4).to_le_bytes()[..chunk.len()]);
    }
    if rd(RX_LEN) as usize != n {
        return None;
    }
    notify(14);
    if raised(29) {
        count(6);
    }
    wr(RX_LEN, 0);
    notify(12);
    Some(n)
}

fn configure(packet: &[u8], buf: &mut [u8; 500]) -> bool {
    if !send(packet) {
        return false;
    }
    let Some(n) = receive(buf, 500) else {
        return false;
    };
    notify(15);
    buf[0] == 4 && matches!(
        hci::complete(&[packet[1], packet[2], packet[3]], &buf[1..n]),
        Ok((1.., []))
    )
}

pub(super) fn pairing_setup(scan: u8) -> Result<(), u16> {
    let mut buf = [0; 500];
    if unsafe { TRACE[32] != 3 } {
        return Err(0x1009);
    }
    let mut name = [0; 252];
    name[..4].copy_from_slice(&[1, 0x13, 0x0c, 248]);
    name[4..12].copy_from_slice(b"LosOS BT");
    let mut eir = [0; 245];
    eir[..7].copy_from_slice(&[1, 0x52, 0x0c, 241, 0, 9, 9]);
    eir[7..15].copy_from_slice(b"LosOS BT");
    let commands: &[&[u8]] = &[
        &[1, 1, 0x0c, 8, 0xbc, 0x14, 0xea, 0x14, 0, 0, 0x3f, 0],
        &name,
        &[1, 0x24, 0x0c, 3, 0x04, 0x02, 0], // phone, cellular
        &eir,
        &[1, 0x56, 0x0c, 1, 1], // Secure Simple Pairing
        &[1, 0x1a, 0x0c, 1, scan],
    ];
    for &cmd in commands {
        if !configure(cmd, &mut buf) {
            return Err(u16::from_le_bytes([cmd[1], cmd[2]]));
        }
    }
    Ok(())
}

pub(super) fn create_connection(addr: [u8; 6]) -> [u8; 17] {
    // Create Connection: all 1, 3 and 5 slot packets without EDR, repetition mode
    // R2, unknown clock offset; the peer may take the master role.
    let mut connect = [1, 5, 4, 13, 0, 0, 0, 0, 0, 0, 0x1e, 0xff, 2, 0, 0, 0, 1];
    connect[4..10].copy_from_slice(&addr);
    connect
}

pub(super) fn link_test(addr: [u8; 6]) -> Result<(), u8> {
    const TIMEOUT: u8 = 0xff;
    let mut buf = [0; 500];
    if !send(&create_connection(addr)) {
        return Err(TIMEOUT);
    }
    let n = receive(&mut buf, 1000).ok_or(TIMEOUT)?;
    notify(15);
    if n != 7 || buf[..3] != [4, 15, 4] || buf[5..7] != [5, 4] {
        return Err(TIMEOUT);
    }
    if buf[3] != 0 {
        return Err(buf[3]);
    }
    let start = super::millis();
    while super::millis().wrapping_sub(start) < 8000 {
        let Some(n) = receive(&mut buf, 100) else {
            continue;
        };
        if n != 14 || buf[..3] != [4, 3, 11] || buf[6..12] != addr {
            continue;
        }
        if buf[3] != 0 {
            return Err(buf[3]);
        }
        if buf[12] != 1 || u16::from_le_bytes([buf[4], buf[5]]) > 0x0eff {
            return Err(TIMEOUT);
        }
        return disconnect([buf[4], buf[5]], &mut buf).ok_or(TIMEOUT);
    }
    Err(TIMEOUT)
}

fn disconnect(handle: [u8; 2], buf: &mut [u8; 500]) -> Option<()> {
    let end = [1, 6, 4, 3, handle[0], handle[1], 0x13];
    let start = super::millis();
    let mut sent = false;
    while super::millis().wrapping_sub(start) < 1000 {
        if !sent {
            sent = send(&end);
        }
        if receive(buf, 50) == Some(7) {
            if sent && buf[..3] == [4, 15, 4] && buf[5..7] == [6, 4] {
                notify(15);
            }
            if buf[..4] == [4, 5, 4, 0] && buf[4..6] == handle {
                return Some(());
            }
        }
    }
    None
}

pub(super) static mut STATS: [u32; 8] = [0; 8];
/// The last inquiry, kept for the Bluetooth page, and how many ran.
pub(super) static mut LAST: Option<sc_bluetooth::inquiry::Inquiry> = None;
pub(super) static mut RUNS: u16 = 0;

pub(super) fn scan(basic: bool) -> [u32; 4] {
    let mode = if basic { 0 } else { 2 };
    unsafe {
        STATS = [mode as u32, 0, 0, 0, 0, 0, 0, 0];
        LAST = None;
        RUNS = RUNS.wrapping_add(1);
    }
    let mut buf = [0; 500];
    // Require a valid local address and Extended Inquiry Result capability.
    let ready = unsafe { TRACE[32] == 3 && TRACE[31].to_le_bytes()[1] & 1 != 0 };
    if !ready {
        return [0xe6, 0, 0, 0];
    }
    // Event mask includes Extended Inquiry Result (bit 46).
    if !configure(&[1, 1, 12, 8, 255, 255, 255, 255, 255, 95, 0, 0], &mut buf) {
        return [0xe7, 0, 0, 0];
    }
    if !configure(&[1, 0x45, 12, 1, mode], &mut buf) {
        return [0xe8, 0, 0, 0];
    }
    // GIAC, 8 * 1.28 s, unlimited responses within that time.
    if !send(&[1, 1, 4, 5, 0x33, 0x8b, 0x9e, 8, 0]) {
        return [0xe9, 0, 0, 0];
    }
    let mut s = sc_bluetooth::inquiry::Inquiry::default();
    let start = super::millis();
    let mut stream = sc_bluetooth::inquiry::Stream::new();
    let mut chunks = 0;
    let mut pending = true;
    let mut sampled = false;
    while s.complete.is_none() && super::millis().wrapping_sub(start) < 12000 {
        if !sampled && super::millis().wrapping_sub(start) >= 500 {
            super::rf_snapshot(3);
            sampled = true;
        }
        let Some(n) = receive(&mut buf, 100) else {
            continue;
        };
        if pending {
            notify(15);
            pending = false
        }
        chunks += 1;
        stream.feed(&mut s, &buf[..n]);
    }
    unsafe {
        STATS = [
            mode as u32,
            super::millis().wrapping_sub(start),
            chunks,
            stream.frames,
            stream.results,
            stream.ignored,
            stream.stray,
            stream.pending() as u32,
        ]
    };
    let complete = s.complete;
    let status = match s.complete {
        Some(0) if s.ambiguous => 0x13,
        Some(0) if s.matched.is_some() => 0x12,
        Some(0) => 0x11,
        Some(_) => 0xea,
        None => 0xeb,
    };
    let r = [
        status,
        s.reports as u32,
        s.named as u32,
        complete.unwrap_or(255) as u32,
    ];
    unsafe { LAST = Some(s) };
    r
}
