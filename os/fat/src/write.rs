//! Writing to FAT32: create or replace a file, delete a file or an empty folder, make a folder. New names must be
//! 8.3 (upper-case, no long names are created); existing long names are matched, and deleted along with their file.
//! Order of writes keeps the volume readable if power is lost midway: data first, then the directory entry, then the old
//! chain is freed. Both FAT copies are updated. The FSInfo hints are left alone (readers treat them as hints).
use crate::{to_83, u16le, u32le, Fat};
use sc_hal::{BlockDevice, Error};

/// A directory entry found by a search, with where it lives.
struct Entry {
    lba: u32,
    off: usize,
    cluster: u32,
    is_dir: bool,
    /// the long-name entries just before it
    lfn: [(u32, usize); 20],
    lfn_len: usize,
}

struct Search {
    found: Option<Entry>,
    /// first reusable slot: a deleted entry, or the end marker
    free: Option<(u32, usize)>,
    /// the last cluster of the directory, to extend it
    last: u32,
}

impl<B: BlockDevice> Fat<B> {
    fn writable(&self) -> Result<(), Error> {
        if self.fat12 {
            Err(Error::Unsupported)
        } else {
            Ok(())
        }
    }

    fn put_sector(&mut self, lba: u32, data: &[u8; 512]) -> Result<(), Error> {
        self.dev.write_block(lba, data)?;
        if self.cache_ok && self.cache_lba == lba {
            self.cache = *data;
        }
        self.cursor.path_len = 0; // sizes and chains may have changed
        Ok(())
    }

    fn set_fat(&mut self, c: u32, v: u32) -> Result<(), Error> {
        for copy in 0..self.nfats {
            let lba = self.fat_lba + copy * self.fat_sz + c / 128;
            let mut s = [0u8; 512];
            self.dev.read_block(lba, &mut s)?;
            let o = (c % 128) as usize * 4;
            let old = u32le(&s, o);
            s[o..o + 4].copy_from_slice(&((old & 0xf000_0000) | (v & 0x0fff_ffff)).to_le_bytes());
            self.put_sector(lba, &s)?;
        }
        Ok(())
    }

    /// Allocate a free cluster and mark it end-of-chain.
    fn alloc(&mut self) -> Result<u32, Error> {
        let total = self.clusters;
        for i in 0..total {
            let c = 2 + (self.next_free - 2 + i) % total;
            if self.next_cluster(c)? == 0 {
                self.set_fat(c, 0x0fff_ffff)?;
                self.next_free = c + 1;
                if self.next_free >= total + 2 {
                    self.next_free = 2;
                }
                return Ok(c);
            }
        }
        Err(Error::TooLarge)
    }

    fn free_chain(&mut self, mut c: u32) -> Result<(), Error> {
        let mut guard = 0;
        while self.valid(c) {
            let next = self.next_cluster(c)?;
            self.set_fat(c, 0)?;
            c = next;
            guard += 1;
            if guard > self.clusters {
                return Err(Error::Io);
            }
        }
        Ok(())
    }

    fn zero_cluster(&mut self, c: u32) -> Result<(), Error> {
        for s in 0..self.spc {
            self.put_sector(self.cluster_lba(c) + s, &[0; 512])?;
        }
        Ok(())
    }

