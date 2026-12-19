//! The phone's internal user disk, as the stock Spreadtrum firmware stores it in NOR flash. Read-only.
//!
//! It is a small FAT12 volume whose sectors are items in the vendor's log-structured NV store: sector `n` is item
//! `FIRST_ID + n`. The store is a run of 32 KiB blocks, each ending in a sequence number and `aa55`. A block holds
//! records `id, crc, id, len` (little-endian u16) followed by `len` bytes, padded to an even length. An item is
//! rewritten by appending a new record and zeroing the first `id` of the old one. Sectors that were never written
//! have no record.
use sc_hal::{BlockDevice, Error};

/// Where the store lives in the E281's flash.
pub const E281_OFFSET: usize = 0x3b_8000;
pub const E281_LEN: usize = 0x4_8000;

const BLOCK: usize = 0x8000;
const FIRST_ID: u16 = 0xb54;
const MAX_SECTORS: usize = 128;
const ABSENT: u32 = u32::MAX;

pub struct NvDisk<'a> {
    store: &'a [u8],
    /// Offset in `store` of each sector's data.
    at: [u32; MAX_SECTORS],
}

fn u16at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

impl<'a> NvDisk<'a> {
    /// Index the store. `None` if it holds no boot sector.
    pub fn new(store: &'a [u8]) -> Option<Self> {
        let mut at = [ABSENT; MAX_SECTORS];
        let mut seq_of = [0u16; MAX_SECTORS];
        for (b, block) in store.chunks_exact(BLOCK).enumerate() {
            if u16at(block, BLOCK - 2) != 0x55aa {
                continue;
            }
            let seq = u16at(block, BLOCK - 4);
            let mut o = 0;
            while o + 8 <= BLOCK - 4 {
                let (live, id, len) = (u16at(block, o), u16at(block, o + 4), u16at(block, o + 6) as usize);
                if id == 0xffff || (live != id && live != 0) || o + 8 + len > BLOCK {
                    break;
                }
                let n = id.wrapping_sub(FIRST_ID) as usize;
                if live != 0 && n < MAX_SECTORS && len == 512 && (at[n] == ABSENT || seq >= seq_of[n]) {
                    at[n] = (b * BLOCK + o + 8) as u32;
                    seq_of[n] = seq;
                }
                o += 8 + ((len + 1) & !1);
            }
        }
        (at[0] != ABSENT).then_some(NvDisk { store, at })
    }
}

