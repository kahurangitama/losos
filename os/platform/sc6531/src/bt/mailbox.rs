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

fn notify(bit: u32) {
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

fn send(bytes: &[u8]) -> bool {
    if rd(RX_LEN) != 0 || bytes.len() > 500 {
        return false;
    }
    wr(TX_LEN, bytes.len() as u32);
    super::copy(TX, bytes);
    notify(13);
    true
}

fn receive(buf: &mut [u8; 500], timeout: u32) -> Option<usize> {
    let t = super::millis();
    while rd(RX_LEN) == 0 {
        if super::millis().wrapping_sub(t) >= timeout {
            return None;
        }
    }
    // The producer publishes the length before copying the payload.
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
    n == 7 && buf[..3] == [4, 14, 4] && buf[3] != 0 && buf[4..6] == packet[1..3] && buf[6] == 0
}

pub(super) static mut STATS: [u32; 8] = [0; 8];

pub(super) fn scan(basic: bool) -> [u32; 4] {
    let mode = if basic { 0 } else { 2 };
    unsafe { STATS = [mode as u32, 0, 0, 0, 0, 0, 0, 0] };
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
    while s.complete.is_none() && super::millis().wrapping_sub(start) < 12000 {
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
    let status = match s.complete {
        Some(0) if s.ambiguous => 0x13,
        Some(0) if s.matched.is_some() => 0x12,
        Some(0) => 0x11,
        Some(_) => 0xea,
        None => 0xeb,
    };
    [
        status,
        s.reports as u32,
        s.named as u32,
        s.complete.unwrap_or(255) as u32,
    ]
}
