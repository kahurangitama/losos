//! What is on the SD card: playable files (with their tag text) and playlists.
use crate::decode::Kind;
use crate::src::SdFile;
use crate::{playlist, tags, text::Label};
use sc_sdk::Sys;

pub const MAX_TRACKS: usize = 640;
pub const MAX_PLAYLISTS: usize = 48;
const PATHS: usize = 72 * 1024;
const LABELS: usize = 40 * 1024;
const MAX_DEPTH: usize = 8;

#[derive(Clone, Copy)]
struct Entry {
    path: u32,
    path_len: u16,
    label: u32,
    title_len: u8,
    artist_len: u8,
    size: u32,
}

const NO_ENTRY: Entry = Entry { path: 0, path_len: 0, label: 0, title_len: 0, artist_len: 0, size: 0 };

pub struct Library {
    paths: [u8; PATHS],
    paths_len: usize,
    labels: [u8; LABELS],
    labels_len: usize,
    tracks: [Entry; MAX_TRACKS],
    pub count: usize,
    lists: [Entry; MAX_PLAYLISTS],
    pub list_count: usize,
    /// something did not fit
    pub truncated: bool,
}

impl Library {
    pub const fn new() -> Self {
        Library {
            paths: [0; PATHS], paths_len: 0, labels: [0; LABELS], labels_len: 0,
            tracks: [NO_ENTRY; MAX_TRACKS], count: 0, lists: [NO_ENTRY; MAX_PLAYLISTS], list_count: 0, truncated: false,
        }
    }

    fn str_at(pool: &[u8], at: u32, len: usize) -> &str {
        core::str::from_utf8(&pool[at as usize..at as usize + len]).unwrap_or("")
    }

    pub fn path(&self, i: usize) -> &str {
        Self::str_at(&self.paths, self.tracks[i].path, self.tracks[i].path_len as usize)
    }
    pub fn size(&self, i: usize) -> u32 {
        self.tracks[i].size
    }
    pub fn title(&self, i: usize) -> &str {
        let e = &self.tracks[i];
        Self::str_at(&self.labels, e.label, e.title_len as usize)
    }
    pub fn artist(&self, i: usize) -> &str {
        let e = &self.tracks[i];
        Self::str_at(&self.labels, e.label + e.title_len as u32, e.artist_len as usize)
    }
    pub fn list_path(&self, i: usize) -> (&str, u32) {
        (Self::str_at(&self.paths, self.lists[i].path, self.lists[i].path_len as usize), self.lists[i].size)
    }

    pub fn find(&self, path: &str) -> Option<usize> {
        (0..self.count).find(|&i| self.path(i).eq_ignore_ascii_case(path))
    }

    fn add_path(&mut self, path: &str) -> Option<u32> {
        let at = self.paths_len;
        self.paths.get_mut(at..at + path.len())?.copy_from_slice(path.as_bytes());
        self.paths_len += path.len();
        Some(at as u32)
    }

    fn add_track(&mut self, sys: Sys, path: &str, size: u32) {
        let t = tags::read(&mut SdFile { sys, path, size });
        let title = if t.title.is_empty() {
            let name = path.rsplit('/').next().unwrap_or(path);
            Label::from_utf8(name.rsplit_once('.').map_or(name, |x| x.0).as_bytes())
        } else {
            t.title
        };
        let (ti, ar) = (title.as_str().as_bytes(), t.artist.as_str().as_bytes());
        let label = self.labels_len;
        if self.count == MAX_TRACKS || label + ti.len() + ar.len() > LABELS {
            self.truncated = true;
            return;
        }
        let Some(at) = self.add_path(path) else {
            self.truncated = true;
            return;
        };
        self.labels[label..label + ti.len()].copy_from_slice(ti);
        self.labels[label + ti.len()..label + ti.len() + ar.len()].copy_from_slice(ar);
        self.labels_len += ti.len() + ar.len();
        self.tracks[self.count] =
            Entry { path: at, path_len: path.len() as u16, label: label as u32, title_len: ti.len() as u8, artist_len: ar.len() as u8, size };
        self.count += 1;
    }

