//! Louder voice: the far side leaves most of the range unused.

/// `boost` in quarters: 4 leaves the voice as it is.
pub const PLAIN: u8 = 4;
/// Up to here the voice only grows; what is above is pressed together instead of cut off.
const KNEE: i32 = 20_000;

pub fn louder(v: i16, boost: u8) -> i16 {
    let v = v as i32 * boost as i32 / PLAIN as i32;
    let over = v.abs() - KNEE;
    let v = if over > 0 { (KNEE + over / 6).min(i16::MAX as i32) * v.signum() } else { v };
    v as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_grows_and_never_turns_over() {
        assert_eq!((louder(2000, 16), louder(-2000, 16), louder(1234, PLAIN), louder(0, 32)), (8000, -8000, 1234, 0));
        for boost in [8, 16, 32] {
            let mut last = i16::MIN;
            for v in i16::MIN..=i16::MAX {
                let l = louder(v, boost);
                assert!(l >= last && (v == 0 || l.signum() == v.signum()), "{v} at {boost}");
                last = l;
            }
        }
    }
}
