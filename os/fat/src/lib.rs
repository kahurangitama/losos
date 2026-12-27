//! FAT32 and FAT12 reader (FAT32 also writes, see `write.rs`): MBR or superfloppy, case-insensitive paths. Files can be addressed by their 8.3 name or
//! their long (VFAT) name; `list`/`list_ex` report 8.3 names, `list_long` reports long ones. One 512-byte sector
//! cache and a cursor for sequential reads of one file, no allocation.
#![no_std]

mod mount;
mod removable;
mod write;
pub mod sprd;

pub use mount::Mounted;
pub use removable::Removable;

use sc_hal::{BlockDevice, Error, Storage};

pub struct Fat<B> {
    dev: B,
    part_lba: u32,
    spc: u32,           // sectors per cluster
    fat_lba: u32,       // first FAT sector (absolute)
    data_lba: u32,      // first data sector (absolute)
    root: u32,          // root directory cluster; 0 on FAT12, whose root is the fixed area below
    fat12: bool,
    root_lba: u32,
    root_sectors: u32,
    clusters: u32,
    nfats: u32,
    fat_sz: u32,
    /// where the next search for a free cluster starts
    next_free: u32,
    /// Free clusters by the FSInfo sector's count, kept up to date; `None`: that sector does not know.
    free: Option<u32>,
    free_dirty: bool,
    info_lba: u32,
    /// date and time written into new directory entries (DOS format)
    stamp: (u16, u16),
    cache: [u8; 512],
    cache_lba: u32,
    cache_ok: bool,
    cursor: Cursor,
    tail: Tail,
}

/// Where the last `append` ended up, so that a long file's chain is not walked on every one. It holds while the file's entry
/// still says the same and no chain was freed.
#[derive(Clone, Copy, PartialEq, Default)]
struct Tail {
    entry: (u32, usize),
    first: u32,
    size: u32,
    /// the last cluster; 0 = nothing known
    cluster: u32,
}

/// Where the last `read` ended up, so that streaming a file neither resolves its path again nor walks its cluster
/// chain from the start on every call.
struct Cursor {
    path: [u8; CURSOR_PATH],
    /// 0 = empty
    path_len: usize,
    first: u32,
    size: u32,
    /// `cluster` is the `index`-th cluster of the file
    index: u32,
    cluster: u32,
}

const CURSOR_PATH: usize = 192;
/// Most sectors read with one command (8 KiB).
const MAX_RUN: usize = 16;
/// Longest long name we report or match, in UTF-8 bytes.
const NAME_CAP: usize = 255;

/// Where a long-name entry keeps its 13 letters.
const LFN_AT: [usize; 13] = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];

/// Names differ only in the case of letters.
fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || a.chars().flat_map(char::to_lowercase).eq(b.chars().flat_map(char::to_lowercase))
}

/// Collects the long-name entries that precede a short entry.
struct LongName {
    units: [u16; 260],
    checksum: u8,
    /// sequence number expected next; 0 = complete, 0xff = nothing valid
    next: u8,
    len: usize,
}

impl LongName {
    fn push(&mut self, d: &[u8]) {
        let seq = d[0] & 0x1f;
        if seq == 0 || seq > 20 {
            self.next = 0xff;
            return;
        }
        if d[0] & 0x40 != 0 {
            (self.checksum, self.len) = (d[13], seq as usize * 13);
        } else if seq != self.next || d[13] != self.checksum {
            self.next = 0xff;
            return;
        }
        for (i, &o) in LFN_AT.iter().enumerate() {
            self.units[(seq as usize - 1) * 13 + i] = u16::from_le_bytes([d[o], d[o + 1]]);
        }
        self.next = seq - 1;
    }

