//! Writing to FAT32: create or replace a file, delete a file or an empty folder, make a folder. New files get an 8.3 name
//! (upper-case); `rename` adds a long one. Existing long names are matched, and deleted along with their file.
//! Order of writes keeps the volume readable if power is lost midway: data first, then the directory entry, then the old
//! chain is freed. Both FAT copies are updated. The free count in FSInfo is
//! kept by `space`; the other hint is left alone.
use crate::{to_83, u16le, u32le, Fat, Tail};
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

    /// Write consecutive whole sectors.
    fn put_sectors(&mut self, lba: u32, data: &[u8]) -> Result<(), Error> {
        if self.cache_lba.wrapping_sub(lba) < (data.len() / 512) as u32 {
            self.cache_ok = false;
        }
        self.cursor.path_len = 0;
        self.dev.write_blocks(lba, data)
    }

    fn set_fat(&mut self, c: u32, v: u32) -> Result<(), Error> {
        self.set_fats(&[(c, v)])
    }

    /// Set entries that lie in one sector of the FAT.
    fn set_fats(&mut self, entries: &[(u32, u32)]) -> Result<(), Error> {
        for &(c, v) in entries {
            self.free_changed(c, v)?;
        }
        for copy in 0..self.nfats {
            let lba = self.fat_lba + copy * self.fat_sz + entries[0].0 / 128;
            let mut s = [0u8; 512];
            self.dev.read_block(lba, &mut s)?;
            for &(c, v) in entries {
                let o = (c % 128) as usize * 4;
                let old = u32le(&s, o);
                s[o..o + 4].copy_from_slice(&((old & 0xf000_0000) | (v & 0x0fff_ffff)).to_le_bytes());
            }
            self.put_sector(lba, &s)?;
        }
        Ok(())
    }

    /// Keep the free count while entry `c` becomes `v`.
    fn free_changed(&mut self, c: u32, v: u32) -> Result<(), Error> {
        let was = self.next_cluster(c)?;
        if let Some(n) = &mut self.free {
            match (was == 0, v == 0) {
                (true, false) => *n = n.saturating_sub(1),
                (false, true) => *n += 1,
                _ => return Ok(()),
            }
            self.free_dirty = true;
        }
        Ok(())
    }

    /// Allocate a free cluster and mark it end-of-chain.
    fn alloc(&mut self) -> Result<u32, Error> {
        self.alloc_after(0)
    }

    /// The same, and `prev` (if not 0), the end of a chain, now leads to it.
    fn alloc_after(&mut self, prev: u32) -> Result<u32, Error> {
        let total = self.clusters;
        for i in 0..total {
            let c = 2 + (self.next_free - 2 + i) % total;
            if self.next_cluster(c)? == 0 {
                const END: u32 = 0x0fff_ffff;
                if prev != 0 && prev / 128 == c / 128 {
                    self.set_fats(&[(c, END), (prev, c)])?;
                } else {
                    self.set_fat(c, END)?;
                    if prev != 0 {
                        self.set_fat(prev, c)?;
                    }
                }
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
        self.tail = Tail::default();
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
        let entry = self.entry(name, attr, cluster, size);
        let mut s = [0u8; 512];
        self.dev.read_block(slot.0, &mut s)?;
        s[slot.1..slot.1 + 32].copy_from_slice(&entry);
        self.put_sector(slot.0, &s)
    }

    fn entry(&self, name: &[u8; 11], attr: u8, cluster: u32, size: u32) -> [u8; 32] {
        let mut d = [0; 32];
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
        d
    }

    /// Split `path` into the folder (its first cluster) and the 8.3 name of the last component.
    fn parent_of(&mut self, path: &str) -> Result<(u32, [u8; 11]), Error> {
        let path = path.trim_end_matches('/');
        let (dir, name) = path.rsplit_once('/').ok_or(Error::Unsupported)?;
        let short = to_83(name).filter(|n| n[0] != b'.' && n.is_ascii());
        let (cluster, _, is_dir) = self.lookup(dir)?;
        if !is_dir {
            return Err(Error::NotFound);
        }
        let name = match short {
            Some(n) => n,
            None => self.named(cluster, name)?.ok_or(Error::Unsupported)?,
        };
        Ok((cluster, name))
    }

    /// Like `parent_of`, for an entry that exists: its short name may be another one than the path looks like.
    fn entry_of(&mut self, path: &str) -> Result<(u32, [u8; 11]), Error> {
        let (dir, short) = self.parent_of(path)?;
        let name = path.rsplit('/').next().unwrap_or("");
        Ok((dir, self.named(dir, name)?.unwrap_or(short)))
    }

    /// The 8.3 name of the entry with this name, long or short.
    fn named(&mut self, dir: u32, name: &str) -> Result<Option<[u8; 11]>, Error> {
        let short = to_83(name);
        let mut found = None;
        self.walk_dir(dir, &mut |n, long, _, _, _, _| {
            let same = Some(*n) == short || long.is_some_and(|l| crate::same_name(l, name));
            if same {
                found = Some(*n);
            }
            same
        })?;
        Ok(found)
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
            let c = match self.alloc_after(prev) {
                Ok(c) => c,
                Err(e) => {
                    self.free_chain(first)?;
                    return Err(e);
                }
            };
            if i == 0 {
                first = c;
            }
            prev = c;
            let mut s = 0;
            while s < self.spc as usize {
                let at = i * cbytes + s * 512;
                // whole sectors of the body
                if let Some(rest) = at.checked_sub(head.len()).and_then(|from| data.get(from..)) {
                    let run = rest.len().min(cbytes - s * 512) / 512;
                    if run > 0 {
                        self.put_sectors(self.cluster_lba(c) + s as u32, &rest[..run * 512])?;
                        s += run;
                        continue;
                    }
                }
                let mut b = [0u8; 512];
                for (k, o) in b.iter_mut().enumerate() {
                    let p = at + k;
                    *o = if p < head.len() { head[p] } else { data.get(p - head.len()).copied().unwrap_or(0) };
                }
                self.put_sector(self.cluster_lba(c) + s as u32, &b)?;
                s += 1;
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
            let known = Tail { entry: (e.lba, e.off), first, size, cluster: self.tail.cluster };
            if known.cluster != 0 && known == self.tail {
                c = known.cluster;
            } else {
                c = first;
                for _ in 0..(size - 1) / cbytes {
                    c = self.next_cluster(c)?;
                }
            }
            if !self.valid(c) {
                return Err(Error::Io);
            }
        }
        let (mut pos, mut done) = (size, 0);
        while done < data.len() {
            if pos % cbytes == 0 {
                let new = self.alloc_after(c)?;
                if c == 0 {
                    first = new;
                }
                c = new;
            }
            let lba = self.cluster_lba(c) + pos % cbytes / 512;
            let at = (pos % 512) as usize;
            let run = (data.len() - done).min((cbytes - pos % cbytes) as usize) / 512 * 512;
            if at == 0 && run > 0 {
                self.put_sectors(lba, &data[done..done + run])?;
                pos += run as u32;
                done += run;
                continue;
            }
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
        self.put_sector(e.lba, &entry)?;
        self.tail = Tail { entry: (e.lba, e.off), first, size: end, cluster: c };
        Ok(())
    }

    /// Overwrite part of an existing file. It does not grow.
    pub(crate) fn patch_at(&mut self, path: &str, offset: u32, data: &[u8]) -> Result<(), Error> {
        self.writable()?;
        let (first, size, is_dir) = self.lookup(path)?;
        if is_dir {
            return Err(Error::NotFound);
        }
        if offset.checked_add(data.len() as u32).is_none_or(|end| end > size) {
            return Err(Error::TooLarge);
        }
        let cbytes = self.spc * 512;
        let (mut c, mut index, mut done) = (first, 0, 0);
        while done < data.len() {
            let pos = offset + done as u32;
            while index < pos / cbytes {
                c = self.next_cluster(c)?;
                index += 1;
            }
            if !self.valid(c) {
                return Err(Error::Io);
            }
            let lba = self.cluster_lba(c) + pos % cbytes / 512;
            let at = (pos % 512) as usize;
            let n = (512 - at).min(data.len() - done);
            let mut b = [0u8; 512];
            self.dev.read_block(lba, &mut b)?;
            b[at..at + n].copy_from_slice(&data[done..done + n]);
            self.put_sector(lba, &b)?;
            done += n;
        }
        Ok(())
    }

    /// `slots.len()` free entries in a row in `dir`, which grows if it has to.
    fn free_run(&mut self, dir: u32, slots: &mut [(u32, usize)]) -> Result<(), Error> {
        let (mut c, mut n, mut end, mut guard) = (dir, 0, false, 0);
        loop {
            for s in 0..self.spc {
                let lba = self.cluster_lba(c) + s;
                self.sector(lba)?;
                for e in 0..16 {
                    end |= self.cache[e * 32] == 0;
                    if !end && self.cache[e * 32] != 0xe5 {
                        n = 0;
                        continue;
                    }
                    slots[n] = (lba, e * 32);
                    n += 1;
                    if n == slots.len() {
                        return Ok(());
                    }
                }
            }
            let next = self.next_cluster(c)?;
            c = if self.valid(next) {
                next
            } else {
                let new = self.alloc()?;
                self.zero_cluster(new)?;
                self.set_fat(c, new)?;
                new
            };
            guard += 1;
            if guard > self.clusters {
                return Err(Error::Io);
            }
        }
    }

    /// Give a file or folder a new long name. Its 8.3 name stays. The new entries are complete before the old ones go.
    pub(crate) fn rename_at(&mut self, path: &str, new: &str) -> Result<(), Error> {
        self.writable()?;
        let (dir, short) = self.entry_of(path)?;
        self.put_at(dir, short, dir, new, false)
    }

    /// Put the file or folder `path` where `to` says, a path with its new name, without touching its data. If the power went between the two
    /// steps of an earlier try, both names lead to one file: then only the old name goes.
    pub(crate) fn relocate_at(&mut self, path: &str, to: &str) -> Result<(), Error> {
        self.writable()?;
        let (from, short) = self.entry_of(path)?;
        let (folder, new) = to.rsplit_once('/').ok_or(Error::Unsupported)?;
        let (dir, _, is_dir) = self.lookup(folder)?;
        if !is_dir {
            return Err(Error::NotFound);
        }
        let old = self.search(from, &short)?.found.ok_or(Error::NotFound)?;
        if dir == from {
            // unlike `rename`: nothing is left under the old name, not even its short form
            return self.put_at(from, short, dir, new, true);
        }
        // not into itself
        let (mut up, mut guard) = (dir, 0);
        while old.is_dir && up != self.root {
            if up == old.cluster || guard > 64 {
                return Err(Error::Unsupported);
            }
            up = self.parent_cluster(up)?;
            guard += 1;
        }
        if let Some(there) = self.named(dir, new)? {
            let e = self.search(dir, &there)?.found.ok_or(Error::NotFound)?;
            if e.cluster != old.cluster || old.cluster == 0 {
                return Err(Error::Unsupported);
            }
            self.erase(&old)?;
        } else {
            self.put_at(from, short, dir, new, true)?;
        }
        if old.is_dir {
            // the way up leads to the new place
            let (lba, up) = (self.cluster_lba(old.cluster), if dir == self.root { 0 } else { dir });
            let mut s = [0u8; 512];
            self.dev.read_block(lba, &mut s)?;
            s[32 + 20..32 + 22].copy_from_slice(&((up >> 16) as u16).to_le_bytes());
            s[32 + 26..32 + 28].copy_from_slice(&(up as u16).to_le_bytes());
            self.put_sector(lba, &s)?;
        }
        Ok(())
    }

    /// The folder that the folder at `c` is in.
    fn parent_cluster(&mut self, c: u32) -> Result<u32, Error> {
        self.sector(self.cluster_lba(c))?;
        let up = (u16le(&self.cache, 32 + 20) << 16) | u16le(&self.cache, 32 + 26);
        Ok(if up == 0 { self.root } else { up })
    }

    /// The entry `short` of the folder `from` becomes `new` in `dir`.
    fn put_at(&mut self, from: u32, short: [u8; 11], dir: u32, new: &str, fresh: bool) -> Result<(), Error> {
        let old_short = short;
        if self.named(dir, new)?.is_some_and(|n| dir != from || n != short) {
            return Err(Error::Unsupported);
        }
        let mut short = crate::plain_83(new).unwrap_or(short);
        if fresh && crate::plain_83(new).is_none() {
            short = self.free_short(dir, short)?;
        }
        let old = self.search(from, &old_short)?.found.ok_or(Error::NotFound)?;
        let mut s = [0u8; 512];
        self.dev.read_block(old.lba, &mut s)?;
        let mut entry = [0u8; 32];
        entry.copy_from_slice(&s[old.off..old.off + 32]);
        // a program that asks for short names must find the new one, not the name before
        entry[..11].copy_from_slice(&short);
        self.add_entry(dir, new, entry)?;
        // the folder may have grown, but nothing in it moved
        self.erase(&old)
    }

    /// Put `entry`, which has its short name, into `dir` with the long name `new`. The entry itself is written last.
    fn add_entry(&mut self, dir: u32, new: &str, entry: [u8; 32]) -> Result<(), Error> {
        let bad = |c: char| c < ' ' || "\"*/:<>?\\|".contains(c);
        let units = new.encode_utf16().count();
        if units == 0 || new.len() > crate::NAME_CAP || new.contains(bad) || new.ends_with(['.', ' ']) || new.starts_with(' ') {
            return Err(Error::Unsupported);
        }
        let parts = units.div_ceil(13);
        let mut slots = [(0u32, 0usize); 21];
        self.free_run(dir, &mut slots[..parts + 1])?;
        let mut s = [0u8; 512];
        let sum = entry[..11].iter().fold(0u8, |s, &b| s.rotate_right(1).wrapping_add(b));
        for (i, slot) in slots[..=parts].iter().enumerate() {
            let mut d = [0u8; 32];
            if i == parts {
                d = entry;
            } else {
                let part = parts - 1 - i;
                (d[0], d[11], d[13]) = (part as u8 + 1 | if i == 0 { 0x40 } else { 0 }, 0x0f, sum);
                let mut text = new.encode_utf16().skip(part * 13).chain([0]);
                for o in crate::LFN_AT {
                    d[o..o + 2].copy_from_slice(&text.next().unwrap_or(0xffff).to_le_bytes());
                }
            }
            self.dev.read_block(slot.0, &mut s)?;
            s[slot.1..slot.1 + 32].copy_from_slice(&d);
            self.put_sector(slot.0, &s)?;
        }
        Ok(())
    }

    /// `like`, or a name made from it that `dir` does not have.
    fn free_short(&mut self, dir: u32, like: [u8; 11]) -> Result<[u8; 11], Error> {
        let mut name = like;
        for n in 1..10_000u32 {
            if self.search(dir, &name)?.found.is_none() {
                return Ok(name);
            }
            name[3] = b'~';
            for (i, c) in name[4..8].iter_mut().enumerate() {
                *c = b'0' + (n / 10u32.pow(3 - i as u32) % 10) as u8;
            }
            name[..3].iter_mut().filter(|c| **c == b' ').for_each(|c| *c = b'_');
        }
        Err(Error::Unsupported)
    }

    fn erase(&mut self, e: &Entry) -> Result<(), Error> {
        for slot in e.lfn[..e.lfn_len].iter().copied().chain([(e.lba, e.off)]) {
            let mut s = [0u8; 512];
            self.dev.read_block(slot.0, &mut s)?;
            s[slot.1] = 0xe5;
            self.put_sector(slot.0, &s)?;
        }
        Ok(())
    }

    pub(crate) fn remove_at(&mut self, path: &str) -> Result<(), Error> {
        self.writable()?;
        let (dir, name) = self.entry_of(path)?;
        self.remove_short(dir, &name)
    }

    fn remove_short(&mut self, dir: u32, name: &[u8; 11]) -> Result<(), Error> {
        let e = self.search(dir, name)?.found.ok_or(Error::NotFound)?;
        if e.is_dir {
            let mut empty = true;
            self.walk_dir(e.cluster, &mut |n, _, _, _, _, _| {
                empty &= n[0] == b'.';
                false
            })?;
            if !empty {
                return Err(Error::Unsupported);
            }
        }
        self.erase(&e)?;
        self.free_chain(e.cluster)
    }

    /// Make a folder. One whose name starts with a dot is hidden, also from systems where the dot means nothing.
    pub(crate) fn mkdir_at(&mut self, path: &str) -> Result<(), Error> {
        self.writable()?;
        let (folder, name) = path.trim_end_matches('/').rsplit_once('/').ok_or(Error::Unsupported)?;
        if crate::plain_83(name).is_none() || name.bytes().any(|c| c.is_ascii_lowercase()) {
            let (dir, _, is_dir) = self.lookup(folder)?;
            if !is_dir || self.named(dir, name)?.is_some() {
                return Err(Error::Unsupported);
            }
            // the short name Windows would give it, as far as the letters go: ".losos" is LOSOS~1
            let mut short = [b' '; 11];
            let mut n = 0;
            for c in name.bytes().filter(u8::is_ascii_alphanumeric).take(6) {
                short[n] = c.to_ascii_uppercase();
                n += 1;
            }
            short[n..n + 2].copy_from_slice(b"~1");
            let short = match crate::plain_83(name) {
                Some(n) => n,
                None => self.free_short(dir, short)?,
            };
            let c = self.new_folder(dir)?;
            let entry = self.entry(&short, if name.starts_with('.') { 0x12 } else { 0x10 }, c, 0);
            return self.add_entry(dir, name, entry).inspect_err(|_| {
                let _ = self.free_chain(c);
            });
        }
        let (dir, name) = self.parent_of(path)?;
        let found = self.search(dir, &name)?;
        if found.found.is_some() {
            return Err(Error::Unsupported);
        }
        let slot = self.slot_for_new(dir, found.free, found.last)?;
        let c = self.new_folder(dir)?;
        self.put_entry(slot, &name, 0x10, c, 0)
    }

    /// A cluster with the entries every folder in `dir` begins with.
    fn new_folder(&mut self, dir: u32) -> Result<u32, Error> {
        let c = self.alloc()?;
        self.zero_cluster(c)?;
        let lba = self.cluster_lba(c);
        self.put_entry((lba, 0), b".          ", 0x10, c, 0)?;
        self.put_entry((lba, 32), b"..         ", 0x10, if dir == self.root { 0 } else { dir }, 0)?;
        Ok(c)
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

    /// The volume, and how many more writes succeed.
    struct Ram(Vec<u8>, usize);
    impl BlockDevice for Ram {
        fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error> {
            buf.copy_from_slice(&self.0[lba as usize * 512..][..512]);
            Ok(())
        }
        fn write_block(&mut self, lba: u32, buf: &[u8; 512]) -> Result<(), Error> {
            self.1 = self.1.checked_sub(1).ok_or(Error::Io)?;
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
        Fat::new(Ram(d, usize::MAX)).unwrap()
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
    fn patch_inside_a_file() {
        let mut f = empty(64);
        let mut all: Vec<u8> = (0..3000).map(|i| i as u8).collect();
        f.write_file("/A.WAV", &all).unwrap();
        for (at, n) in [(0, 44), (500, 700), (2990, 10)] {
            f.patch("/A.WAV", at, &vec![0xee; n]).unwrap();
            all[at as usize..][..n].fill(0xee);
            assert_eq!(read_all(&mut f, "/A.WAV"), all);
        }
        assert_eq!(f.patch("/A.WAV", 2990, &[0; 11]), Err(Error::TooLarge));
        assert!(f.patch("/B.WAV", 0, &[0; 1]).is_err());
    }

    fn long_names(f: &mut Fat<Ram>, dir: &str) -> Vec<std::string::String> {
        let mut v = vec![];
        f.list_long(dir, &mut |n, _, _| v.push(n.into())).unwrap();
        v
    }

    #[test]
    fn a_finished_download_is_listed_by_its_new_name() {
        let mut f = empty(200);
        f.mkdir("/apps").unwrap();
        f.write_file("/apps/1A2B3C4D.PRT", b"app").unwrap();
        f.rename("/apps/1A2B3C4D.PRT", "clock.cvr").unwrap();
        let mut names = Vec::new();
        f.list("/apps", &mut |n, _| names.push(std::string::String::from(n))).unwrap();
        assert_eq!(names, ["CLOCK.CVR"]);
        // the next download of the same app is a file of its own
        f.write_file("/apps/1A2B3C4D.PRT", b"newer").unwrap();
        assert_eq!(read_all(&mut f, "/apps/clock.cvr"), b"app");
    }

    #[test]
    fn a_name_that_older_systems_left_behind_is_not_listed() {
        let mut f = empty(200);
        f.mkdir("/apps").unwrap();
        f.write_file("/apps/1A2B3C4D.PRT", b"app").unwrap();
        f.rename("/apps/1A2B3C4D.PRT", "clock.cvr").unwrap();
        // the entry as it was written before: the old short name, and long name parts with its checksum
        let old = b"1A2B3C4DPRT";
        let sum = old.iter().fold(0u8, |s, &b| s.rotate_right(1).wrapping_add(b));
        for d in f.dev.0.chunks_exact_mut(32) {
            if &d[..11] == b"CLOCK   CVR" {
                d[..11].copy_from_slice(old);
            } else if d[11] == 0x0f && d[0] == 0x41 {
                d[13] = sum;
            }
        }
        f.cache_ok = false;
        let mut names = Vec::new();
        f.list("/apps", &mut |n, _| names.push(std::string::String::from(n))).unwrap();
        assert_eq!(names, ["CLOCK.CVR"]);
        assert_eq!(read_all(&mut f, "/apps/CLOCK.CVR"), b"app");
        f.remove("/apps/CLOCK.CVR").unwrap();
        assert!(long_names(&mut f, "/apps").is_empty());
    }

    #[test]
    fn rename_with_long_names() {
        let mut f = empty(100);
        f.mkdir("/REC").unwrap();
        for i in 0..14 {
            f.write_file(&std::format!("/REC/REC{i:05}.MP3"), &[i; 600]).unwrap();
        }
        let free = free_clusters(&mut f);
        // crosses the end of the directory's first cluster
        let name = "Нарада з командою щодо нового телефону.mp3";
        f.rename("/REC/REC00003.MP3", name).unwrap();
        assert_eq!(free_clusters(&mut f), free - 1);
        for path in ["/REC/REC00003.MP3", &std::format!("/REC/{name}")] {
            assert_eq!(read_all(&mut f, path), [3; 600]);
        }
        assert_eq!(long_names(&mut f, "/REC").iter().filter(|n| *n == name).count(), 1);
        assert_eq!(long_names(&mut f, "/REC").len(), 14);
        // taken by another file, or not allowed
        for bad in ["REC00004.MP3", "a/b", "", "x?", "dot."] {
            assert!(f.rename("/REC/REC00005.MP3", bad).is_err(), "{bad}");
        }
        assert!(f.rename("/REC/REC00005.MP3", name).is_err());
        // exactly 13 and 26 letters: no terminator entry; the file found by its long name
        f.rename(&std::format!("/REC/{name}"), "abcdefghi.mp3").unwrap();
        assert!(long_names(&mut f, "/REC").contains(&"abcdefghi.mp3".into()));
        f.append("/REC/abcdefghi.mp3", &[3; 10]).unwrap();
        assert_eq!(read_all(&mut f, "/REC/REC00003.MP3"), [3; 610]);
        f.rename("/REC/REC00003.MP3", "Запис.mp3").unwrap();
        f.remove("/REC/Запис.mp3").unwrap();
        assert_eq!(long_names(&mut f, "/REC").len(), 13);
        assert!(fats_agree(&f));
    }

    #[test]
    fn a_hidden_folder_and_moving_between_folders() {
        let mut f = empty(200);
        f.mkdir("/.losos").unwrap();
        assert!(f.mkdir("/.losos").is_err());
        f.mkdir("/.losos/apps").unwrap();
        f.mkdir("/.losos/cache").unwrap();
        assert_eq!(long_names(&mut f, "/"), [".losos"]);
        let (dir, short) = f.entry_of("/.losos").unwrap();
        let e = f.search(dir, &short).unwrap().found.unwrap();
        f.sector(e.lba).unwrap();
        assert_eq!(f.cache[e.off + 11], 0x12);
        // programs that know only short names do not see it
        f.list_ex("/", &mut |n, _, _| panic!("{n}")).unwrap();

        f.mkdir("/apps").unwrap();
        for (i, long) in ["Tiny Kingdoms.cvr", "Моя гра.cvr"].iter().enumerate() {
            f.write_file(&std::format!("/apps/A{i}.CVR"), &[i as u8 + 1; 5000]).unwrap();
            f.rename(&std::format!("/apps/A{i}.CVR"), long).unwrap();
        }
        f.write_file("/SMS1.BIN", &[7; 900]).unwrap();
        // the short name is taken where the file goes
        f.write_file("/.losos/apps/A0.CVR", b"other").unwrap();
        let free = free_clusters(&mut f);
        f.relocate("/SMS1.BIN", "/.losos/cache/SMS1.BIN").unwrap();
        for long in ["Tiny Kingdoms.cvr", "Моя гра.cvr"] {
            f.relocate(&std::format!("/apps/{long}"), &std::format!("/.losos/apps/{long}")).unwrap();
        }
        assert_eq!(free_clusters(&mut f), free);
        assert_eq!(read_all(&mut f, "/.losos/cache/SMS1.BIN"), [7; 900]);
        assert_eq!(read_all(&mut f, "/.losos/apps/Tiny Kingdoms.cvr"), [1; 5000]);
        assert_eq!(read_all(&mut f, "/.losos/apps/Моя гра.cvr"), [2; 5000]);
        assert_eq!(read_all(&mut f, "/.losos/apps/A0.CVR"), b"other");
        assert!(long_names(&mut f, "/apps").is_empty());
        // a folder with all that is in it, but not into itself
        f.write_file("/apps/B.BIN", &[4; 700]).unwrap();
        f.mkdir("/apps/deep").unwrap();
        assert!(f.relocate("/apps", "/apps/deep/apps").is_err());
        assert!(f.relocate("/apps", "/apps/apps").is_err());
        f.relocate("/apps", "/.losos/Мої програми").unwrap();
        assert_eq!(read_all(&mut f, "/.losos/Мої програми/B.BIN"), [4; 700]);
        let (moved, up) = (f.lookup("/.losos/Мої програми").unwrap().0, f.lookup("/.losos").unwrap().0);
        assert_eq!(f.parent_cluster(moved), Ok(up));
        f.relocate("/.losos/Мої програми", "/apps").unwrap();
        assert_eq!(f.parent_cluster(moved), Ok(f.root));
        // nothing is replaced
        f.write_file("/SMS1.BIN", b"new").unwrap();
        assert!(f.relocate("/SMS1.BIN", "/.losos/cache/SMS1.BIN").is_err());
        assert_eq!(read_all(&mut f, "/SMS1.BIN"), b"new");
        assert!(fats_agree(&f));
    }

    #[test]
    fn folders_keep_the_letters_of_their_names() {
        let mut f = empty(100);
        for n in ["Screenshots", "Received", "Мої файли", "Я", "PLAIN"] {
            f.mkdir(&std::format!("/{n}")).unwrap();
            assert!(f.mkdir(&std::format!("/{n}")).is_err(), "{n}");
            f.write_file(&std::format!("/{n}/A.TXT"), n.as_bytes()).unwrap();
        }
        assert_eq!(long_names(&mut f, "/"), ["Screenshots", "Received", "Мої файли", "Я", "PLAIN"]);
        assert_eq!(read_all(&mut f, "/Мої файли/A.TXT"), "Мої файли".as_bytes());
        assert!(f.mkdir("/a:b").is_err());
        assert_eq!(long_names(&mut f, "/").len(), 5);
        assert!(fats_agree(&f));
    }

    #[test]
    fn the_card_of_an_older_system_is_put_in_order() {
        use sc_hal::card;
        let mut f = empty(900);
        for d in ["apps", "ext", "saves", "STORE", "DCIM"] {
            f.mkdir(&std::format!("/{d}")).unwrap();
        }
        let files = [
            ("/SMS1.BIN", "/.losos/cellular/SMS1.BIN"),
            ("/CALLS.BIN", "/.losos/cellular/CALLS.BIN"),
            ("/CAMERA.CFG", "/.losos/data/camera/CAMERA.CFG"),
            ("/SHOT0001.BMP", "/Screenshots/SHOT0001.BMP"),
            ("/BT0001.JPG", "/Received/BT0001.JPG"),
            ("/apps/CLOCK.CVR", "/.losos/apps/CLOCK.CVR"),
            ("/apps/MENU.IDX", "/.losos/cache/MENU.IDX"),
            ("/apps/01234567.PRT", "/.losos/cache/parts/01234567.PRT"),
            ("/ext/LANG-UK.CVR", "/.losos/apps/LANG-UK.CVR"),
            ("/saves/POKEM1A2.SAV", "/.losos/data/gb/POKEM1A2.SAV"),
            ("/saves/KINGDOMS.SAV", "/.losos/data/kingdoms/KINGDOMS.SAV"),
            ("/STORE/UK2.TXT", "/.losos/cache/store/UK2.TXT"),
            // the user's, and what the shell takes over
            ("/NOTES.TXT", "/NOTES.TXT"),
            ("/BTBOND.BIN", "/BTBOND.BIN"),
            ("/saves/PERMS.DAT", "/saves/PERMS.DAT"),
            ("/DCIM/A.JPG", "/DCIM/A.JPG"),
        ];
        for (from, _) in files {
            f.write_file(from, from.as_bytes()).unwrap();
        }
        for i in 0..30 {
            f.write_file(&std::format!("/apps/N{i}.CVR"), b"app").unwrap();
            f.rename(&std::format!("/apps/N{i}.CVR"), &std::format!("Програма {i}.cvr")).unwrap();
        }
        f.write_file("/STORE/UK.TXT", b"of the old store").unwrap();
        f.write_file("/apps/README.TXT", b"mine").unwrap();
        f.write_file("/apps/MAC.TMP", b"of the clock").unwrap();
        f.rename("/apps/MAC.TMP", "._CLOCK.CVR").unwrap();
        for round in 0..2 {
            card::arrange(&mut f, &mut || {});
            for (from, to) in files {
                assert_eq!(read_all(&mut f, to), from.as_bytes(), "round {round}");
            }
            for i in 0..30 {
                assert_eq!(read_all(&mut f, &std::format!("/.losos/apps/Програма {i}.cvr")), b"app");
            }
            let mut left = long_names(&mut f, "/");
            left.sort();
            assert_eq!(left, [".losos", "BTBOND.BIN", "DCIM", "NOTES.TXT", "Received", "Screenshots", "apps", "saves"]);
            assert_eq!(long_names(&mut f, "/apps"), ["README.TXT"]);
        }
        // an older system ran in between
        for n in ["/SMS1.BIN", "/CALLS.BIN", "/apps/CLOCK.CVR", "/saves/POKEM1A2.SAV", "/BT0001.JPG"] {
            f.write_file(n, b"newer").unwrap();
        }
        card::arrange(&mut f, &mut || {});
        assert_eq!(read_all(&mut f, "/.losos/apps/CLOCK.CVR"), b"newer");
        assert_eq!(read_all(&mut f, "/.losos/data/gb/POKEM1A2.SAV"), b"newer");
        assert_eq!(read_all(&mut f, "/.losos/data/gb/old POKEM1A2.SAV"), b"/saves/POKEM1A2.SAV");
        assert_eq!(read_all(&mut f, "/.losos/cellular/old CALLS.BIN"), b"/CALLS.BIN");
        for (n, old) in [("/SMS1.BIN", "/.losos/cellular/SMS1.BIN"), ("/BT0001.JPG", "/Received/BT0001.JPG")] {
            assert_eq!((read_all(&mut f, n), read_all(&mut f, old)), (b"newer".to_vec(), n.as_bytes().to_vec()));
        }
        assert!(fats_agree(&f));
    }

    #[test]
    fn a_move_that_was_cut_short_is_finished() {
        let mut whole = empty(100);
        whole.mkdir("/new").unwrap();
        whole.write_file("/A.BIN", &[9; 3000]).unwrap();
        let start = whole.dev.0.clone();
        let mut cuts = 0;
        for limit in 0.. {
            let mut f = empty(100);
            f.dev.0 = start.clone();
            f.remount();
            f.dev.1 = limit;
            let done = f.relocate("/A.BIN", "/new/A.BIN").is_ok();
            f.dev.1 = usize::MAX;
            f.remount();
            if done {
                break;
            }
            cuts += 1;
            let _ = f.relocate("/A.BIN", "/new/A.BIN");
            assert_eq!(read_all(&mut f, "/new/A.BIN"), [9; 3000], "cut after {limit} writes");
            assert_eq!(long_names(&mut f, "/"), ["new"]);
            assert!(fats_agree(&f));
        }
        assert!(cuts >= 2);
    }

    #[test]
    fn the_free_count_is_kept_on_the_card() {
        let mut f = empty(64);
        assert_eq!(f.space("/"), Some((30, None)));
        let mut d = f.dev.0;
        // room for an FSInfo sector: use the last sector, outside the volume's clusters
        let info = d.len() / 512;
        d.resize(d.len() + 512, 0);
        d[48..50].copy_from_slice(&(info as u16).to_le_bytes());
        let i = &mut d[info * 512..];
        i[..4].copy_from_slice(b"RRaA");
        i[484..488].copy_from_slice(b"rrAa");
        i[488..492].copy_from_slice(&60u32.to_le_bytes());
        let mut f = Fat::new(Ram(d, usize::MAX)).unwrap();
        assert_eq!(f.space("/"), Some((30, Some(30))));
        f.write_file("/A.BIN", &[1; 512 * 10]).unwrap();
        assert_eq!(f.space("/"), Some((30, Some(25))));
        let mut f = Fat::new(Ram(f.dev.0, usize::MAX)).unwrap();
        assert_eq!(f.space("/"), Some((30, Some(25))));
        f.remove("/A.BIN").unwrap();
        assert_eq!(f.space("/"), Some((30, Some(30))));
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

    #[test]
    fn appending_goes_on_from_the_end_it_knows() {
        let mut f = empty(120);
        f.write_file("/A.AVI", b"").unwrap();
        f.write_file("/B.TXT", b"b").unwrap();
        let mut want = Vec::new();
        for i in 0..12usize {
            let part: Vec<u8> = (0..[512, 1024, 700, 324][i % 4]).map(|k| (k * 7 + i) as u8).collect();
            f.append("/A.AVI", &part).unwrap();
            want.extend(part);
            if i == 5 {
                // another file grows in between, and one goes away
                f.append("/B.TXT", &[3; 600]).unwrap();
                f.remove("/B.TXT").unwrap();
            }
        }
        assert_eq!(read_all(&mut f, "/A.AVI"), want);
        assert!(fats_agree(&f));
        // the file is replaced by one of the same size: nothing remembered of the old one may be used
        let new = vec![9u8; want.len()];
        f.write_file("/A.AVI", &new).unwrap();
        f.append("/A.AVI", &[1; 512]).unwrap();
        assert_eq!(read_all(&mut f, "/A.AVI"), [new, vec![1; 512]].concat());
        let free = free_clusters(&mut f);
        f.remove("/A.AVI").unwrap();
        assert_eq!(free_clusters(&mut f), free + (want.len() + 512).div_ceil(512) as u32);
    }
}