    /// Walk the whole card. `progress(found)` is called as files are added.
    pub fn scan(&mut self, sys: Sys, mut progress: impl FnMut(usize)) {
        (self.paths_len, self.labels_len, self.count, self.list_count, self.truncated) = (0, 0, 0, 0, false);
        // depth-first, with the current directory path and the next entry index of every level
        let mut path = [0u8; 512];
        let mut len = 0usize;
        let mut stack = [(0usize, 0u32); MAX_DEPTH];
        let mut depth = 0usize;
        let mut name = [0u8; 256];
        loop {
            let dir = if len == 0 { "/" } else { core::str::from_utf8(&path[..len]).unwrap_or("/") };
            let index = stack[depth].1;
            stack[depth].1 += 1;
            let Some((n, size, is_dir)) = sys.dir_list_long(dir, index, &mut name) else {
                if depth == 0 {
                    break;
                }
                len = stack[depth].0;
                depth -= 1;
                continue;
            };
            let Ok(nm) = core::str::from_utf8(&name[..n]) else { continue };
            // dot files include the "._*" metadata macOS drops next to every file
            if nm.starts_with('.') || len + 1 + n > path.len() {
                continue;
            }
            path[len] = b'/';
            path[len + 1..len + 1 + n].copy_from_slice(&name[..n]);
            let full_len = len + 1 + n;
            if is_dir {
                let system = depth == 0 && ["apps", "roms", "System Volume Information"].iter().any(|s| nm.eq_ignore_ascii_case(s));
                if !system && depth + 1 < MAX_DEPTH {
                    depth += 1;
                    stack[depth] = (len, 0);
                    len = full_len;
                }
                continue;
            }
            let Ok(full) = core::str::from_utf8(&path[..full_len]) else { continue };
            if Kind::from_name(nm).is_some() {
                self.add_track(sys, full, size);
                progress(self.count);
            } else if playlist::is_playlist(nm) {
                match (self.list_count < MAX_PLAYLISTS).then(|| self.add_path(full)).flatten() {
                    Some(at) => {
                        self.lists[self.list_count] = Entry { path: at, path_len: full_len as u16, size, ..NO_ENTRY };
                        self.list_count += 1;
                    }
                    None => self.truncated = true,
                }
            }
        }
        self.sort();
    }

    fn sort(&mut self) {
        let labels = &self.labels;
        self.tracks[..self.count].sort_unstable_by(|a, b| {
            let key = |e: &Entry| labels[e.label as usize..e.label as usize + e.title_len as usize].iter().map(u8::to_ascii_lowercase);
            key(a).cmp(key(b)).then(a.path.cmp(&b.path))
        });
    }

    /// Track ids of playlist `i`, in file order, into `out`. Entries that are not on the card are left out.
    pub fn load_playlist(&self, sys: Sys, i: usize, out: &mut [u16]) -> usize {
        let (path, size) = self.list_path(i);
        let dir = path.rsplit_once('/').map_or("", |x| x.0);
        let mut n = 0;
        let mut line = [0u8; 512];
        let mut ll = 0usize;
        let mut chunk = [0u8; 512];
        let mut off = 0u32;
        let mut resolved = [0u8; 512];
        let mut finish = |line: &[u8], n: &mut usize| {
            if let Some(id) = playlist::resolve(dir, line, &mut resolved).and_then(|p| self.find(p)) {
                if *n < out.len() {
                    out[*n] = id as u16;
                    *n += 1;
                }
            }
        };
        while off < size {
            let Some(got @ 1..) = sys.read_file(path, off, &mut chunk) else { break };
            off += got as u32;
            for &b in &chunk[..got] {
                if b == b'\n' {
                    finish(&line[..ll], &mut n);
                    ll = 0;
                } else if ll < line.len() {
                    line[ll] = b;
                    ll += 1;
                }
            }
        }
        finish(&line[..ll], &mut n);
        n
    }
}