    /// The name as UTF-8, if a complete one belonging to `short` was collected.
    fn finish<'b>(&self, short: &[u8; 11], out: &'b mut [u8; NAME_CAP]) -> Option<&'b str> {
        let sum = short.iter().fold(0u8, |s, &b| s.rotate_right(1).wrapping_add(b));
        if self.next != 0 || sum != self.checksum {
            return None;
        }
        let units = self.units[..self.len].iter().copied().take_while(|&u| u != 0);
        let mut n = 0;
        for c in char::decode_utf16(units) {
            let c = c.unwrap_or('\u{fffd}');
            if n + c.len_utf8() > NAME_CAP {
                return None;
            }
            n += c.encode_utf8(&mut out[n..]).len();
        }
        core::str::from_utf8(&out[..n]).ok().filter(|s| !s.is_empty() && !s.contains('/'))
    }
}

/// `NAME    EXT` -> `NAME.EXT`
fn short_name<'b>(n: &[u8; 11], buf: &'b mut [u8; 12]) -> Option<&'b str> {
    let mut len = 0;
    for &c in n[..8].iter().take_while(|&&c| c != b' ') {
        buf[len] = c;
        len += 1;
    }
    if n[8] != b' ' {
        buf[len] = b'.';
        len += 1;
        for &c in n[8..].iter().take_while(|&&c| c != b' ') {
            buf[len] = c;
            len += 1;
        }
    }
    core::str::from_utf8(&buf[..len]).ok()
}

