//! Checking RSA signatures (RFC 8017): keys of 2048, 3072 and 4096 bits with the exponent 65537. Only public numbers pass here.
use sha2::Digest;

const LONGEST: usize = 512;

/// The two numbers of an `RSAPublicKey`, or none if it is not one we take.
fn modulus(key: &[u8]) -> Option<&[u8]> {
    /// The contents of the element with this tag, and what follows it.
    fn take(tag: u8, d: &[u8]) -> Option<(&[u8], &[u8])> {
        let (&t, d) = d.split_first()?;
        let (&n, d) = d.split_first()?;
        let (n, d) = match n {
            0..=0x7f => (n as usize, d),
            0x81 => (*d.first()? as usize, &d[1..]),
            0x82 => (u16::from_be_bytes([*d.first()?, *d.get(1)?]) as usize, &d[2..]),
            _ => return None,
        };
        (t == tag && n <= d.len()).then(|| d.split_at(n))
    }
    let (both, rest) = take(0x30, key)?;
    let (n, more) = take(2, both)?;
    let (e, end) = take(2, more)?;
    let n = n.strip_prefix(&[0])?;
    let fits = matches!(n.len(), 256 | 384 | 512) && n[0] >= 0x80 && n[n.len() - 1] & 1 == 1;
    (fits && e == [1, 0, 1] && rest.is_empty() && end.is_empty()).then_some(n)
}

/// `to` += `x` * `k`; what does not fit is returned. ARM code: Thumb of this CPU has no long multiplication.
#[cfg_attr(target_arch = "arm", instruction_set(arm::a32))]
#[inline(never)]
fn add_product(to: &mut [u32], x: &[u32], k: u32) -> u32 {
    let mut carry = 0;
    for (t, &x) in to.iter_mut().zip(x) {
        let v = x as u64 * k as u64 + *t as u64 + carry as u64;
        (*t, carry) = (v as u32, (v >> 32) as u32);
    }
    carry
}

/// Numbers modulo an odd `n` whose highest bit is set, lowest word first; R = 2 ^ (32 * words). Not for secrets: the time depends on them.
struct Modulo<'a> {
    n: &'a [u32],
    /// -1 / `n[0]` modulo 2 ^ 32
    inverse: u32,
}
impl<'a> Modulo<'a> {
    fn new(n: &'a [u32]) -> Self {
        // Newton: every step doubles the number of right bits, 3 to begin with
        let inverse = (0..4).fold(n[0], |i, _| i.wrapping_mul(2u32.wrapping_sub(n[0].wrapping_mul(i))));
        Self { n, inverse: inverse.wrapping_neg() }
    }
    /// Take `n` away once, if `x` with `over` above it is not less.
    fn reduce(&self, x: &mut [u32], over: bool) {
        if over || x.iter().rev().ge(self.n.iter().rev()) {
            let mut borrow = false;
            for (x, &n) in x.iter_mut().zip(self.n) {
                let (v, a) = x.overflowing_sub(n);
                let (v, b) = v.overflowing_sub(borrow as u32);
                (*x, borrow) = (v, a || b);
            }
        }
    }
    fn double(&self, x: &mut [u32]) {
        let mut carry = 0;
        for x in x.iter_mut() {
            (*x, carry) = (*x << 1 | carry, *x >> 31);
        }
        self.reduce(x, carry == 1);
    }
    /// `a` = `a` * `b` / R (Montgomery; Handbook of Applied Cryptography, 14.36).
    fn mul(&self, a: &mut [u32], b: &[u32]) {
        let len = a.len();
        // the sum moves up by a word each time instead of being shifted down
        let mut sum = [0; 2 * WORDS + 1];
        let mut over = 0;
        for (i, &k) in a.iter().enumerate() {
            let sum = &mut sum[i..=i + len];
            let (low, high) = sum.split_at_mut(len);
            let c = add_product(low, b, k);
            let k = low[0].wrapping_mul(self.inverse);
            let d = add_product(low, self.n, k);
            let top = c as u64 + d as u64 + over;
            (high[0], over) = (top as u32, top >> 32);
        }
        a.copy_from_slice(&sum[len..2 * len]);
        self.reduce(a, over != 0);
    }
    fn square(&self, a: &mut [u32]) {
        let mut b = [0; WORDS];
        let b = &mut b[..a.len()];
        b.copy_from_slice(a);
        self.mul(a, b);
    }
}

