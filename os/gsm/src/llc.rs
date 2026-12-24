//! Frames between the phone and the packet network (3GPP TS 44.064): here the unnumbered information frame, which
//! carries the signalling and user data that need no repeating at this level.

/// Bytes a frame adds: address, two of control, three of check.
pub const EXTRA: usize = 6;
/// Whom a frame is for: signalling (GMM and SM), the four qualities of user data, SMS.
pub const SIGNALLING: u8 = 1;
pub const DATA: u8 = 3;
pub const SMS: u8 = 7;

/// The check of a frame, sent lowest byte first.
fn check(b: &[u8]) -> u32 {
    !b.iter().fold(0xff_ffff, |c, &b| (0..8).fold(c ^ b as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xad_85dd } else { c >> 1 })) & 0xff_ffff
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frame<'a> {
    pub to: u8,
    pub number: u16,
    pub ciphered: bool,
    pub data: &'a [u8],
}

/// Writes an unciphered frame from the phone and gives its length.
pub fn write(to: u8, number: u16, data: &[u8], out: &mut [u8]) -> Option<usize> {
    let n = data.len() + 3;
    let out = out.get_mut(..n + 3)?;
    // the check covers all of it (PM)
    out[..3].copy_from_slice(&[to & 15, 0xc0 | (number >> 6 & 7) as u8, (number as u8) << 2 | 1]);
    out[3..n].copy_from_slice(data);
    let c = check(&out[..n]).to_le_bytes();
    out[n..].copy_from_slice(&c[..3]);
    Some(n + 3)
}

/// Reads a frame from the network; one that is damaged or of another kind is `None`. The check of a ciphered one is
/// itself ciphered and not looked at.
pub fn read(b: &[u8]) -> Option<Frame<'_>> {
    let n = b.len().checked_sub(3).filter(|&n| n >= 3)?;
    // a command from the network, control field of an information frame
    if b[0] & 0xf0 != 0x40 || b[1] >> 5 != 6 {
        return None;
    }
    let ciphered = b[2] & 2 != 0;
    // without PM the check covers the headers only: 4 bytes of what it carries with user data, none with signalling
    let covered = match (b[2] & 1, b[0] & 15) {
        (1, _) => n,
        (_, 3 | 5 | 9 | 11) => n.min(7),
        _ => 3,
    };
    let ours = check(&b[..covered]).to_le_bytes();
    (ciphered || ours[..3] == b[n..]).then_some(Frame { to: b[0] & 15, number: (b[1] as u16 & 7) << 6 | (b[2] >> 2) as u16, ciphered, data: &b[3..n] })
}

/// Whether a frame only fills the channel; it has no check.
pub fn filler(b: &[u8]) -> bool {
    b.starts_with(&[0x43, 0xc0, 0x01, 0x2b])
}

/// Whether we will have something to say to a frame of the network at once: to data, to settings, to signalling but the check of
/// the card (which takes too long) and mere information.
pub fn answered(b: &[u8]) -> bool {
    match read(b) {
        Some(f) => !f.ciphered && (f.to == DATA || f.to == SIGNALLING && !matches!(f.data, [8, 0x12 | 0x21, ..])),
        None => !filler(b) && b.len() > 4 && b[0] & 0xf0 == 0x40 && b[1] & 0xef == 0xeb,
    }
}

