//! Montgomery arithmetic modulo a prime of 384 bits, for the field and for the scalars.
//!
//! The crate this comes from has the same functions unrolled by fiat-crypto: 23 KB for one multiplication. Read in place from the flash of
//! a phone, through an instruction cache of 8 KB, that took 13 s for one signature. These loops stay in the cache. They work on 32-bit
//! limbs on every machine, so that the tests on a computer run what the phone runs. No branch and no index depends on the numbers.
use elliptic_curve::bigint::Word;

const WORDS: usize = 384 / Word::BITS as usize;
/// As `crypto-bigint` keeps a number.
pub type Words = [Word; WORDS];
type Limbs = [u32; 12];

const PER_WORD: usize = Word::BITS as usize / 32;

const fn limbs(a: &Words) -> Limbs {
    let mut to = [0; 12];
    let mut i = 0;
    while i < 12 {
        to[i] = (a[i / PER_WORD] >> (32 * (i % PER_WORD))) as u32;
        i += 1;
    }
    to
}

const fn words(a: &Limbs) -> Words {
    let mut to = [0; WORDS];
    let mut i = 0;
    while i < 12 {
        to[i / PER_WORD] |= (a[i] as Word) << (32 * (i % PER_WORD));
        i += 1;
    }
    to
}

pub struct Modulus {
    m: Limbs,
    /// -1 / m modulo 2^32.
    inverse: u32,
    /// 2^768 modulo m.
    square: Limbs,
}

/// `a`, with `top` above it, less the modulus unless that is negative; `a` is less than twice the modulus.
const fn reduce(a: &Limbs, top: u32, m: &Limbs) -> Limbs {
    let (mut less, mut borrow, mut i) = ([0; 12], 0u64, 0);
    while i < 12 {
        let x = (a[i] as u64).wrapping_sub(m[i] as u64).wrapping_sub(borrow);
        less[i] = x as u32;
        borrow = x >> 63;
        i += 1;
    }
    // all ones if `a` was smaller
    let keep = ((top as u64).wrapping_sub(borrow) >> 63) as u32;
    let mask = keep.wrapping_neg();
    i = 0;
    while i < 12 {
        less[i] = a[i] & mask | less[i] & !mask;
        i += 1;
    }
    less
}

const fn sum(a: &Limbs, b: &Limbs, m: &Limbs) -> Limbs {
    let (mut to, mut carry, mut i) = ([0; 12], 0u64, 0);
    while i < 12 {
        let x = a[i] as u64 + b[i] as u64 + carry;
        to[i] = x as u32;
        carry = x >> 32;
        i += 1;
    }
    reduce(&to, carry as u32, m)
}

/// a b / 2^384 modulo m.
#[inline(never)]
const fn product(a: &Limbs, b: &Limbs, n: &Modulus) -> Limbs {
    let (mut t, mut top) = ([0u32; 12], 0u32);
    let mut i = 0;
    while i < 12 {
        let by = b[i] as u64;
        let (mut carry, mut j) = (0u64, 0);
        while j < 12 {
            let x = a[j] as u64 * by + t[j] as u64 + carry;
            t[j] = x as u32;
            carry = x >> 32;
            j += 1;
        }
        let high = top as u64 + carry;
        // add the multiple of m that makes the lowest limb 0, and drop that limb
        let by = t[0].wrapping_mul(n.inverse) as u64;
        carry = (n.m[0] as u64 * by + t[0] as u64) >> 32;
        j = 1;
        while j < 12 {
            let x = n.m[j] as u64 * by + t[j] as u64 + carry;
            t[j - 1] = x as u32;
            carry = x >> 32;
            j += 1;
        }
        let x = high + carry;
        t[11] = x as u32;
        top = (x >> 32) as u32;
        i += 1;
    }
    reduce(&t, top, &n.m)
}

impl Modulus {
    pub const fn new(modulus: &Words) -> Self {
        let m = limbs(modulus);
        // Newton: each step doubles the number of right bits, and an odd number is its own inverse in 3 bits
        let (mut inverse, mut i) = (m[0], 0);
        while i < 4 {
            inverse = inverse.wrapping_mul(2u32.wrapping_sub(m[0].wrapping_mul(inverse)));
            i += 1;
        }
        let mut square = [0; 12];
        square[0] = 1;
        i = 0;
        while i < 768 {
            square = sum(&square, &square, &m);
            i += 1;
        }
        Self { m, inverse: inverse.wrapping_neg(), square }
    }
    pub const fn mul(&self, a: &Words, b: &Words) -> Words {
        words(&product(&limbs(a), &limbs(b), self))
    }
    pub const fn add(&self, a: &Words, b: &Words) -> Words {
        words(&sum(&limbs(a), &limbs(b), &self.m))
    }
    pub const fn sub(&self, a: &Words, b: &Words) -> Words {
        let (a, b) = (limbs(a), limbs(b));
        let (mut to, mut borrow, mut i) = ([0; 12], 0u64, 0);
        while i < 12 {
            let x = (a[i] as u64).wrapping_sub(b[i] as u64).wrapping_sub(borrow);
            to[i] = x as u32;
            borrow = x >> 63;
            i += 1;
        }
        let mask = (borrow as u32).wrapping_neg();
        let mut carry = 0u64;
        i = 0;
        while i < 12 {
            let x = to[i] as u64 + (self.m[i] & mask) as u64 + carry;
            to[i] = x as u32;
            carry = x >> 32;
            i += 1;
        }
        words(&to)
    }
    pub const fn to_mont(&self, a: &Words) -> Words {
        words(&product(&limbs(a), &self.square, self))
    }
    pub const fn from_mont(&self, a: &Words) -> Words {
        let mut one = [0; 12];
        one[0] = 1;
        words(&product(&limbs(a), &one, self))
    }
    /// m - 2: raised to it, a number becomes its inverse.
    pub const fn less_two(&self) -> [u64; 6] {
        // the lowest limb of both moduli is more than 1
        let (mut to, mut i) = ([0; 6], 0);
        while i < 12 {
            to[i / 2] |= (self.m[i] as u64) << (32 * (i % 2));
            i += 1;
        }
        to[0] -= 2;
        to
    }
}
