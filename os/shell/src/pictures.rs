//! Files of a kind on the memory card and in the phone memory: pictures for the wallpaper list, MIDI files for the tones.
use sc_hal::Storage;

const PATH: usize = 160;
const MAX_DEPTH: usize = 4;

/// At most `MAX` files with paths of up to `LONG` bytes.
pub struct Files<const MAX: usize, const LONG: usize> {
    paths: [[u8; LONG]; MAX],
    lens: [u8; MAX],
    sizes: [u32; MAX],
    count: usize,
    ends: &'static [&'static str],
    /// The size of the largest that is any use.
    most: u32,
}

pub type Pictures = Files<40, PATH>;
/// MIDI files that can be a tone of the phone.
pub type Tones = Files<32, 96>;

impl Pictures {
    pub const fn new() -> Self {
        Self::of(&["jpg", "jpeg", "png", "bmp"], u32::MAX)
    }
}

impl Tones {
    pub const fn new() -> Self {
        Self::of(&["mid", "midi"], sc_kernel::TONE_MAX as u32)
    }
}

impl<const MAX: usize, const LONG: usize> Files<MAX, LONG> {
    const fn of(ends: &'static [&'static str], most: u32) -> Self {
        Files { ends, most, paths: [[0; LONG]; MAX], lens: [0; MAX], sizes: [0; MAX], count: 0 }
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn path(&self, i: usize) -> &str {
        core::str::from_utf8(&self.paths[i][..self.lens[i] as usize]).unwrap_or("/")
    }

    pub fn size(&self, i: usize) -> u32 {
        self.sizes[i]
    }

    /// File name, without the folder.
    pub fn name(&self, i: usize) -> &str {
        self.path(i).rsplit('/').next().unwrap_or("")
    }

    pub fn scan<S: Storage>(&mut self, st: &mut S) {
        self.count = 0;
        self.walk(st, "/", 0);
    }

    fn walk<S: Storage>(&mut self, st: &mut S, dir: &str, depth: usize) {
        // Sub-folders are walked after this listing has finished: the file system has one read cursor.
        let mut subs = [[0u8; 64]; 16];
        let mut sub_lens = [0usize; 16];
        let mut nsubs = 0;
        let base = dir.trim_end_matches('/').as_bytes();
        let _ = st.list_long(dir, &mut |name, size, is_dir| {
            let b = name.as_bytes();
            if b.is_empty() || b[0] == b'.' {
                return;
            }
            if is_dir {
                let skip = depth == 0 && ["roms", "System Volume Information"].iter().any(|s| name.eq_ignore_ascii_case(s));
                if !skip && nsubs < subs.len() && b.len() <= 64 {
                    subs[nsubs][..b.len()].copy_from_slice(b);
                    sub_lens[nsubs] = b.len();
                    nsubs += 1;
                }
                return;
            }
            let wanted = size <= self.most && name.rsplit_once('.').is_some_and(|(_, e)| self.ends.iter().any(|x| e.eq_ignore_ascii_case(x)));
            let n = base.len() + 1 + b.len();
            if wanted && self.count < MAX && n <= LONG {
                let p = &mut self.paths[self.count];
                p[..base.len()].copy_from_slice(base);
                p[base.len()] = b'/';
                p[base.len() + 1..n].copy_from_slice(b);
                self.lens[self.count] = n as u8;
                self.sizes[self.count] = size;
                self.count += 1;
            }
        });
        if depth == MAX_DEPTH {
            return;
        }
        for k in 0..nsubs {
            let mut child = [0u8; PATH];
            let n = base.len() + 1 + sub_lens[k];
            if n > PATH {
                continue;
            }
            child[..base.len()].copy_from_slice(base);
            child[base.len()] = b'/';
            child[base.len() + 1..n].copy_from_slice(&subs[k][..sub_lens[k]]);
            if let Ok(child) = core::str::from_utf8(&child[..n]) {
                self.walk(st, child, depth + 1);
            }
        }
    }
}
