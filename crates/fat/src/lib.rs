//! Read-only FAT32 reader: MBR or superfloppy, 8.3 names (long-name entries are skipped, their
//! 8.3 alias is used), case-insensitive paths. One 512-byte sector cache, no allocation.
#![no_std]

use sc_hal::{BlockDevice, Error, Storage};

pub struct Fat<B> {
    dev: B,
    part_lba: u32,
    spc: u32,           // sectors per cluster
    fat_lba: u32,       // first FAT sector (absolute)
    data_lba: u32,      // first data sector (absolute)
    root: u32,          // root directory cluster
    clusters: u32,
    cache: [u8; 512],
    cache_lba: u32,
    cache_ok: bool,
}

fn u16le(b: &[u8], o: usize) -> u32 { u16::from_le_bytes([b[o], b[o + 1]]) as u32 }
fn u32le(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

const EOC: u32 = 0x0FFF_FFF8;

impl<B: BlockDevice> Fat<B> {
    pub fn new(dev: B) -> Result<Self, Error> {
        let mut f = Fat { dev, part_lba: 0, spc: 0, fat_lba: 0, data_lba: 0, root: 0, clusters: 0, cache: [0; 512], cache_lba: 0, cache_ok: false };
        f.sector(0)?;
        // MBR (no BPB jump byte at 0 and a partition type of FAT32) -> follow the first partition.
        if f.cache[0] != 0xEB && f.cache[0] != 0xE9 && f.cache[510] == 0x55 && f.cache[511] == 0xAA {
            f.part_lba = u32le(&f.cache, 446 + 8);
            f.sector(f.part_lba)?;
        }
        let b = &f.cache;
        if b[510] != 0x55 || b[511] != 0xAA || u16le(b, 11) != 512 || u16le(b, 17) != 0 || u16le(b, 22) != 0 {
            return Err(Error::Unsupported); // not FAT32 with 512-byte sectors
        }
        f.spc = b[13] as u32;
        let reserved = u16le(b, 14);
        let nfats = b[16] as u32;
        let fat_sz = u32le(b, 36);
        let total = u32le(b, 32);
        f.root = u32le(b, 44);
        if f.spc == 0 || !f.spc.is_power_of_two() || fat_sz == 0 {
            return Err(Error::Unsupported);
        }
        f.fat_lba = f.part_lba + reserved;
        f.data_lba = f.fat_lba + nfats * fat_sz;
        f.clusters = (total.saturating_sub(reserved + nfats * fat_sz)) / f.spc;
        Ok(f)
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
        self.sector(self.fat_lba + c / 128)?;
        Ok(u32le(&self.cache, (c % 128) as usize * 4) & 0x0FFF_FFFF)
    }

    fn cluster_lba(&self, c: u32) -> u32 {
        self.data_lba + (c - 2) * self.spc
    }

    fn valid(&self, c: u32) -> bool {
        c >= 2 && c < self.clusters + 2 && c < EOC
    }

    /// Visit directory entries; `f(name83, is_dir, first_cluster, size)` returns true to stop.
    fn walk_dir(&mut self, dir: u32, f: &mut dyn FnMut(&[u8; 11], bool, u32, u32) -> bool) -> Result<(), Error> {
        let mut c = dir;
        let mut guard = 0u32;
        while self.valid(c) {
            for s in 0..self.spc {
                self.sector(self.cluster_lba(c) + s)?;
                for e in 0..16 {
                    let d = &self.cache[e * 32..e * 32 + 32];
                    match d[0] {
                        0x00 => return Ok(()),
                        0xE5 => continue,
                        _ => {}
                    }
                    let attr = d[11];
                    if attr == 0x0F || attr & 0x08 != 0 {
                        continue; // long-name part or volume label
                    }
                    let name: [u8; 11] = d[0..11].try_into().unwrap();
                    let cl = (u16le(d, 20) << 16) | u16le(d, 26);
                    if f(&name, attr & 0x10 != 0, cl, u32le(d, 28)) {
                        return Ok(());
                    }
                }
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
            let want = to_83(comp).ok_or(Error::NotFound)?;
            let mut found = None;
            self.walk_dir(cur.0, &mut |n, dir, cl, sz| {
                if *n == want {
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

impl<B: BlockDevice> Storage for Fat<B> {
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        self.list_ex(dir, &mut |n, s, d| {
            if !d {
                f(n, s)
            }
        })
    }

    fn list_ex(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        let (cl, _, is_dir) = self.lookup(dir)?;
        if !is_dir {
            return Err(Error::NotFound);
        }
        self.walk_dir(cl, &mut |n, d, _, size| {
            if d && (n[0] == b'.') {
                return false; // "." and ".."
            }
            let mut buf = [0u8; 12];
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
            if let Ok(s) = core::str::from_utf8(&buf[..len]) {
                f(s, size, d);
            }
            false
        })
    }

    fn read(&mut self, path: &str, offset: u32, out: &mut [u8]) -> Result<usize, Error> {
        let (first, size, is_dir) = self.lookup(path)?;
        if is_dir {
            return Err(Error::NotFound);
        }
        if offset >= size || out.is_empty() {
            return Ok(0);
        }
        let want = out.len().min((size - offset) as usize);
        let cbytes = self.spc * 512;
        let mut c = first;
        for _ in 0..offset / cbytes {
            if !self.valid(c) {
                return Err(Error::Io);
            }
            c = self.next_cluster(c)?;
        }
        let mut pos = offset % cbytes;
        let mut done = 0;
        while done < want {
            if !self.valid(c) {
                return Err(Error::Io);
            }
            while pos < cbytes && done < want {
                let lba = self.cluster_lba(c) + pos / 512;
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
            }
        }
        Ok(done)
    }
}
