//! Secrets of apps for the card: nobody reads or changes them without the key, which stays in the phone.
use aes_gcm::{aead::AeadInPlace, Aes256Gcm, KeyInit};

/// So much longer is what is sealed: a random number and a proof.
pub const SEALED: usize = 12 + 16;

/// `len` bytes of `data` become `len + SEALED`; `whose` must be the same to open them. `None`: no room.
pub fn seal(key: &[u8; 32], nonce: [u8; 12], whose: &[u8], data: &mut [u8], len: usize) -> Option<usize> {
    let all = len.checked_add(SEALED).filter(|&n| n <= data.len())?;
    data.copy_within(..len, 12);
    data[..12].copy_from_slice(&nonce);
    let tag = Aes256Gcm::new(key.into()).encrypt_in_place_detached(&nonce.into(), whose, &mut data[12..12 + len]).ok()?;
    data[12 + len..all].copy_from_slice(&tag);
    Some(all)
}

/// The other way; the new length. `None`: another key, another owner, or damaged. The data is of no use then.
pub fn open(key: &[u8; 32], whose: &[u8], data: &mut [u8], len: usize) -> Option<usize> {
    let n = len.checked_sub(SEALED).filter(|_| len <= data.len())?;
    let nonce: [u8; 12] = data[..12].try_into().ok()?;
    let tag: [u8; 16] = data[12 + n..len].try_into().ok()?;
    let r = Aes256Gcm::new(key.into()).decrypt_in_place_detached(&nonce.into(), whose, &mut data[12..12 + n], &tag.into());
    if r.is_err() {
        data[..len].fill(0);
        return None;
    }
    data.copy_within(12..12 + n, 0);
    Some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_owner_with_the_key_opens_it() {
        let mut b = [0u8; 64];
        b[..6].copy_from_slice(b"secret");
        assert_eq!(seal(&[7; 32], [1; 12], b"mail", &mut b, 6), Some(6 + SEALED));
        assert!(!b.windows(6).any(|w| w == b"secret"));
        let sealed = b;
        assert_eq!(open(&[7; 32], b"mail", &mut b, 6 + SEALED), Some(6));
        assert_eq!(&b[..6], b"secret");
        for (key, whose, bit) in [([8; 32], &b"mail"[..], 0), ([7; 32], b"game", 0), ([7; 32], b"mail", 1)] {
            let mut b = sealed;
            b[14] ^= bit;
            assert_eq!(open(&key, whose, &mut b, 6 + SEALED), None);
            assert!(b[..34].iter().all(|&x| x == 0));
        }
        assert_eq!((seal(&[7; 32], [1; 12], b"", &mut [0; 30], 6), open(&[7; 32], b"", &mut [0; 30], 5)), (None, None));
    }
}