const WORDS: usize = LONGEST / 4;

/// What the signature was made from: `signature` ^ 65537 mod `n`.
fn open<'a>(n: &[u8], signature: &[u8], to: &'a mut [u8; LONGEST]) -> Option<&'a [u8]> {
    if signature.len() != n.len() || signature >= n {
        return None;
    }
    let len = n.len() / 4;
    let words = |bytes: &[u8]| {
        let mut w = [0; WORDS];
        w.iter_mut().zip(bytes.rchunks_exact(4)).for_each(|(w, b)| *w = u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
        w
    };
    let (n, mut base) = (words(n), words(signature));
    let (m, base) = (Modulo::new(&n[..len]), &mut base[..len]);
    // R modulo n, then R * 2 ^ bits, squared until that is R * R
    let mut x = [0; WORDS];
    let x = &mut x[..len];
    m.reduce(x, true);
    let mut bits = if len == 96 { 96 } else { 64 };
    (0..bits).for_each(|_| m.double(x));
    while bits < len * 32 {
        m.square(x);
        bits *= 2;
    }
    m.mul(base, x);
    x.copy_from_slice(base);
    (0..16).for_each(|_| m.square(x));
    m.mul(x, base);
    // out of the form with R
    base.fill(0);
    base[0] = 1;
    m.mul(x, base);
    to.rchunks_exact_mut(4).skip(WORDS - len).zip(&*x).for_each(|(b, w)| b.copy_from_slice(&w.to_be_bytes()));
    Some(&to[..len * 4])
}

/// RSASSA-PKCS1-v1_5. `kind` is the `DigestInfo` in front of the hash.
pub fn pkcs1<H: Digest>(key: &[u8], message: &[u8], signature: &[u8], kind: &[u8]) -> bool {
    let mut to = [0; LONGEST];
    let Some(m) = modulus(key).and_then(|n| open(n, signature, &mut to)) else { return false };
    let hash = H::digest(message);
    let (pad, info) = m.split_at(m.len() - hash.len() - kind.len());
    let (last, ones) = (pad[pad.len() - 1], &pad[2..pad.len() - 1]);
    pad[..2] == [0, 1] && last == 0 && ones.iter().all(|&b| b == 0xff) && info[..kind.len()] == *kind && info[kind.len()..] == *hash
}