fn u16le(b: &[u8], o: usize) -> u32 { u16::from_le_bytes([b[o], b[o + 1]]) as u32 }
fn u32le(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

const EOC: u32 = 0x0FFF_FFF8;

impl<B: BlockDevice> Fat<B> {
    pub fn new(dev: B) -> Result<Self, Error> {
        let mut f = Fat { dev, fat12: false, root_lba: 0, root_sectors: 0, part_lba: 0, spc: 0, fat_lba: 0, data_lba: 0, root: 0, clusters: 0, nfats: 0, fat_sz: 0, next_free: 2, free: None, free_dirty: false, info_lba: 0, stamp: (0x5021, 0), cache: [0; 512], cache_lba: 0, cache_ok: false, cursor: Cursor { path: [0; CURSOR_PATH], path_len: 0, first: 0, size: 0, index: 0, cluster: 0 }, tail: Tail::default() };
        f.sector(0)?;
        // MBR (no BPB jump byte at 0 and a partition type of FAT32) -> follow the first partition.
        if f.cache[0] != 0xEB && f.cache[0] != 0xE9 && f.cache[510] == 0x55 && f.cache[511] == 0xAA {
            f.part_lba = u32le(&f.cache, 446 + 8);
            f.sector(f.part_lba)?;
        }
        let b = &f.cache;
        if b[510] != 0x55 || b[511] != 0xAA || u16le(b, 11) != 512 {
            return Err(Error::Unsupported);
        }
        f.fat12 = u16le(b, 22) != 0;
        f.spc = b[13] as u32;
        let reserved = u16le(b, 14);
        let nfats = b[16] as u32;
        let (fat_sz, mut total) = if f.fat12 { (u16le(b, 22), u16le(b, 19)) } else { (u32le(b, 36), u32le(b, 32)) };
        if total == 0 {
            total = u32le(b, 32);
        }
        f.root_sectors = (u16le(b, 17) * 32).div_ceil(512);
        if f.fat12 != (f.root_sectors != 0) {
            return Err(Error::Unsupported);
        }
        f.root = if f.fat12 { 0 } else { u32le(b, 44) };
        if f.spc == 0 || !f.spc.is_power_of_two() || fat_sz == 0 {
            return Err(Error::Unsupported);
        }
        (f.nfats, f.fat_sz) = (nfats, fat_sz);
        f.fat_lba = f.part_lba + reserved;
        f.root_lba = f.fat_lba + nfats * fat_sz;
        f.data_lba = f.root_lba + f.root_sectors;
        f.clusters = (total.saturating_sub(reserved + nfats * fat_sz + f.root_sectors)) / f.spc;
        if f.fat12 && f.clusters >= 4085 {
            return Err(Error::Unsupported); // FAT16
        }
        let info = u16le(&f.cache, 48);
        if !f.fat12 && info != 0 && info != 0xffff {
            f.info_lba = f.part_lba + info;
            f.read_info();
        }
        Ok(f)
    }

    fn read_info(&mut self) {
        self.free = None;
        self.free_dirty = false;
        if self.info_lba != 0 && self.sector(self.info_lba).is_ok() && self.cache[..4] == *b"RRaA" && self.cache[484..488] == *b"rrAa" {
            self.free = Some(u32le(&self.cache, 488)).filter(|&n| n <= self.clusters);
        }
    }

    fn sector(&mut self, lba: u32) -> Result<(), Error> {
        if !(self.cache_ok && self.cache_lba == lba) {
            self.cache_ok = false;
            self.dev.read_block(lba, &mut self.cache)?;
            self.cache_lba = lba;
            self.cache_ok = true;
        }
        Ok(())
    }

    fn next_cluster(&mut self, c: u32) -> Result<u32, Error> {
        if self.fat12 {
            // 12-bit entries, which may straddle a sector boundary
            let at = c + c / 2;
            self.sector(self.fat_lba + at / 512)?;
            let lo = self.cache[at as usize % 512] as u32;
            self.sector(self.fat_lba + (at + 1) / 512)?;
            let v = lo | (self.cache[(at as usize + 1) % 512] as u32) << 8;
            return Ok(if c & 1 != 0 { v >> 4 } else { v & 0xfff });
        }
        self.sector(self.fat_lba + c / 128)?;
        Ok(u32le(&self.cache, (c % 128) as usize * 4) & 0x0FFF_FFFF)
    }

    fn cluster_lba(&self, c: u32) -> u32 {
        self.data_lba + (c - 2) * self.spc
    }

    fn valid(&self, c: u32) -> bool {
        c >= 2 && c < self.clusters + 2 && c < EOC
    }

    /// Visit directory entries; `f(name83, long_name, is_dir, first_cluster, size, written)` returns true to stop.
    fn walk_dir(&mut self, dir: u32, f: &mut dyn FnMut(&[u8; 11], Option<&str>, bool, u32, u32, u32) -> bool) -> Result<(), Error> {
        let mut long = LongName { units: [0; 260], checksum: 0, next: 0xff, len: 0 };
        let fixed = self.fat12 && dir == 0;
        let mut c = dir;
        let mut guard = 0u32;
        while fixed || self.valid(c) {
            let (start, count) = if fixed { (self.root_lba, self.root_sectors) } else { (self.cluster_lba(c), self.spc) };
            for s in 0..count {
                self.sector(start + s)?;
                for e in 0..16 {
                    let d = &self.cache[e * 32..e * 32 + 32];
                    match d[0] {
                        0x00 => return Ok(()),
                        0xE5 => {
                            long.next = 0xff;
                            continue;
                        }
                        _ => {}
                    }
                    let attr = d[11];
                    if attr == 0x0F {
                        long.push(d);
                        continue;
                    }
                    if attr & 0x08 != 0 {
                        long.next = 0xff;
                        continue; // volume label
                    }
                    let name: [u8; 11] = d[0..11].try_into().unwrap();
                    let cl = (u16le(d, 20) << 16) | u16le(d, 26);
                    let (written, size) = (u32le(d, 22), u32le(d, 28));
                    let mut nb = [0u8; NAME_CAP];
                    let stop = f(&name, long.finish(&name, &mut nb), attr & 0x10 != 0, cl, size, written);
                    long.next = 0xff;
                    if stop {
                        return Ok(());
                    }
                }
            }
            if fixed {
                break;
            }
            c = self.next_cluster(c)?;
            guard += 1;
            if guard > self.clusters {
                return Err(Error::Io); // loop in FAT chain
            }
        }
        Ok(())
    }

    /// Resolve a '/'-separated path to (first cluster, size, is_dir).
    fn lookup(&mut self, path: &str) -> Result<(u32, u32, bool), Error> {
        let mut cur = (self.root, 0u32, true);
        for comp in path.split('/').filter(|c| !c.is_empty()) {
            if !cur.2 {
                return Err(Error::NotFound);
            }
            let want = to_83(comp);
            let mut found = None;
            self.walk_dir(cur.0, &mut |n, long, dir, cl, sz, _| {
                if Some(*n) == want || long.is_some_and(|l| same_name(l, comp)) {
                    found = Some((if cl == 0 { 0 } else { cl }, sz, dir));
                    true
                } else {
                    false
                }
            })?;
            cur = found.ok_or(Error::NotFound)?;
            if cur.2 && cur.0 == 0 {
                cur.0 = self.root; // ".." to root is encoded as cluster 0
            }
        }
        Ok(cur)
    }
}

/// "name.ext" -> space padded upper-case 8.3.
fn to_83(s: &str) -> Option<[u8; 11]> {
    if s.starts_with('.') {
        return None;
    }
    let mut out = [b' '; 11];
    let (base, ext) = match s.rfind('.') {
        Some(i) if i > 0 => (&s[..i], &s[i + 1..]),
        _ => (s, ""),
    };
    if base.is_empty() || base.len() > 8 || ext.len() > 3 {
        return None;
    }
    for (i, b) in base.bytes().enumerate() {
        out[i] = b.to_ascii_uppercase();
    }
    for (i, b) in ext.bytes().enumerate() {
        out[8 + i] = b.to_ascii_uppercase();
    }
    Some(out)
}

/// The 8.3 form of a name that is one apart from the case of its letters.
fn plain_83(s: &str) -> Option<[u8; 11]> {
    let plain = |c: u8| c.is_ascii_alphanumeric() || b"_-~!#$%&'()@^`{}".contains(&c);
    let base = s.rsplit_once('.').map_or(s, |(b, _)| b);
    let ext = s.rsplit_once('.').map_or("", |(_, e)| e);
    (base.bytes().all(plain) && ext.bytes().all(plain)).then(|| to_83(s)).flatten()
}

impl<B: BlockDevice> Fat<B> {
    fn list_with(&mut self, dir: &str, long_names: bool, f: &mut dyn FnMut(&str, u32, bool, u32)) -> Result<(), Error> {
        let (cl, _, is_dir) = self.lookup(dir)?;
        if !is_dir {
            return Err(Error::NotFound);
        }
        self.walk_dir(cl, &mut |n, long, d, cluster, size, written| {
            if d && (n[0] == b'.') {
                return false; // "." and ".."
            }
            // Hidden folders, and the "._*" metadata macOS leaves next to every file: its short name looks like a real file's.
            if !long_names && long.is_some_and(|l| l.starts_with('.')) {
                return false;
            }
            // Systems up to 0.7.0 kept the old short name in a rename: "clock.cvr" could still be "1A2B3C4D.PRT".
            let n = &long.and_then(plain_83).filter(|l| l[8..] != n[8..]).unwrap_or(*n);
            let mut buf = [0u8; 12];
            if let Some(s) = long.filter(|_| long_names).or_else(|| short_name(n, &mut buf)) {
                f(s, size, d, written.rotate_left(7) ^ cluster);
            }
            false
        })
    }
}

impl<B: BlockDevice> Storage for Fat<B> {
    fn raw_device(&mut self) -> Option<&mut dyn BlockDevice> {
        // the cached sector may be stale as soon as the host writes
        self.cache_ok = false;
        self.tail = Tail::default();
        Some(&mut self.dev)
    }
    fn remount(&mut self) {
        self.cache_ok = false;
        self.cursor.path_len = 0;
        self.cursor.index = 0;
        self.tail = Tail::default();
        self.next_free = 2;
        self.read_info();
    }
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        self.list_ex(dir, &mut |n, s, d| {
            if !d {
                f(n, s)
            }
        })
    }

    fn list_ex(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        self.list_with(dir, false, &mut |n, s, d, _| f(n, s, d))
    }

    fn list_long(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        self.list_with(dir, true, &mut |n, s, d, _| f(n, s, d))
    }

    // The time alone is not enough: there may be no clock, and copies keep the time of their original.
    fn list_marked(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, u32)) -> Result<(), Error> {
        self.list_with(dir, false, &mut |n, s, d, mark| {
            if !d {
                f(n, s, mark)
            }
        })
    }

    fn space(&mut self, _path: &str) -> Option<(u32, Option<u32>)> {
        let spc = self.spc as u64;
        let kib = |clusters: u32| (clusters as u64 * spc / 2) as u32;
        let total = kib(self.clusters);
        if !self.fat12 {
            // counting free clusters means reading a FAT of megabytes
            let Some(free) = self.free else { return Some((total, None)) };
            if core::mem::take(&mut self.free_dirty) && self.sector(self.info_lba).is_ok() {
                self.cache[488..492].copy_from_slice(&free.to_le_bytes());
                let _ = self.dev.write_block(self.info_lba, &self.cache);
            }
            return Some((total, Some(kib(free))));
        }
        let mut free = 0;
        for c in 2..self.clusters + 2 {
            free += (self.next_cluster(c).ok()? == 0) as u32;
        }
        Some((total, Some((free as u64 * self.spc as u64 / 2) as u32)))
    }

    fn write_file_parts(&mut self, path: &str, head: &[u8], data: &[u8]) -> Result<(), Error> {
        self.write_parts_at(path, head, data)
    }
    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.write_file_at(path, data)
    }

    fn append(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.append_at(path, data)
    }

    fn patch(&mut self, path: &str, offset: u32, data: &[u8]) -> Result<(), Error> {
        self.patch_at(path, offset, data)
    }

    fn rename(&mut self, path: &str, name: &str) -> Result<(), Error> {
        self.rename_at(path, name)
    }

    fn relocate(&mut self, path: &str, to: &str) -> Result<(), Error> {
        self.relocate_at(path, to)
    }

    fn remove(&mut self, path: &str) -> Result<(), Error> {
        self.remove_at(path)
    }

    fn mkdir(&mut self, path: &str) -> Result<(), Error> {
        self.mkdir_at(path)
    }

    fn read(&mut self, path: &str, offset: u32, out: &mut [u8]) -> Result<usize, Error> {
        let p = path.as_bytes();
        let hit = self.cursor.path_len != 0 && self.cursor.path[..self.cursor.path_len] == *p;
        if !hit {
            let (first, size, is_dir) = self.lookup(path)?;
            if is_dir {
                return Err(Error::NotFound);
            }
            let keep = if p.len() <= CURSOR_PATH { p.len() } else { 0 };
            self.cursor.path[..keep].copy_from_slice(&p[..keep]);
            (self.cursor.path_len, self.cursor.first, self.cursor.size, self.cursor.index, self.cursor.cluster) =
                (keep, first, size, 0, first);
        }
        let (first, size) = (self.cursor.first, self.cursor.size);
        if offset >= size || out.is_empty() {
            return Ok(0);
        }
        let want = out.len().min((size - offset) as usize);
        let cbytes = self.spc * 512;
        let target = offset / cbytes;
        let (mut index, mut c) =
            if self.cursor.index <= target { (self.cursor.index, self.cursor.cluster) } else { (0, first) };
        while index < target {
            if !self.valid(c) {
                return Err(Error::Io);
            }
            c = self.next_cluster(c)?;
            index += 1;
        }
        let mut pos = offset % cbytes;
        let mut done = 0;
        while done < want {
            if !self.valid(c) {
                return Err(Error::Io);
            }
            (self.cursor.index, self.cursor.cluster) = (index, c);
            while pos < cbytes && done < want {
                let lba = self.cluster_lba(c) + pos / 512;
                // whole sectors that stay inside this cluster: straight into the caller's buffer, one multi-block command
                let run = ((want - done) / 512).min(((cbytes - pos) / 512) as usize).min(MAX_RUN);
                if pos % 512 == 0 && run >= 2 {
                    self.cache_ok = false;
                    self.dev.read_blocks(lba, &mut out[done..done + run * 512])?;
                    done += run * 512;
                    pos += (run * 512) as u32;
                    continue;
                }
                self.sector(lba)?;
                let so = (pos % 512) as usize;
                let n = (512 - so).min(want - done);
                out[done..done + n].copy_from_slice(&self.cache[so..so + n]);
                done += n;
                pos += n as u32;
            }
            pos = 0;
            if done < want {
                c = self.next_cluster(c)?;
                index += 1;
            }
        }
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{string::String, vec, vec::Vec};

    struct Ram(Vec<u8>);
    impl BlockDevice for Ram {
        fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error> {
            buf.copy_from_slice(&self.0[lba as usize * 512..][..512]);
            Ok(())
        }
    }

    fn short_entry(name: &[u8; 11], cluster: u16, size: u32) -> [u8; 32] {
        let mut e = [0u8; 32];
        e[..11].copy_from_slice(name);
        e[11] = 0x20;
        e[26..28].copy_from_slice(&cluster.to_le_bytes());
        e[28..].copy_from_slice(&size.to_le_bytes());
        e
    }

    fn long_entries(long: &str, short: &[u8; 11]) -> Vec<[u8; 32]> {
        let sum = short.iter().fold(0u8, |s, &b| s.rotate_right(1).wrapping_add(b));
        let mut u: Vec<u16> = long.encode_utf16().collect();
        if u.len() % 13 != 0 {
            u.push(0);
            while u.len() % 13 != 0 {
                u.push(0xffff);
            }
        }
        let n = u.len() / 13;
        (0..n)
            .rev()
            .map(|i| {
                let mut e = [0u8; 32];
                e[0] = (i + 1) as u8 | if i == n - 1 { 0x40 } else { 0 };
                e[11] = 0x0f;
                e[13] = sum;
                for (k, o) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].into_iter().enumerate() {
                    e[o..o + 2].copy_from_slice(&u[i * 13 + k].to_le_bytes());
                }
                e
            })
            .collect()
    }

    /// Sector 0 BPB, sector 1 FAT, root at cluster 2, a 3-cluster file at clusters 3 -> 5 -> 4.
    fn volume(entries: &[[u8; 32]], data: &[u8]) -> Fat<Ram> {
        let mut d = vec![0u8; 512 * 16];
        d[0] = 0xeb;
        d[11..13].copy_from_slice(&512u16.to_le_bytes());
        d[13] = 1;
        d[14..16].copy_from_slice(&1u16.to_le_bytes());
        d[16] = 1;
        d[32..36].copy_from_slice(&16u32.to_le_bytes());
        d[36..40].copy_from_slice(&1u32.to_le_bytes());
        d[44..48].copy_from_slice(&2u32.to_le_bytes());
        d[510] = 0x55;
        d[511] = 0xaa;
        for (c, next) in [(2u32, 0x0fff_ffffu32), (3, 5), (5, 4), (4, 0x0fff_ffff)] {
            d[512 + c as usize * 4..][..4].copy_from_slice(&next.to_le_bytes());
        }
        for (i, e) in entries.iter().enumerate() {
            d[1024 + i * 32..][..32].copy_from_slice(e);
        }
        for (k, c) in [3usize, 5, 4].into_iter().enumerate() {
            let part = data.chunks(512).nth(k).unwrap_or(&[]);
            d[(2 + c - 2) * 512..][..part.len()].copy_from_slice(part);
        }
        Fat::new(Ram(d)).unwrap()
    }

    fn names(f: &mut Fat<Ram>, long: bool) -> Vec<String> {
        let mut v = vec![];
        let mut cb = |n: &str, _: u32, _: bool| v.push(String::from(n));
        if long { f.list_long("/", &mut cb).unwrap() } else { f.list_ex("/", &mut cb).unwrap() }
        v
    }

    #[test]
    fn long_names_list_and_open() {
        for long in ["Some Artist - A Rather Long Title.mp3", "Океан Ельзи - Обійми.mp3", "exactly13chr.", "Wait...mp3"] {
            let s = b"SOMEAR~1MP3";
            let mut e = long_entries(long, s);
            e.push(short_entry(s, 3, 1200));
            let data: Vec<u8> = (0..1200).map(|i| i as u8).collect();
            let mut f = volume(&e, &data);
            assert_eq!(names(&mut f, true), [long]);
            assert_eq!(names(&mut f, false), ["SOMEAR~1.MP3"]);
            let mut b = [0u8; 4];
            assert_eq!(f.read(&std::format!("/{long}"), 0, &mut b), Ok(4));
            assert_eq!(f.read("/somear~1.mp3", 4, &mut b), Ok(4));
            assert_eq!(b, [4, 5, 6, 7]);
        }
    }

    #[test]
    fn short_listing_skips_mac_metadata() {
        let mut e = long_entries("._radio.cvr", b"_RADIO~1CVR");
        e.push(short_entry(b"_RADIO~1CVR", 3, 1200));
        e.extend(long_entries("radio.cvr", b"RADIO~1 CVR"));
        e.push(short_entry(b"RADIO~1 CVR", 3, 1200));
        let mut f = volume(&e, &[]);
        assert_eq!(names(&mut f, false), ["RADIO~1.CVR"]);
        assert_eq!(names(&mut f, true), ["._radio.cvr", "radio.cvr"]);
    }

    #[test]
    fn orphaned_long_name_is_ignored() {
        let mut e = long_entries("belongs to another file.mp3", b"OTHER   MP3");
        e.push(short_entry(b"SONG    MP3", 3, 1200));
        assert_eq!(names(&mut volume(&e, &[]), true), ["SONG.MP3"]);
    }

    #[test]
    fn cursor_reads_match_in_any_order() {
        let data: Vec<u8> = (0..1400).map(|i| (i * 7) as u8).collect();
        let mut f = volume(&[short_entry(b"SONG    MP3", 3, 1400)], &data);
        for (off, len) in [(0, 100), (100, 500), (600, 600), (1200, 300), (30, 40), (1030, 10), (511, 2), (1399, 9), (0, 1400)] {
            let mut b = vec![0u8; len];
            let n = f.read("/SONG.MP3", off as u32, &mut b).unwrap();
            assert_eq!(n, len.min(1400 - off));
            assert_eq!(b[..n], data[off..off + n], "offset {off}");
        }
    }

    /// Counts how many reads arrive as runs of several sectors.
    struct Counting {
        d: Vec<u8>,
        runs: usize,
    }
    impl BlockDevice for Counting {
        fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error> {
            buf.copy_from_slice(&self.d[lba as usize * 512..][..512]);
            Ok(())
        }
        fn read_blocks(&mut self, lba: u32, out: &mut [u8]) -> Result<(), Error> {
            self.runs += 1;
            out.copy_from_slice(&self.d[lba as usize * 512..][..out.len()]);
            Ok(())
        }
    }

    #[test]
    fn multi_sector_reads_match_and_are_used() {
        // 4 sectors per cluster; root = cluster 2 (sectors 2..6), the file = clusters 3, 4 (sectors 6..14)
        let mut d = vec![0u8; 512 * 40];
        d[0] = 0xeb;
        d[11..13].copy_from_slice(&512u16.to_le_bytes());
        d[13] = 4;
        d[14..16].copy_from_slice(&1u16.to_le_bytes());
        d[16] = 1;
        d[32..36].copy_from_slice(&40u32.to_le_bytes());
        d[36..40].copy_from_slice(&1u32.to_le_bytes());
        d[44..48].copy_from_slice(&2u32.to_le_bytes());
        d[510] = 0x55;
        d[511] = 0xaa;
        for (c, next) in [(2u32, 0x0fff_ffffu32), (3, 4), (4, 0x0fff_ffff)] {
            d[512 + c as usize * 4..][..4].copy_from_slice(&next.to_le_bytes());
        }
        let data: Vec<u8> = (0..4096 - 100).map(|i| (i * 13 + i / 512) as u8).collect();
        d[2 * 512..][..32].copy_from_slice(&short_entry(b"SONG    MP3", 3, data.len() as u32));
        d[6 * 512..][..data.len()].copy_from_slice(&data);
        let mut f = Fat::new(Counting { d, runs: 0 }).unwrap();
        for (off, len) in [(0, 4096 - 100), (0, 2048), (512, 1536), (100, 3000), (1024, 513), (2048, 600), (7, 8000)] {
            let mut b = vec![0u8; len];
            let n = f.read("/SONG.MP3", off as u32, &mut b).unwrap();
            assert_eq!(n, len.min(data.len() - off));
            assert_eq!(b[..n], data[off..off + n], "offset {off} len {len}");
        }
        assert!(f.dev.runs >= 4, "multi-sector path not used: {}", f.dev.runs);
    }
}
