//! Records the OS keeps in a few reserved sectors of NOR flash (settings, contacts, messages that have no card).
//!
//! Each record has two banks, written alternately. A bank counts once its header, which holds the length and checksum
//! and is programmed last, matches the data, so an interrupted save leaves the previous one in place.
use crate::Error;

pub const SECTOR: usize = 4096;

/// A region of NOR flash. Offsets are relative to the start of the region.
pub trait Nor {
    fn read(&mut self, offset: usize, buf: &mut [u8]);
    /// Set the sector starting at `offset` to 0xFF.
    fn erase(&mut self, offset: usize) -> Result<(), Error>;
    /// Program erased bytes.
    fn program(&mut self, offset: usize, data: &[u8]) -> Result<(), Error>;
}

/// `(first sector of the first bank, sectors per bank)` of each record.
const SLOTS: [(usize, usize); 3] = [(0, 1), (2, 5), (12, 2)];
pub const SETTINGS: usize = 0;
pub const CONTACTS: usize = 1;
pub const MESSAGES: usize = 2;
/// Size of the whole region.
pub const SIZE: usize = 16 * SECTOR;

const MAGIC: u32 = u32::from_le_bytes(*b"SCR1");
/// Magic, generation, length, CRC-32 of generation, length and data.
const HEAD: usize = 16;

/// Largest record `slot` can hold.
pub const fn capacity(slot: usize) -> usize {
    SLOTS[slot].1 * SECTOR - HEAD
}

