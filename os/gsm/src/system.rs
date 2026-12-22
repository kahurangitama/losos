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

/// How a cell lays out its common channels (GSM 04.08, 10.5.2.11).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Common {
    /// Timeslots with common channels, 1-4.
    pub slots: u8,
    /// They share the timeslot with the signalling channels: 3 blocks in 51 frames instead of 9.
    pub combined: bool,
    /// Blocks kept for channel assignments, in which nobody is paged.
    pub reserved: u8,
    /// A phone's paging block comes once in this many multiframes of 51, 2-9.
    pub period: u8,
}

/// Where the pages for one phone are sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Paging {
    /// Timeslot 0, 2, 4 or 6.
    pub slot: u8,
    /// First frame of the block in the multiframe of 51.
    pub frame: u8,
    /// Which multiframe of `period`.
    pub multiframe: u8,
    pub period: u8,
}

impl Common {
    /// From a System Information type 3 block; None for any other block or a layout that does not exist.
    pub fn from_type3(b: &[u8; 23]) -> Option<Self> {
        if b[1] & 15 != 6 || b[2] != 0x1b {
            return None;
        }
        let (slots, combined) = match b[10] & 7 {
            0 => (1, false),
            1 => (1, true),
            2 => (2, false),
            4 => (3, false),
            6 => (4, false),
            _ => return None,
        };
        let reserved = b[10] >> 3 & 7;
        (!combined || reserved < 3).then_some(Self { slots, combined, reserved, period: (b[11] & 7) + 2 })
    }

    /// The block of the phone whose subscriber number (IMSI) ends in these three digits (GSM 05.02, 6.5.2).
    pub fn paging(&self, last_three: u16) -> Paging {
        const FIRST: [u8; 9] = [6, 12, 16, 22, 26, 32, 36, 42, 46];
        let each = (if self.combined { 3 } else { 9 } - self.reserved) as u16;
        let groups = each * self.period as u16;
        let n = last_three % 1000 % (self.slots as u16 * groups);
        let group = n % groups;
        Paging {
            slot: (n / groups) as u8 * 2,
            frame: FIRST[(self.reserved as u16 + group % each) as usize],
            multiframe: (group / each) as u8,
            period: self.period,
        }
    }
}

impl Paging {
    /// Whether the block starts in this frame of the network.
    pub fn starts(&self, frame: u32) -> bool {
        frame % 51 == self.frame as u32 && frame / 51 % self.period as u32 == self.multiframe as u32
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

    fn layout(description: [u8; 2]) -> Option<Common> {
        let mut b = block([0x00, 0xf1, 0x10]);
        b[10..12].copy_from_slice(&description);
        Common::from_type3(&b)
    }

    #[test]
    fn reads_the_common_channel_layout() {
        // attach flag set, 2 blocks reserved, one timeslot; 5 multiframes
        assert_eq!(layout([0x50, 0x03]), Some(Common { slots: 1, combined: false, reserved: 2, period: 5 }));
        assert_eq!(layout([0x09, 0x00]), Some(Common { slots: 1, combined: true, reserved: 1, period: 2 }));
        assert_eq!(layout([0x06, 0x07]), Some(Common { slots: 4, combined: false, reserved: 0, period: 9 }));
        assert_eq!(layout([0x03, 0x00]), None);
        assert_eq!(layout([0x19, 0x00]), None);
    }

    #[test]
    fn finds_the_paging_block() {
        let c = layout([0x50, 0x03]).unwrap();
        // 7 blocks x 5 multiframes = 35 groups; 123 % 35 = 18 = 2 * 7 + 4: block 2 + 4, multiframe 2
        let p = c.paging(123);
        assert_eq!(p, Paging { slot: 0, frame: 36, multiframe: 2, period: 5 });
        assert!(p.starts(51 * 7 + 36));
        assert!(!p.starts(51 * 8 + 36) && !p.starts(51 * 7 + 32));
        // 4 timeslots x 81 groups: 999 % 324 = 27 -> slot 0; 300 -> slot 3 * 2, group 57
        let c = layout([0x06, 0x07]).unwrap();
        assert_eq!(c.paging(999), Paging { slot: 0, frame: 6, multiframe: 3, period: 9 });
        assert_eq!(c.paging(300), Paging { slot: 6, frame: 22, multiframe: 6, period: 9 });
    }

    #[test]
    fn every_phone_has_one_block_in_a_period() {
        for d in [[0x00, 0x00], [0x38, 0x07], [0x01, 0x03], [0x11, 0x07]] {
            let c = layout(d).unwrap();
            for n in 0..1000 {
                let p = c.paging(n);
                assert_eq!((0..51 * c.period as u32).filter(|&f| p.starts(f)).count(), 1, "{c:?} {n}");
            }
        }
    }
}