    /// Search directory `dir` for the 8.3 name `want`.
    fn search(&mut self, dir: u32, want: &[u8; 11]) -> Result<Search, Error> {
        let mut out = Search { found: None, free: None, last: dir };
        let mut lfn = [(0u32, 0usize); 20];
        let mut lfn_len = 0;
        let mut c = dir;
        let mut guard = 0;
        'chain: while self.valid(c) {
            out.last = c;
            for s in 0..self.spc {
                let lba = self.cluster_lba(c) + s;
                self.sector(lba)?;
                for e in 0..16 {
                    let d = &self.cache[e * 32..e * 32 + 32];
                    let slot = (lba, e * 32);
                    match d[0] {
                        0x00 => {
                            out.free.get_or_insert(slot);
                            break 'chain;
                        }
                        0xe5 => {
                            out.free.get_or_insert(slot);
                            lfn_len = 0;
                        }
                        _ if d[11] == 0x0f => {
                            if lfn_len < lfn.len() {
                                lfn[lfn_len] = slot;
                                lfn_len += 1;
                            }
                        }
                        _ => {
                            if d[11] & 0x08 == 0 && d[0..11] == want[..] {
                                out.found = Some(Entry {
                                    lba,
                                    off: e * 32,
                                    cluster: (u16le(d, 20) << 16) | u16le(d, 26),
                                    is_dir: d[11] & 0x10 != 0,
                                    lfn,
                                    lfn_len,
                                });
                                break 'chain;
                            }
                            lfn_len = 0;
                        }
                    }
                }
            }
            c = self.next_cluster(c)?;
            guard += 1;
            if guard > self.clusters {
                return Err(Error::Io);
            }
        }
        Ok(out)
    }

    /// Where a new entry goes in `dir`: a free slot, or a new cluster appended to the directory.
    fn slot_for_new(&mut self, dir: u32, free: Option<(u32, usize)>, last: u32) -> Result<(u32, usize), Error> {
        if let Some(s) = free {
            return Ok(s);
        }
        let c = self.alloc()?;
        self.zero_cluster(c)?;
        self.set_fat(last, c)?;
        let _ = dir;
        Ok((self.cluster_lba(c), 0))
    }

    fn put_entry(&mut self, slot: (u32, usize), name: &[u8; 11], attr: u8, cluster: u32, size: u32) -> Result<(), Error> {
        let mut s = [0u8; 512];
        self.dev.read_block(slot.0, &mut s)?;
        let d = &mut s[slot.1..slot.1 + 32];
        d.fill(0);
        d[..11].copy_from_slice(name);
        d[11] = attr;
        let (date, time) = self.stamp;
        for o in [14, 22] {
            d[o..o + 2].copy_from_slice(&time.to_le_bytes());
        }
        for o in [16, 18, 24] {
            d[o..o + 2].copy_from_slice(&date.to_le_bytes());
        }
        d[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
        d[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
        d[28..32].copy_from_slice(&size.to_le_bytes());
        self.put_sector(slot.0, &s)
    }

    /// Split `path` into the folder (its first cluster) and the 8.3 name of the last component.
    fn parent_of(&mut self, path: &str) -> Result<(u32, [u8; 11]), Error> {
        let path = path.trim_end_matches('/');
        let (dir, name) = path.rsplit_once('/').ok_or(Error::Unsupported)?;
        let name = to_83(name).filter(|n| n[0] != b'.').ok_or(Error::Unsupported)?;
        let (cluster, _, is_dir) = self.lookup(dir)?;
        if !is_dir {
            return Err(Error::NotFound);
        }
        Ok((cluster, name))
    }

    pub(crate) fn write_file_at(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.write_parts_at(path, &[], data)
    }

    /// The file is `head` followed by `data` (a header kept apart from a large body, e.g. an image).
    pub(crate) fn write_parts_at(&mut self, path: &str, head: &[u8], data: &[u8]) -> Result<(), Error> {
        self.writable()?;
        let total = head.len() + data.len();
        let (dir, name) = self.parent_of(path)?;
        let found = self.search(dir, &name)?;
        if found.found.as_ref().is_some_and(|e| e.is_dir) {
            return Err(Error::Unsupported);
        }
        let cbytes = (self.spc * 512) as usize;
        let need = total.div_ceil(cbytes);
        // a free slot first, so that nothing is written if there is no room for the entry
        let slot = match &found.found {
            Some(e) => (e.lba, e.off),
            None => self.slot_for_new(dir, found.free, found.last)?,
        };
        let mut first = 0;
        let mut prev = 0;
        for i in 0..need {
            let c = match self.alloc() {
                Ok(c) => c,
                Err(e) => {
                    self.free_chain(first)?;
                    return Err(e);
                }
            };
            if i == 0 {
                first = c;
            } else {
                self.set_fat(prev, c)?;
            }
            prev = c;
            for s in 0..self.spc as usize {
                let mut b = [0u8; 512];
                let at = i * cbytes + s * 512;
                for (k, o) in b.iter_mut().enumerate() {
                    let p = at + k;
                    *o = if p < head.len() { head[p] } else { data.get(p - head.len()).copied().unwrap_or(0) };
                }
                self.put_sector(self.cluster_lba(c) + s as u32, &b)?;
            }
        }
        self.put_entry(slot, &name, 0x20, first, total as u32)?;
        if let Some(old) = found.found {
            self.free_chain(old.cluster)?;
        }
        Ok(())
    }

    /// Add `data` to the end of an existing file. The size in the entry changes last.
    pub(crate) fn append_at(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.writable()?;
        let (dir, name) = self.parent_of(path)?;
        let e = self.search(dir, &name)?.found.filter(|e| !e.is_dir).ok_or(Error::NotFound)?;
        let mut entry = [0u8; 512];
        self.dev.read_block(e.lba, &mut entry)?;
        let size = u32le(&entry, e.off + 28);
        let end = size.checked_add(data.len() as u32).ok_or(Error::TooLarge)?;
        let cbytes = self.spc * 512;
        let mut first = e.cluster;
        let mut c = 0; // the cluster being filled; 0 = none yet
        if size > 0 {
            c = first;
            for _ in 0..(size - 1) / cbytes {
                c = self.next_cluster(c)?;
            }
            if !self.valid(c) {
                return Err(Error::Io);
            }
        }
        let (mut pos, mut done) = (size, 0);
        while done < data.len() {
            if pos % cbytes == 0 {
                let n = self.alloc()?;
                if c == 0 {
                    first = n;
                } else {
                    self.set_fat(c, n)?;
                }
                c = n;
            }
            let lba = self.cluster_lba(c) + pos % cbytes / 512;
            let at = (pos % 512) as usize;
            let n = (512 - at).min(data.len() - done);
            let mut b = [0u8; 512];
            if at > 0 {
                self.dev.read_block(lba, &mut b)?;
            }
            b[at..at + n].copy_from_slice(&data[done..done + n]);
            self.put_sector(lba, &b)?;
            pos += n as u32;
            done += n;
        }
        let d = &mut entry[e.off..e.off + 32];
        d[20..22].copy_from_slice(&((first >> 16) as u16).to_le_bytes());
        d[26..28].copy_from_slice(&(first as u16).to_le_bytes());
        d[28..32].copy_from_slice(&end.to_le_bytes());
        self.put_sector(e.lba, &entry)
    }

    pub(crate) fn remove_at(&mut self, path: &str) -> Result<(), Error> {
        self.writable()?;
        let (dir, name) = self.parent_of(path)?;
        let e = self.search(dir, &name)?.found.ok_or(Error::NotFound)?;
        if e.is_dir {
            let mut empty = true;
            self.walk_dir(e.cluster, &mut |n, _, _, _, _| {
                empty &= n[0] == b'.';
                false
            })?;
            if !empty {
                return Err(Error::Unsupported);
            }
        }
        for slot in e.lfn[..e.lfn_len].iter().copied().chain([(e.lba, e.off)]) {
            let mut s = [0u8; 512];
            self.dev.read_block(slot.0, &mut s)?;
            s[slot.1] = 0xe5;
            self.put_sector(slot.0, &s)?;
        }
        self.free_chain(e.cluster)
    }

    pub(crate) fn mkdir_at(&mut self, path: &str) -> Result<(), Error> {
        self.writable()?;
        let (dir, name) = self.parent_of(path)?;
        let found = self.search(dir, &name)?;
        if found.found.is_some() {
            return Err(Error::Unsupported);
        }
        let slot = self.slot_for_new(dir, found.free, found.last)?;
        let c = self.alloc()?;
        self.zero_cluster(c)?;
        let lba = self.cluster_lba(c);
        self.put_entry((lba, 0), b".          ", 0x10, c, 0)?;
        self.put_entry((lba, 32), b"..         ", 0x10, if dir == self.root { 0 } else { dir }, 0)?;
        self.put_entry(slot, &name, 0x10, c, 0)
    }

    /// Date and time for new entries, in DOS format.
    pub fn set_stamp(&mut self, date: u16, time: u16) {
        self.stamp = (date, time);
    }
}


#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use sc_hal::Storage;
    use std::{vec, vec::Vec};

    struct Ram(Vec<u8>);
    impl BlockDevice for Ram {
        fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error> {
            buf.copy_from_slice(&self.0[lba as usize * 512..][..512]);
            Ok(())
        }
        fn write_block(&mut self, lba: u32, buf: &[u8; 512]) -> Result<(), Error> {
            self.0[lba as usize * 512..][..512].copy_from_slice(buf);
            Ok(())
        }
    }

    /// An empty FAT32 volume: 1 reserved sector, two 1-sector FATs, `sectors - 3` one-sector clusters, root at cluster 2.
    fn empty(sectors: usize) -> Fat<Ram> {
        let mut d = vec![0u8; 512 * sectors];
        d[0] = 0xeb;
        d[11..13].copy_from_slice(&512u16.to_le_bytes());
        d[13] = 1;
        d[14..16].copy_from_slice(&1u16.to_le_bytes());
        d[16] = 2;
        d[32..36].copy_from_slice(&(sectors as u32).to_le_bytes());
        d[36..40].copy_from_slice(&1u32.to_le_bytes());
        d[44..48].copy_from_slice(&2u32.to_le_bytes());
        d[510] = 0x55;
        d[511] = 0xaa;
        for fat in [512, 1024] {
            d[fat..fat + 4].copy_from_slice(&0x0fff_fff8u32.to_le_bytes());
            d[fat + 4..fat + 8].copy_from_slice(&0x0fff_ffffu32.to_le_bytes());
            d[fat + 8..fat + 12].copy_from_slice(&0x0fff_ffffu32.to_le_bytes()); // root directory: one cluster
        }
        Fat::new(Ram(d)).unwrap()
    }

    fn read_all(f: &mut Fat<Ram>, path: &str) -> Vec<u8> {
        let mut out = vec![0u8; 100_000];
        let n = f.read(path, 0, &mut out).unwrap();
        out.truncate(n);
        out
    }

    fn fats_agree(f: &Fat<Ram>) -> bool {
        f.dev.0[512..1024] == f.dev.0[1024..1536]
    }

    fn free_clusters(f: &mut Fat<Ram>) -> u32 {
        (2..f.clusters + 2).filter(|&c| f.next_cluster(c).unwrap() == 0).count() as u32
    }

    #[test]
    fn create_read_replace_remove() {
        let mut f = empty(64);
        let free = free_clusters(&mut f);
        let a: Vec<u8> = (0..1300).map(|i| (i * 3) as u8).collect(); // three clusters
        f.write_file("/SHOT0001.BMP", &a).unwrap();
        assert_eq!(read_all(&mut f, "/shot0001.bmp"), a);
        assert_eq!(free_clusters(&mut f), free - 3);
        // replace with something smaller: the extra clusters come back
        f.write_file("/SHOT0001.BMP", b"tiny").unwrap();
        assert_eq!(read_all(&mut f, "/SHOT0001.BMP"), b"tiny");
        assert_eq!(free_clusters(&mut f), free - 1);
        // empty file takes no cluster
        f.write_file("/EMPTY.TXT", b"").unwrap();
        assert_eq!(read_all(&mut f, "/EMPTY.TXT"), b"");
        f.remove("/SHOT0001.BMP").unwrap();
        assert_eq!(f.read("/SHOT0001.BMP", 0, &mut [0; 4]), Err(Error::NotFound));
        assert_eq!(free_clusters(&mut f), free);
        assert!(fats_agree(&f));
    }

    #[test]
    fn append_in_uneven_parts() {
        let mut f = empty(64);
        let free = free_clusters(&mut f);
        let all: Vec<u8> = (0..6000u32).map(|i| (i * 7 / 3) as u8).collect();
        for cuts in [vec![0, 512, 1024, 6000], vec![700, 701, 1536, 5000, 6000], vec![1024, 1024, 6000]] {
            f.write_file("/BT0001.MP3", &all[..cuts[0]]).unwrap();
            f.write_file("/OTHER.TXT", b"in between").unwrap();
            for w in cuts.windows(2) {
                f.append("/BT0001.MP3", &all[w[0]..w[1]]).unwrap();
                assert_eq!(read_all(&mut f, "/BT0001.MP3"), all[..w[1]]);
            }
            assert_eq!(free_clusters(&mut f), free - 12 - 1);
            assert_eq!(read_all(&mut f, "/OTHER.TXT"), b"in between");
        }
        assert_eq!(f.append("/NONE.MP3", b"x"), Err(Error::NotFound));
    }

    #[test]
    fn folders_and_directory_growth() {
        let mut f = empty(128);
        f.mkdir("/BOOKS").unwrap();
        f.write_file("/BOOKS/A.TXT", b"hello").unwrap();
        assert_eq!(read_all(&mut f, "/books/a.txt"), b"hello");
        // a non-empty folder cannot be removed
        assert_eq!(f.remove("/BOOKS"), Err(Error::Unsupported));
        // more than 16 entries in the root need a second directory cluster
        for i in 0..40 {
            f.write_file(&std::format!("/F{i:03}.TXT"), &[i as u8; 10]).unwrap();
        }
        for i in 0..40 {
            assert_eq!(read_all(&mut f, &std::format!("/F{i:03}.TXT")), [i as u8; 10]);
        }
        let mut names = 0;
        f.list_ex("/", &mut |_, _, _| names += 1).unwrap();
        assert_eq!(names, 41);
        f.remove("/BOOKS/A.TXT").unwrap();
        f.remove("/BOOKS").unwrap();
        assert!(fats_agree(&f));
    }

    #[test]
    fn full_volume_fails_cleanly() {
        let mut f = empty(16); // 13 clusters
        let free = free_clusters(&mut f);
        assert_eq!(f.write_file("/BIG.BIN", &vec![1u8; 512 * 20]), Err(Error::TooLarge));
        assert_eq!(free_clusters(&mut f), free, "the clusters taken before running out were given back");
        f.write_file("/OK.BIN", &vec![2u8; 512 * 12]).unwrap();
        assert_eq!(read_all(&mut f, "/OK.BIN").len(), 512 * 12);
    }

    #[test]
    fn long_names_and_bad_names() {
        let mut f = empty(64);
        assert_eq!(f.write_file("/A rather long name.txt", b"x"), Err(Error::Unsupported));
        assert_eq!(f.write_file("/NOPE/A.TXT", b"x"), Err(Error::NotFound));
        assert_eq!(f.remove("/MISSING.TXT"), Err(Error::NotFound));
    }
}
