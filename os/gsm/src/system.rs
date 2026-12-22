//! What a cell says about itself on its broadcast channel (GSM 04.08, 9.1.35 and 10.5.1.3).

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cell {
    /// Country and network code; a network code of two or three digits.
    pub country: u16,
    pub network: u16,
    pub long_network: bool,
    pub area: u16,
    pub id: u16,
}

impl Cell {
    /// From a System Information type 3 block; None for any other block or digits that are no numbers.
    pub fn from_type3(b: &[u8; 23]) -> Option<Self> {
        if b[1] & 15 != 6 || b[2] != 0x1b {
            return None;
        }
        let digit = |n: u8| (n < 10).then_some(n as u16);
        let country = digit(b[5] & 15)? * 100 + digit(b[5] >> 4)? * 10 + digit(b[6] & 15)?;
        let two = digit(b[7] & 15)? * 10 + digit(b[7] >> 4)?;
        let third = b[6] >> 4;
        let long_network = third != 15;
        Some(Self {
            country,
            network: if long_network { two * 10 + digit(third)? } else { two },
            long_network,
            area: u16::from_be_bytes([b[8], b[9]]),
            id: u16::from_be_bytes([b[3], b[4]]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(plmn: [u8; 3]) -> [u8; 23] {
        let mut b = [0x2b; 23];
        b[..10].copy_from_slice(&[0x49, 0x06, 0x1b, 0x12, 0x34, plmn[0], plmn[1], plmn[2], 0xab, 0xcd]);
        b
    }

    #[test]
    fn reads_two_and_three_digit_networks() {
        let c = Cell::from_type3(&block([0x00, 0xf1, 0x10])).unwrap();
        assert_eq!(c, Cell { country: 1, network: 1, long_network: false, area: 0xabcd, id: 0x1234 });
        let c = Cell::from_type3(&block([0x13, 0x20, 0x14])).unwrap();
        assert_eq!((c.country, c.network, c.long_network), (310, 412, true));
    }

    #[test]
    fn refuses_other_blocks_and_bad_digits() {
        let mut b = block([0x00, 0xf1, 0x10]);
        b[2] = 0x1a;
        assert_eq!(Cell::from_type3(&b), None);
        assert_eq!(Cell::from_type3(&block([0x0a, 0xf1, 0x10])), None);
        assert_eq!(Cell::from_type3(&[0; 23]), None);
    }
}