pub fn crc32(mut crc: u32, data: &[u8]) -> u32 {
    crc = !crc;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = crc >> 1 ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// Generation and length of the bank at `at`, if it holds a complete record.
fn bank(nor: &mut impl Nor, at: usize, sectors: usize) -> Option<(u32, usize)> {
    let mut head = [0; HEAD];
    nor.read(at, &mut head);
    let word = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    let (generation, len) = (word(4), word(8) as usize);
    if word(0) != MAGIC || len > sectors * SECTOR - HEAD {
        return None;
    }
    let mut crc = crc32(0, &head[4..12]);
    let mut part = [0; 128];
    for done in (0..len).step_by(128) {
        let part = &mut part[..128.min(len - done)];
        nor.read(at + HEAD + done, part);
        crc = crc32(crc, part);
    }
    (crc == word(12)).then_some((generation, len))
}

/// The bank holding the newest complete record: `(which, generation, length)`.
fn newest(nor: &mut impl Nor, slot: usize) -> Option<(usize, u32, usize)> {
    let (start, sectors) = SLOTS[slot];
    let mut best: Option<(usize, u32, usize)> = None;
    for b in 0..2 {
        if let Some((generation, len)) = bank(nor, (start + b * sectors) * SECTOR, sectors) {
            if best.map_or(true, |x| generation > x.1) {
                best = Some((b, generation, len));
            }
        }
    }
    best
}

/// Read record `slot` into `out` and return its length, 0 if nothing has been saved.
pub fn load(nor: &mut impl Nor, slot: usize, out: &mut [u8]) -> Result<usize, Error> {
    let Some((b, _, len)) = newest(nor, slot) else { return Ok(0) };
    let (start, sectors) = SLOTS[slot];
    nor.read((start + b * sectors) * SECTOR + HEAD, out.get_mut(..len).ok_or(Error::TooLarge)?);
    Ok(len)
}

fn holds(nor: &mut impl Nor, at: usize, data: &[u8]) -> bool {
    let mut back = [0; 128];
    data.chunks(128).enumerate().all(|(i, want)| {
        nor.read(at + i * 128, &mut back[..want.len()]);
        back[..want.len()] == *want
    })
}

/// Replace record `slot`. After a failure or a power cut the previous contents are still there.
pub fn save(nor: &mut impl Nor, slot: usize, data: &[u8]) -> Result<(), Error> {
    if data.len() > capacity(slot) {
        return Err(Error::TooLarge);
    }
    let (start, sectors) = SLOTS[slot];
    let (b, generation) = match newest(nor, slot) {
        Some((b, generation, _)) => (1 - b, generation.wrapping_add(1)),
        None => (0, 1),
    };
    let at = (start + b * sectors) * SECTOR;
    // the header's sector goes first, which invalidates the bank before anything else changes
    for s in 0..(HEAD + data.len()).div_ceil(SECTOR) {
        nor.erase(at + s * SECTOR)?;
    }
    nor.program(at + HEAD, data)?;
    if !holds(nor, at + HEAD, data) {
        return Err(Error::Io);
    }
    let mut head = [0; HEAD];
    head[..4].copy_from_slice(&MAGIC.to_le_bytes());
    head[4..8].copy_from_slice(&generation.to_le_bytes());
    head[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
    let crc = crc32(crc32(0, &head[4..12]), data);
    head[12..].copy_from_slice(&crc.to_le_bytes());
    nor.program(at, &head)?;
    if !holds(nor, at, &head) {
        return Err(Error::Io);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{vec, vec::Vec};

    /// Flash that loses power after a number of erased sectors or programmed bytes.
    struct Chip {
        bytes: Vec<u8>,
        ops_left: usize,
    }

    impl Nor for Chip {
        fn read(&mut self, offset: usize, buf: &mut [u8]) {
            buf.copy_from_slice(&self.bytes[offset..offset + buf.len()]);
        }
        fn erase(&mut self, offset: usize) -> Result<(), Error> {
            assert_eq!(offset % SECTOR, 0);
            if self.ops_left == 0 {
                // an interrupted erase leaves a mix of old and erased bytes
                self.bytes[offset + 8..offset + SECTOR / 2].fill(0xff);
                return Err(Error::Io);
            }
            self.ops_left -= 1;
            self.bytes[offset..offset + SECTOR].fill(0xff);
            Ok(())
        }
        fn program(&mut self, offset: usize, data: &[u8]) -> Result<(), Error> {
            for (i, &b) in data.iter().enumerate() {
                if self.ops_left == 0 {
                    return Err(Error::Io);
                }
                self.ops_left -= 1;
                self.bytes[offset + i] &= b;
            }
            Ok(())
        }
    }

    /// Flash full of whatever the stock firmware left there.
    fn chip() -> Chip {
        Chip { bytes: (0..SIZE).map(|i| (i * 31 + i / 7) as u8).collect(), ops_left: usize::MAX }
    }

    fn get(c: &mut Chip, slot: usize) -> Vec<u8> {
        let mut b = vec![0; capacity(slot)];
        let n = load(c, slot, &mut b).unwrap();
        b.truncate(n);
        b
    }

    #[test]
    fn nothing_saved_yet() {
        assert_eq!(get(&mut chip(), SETTINGS), []);
        let mut blank = Chip { bytes: vec![0xff; SIZE], ops_left: 0 };
        assert_eq!(get(&mut blank, CONTACTS), []);
    }

    #[test]
    fn records_round_trip_and_stay_apart() {
        let mut c = chip();
        let big: Vec<u8> = (0..capacity(CONTACTS)).map(|i| (i * 7) as u8).collect();
        save(&mut c, SETTINGS, b"first").unwrap();
        save(&mut c, CONTACTS, &big).unwrap();
        save(&mut c, SETTINGS, b"second").unwrap();
        assert_eq!(get(&mut c, SETTINGS), b"second");
        assert_eq!(get(&mut c, CONTACTS), big);
        for len in [0, 1, SECTOR - HEAD, SECTOR - HEAD + 1, 100] {
            save(&mut c, CONTACTS, &big[..len]).unwrap();
            assert_eq!(get(&mut c, CONTACTS), big[..len]);
        }
    }

    #[test]
    fn a_power_cut_at_any_point_keeps_the_previous_record() {
        let old: Vec<u8> = vec![1; 4200];
        let new: Vec<u8> = vec![2; 4300];
        for survive in 0.. {
            let mut c = chip();
            save(&mut c, CONTACTS, &[0; 5000]).unwrap();
            save(&mut c, CONTACTS, &old).unwrap();
            c.ops_left = survive;
            let done = save(&mut c, CONTACTS, &new).is_ok();
            assert_eq!(get(&mut c, CONTACTS), if done { new.clone() } else { old.clone() }, "after {survive} operations");
            if done {
                break;
            }
        }
    }

    #[test]
    fn flash_that_does_not_take_the_data_is_reported() {
        struct Locked;
        impl Nor for Locked {
            fn read(&mut self, _: usize, buf: &mut [u8]) {
                buf.fill(0x5c);
            }
            fn erase(&mut self, _: usize) -> Result<(), Error> {
                Ok(())
            }
            fn program(&mut self, _: usize, _: &[u8]) -> Result<(), Error> {
                Ok(())
            }
        }
        assert_eq!(save(&mut Locked, SETTINGS, b"x"), Err(Error::Io));
    }

    #[test]
    fn too_large_is_refused_up_front() {
        let mut c = chip();
        let before = c.bytes.clone();
        assert_eq!(save(&mut c, SETTINGS, &[0; SECTOR]), Err(Error::TooLarge));
        assert_eq!(c.bytes, before);
    }
}
