//! What belongs to the phone itself and must never be written: its radio calibration, IMEI, settings and files. It lies at the end of the flash,
//! behind the vendor's software. Two signs have to agree: a table in the software with the borders, and the chain of records at that place.

const SECTOR: usize = 0x1000;

/// A word, then `id, length, data` with the data padded to 4. The numbers of its records.
fn records(d: &[u8], at: usize) -> Vec<u16> {
    let half = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let (mut o, mut ids) = (at + 4, vec![]);
    while let (Some(id), Some(len)) = (half(o), half(o + 2)) {
        if id == 0xffff || len == 0 {
            return ids;
        }
        ids.push(id);
        o += 4 + (len as usize).next_multiple_of(4);
    }
    vec![] // it runs out of the flash: none
}

/// The same is asked by the program in the phone (`nor::whole`): 1 and 2 are of the radio, 5 is the IMEI.
fn chain(d: &[u8], at: usize) -> bool {
    let ids = records(d, at);
    ids.len() >= 40 && [1, 2, 5].iter().all(|i| ids.contains(i))
}

/// The first byte that is the phone's own, and where the records in use begin.
pub fn line(d: &[u8]) -> Option<(usize, usize)> {
    let word = |o: usize| crate::word(d, o).map(|w| w as usize);
    let half = d.len() / 2;
    // files from, to the end of the flash, records from, to
    let told = (0..d.len().min(0x1000)).step_by(4).find_map(|o| {
        let [files, end, from, to] = [word(o)?, word(o + 4)?, word(o + 8)?, word(o + 12)?];
        (end == d.len() && half < from && from % SECTOR == 0 && from < to && to <= files && files < end && chain(d, from)).then_some(from)
    })?;
    // the maker's first set of records may lie before the one in use
    (half..told).step_by(SECTOR).find(|a| chain(d, *a)).or(Some(told)).map(|first| (first, told))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made_up(chains: &[usize], table: [u32; 4]) -> Vec<u8> {
        let mut d = vec![0xffu8; 4 << 20];
        d[..0x1000].fill(0);
        table.iter().enumerate().for_each(|(i, w)| d[0x3d8 + i * 4..0x3dc + i * 4].copy_from_slice(&w.to_le_bytes()));
        for at in chains {
            let mut o = at + 4;
            for id in 1..=45u16 {
                d[o..o + 2].copy_from_slice(&id.to_le_bytes());
                d[o + 2..o + 4].copy_from_slice(&(id % 7 + 1).to_le_bytes());
                o += 4 + (id as usize % 7 + 1).next_multiple_of(4);
            }
        }
        d
    }

    #[test]
    fn the_line_needs_both_signs_and_takes_in_the_first_set() {
        let table = [0x3b8000, 0x400000, 0x3b0000, 0x3b7c00];
        assert_eq!(line(&made_up(&[0x3b0000], table)), Some((0x3b0000, 0x3b0000)));
        assert_eq!(line(&made_up(&[0x3a8000, 0x3b0000], table)), Some((0x3a8000, 0x3b0000)));
        assert_eq!(line(&made_up(&[0x3a8000], table)), None, "nothing where the table points");
        assert_eq!(line(&made_up(&[0x3b0000], [0; 4])), None, "no table");
        assert_eq!(line(&made_up(&[0x3b0000], [0x3b8000, 0x800000, 0x3b0000, 0x3b7c00])), None, "of a larger flash");
    }
}
