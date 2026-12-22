//! HCI packet bodies without an H4 prefix. Controller transport is board-specific.
pub const READ_LOCAL_VERSION: [u8; 3] = [1, 16, 0];
pub const READ_LOCAL_FEATURES: [u8; 3] = [3, 16, 0];
pub const READ_BD_ADDR: [u8; 3] = [9, 16, 0];
pub const RESET: [u8; 3] = [3, 12, 0];
pub const READ_BUFFER_SIZE: [u8; 3] = [5, 16, 0];

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Malformed,
    Unexpected,
    Status(u8),
    Capacity,
}

/// Match exactly one Command Complete event, returning command credits and parameters.
pub fn complete<'a>(cmd: &[u8; 3], event: &'a [u8]) -> Result<(u8, &'a [u8]), Error> {
    if event.len() < 6 || event[1] as usize != event.len() - 2 {
        return Err(Error::Malformed);
    }
    if event[0] != 0x0e || event[3..5] != cmd[..2] {
        return Err(Error::Unexpected);
    }
    if event[5] != 0 {
        return Err(Error::Status(event[5]));
    }
    Ok((event[2], &event[6..]))
}

/// Basic-mode L2CAP over BR/EDR. Call once per available controller credit.
/// The caller owns retransmission of a prepared packet on transport backpressure.
pub struct Acl<'a> {
    handle: u16,
    cid: u16,
    data: &'a [u8],
    max: usize,
    first: bool,
}
impl<'a> Acl<'a> {
    pub fn new(handle: u16, cid: u16, data: &'a [u8], max: u16) -> Result<Self, Error> {
        if handle > 0xeff || cid < 0x40 || data.len() > 65535 || max < 5 {
            return Err(Error::Malformed);
        }
        Ok(Self {
            handle,
            cid,
            data,
            max: max as usize,
            first: true,
        })
    }
    pub fn fragment(&mut self, out: &mut [u8]) -> Result<usize, Error> {
        if !self.first && self.data.is_empty() {
            return Ok(0);
        }
        let prefix = if self.first { 4 } else { 0 };
        let n = self.data.len().min(self.max - prefix);
        let len = prefix + n;
        if out.len() < len + 4 {
            return Err(Error::Capacity);
        }
        let pb = if self.first { 0x2000 } else { 0x1000 };
        out[..2].copy_from_slice(&(self.handle | pb).to_le_bytes());
        out[2..4].copy_from_slice(&(len as u16).to_le_bytes());
        if self.first {
            out[4..6].copy_from_slice(&(self.data.len() as u16).to_le_bytes());
            out[6..8].copy_from_slice(&self.cid.to_le_bytes());
        }
        out[4 + prefix..4 + len].copy_from_slice(&self.data[..n]);
        self.first = false;
        self.data = &self.data[n..];
        Ok(4 + len)
    }
}

/// ACL credits for a single connection. Account for the packet indicator
/// and ACL header in the transport MTU, but not in the HCI payload limit.
pub struct Link {
    handle: u16,
    payload: u16,
    capacity: u16,
    credits: u16,
}

impl Link {
    pub fn from_buffer_size(handle: u16, event: &[u8], transport_mtu: u16) -> Result<Self, Error> {
        let (_, params) = complete(&READ_BUFFER_SIZE, event)?;
        if params.len() != 7 || handle > 0xeff {
            return Err(Error::Malformed);
        }
        let payload =
            u16::from_le_bytes([params[0], params[1]]).min(transport_mtu.saturating_sub(5));
        let capacity = u16::from_le_bytes([params[3], params[4]]);
        if payload < 5 || capacity == 0 {
            return Err(Error::Capacity);
        }
        Ok(Self {
            handle,
            payload,
            capacity,
            credits: capacity,
        })
    }

    pub fn credits(&self) -> u16 {
        self.credits
    }

    pub fn sdu<'a>(&self, cid: u16, bytes: &'a [u8]) -> Result<Acl<'a>, Error> {
        Acl::new(self.handle, cid, bytes, self.payload)
    }

    /// Return a complete H4 packet, or 0 when this SDU has been emitted.
    /// Retry a busy hardware write from the same output buffer.
    pub fn next(&mut self, acl: &mut Acl<'_>, out: &mut [u8]) -> Result<usize, Error> {
        if acl.handle != self.handle || acl.max > self.payload as usize {
            return Err(Error::Unexpected);
        }
        if !acl.first && acl.data.is_empty() {
            return Ok(0);
        }
        if self.credits == 0 || out.is_empty() {
            return Err(Error::Capacity);
        }
        let n = acl.fragment(&mut out[1..])?;
        out[0] = 2;
        self.credits -= 1;
        Ok(n + 1)
    }

    /// Number Of Completed Packets (0x13). Only accept completions for this
    /// connection, never grant more credits than packets outstanding.
    pub fn completed(&mut self, event: &[u8]) -> Result<(), Error> {
        if event.len() != 7 || event[..3] != [0x13, 5, 1] {
            return Err(Error::Malformed);
        }
        if u16::from_le_bytes([event[3], event[4]]) != self.handle {
            return Err(Error::Unexpected);
        }
        let n = u16::from_le_bytes([event[5], event[6]]);
        if n > self.capacity - self.credits {
            return Err(Error::Malformed);
        }
        self.credits += n;
        Ok(())
    }
}

/// The packet types to allow on a link, from the LMP features the peer reported (Core spec, Change
/// Connection Packet Type). Single-slot packets always work; longer and EDR ones only when the peer has them.
pub fn packet_types(peer: &[u8; 8]) -> u16 {
    let has = |bit: usize| peer[bit / 8] >> (bit % 8) & 1 != 0;
    // DM1 and DH1; an EDR bit that is set forbids the type.
    let mut mask = 0x3306 | 0x0018;
    if has(0) {
        mask |= 0x0c00;
    }
    if has(1) {
        mask |= 0xc000;
    }
    for (rate, one, three, five) in [(25, 0x0002, 0x0100, 0x1000), (26, 0x0004, 0x0200, 0x2000)] {
        // The 3 Mb rate is only valid on top of the 2 Mb one.
        if !has(25) || !has(rate) {
            continue;
        }
        mask &= !one;
        if has(39) {
            mask &= !three;
        }
        if has(40) {
            mask &= !five;
        }
    }
    mask
}
