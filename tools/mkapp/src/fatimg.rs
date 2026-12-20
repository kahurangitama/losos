//! Minimal FAT32 formatter: builds an SD-card image containing `/apps/*.sexy` (8.3 names).
//! Layout: 512 B sectors, 1 sector/cluster, 32 reserved, 2 FATs, ~39 MB (>= 65525 clusters so
//! every OS recognises it as FAT32).

const TOTAL: u32 = 80_000;
const RESERVED: u32 = 32;
const NFATS: u32 = 2;

/// 8.3 name for `name`. The long `.sexy` extension is stored as `.SEX` (the alias a PC gives it and the
/// only form the device's FAT reader sees); an over-long base name of a `.sexy` file is truncated to 8.
pub fn to_83(name: &str) -> Result<[u8; 11], String> {
    let (base, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let sexy = ext.eq_ignore_ascii_case("sexy");
    let (base, ext) = if sexy { (&base[..base.len().min(8)], "sex") } else { (base, ext) };
    let ok = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if base.is_empty() || base.len() > 8 || ext.len() > 3 || !ok(base) || !ok(ext) {
        return Err(format!("'{name}' is not a valid 8.3 name"));
    }
    let mut o = [b' '; 11];
    for (i, b) in base.bytes().enumerate() { o[i] = b.to_ascii_uppercase(); }
    for (i, b) in ext.bytes().enumerate() { o[8 + i] = b.to_ascii_uppercase(); }
    Ok(o)
}

struct Fs {
    img: Vec<u8>,
    fat_sz: u32,
    next: u32,
}

impl Fs {
    fn fat_set(&mut self, c: u32, v: u32) {
        for f in 0..NFATS {
            let o = ((RESERVED + f * self.fat_sz) * 512 + c * 4) as usize;
            self.img[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    fn cluster_off(&self, c: u32) -> usize {
        ((RESERVED + NFATS * self.fat_sz + (c - 2)) * 512) as usize
    }
    /// Allocate a chain big enough for `len` bytes; returns the cluster list.
    fn alloc(&mut self, len: usize) -> Vec<u32> {
        let n = len.div_ceil(512).max(1) as u32;
        let chain: Vec<u32> = (self.next..self.next + n).collect();
        self.next += n;
        for (i, &c) in chain.iter().enumerate() {
            self.fat_set(c, chain.get(i + 1).copied().unwrap_or(0x0FFF_FFFF));
        }
        chain
    }
    fn write_chain(&mut self, chain: &[u32], data: &[u8]) {
        for (i, &c) in chain.iter().enumerate() {
            let s = i * 512;
            if s >= data.len() { break; }
            let e = (s + 512).min(data.len());
            let o = self.cluster_off(c);
            self.img[o..o + (e - s)].copy_from_slice(&data[s..e]);
        }
    }
}

fn entry(name: &[u8; 11], attr: u8, cluster: u32, size: u32) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(name);
    e[11] = attr;
    e[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
    e[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
    e[28..32].copy_from_slice(&size.to_le_bytes());
    e
}

/// `files`: (file name in /apps, contents).
pub fn build(files: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    build_with_roms(files, &[])
}

/// Like `build`, plus a `/roms` directory holding `roms` (8.3 names).
pub fn build_with_roms(files: &[(&str, &[u8])], roms: &[(&str, &[u8])]) -> Result<Vec<u8>, String> {
    build_with_dirs(files, &[("ROMS", roms)])
}

/// Like `build`, plus extra top-level directories `(directory name, [(file name, contents)])` (8.3 names).
pub fn build_with_dirs(files: &[(&str, &[u8])], dirs: &[(&str, &[(&str, &[u8])])]) -> Result<Vec<u8>, String> {
    let fat_sz = ((TOTAL - RESERVED) / 128) + 1; // generous upper bound
    let mut fs = Fs { img: vec![0; TOTAL as usize * 512], fat_sz, next: 2 };

    // Boot sector + backup, FSInfo.
    let mut bs = [0u8; 512];
    bs[0..3].copy_from_slice(&[0xEB, 0x58, 0x90]);
    bs[3..11].copy_from_slice(b"MSDOS5.0");
    bs[11..13].copy_from_slice(&512u16.to_le_bytes());
    bs[13] = 1;
    bs[14..16].copy_from_slice(&(RESERVED as u16).to_le_bytes());
    bs[16] = NFATS as u8;
    bs[21] = 0xF8;
    bs[24..26].copy_from_slice(&63u16.to_le_bytes());
    bs[26..28].copy_from_slice(&255u16.to_le_bytes());
    bs[32..36].copy_from_slice(&TOTAL.to_le_bytes());
    bs[36..40].copy_from_slice(&fat_sz.to_le_bytes());
    bs[44..48].copy_from_slice(&2u32.to_le_bytes());
    bs[48..50].copy_from_slice(&1u16.to_le_bytes());
    bs[50..52].copy_from_slice(&6u16.to_le_bytes());
    bs[66] = 0x29;
    bs[67..71].copy_from_slice(&0x5C65_31E0u32.to_le_bytes());
    bs[71..82].copy_from_slice(b"SC6531E    ");
    bs[82..90].copy_from_slice(b"FAT32   ");
    bs[510] = 0x55;
    bs[511] = 0xAA;
    fs.img[..512].copy_from_slice(&bs);
    fs.img[6 * 512..7 * 512].copy_from_slice(&bs);
    let mut info = [0u8; 512];
    info[0..4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
    info[484..488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
    info[488..496].copy_from_slice(&[0xFF; 8]);
    info[508..512].copy_from_slice(&0xAA55_0000u32.to_le_bytes());
    fs.img[512..1024].copy_from_slice(&info);

    fs.fat_set(0, 0x0FFF_FFF8);
    fs.fat_set(1, 0x0FFF_FFFF);

    // Root directory (cluster 2) holds "APPS"; the /apps directory follows it.
    let root = fs.alloc(512);
    assert_eq!(root, [2]);
    let apps_chain = fs.alloc((files.len() + 2) * 32);
    // Files.
    let mut apps_dir: Vec<u8> = Vec::new();
    apps_dir.extend_from_slice(&entry(b".          ", 0x10, apps_chain[0], 0));
    apps_dir.extend_from_slice(&entry(b"..         ", 0x10, 0, 0));
    for (name, data) in files {
        let n83 = to_83(name)?;
        let chain = fs.alloc(data.len());
        fs.write_chain(&chain, data);
        apps_dir.extend_from_slice(&entry(&n83, 0x20, chain[0], data.len() as u32));
    }
    fs.write_chain(&apps_chain, &apps_dir);
    let mut root_dir = entry(b"APPS       ", 0x10, apps_chain[0], 0).to_vec();
    for (dir, list) in dirs.iter().filter(|(_, l)| !l.is_empty()) {
        let chain_d = fs.alloc((list.len() + 2) * 32);
        let mut d: Vec<u8> = Vec::new();
        d.extend_from_slice(&entry(b".          ", 0x10, chain_d[0], 0));
        d.extend_from_slice(&entry(b"..         ", 0x10, 0, 0));
        for (name, data) in list.iter() {
            let n83 = to_83(name)?;
            let chain = fs.alloc(data.len());
            fs.write_chain(&chain, data);
            d.extend_from_slice(&entry(&n83, 0x20, chain[0], data.len() as u32));
        }
        fs.write_chain(&chain_d, &d);
        root_dir.extend_from_slice(&entry(&to_83(dir)?, 0x10, chain_d[0], 0));
    }
    fs.write_chain(&root, &root_dir);
    if fs.next - 2 > TOTAL - RESERVED - NFATS * fat_sz {
        return Err("files do not fit in the image".into());
    }
    Ok(fs.img)
}
