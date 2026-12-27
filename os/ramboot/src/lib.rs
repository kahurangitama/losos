//! E281 v1. Only the resident debug build links this receiver.
//! Transport and handoff are board code. No caller-selected RAM address.
#![no_std]

use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};

/// Where the image is linked; it is the one for the flash.
pub const BASE: usize = 0x0010_0000;
pub const CAPACITY: usize = 2 << 20;
pub const BEGIN: u32 = 0xffff_fff0;
pub const SIG_A: u32 = BEGIN + 1;
pub const SIG_B: u32 = BEGIN + 2;
pub const WINDOW: u32 = 5000;
const IDLE: u32 = 3000;
const TOTAL: u32 = 90000;

#[derive(Debug, PartialEq)]
pub enum Action {
    Continue,
    /// Length of the image, and how much of it is used after its start.
    Boot(usize, usize),
}

/// The end of what stays, as the image says behind its vectors (os/platform/sc6531/src/lib.rs).
fn stays(image: &[u8]) -> Option<usize> {
    let word = |at: usize| Some(u32::from_le_bytes(image.get(at..at + 4)?.try_into().ok()?));
    // ARM B reset
    if word(0)? != 0xea00_0006 || image.get(0x24..0x28)? != b"BOOT" {
        return None;
    }
    (word(0x2c)? as usize).checked_sub(BASE).filter(|&n| n > 0 && n <= image.len())
}

pub struct Receiver<'a> {
    buf: &'a mut [u8],
    key: VerifyingKey,
    header: [u8; 56],
    sig: [u8; 64],
    size: usize,
    next: usize,
    first_half: bool,
    start: u32,
    last: u32,
    closed: bool,
}

impl<'a> Receiver<'a> {
    pub fn new(buf: &'a mut [u8], key: &[u8; 32], now: u32) -> Option<Self> {
        let key = VerifyingKey::from_bytes(key).ok()?;
        if key.is_weak() {
            return None;
        }
        Some(Self {
            buf,
            key,
            header: [0; 56],
            sig: [0; 64],
            size: 0,
            next: 0,
            first_half: false,
            start: now,
            last: now,
            closed: false,
        })
    }

    pub fn expired(&self, now: u32) -> bool {
        self.closed
            || now.wrapping_sub(self.start) >= TOTAL
            || now.wrapping_sub(self.last) >= if self.size == 0 { WINDOW } else { IDLE }
    }

