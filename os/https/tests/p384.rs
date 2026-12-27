//! Our P-384 against RustCrypto's own.
use p384::elliptic_curve::{ff::PrimeField, ops::Reduce, sec1::ToEncodedPoint};
use p384_original as original;

/// Numbers with many zeros and ones as well as plain ones.
fn numbers(n: usize) -> Vec<[u8; 48]> {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let mut all: Vec<[u8; 48]> = (0..n)
        .map(|_| {
            let kind = next();
            core::array::from_fn(|i| match kind >> (i / 4 * 2) & 3 {
                0 => 0,
                1 => 0xff,
                _ => next() as u8,
            })
        })
        .collect();
    let hex = |s: &str| core::array::from_fn(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap());
    let order: [u8; 48] = hex("ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973");
    for less in 0..4 {
        let mut o = order;
        o[47] -= less;
        all.push(o);
        let mut small = [0; 48];
        small[47] = less;
        all.push(small);
    }
    all
}

#[test]
fn scalars() {
    use original::{elliptic_curve::bigint::U384 as Ub, Scalar as B};
    use p384::{Scalar as A, U384 as Ua};
    let all = numbers(400);
    let same = |a: A, b: B, what: &str| assert_eq!(a.to_repr()[..], b.to_repr()[..], "{what}");
    for w in all.windows(2) {
        let ours = |n: &[u8; 48]| <A as Reduce<Ua>>::reduce(Ua::from_be_slice(n));
        let theirs = |n: &[u8; 48]| B::reduce(Ub::from_be_slice(n));
        let (a, x, b, y) = (ours(&w[0]), ours(&w[1]), theirs(&w[0]), theirs(&w[1]));
        same(a, b, "reduce");
        same(a * x, b * y, "mul");
        same(a + x, b + y, "add");
        same(a - x, b - y, "sub");
        same(-a, -b, "neg");
        same(a.square(), b.square(), "square");
        same(a.invert().unwrap_or(A::ZERO), b.invert().unwrap_or(B::ZERO), "invert");
    }
}

/// Points go through all of the field: multiplication, inversion, square roots.
#[test]
fn points() {
    use original::{elliptic_curve::bigint::U384 as Ub, ProjectivePoint as Q, Scalar as B};
    use p384::{ProjectivePoint as P, PublicKey, Scalar as A, U384 as Ua};
    let (mut p, mut q) = (P::GENERATOR, Q::GENERATOR);
    for n in numbers(60) {
        let a = <A as Reduce<Ua>>::reduce(Ua::from_be_slice(&n));
        let b = B::reduce(Ub::from_be_slice(&n));
        (p, q) = (p * a + P::GENERATOR * a + P::GENERATOR, q * b + Q::GENERATOR * b + Q::GENERATOR);
        for short in [false, true] {
            let point = p.to_affine().to_encoded_point(short);
            assert_eq!(point.as_bytes(), q.to_affine().to_encoded_point(short).as_bytes());
            assert!(PublicKey::from_sec1_bytes(point.as_bytes()).unwrap().to_projective() == p);
        }
    }
}

#[test]
fn signatures() {
    use original::ecdsa::{signature::hazmat::PrehashSigner, Signature as Theirs, SigningKey};
    use p384::ecdsa::{signature::hazmat::PrehashVerifier, Signature, VerifyingKey};
    let mut checked = 0;
    for n in numbers(40) {
        let Ok(key) = SigningKey::from_slice(&n) else { continue };
        let point = key.verifying_key().to_encoded_point(false);
        let ours = VerifyingKey::from_sec1_bytes(point.as_bytes()).unwrap();
        let hash: [u8; 48] = core::array::from_fn(|i| n[47 - i] ^ i as u8);
        let made: Theirs = key.sign_prehash(&hash).unwrap();
        let good = Signature::from_slice(&made.to_bytes()).unwrap();
        assert!(ours.verify_prehash(&hash, &good).is_ok());
        let mut other = hash;
        other[20] ^= 1;
        assert!(ours.verify_prehash(&other, &good).is_err());
        for at in [0, 47, 48, 95] {
            let mut bytes = made.to_bytes();
            bytes[at] ^= 1;
            if let Ok(bad) = Signature::from_slice(&bytes) {
                assert!(ours.verify_prehash(&hash, &bad).is_err());
            }
        }
        checked += 1;
    }
    assert!(checked > 30);
}