impl BlockDevice for NvDisk<'_> {
    fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error> {
        match self.at.get(lba as usize) {
            None => Err(Error::Io),
            Some(&ABSENT) => {
                buf.fill(0);
                Ok(())
            }
            Some(&o) => {
                buf.copy_from_slice(&self.store[o as usize..o as usize + 512]);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::{Fat, Mounted};
    use sc_hal::Storage;
    use std::{string::String, vec, vec::Vec};

    fn record(out: &mut Vec<u8>, id: u16, live: bool, data: &[u8]) {
        for v in [if live { id } else { 0 }, 0x1234, id, data.len() as u16] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0xff);
        }
    }

    fn block(mut records: Vec<u8>, seq: u16) -> Vec<u8> {
        records.resize(BLOCK - 4, 0xff);
        records.extend_from_slice(&seq.to_le_bytes());
        records.extend_from_slice(&[0xaa, 0x55]);
        records
    }

    fn entry(name: &[u8; 11], attr: u8, cluster: u16, size: u32) -> [u8; 32] {
        let mut e = [0u8; 32];
        e[..11].copy_from_slice(name);
        e[11] = attr;
        e[26..28].copy_from_slice(&cluster.to_le_bytes());
        e[28..].copy_from_slice(&size.to_le_bytes());
        e
    }

    /// Same geometry as the phone's: 1 reserved sector, one 1-sector FAT, 512 root entries, data from sector 34.
    fn store() -> Vec<u8> {
        let mut bs = [0u8; 512];
        bs[0] = 0xeb;
        bs[11..13].copy_from_slice(&512u16.to_le_bytes());
        bs[13] = 1;
        bs[14] = 1;
        bs[16] = 1;
        bs[17..19].copy_from_slice(&512u16.to_le_bytes());
        bs[19..21].copy_from_slice(&103u16.to_le_bytes());
        bs[22] = 1;
        bs[510..].copy_from_slice(&[0x55, 0xaa]);
        let mut fat = [0u8; 512];
        // clusters: 2 = directory, 3 -> 4 = a two-sector file
        for (c, v) in [(2usize, 0xfffu16), (3, 4), (4, 0xfff)] {
            let o = c * 3 / 2;
            if c & 1 == 0 {
                fat[o] = v as u8;
                fat[o + 1] |= (v >> 8) as u8;
            } else {
                fat[o] |= (v << 4) as u8;
                fat[o + 1] = (v >> 4) as u8;
            }
        }
        let mut root = [0u8; 512];
        root[..32].copy_from_slice(&entry(b"PHOTOS     ", 0x10, 2, 0));
        let mut dir = [0u8; 512];
        dir[..32].copy_from_slice(&entry(b"NOTE    TXT", 0x20, 3, 700));
        let mut a = Vec::new();
        record(&mut a, 0x20d, true, &[7]); // odd length, unrelated item
        record(&mut a, FIRST_ID, true, &bs);
        record(&mut a, FIRST_ID + 1, false, &[0x99; 512]); // superseded FAT
        record(&mut a, FIRST_ID + 34, true, &dir);
        record(&mut a, FIRST_ID + 35, true, &[b'a'; 512]);
        let mut b = Vec::new();
        record(&mut b, FIRST_ID + 1, true, &fat);
        record(&mut b, FIRST_ID + 2, true, &root);
        record(&mut b, FIRST_ID + 36, true, &[b'b'; 512]);
        let mut s = block(a, 1);
        s.extend(vec![0xff; BLOCK]); // an erased block
        s.extend(block(b, 2));
        s
    }

    fn names<S: Storage>(s: &mut S, dir: &str) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        s.list_long(dir, &mut |n, _, d| out.push((String::from(n), d))).unwrap();
        out
    }

    #[test]
    fn reads_a_file_from_the_store() {
        let s = store();
        let mut f = Fat::new(NvDisk::new(&s).unwrap()).unwrap();
        assert_eq!(names(&mut f, "/"), [(String::from("PHOTOS"), true)]);
        assert_eq!(names(&mut f, "/photos"), [(String::from("NOTE.TXT"), false)]);
        let mut buf = [0u8; 1024];
        assert_eq!(f.read("/photos/note.txt", 0, &mut buf), Ok(700));
        assert!(buf[..512].iter().all(|&c| c == b'a') && buf[512..700].iter().all(|&c| c == b'b'));
    }

    #[test]
    fn newest_block_wins() {
        let mut s = block(
            {
                let mut r = Vec::new();
                record(&mut r, FIRST_ID, true, &[2; 512]);
                r
            },
            5,
        );
        let mut old = Vec::new();
        record(&mut old, FIRST_ID, true, &[1; 512]);
        s.extend(block(old, 3));
        let mut buf = [0u8; 512];
        NvDisk::new(&s).unwrap().read_block(0, &mut buf).unwrap();
        assert_eq!(buf[0], 2);
    }

    #[test]
    fn erased_or_garbage_store_is_not_a_disk() {
        assert!(NvDisk::new(&vec![0xff; BLOCK * 3]).is_none());
        let noise: Vec<u8> = (0..BLOCK as u32 * 3).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
        assert!(NvDisk::new(&noise).is_none());
    }

    #[test]
    fn mounts_as_a_folder() {
        let (s, s2) = (store(), store());
        let main = Fat::new(NvDisk::new(&s).unwrap()).unwrap();
        let mut m = Mounted::new(main, "Phone memory", Fat::new(NvDisk::new(&s2).unwrap()).ok());
        assert_eq!(names(&mut m, "/"), [(String::from("PHOTOS"), true), (String::from("Phone memory"), true)]);
        assert_eq!(names(&mut m, "/Phone memory"), [(String::from("PHOTOS"), true)]);
        assert_eq!(names(&mut m, "/Phone memory/Photos"), [(String::from("NOTE.TXT"), false)]);
        let mut buf = [0u8; 4];
        assert_eq!(m.read("/phone memory/photos/note.txt", 510, &mut buf), Ok(4));
        assert_eq!(&buf, b"aabb");
    }

    /// Against a real dump: `SC_FLASH_DUMP=path cargo test -p sc-fat real_dump -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_dump() {
        let dump = std::fs::read(std::env::var("SC_FLASH_DUMP").unwrap()).unwrap();
        let disk = NvDisk::new(&dump[E281_OFFSET..E281_OFFSET + E281_LEN]).expect("no disk in the dump");
        let mut f = Fat::new(disk).unwrap();
        std::println!("space: {:?}", f.space("/"));
        fn walk<S: Storage>(f: &mut S, dir: &str) {
            let mut out = Vec::new();
            f.list_long(dir, &mut |n, s, d| out.push((String::from(n), s, d))).unwrap();
            for (n, size, d) in out {
                let p = std::format!("{}/{n}", dir.trim_end_matches('/'));
                if d {
                    std::println!("{p}/");
                    walk(f, &p);
                } else {
                    let mut buf = vec![0; size as usize];
                    assert_eq!(f.read(&p, 0, &mut buf), Ok(size as usize));
                    std::println!("{p}  {size}  {}", String::from_utf8_lossy(&buf[..buf.len().min(40)]).escape_default());
                }
            }
        }
        walk(&mut f, "/");
    }
}