    // One invalid frame ends this boot window. Only the final verified
    // signature can authorize a jump. ACKs must echo the first eight bytes.
    pub fn accept(&mut self, frame: &[u8], now: u32) -> Result<Action, u8> {
        if self.expired(now) {
            self.closed = true;
            return Err(1);
        }
        self.closed = true;
        if frame.len() != 64 || &frame[..4] != b"RAM1" {
            return Err(2);
        }
        let op = u32::from_le_bytes(frame[4..8].try_into().unwrap());
        let body = &frame[8..];
        if self.size == 0 {
            if op != BEGIN || &body[..8] != b"E281RAM1" || body[16] == 0 {
                return Err(2);
            }
            let len = u32::from_le_bytes(body[8..12].try_into().unwrap()) as usize;
            if body[12..16] != (BASE as u32).to_le_bytes()
                || len < 32
                || len > CAPACITY
                || len > self.buf.len()
                || len % 4 != 0
            {
                return Err(3);
            }
            self.size = len;
            self.header.copy_from_slice(body);
        } else if self.next < self.size {
            if op as usize != self.next {
                return Err(4);
            }
            let n = (self.size - self.next).min(56);
            if body[n..].iter().any(|&b| b != 0) {
                return Err(2);
            }
            self.buf[self.next..self.next + n].copy_from_slice(&body[..n]);
            self.next += n;
        } else {
            if body[32..].iter().any(|&b| b != 0) {
                return Err(2);
            }
            if !self.first_half && op == SIG_A {
                self.sig[..32].copy_from_slice(&body[..32]);
                self.first_half = true;
            } else if self.first_half && op == SIG_B {
                self.sig[32..].copy_from_slice(&body[..32]);
                let image = &self.buf[..self.size];
                let hash = Sha256::new()
                    .chain_update(self.header)
                    .chain_update(image)
                    .finalize();
                self.key
                    .verify_strict(&hash, &Signature::from_bytes(&self.sig))
                    .map_err(|_| 5u8)?;
                return stays(image).map(|n| Action::Boot(self.size, n)).ok_or(6);
            } else {
                return Err(4);
            }
        }
        self.last = now;
        self.closed = false;
        Ok(Action::Continue)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn packet(op: u32, data: &[u8]) -> [u8; 64] {
        let mut f = [0; 64];
        f[..4].copy_from_slice(b"RAM1");
        f[4..8].copy_from_slice(&op.to_le_bytes());
        f[8..8 + data.len()].copy_from_slice(data);
        f
    }

    fn fixture() -> ([u8; 32], [[u8; 64]; 5]) {
        let sk = SigningKey::from_bytes(&[7; 32]);
        let mut header = [0; 56];
        header[..8].copy_from_slice(b"E281RAM1");
        header[8..12].copy_from_slice(&64u32.to_le_bytes());
        header[12..16].copy_from_slice(&(BASE as u32).to_le_bytes());
        header[16] = b'x';
        let mut image = [1; 64];
        image[..4].copy_from_slice(&0xea00_0006u32.to_le_bytes());
        image[0x24..0x28].copy_from_slice(b"BOOT");
        image[0x2c..0x30].copy_from_slice(&(BASE as u32 + 60).to_le_bytes());
        let hash = Sha256::new()
            .chain_update(header)
            .chain_update(image)
            .finalize();
        let sig = sk.sign(&hash).to_bytes();
        (
            sk.verifying_key().to_bytes(),
            [
                packet(BEGIN, &header),
                packet(0, &image[..56]),
                packet(56, &image[56..]),
                packet(SIG_A, &sig[..32]),
                packet(SIG_B, &sig[32..]),
            ],
        )
    }

    #[test]
    fn only_final_frame_can_boot() {
        let (pk, frames) = fixture();
        let mut buf = [0; 64];
        let mut rx = Receiver::new(&mut buf, &pk, 0).unwrap();
        for f in &frames[..4] {
            assert_eq!(rx.accept(f, 0), Ok(Action::Continue));
        }
        assert_eq!(rx.accept(&frames[4], 0), Ok(Action::Boot(64, 60)));
        assert_eq!(rx.accept(&frames[4], 0), Err(1));
    }

    #[test]
    fn an_image_says_what_stays() {
        let mut image = [0; 64];
        image[..4].copy_from_slice(&0xea00_0006u32.to_le_bytes());
        image[0x24..0x28].copy_from_slice(b"BOOT");
        let mut with = |end: u32| {
            image[0x2c..0x30].copy_from_slice(&end.to_le_bytes());
            stays(&image)
        };
        assert_eq!((with(0x10_0001), with(0x10_0040)), (Some(1), Some(64)));
        assert_eq!((with(0), with(0x10_0000), with(0x10_0041)), (None, None, None));
        assert_eq!((stays(&image[..32]), stays(&[0; 64])), (None, None));
    }

    #[test]
    fn reject_tamper_and_wrong_key() {
        for i in 0..=5 {
            let (mut pk, mut frames) = fixture();
            if i == 5 {
                pk = SigningKey::from_bytes(&[8; 32]).verifying_key().to_bytes();
            } else {
                frames[i][if i == 0 { 24 } else { 8 }] ^= 1;
            }
            let mut buf = [0; 64];
            let mut rx = Receiver::new(&mut buf, &pk, 0).unwrap();
            for f in &frames[..4] {
                assert_eq!(rx.accept(f, 0), Ok(Action::Continue));
            }
            assert_eq!(rx.accept(&frames[4], 0), Err(5));
        }
    }

    #[test]
    fn bounds_order_and_timeout() {
        let (pk, f) = fixture();
        let mut buf = [0; 64];
        let mut rx = Receiver::new(&mut buf, &pk, u32::MAX - 5).unwrap();
        assert_eq!(rx.accept(&f[0], 1), Ok(Action::Continue));
        assert!(rx.expired(3001));
        assert!(rx.accept(&f[1], 3001).is_err());
        for bad in [&f[1][..63], &f[0], &f[2], &f[3]] {
            let mut r = Receiver::new(&mut buf, &pk, 0).unwrap();
            r.accept(&f[0], 1).unwrap();
            assert!(r.accept(bad, 2).is_err());
            assert!(r.expired(3));
        }
        for size in [0u32, 33, 68, u32::MAX] {
            let mut header = f[0];
            header[16..20].copy_from_slice(&size.to_le_bytes());
            let mut r = Receiver::new(&mut buf, &pk, 0).unwrap();
            assert_eq!(r.accept(&header, 0), Err(3));
        }
    }
}