/// Answers the network's wish to agree on settings (XID): all as it proposes, but nothing for the layer above, so no
/// compression. The length of our frame.
pub fn agree(b: &[u8], out: &mut [u8]) -> Option<usize> {
    let n = b.len().checked_sub(3).filter(|&n| n >= 2)?;
    if b[0] & 0xf0 != 0x40 || b[1] & 0xef != 0xeb || check(&b[..n]).to_le_bytes()[..3] != b[n..] {
        return None;
    }
    // an answer from the phone has the same mark as a command of the network
    out.get_mut(..2)?.copy_from_slice(&b[..2]);
    let mut to = 2;
    let mut d = &b[2..n];
    while let Some(&first) = d.first() {
        let (head, len) = if first & 0x80 != 0 { (2, (first as usize & 3) << 6 | *d.get(1)? as usize >> 2) } else { (1, first as usize & 3) };
        let item = d.get(..head + len)?;
        if first >> 2 & 31 != 11 {
            out.get_mut(to..to + item.len())?.copy_from_slice(item);
            to += item.len();
        }
        d = &d[item.len()..];
    }
    let c = check(&out[..to]).to_le_bytes();
    out.get_mut(to..to + 3)?.copy_from_slice(&c[..3]);
    Some(to + 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_carry_their_check() {
        // residue of a good frame is the same for all; the value for "123456789" is that of CRC-24 with this polynomial
        let mut b = [0; 32];
        let n = write(SIGNALLING, 0x145, &[8, 1, 2], &mut b).unwrap();
        assert_eq!(b[..6], [1, 0xc5, 0x15, 8, 1, 2]);
        assert_eq!(n, 3 + EXTRA);
        let residue = check(&b[..n]);
        let m = write(DATA, 7, &[0x65; 20], &mut b).unwrap();
        assert_eq!(check(&b[..m]), residue);
        assert_eq!(write(1, 0, &[0; 30], &mut b), None);
    }

    #[test]
    fn tells_what_wants_an_answer() {
        let from_network = |to: u8, data: &[u8]| {
            let mut b = [0; 60];
            let n = write(to, 1, data, &mut b).unwrap();
            b[0] |= 0x40;
            let c = check(&b[..n - 3]).to_le_bytes();
            b[n - 3..n].copy_from_slice(&c[..3]);
            answered(&b[..n])
        };
        assert!(from_network(DATA, &[0x65, 0, 0, 0, 1]));
        assert!(from_network(SIGNALLING, &[8, 2, 1]));
        assert!(!from_network(SIGNALLING, &[8, 0x12, 1]));
        assert!(!from_network(SIGNALLING, &[8, 0x21, 1]));
        assert!(filler(&[0x43, 0xc0, 1, 0x2b, 0x2b, 0x2b, 0x2b]) && !answered(&[0x43, 0xc0, 1, 0x2b, 0x2b, 0x2b, 0x2b]));
    }
    #[test]
    fn settings_are_agreed() {
        // version, longest frame (two bytes), three bytes for the layer above
        let mut b = std::vec![0x43, 0xfb, 0x01, 0, 0x16, 5, 0xf0, 0xac, 12, 1, 2, 3];
        let c = check(&b).to_le_bytes();
        b.extend(&c[..3]);
        let mut out = [0; 32];
        let n = agree(&b, &mut out).unwrap();
        assert_eq!(out[..n - 3], [0x43, 0xfb, 0x01, 0, 0x16, 5, 0xf0]);
        assert_eq!(check(&out[..n - 3]).to_le_bytes()[..3], out[n - 3..n]);
        for i in 0..b.len() {
            assert_eq!(agree(&b[..i], &mut out), None);
        }
        assert_eq!(agree(&b, &mut [0; 5]), None);
    }

    #[test]
    fn reads_frames_of_the_network() {
        let mut b = [0; 32];
        let n = write(SIGNALLING, 300, &[8, 2, 1, 0x49], &mut b).unwrap();
        // from the phone: not for us
        assert_eq!(read(&b[..n]), None);
        b[0] |= 0x40;
        let c = check(&b[..n - 3]).to_le_bytes();
        b[n - 3..n].copy_from_slice(&c[..3]);
        assert_eq!(read(&b[..n]), Some(Frame { to: 1, number: 300, ciphered: false, data: &[8, 2, 1, 0x49] }));
        for i in 0..n * 8 {
            b[i / 8] ^= 1 << (i % 8);
            // a damaged one passes only when it claims to be ciphered
            assert!(read(&b[..n]).is_none_or(|f| f.ciphered));
            b[i / 8] ^= 1 << (i % 8);
        }
        for i in 0..6 {
            assert_eq!(read(&b[..i]), None);
        }
    }
}