/// RSASSA-PSS as TLS 1.3 wants it: MGF1 with the same hash, salt as long as the hash.
pub fn pss<H: Digest>(key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    let mut to = [0; LONGEST];
    let Some(len) = modulus(key).and_then(|n| open(n, signature, &mut to)).map(<[u8]>::len) else { return false };
    let size = <H as Digest>::output_size();
    let (data, rest) = to[..len].split_at_mut(len - size - 1);
    let (hash, trailer) = rest.split_at(size);
    if trailer != [0xbc] || data[0] >= 0x80 {
        return false;
    }
    for (i, part) in data.chunks_mut(size).enumerate() {
        let mask = H::new().chain_update(&*hash).chain_update((i as u32).to_be_bytes()).finalize();
        part.iter_mut().zip(mask).for_each(|(d, m)| *d ^= m);
    }
    data[0] &= 0x7f;
    let (zeros, salt) = data.split_at(data.len() - size);
    let (one, zeros) = zeros.split_last().unwrap();
    let again = H::new().chain_update([0; 8]).chain_update(H::digest(message)).chain_update(salt).finalize();
    *one == 1 && zeros.iter().all(|&b| b == 0) && *again == *hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::rsa::{pkcs1::EncodeRsaPublicKey, traits::PublicKeyParts, Pkcs1v15Sign, Pss, RsaPrivateKey};
    use sha2::{Sha256, Sha384, Sha512};

    const SHA256: [u8; 19] = [0x30, 0x31, 0x30, 0x0d, 6, 9, 0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 1, 5, 0, 4, 0x20];

    #[test]
    fn signatures_of_another_library() {
        for bits in [2048, 3072] {
            let mut rng = crate::rng::Rng::new([7; 32]);
            let private = RsaPrivateKey::new(&mut rng, bits).unwrap();
            let key = private.to_public_key().to_pkcs1_der().unwrap().into_vec();
            assert_eq!(modulus(&key).unwrap().len(), private.size());
            let mut wrong_key = key.clone();
            wrong_key[40] ^= 1;

            let info = [&SHA256[..], &Sha256::digest(b"text")].concat();
            let s = private.sign(Pkcs1v15Sign::new_unprefixed(), &info).unwrap();
            assert!(pkcs1::<Sha256>(&key, b"text", &s, &SHA256));
            assert!(!pkcs1::<Sha256>(&key, b"test", &s, &SHA256));
            assert!(!pkcs1::<Sha256>(&wrong_key, b"text", &s, &SHA256));
            assert!(!pss::<Sha256>(&key, b"text", &s));

            macro_rules! check {
                ($($h:ty)*) => {$(
                    let mut s = private.sign_with_rng(&mut rng, Pss::new::<$h>(), &<$h>::digest(b"text")).unwrap();
                    assert!(pss::<$h>(&key, b"text", &s));
                    assert!(!pss::<$h>(&key, b"test", &s));
                    assert!(!pss::<$h>(&key, b"text", &s[1..]));
                    for i in [0, 100, s.len() - 1] {
                        s[i] ^= 1;
                        assert!(!pss::<$h>(&key, b"text", &s));
                        s[i] ^= 1;
                    }
                    let short = private.sign_with_rng(&mut rng, Pss::new_with_salt::<$h>(8), &<$h>::digest(b"text")).unwrap();
                    assert!(!pss::<$h>(&key, b"text", &short));
                )*};
            }
            check!(Sha256 Sha384 Sha512);
        }
    }

    #[test]
    fn power_of_another_library() {
        use ::rsa::BigUint;
        let mut rng = crate::rng::Rng::new([3; 32]);
        for len in [256, 384, 512] {
            for round in 0..12 {
                let mut n = vec![0xff; len];
                match round {
                    0 => {}
                    // the smallest one
                    1 => n[1..len - 1].fill(0),
                    _ => rand_core::RngCore::fill_bytes(&mut rng, &mut n),
                }
                n[0] |= 0x80;
                n[len - 1] |= 1;
                let mut any = n.clone();
                rand_core::RngCore::fill_bytes(&mut rng, &mut any[1..]);
                any[0] &= 0x7f;
                let mut below = n.clone();
                below[len - 1] ^= 1;
                let mut one = vec![0; len];
                one[len - 1] = 1;
                for s in [any, below, one, vec![0; len]] {
                    let right = BigUint::from_bytes_be(&s).modpow(&BigUint::from(65537u32), &BigUint::from_bytes_be(&n));
                    let mut to = [0; LONGEST];
                    assert_eq!(BigUint::from_bytes_be(open(&n, &s, &mut to).unwrap()), right, "{len} {round}");
                }
                assert!(open(&n, &n, &mut [0; LONGEST]).is_none());
            }
        }
    }

    #[test]
    fn nonsense_is_no_key() {
        for key in [&[][..], &[0x30], &[0x30, 0x82], &[0x30, 0x82, 1], &[0x30, 3, 2, 1, 5], &[0x30, 0x84, 0, 0, 0, 0]] {
            assert!(modulus(key).is_none());
        }
    }
}
