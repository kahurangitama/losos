//! Writes a film while it is being taken: pictures and sound come in, whole blocks of the file go out.

/// Kinds of file the camera can write. The settings offer all of these, so only what works belongs here.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    /// Motion-JPEG and plain PCM.
    Avi,
}

pub const FORMATS: [Format; 1] = [Format::Avi];

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Avi => "AVI",
        }
    }
    pub fn extension(self) -> &'static [u8; 3] {
        match self {
            Format::Avi => b"AVI",
        }
    }
}

pub const W: usize = 240;
pub const H: usize = 320;
pub const FPS: u32 = 15;
/// Samples a second, 16 bits, mono.
pub const RATE: u32 = 16_000;
/// A piece of sound: as long as three pictures.
pub const PIECE: usize = 3200;
/// What stands before the first picture, filled up so that the rest is written in whole sectors.
pub const HEAD: usize = 2048;
/// Written at once: whole clusters of most cards.
const BLOCK: usize = 32 * 1024;
/// Room for `Film::buf`: a block, and what one piece or picture adds to it.
pub const BUFFER: usize = 96 * 1024;
/// Largest picture; larger ones are left out.
const PICTURE_MAX: usize = 48 * 1024;
/// Players count in 31 bits; the index still has to fit.
const FILE_MAX: u32 = 1_900_000_000;
/// Entries of `Film::parts` that are not a picture's size.
const SOUND: u16 = 0xffff;

/// Where the file goes.
pub trait File {
    fn append(&mut self, data: &[u8]) -> bool;
    fn patch(&mut self, at: u32, data: &[u8]) -> bool;
}

pub struct Film<'a> {
    /// `BUFFER` bytes; the first `n` are not written yet.
    buf: &'a mut [u8],
    n: usize,
    /// What the file has behind the head, in the order of the file: the size of a picture (0: the one before stays) or `SOUND`.
    parts: &'a mut [u16],
    count: usize,
    pub frames: u32,
    /// `PIECE` samples; the first `waiting` belong to the next piece.
    pcm: &'a mut [i16],
    waiting: usize,
    /// Samples so far. None: a film without sound.
    pub samples: Option<u32>,
    /// Bytes of the file so far.
    pub size: u32,
}

fn le(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

impl<'a> Film<'a> {
    pub fn new(buf: &'a mut [u8], parts: &'a mut [u16], pcm: &'a mut [i16], sound: bool) -> Film<'a> {
        Film { buf: &mut buf[..BUFFER], n: 0, parts, count: 0, frames: 0, pcm: &mut pcm[..PIECE], waiting: 0, samples: sound.then_some(0), size: HEAD as u32 }
    }

    /// The first `HEAD` bytes of the file. `movi`: bytes of pictures and sound, 0 while the film is being taken.
    pub fn head(&self, movi: u32, out: &mut [u8; HEAD]) {
        out.fill(0);
        let mut at = 0;
        let mut put = |id: &[u8; 4], len: u32, words: &[u32]| {
            out[at..at + 4].copy_from_slice(id);
            le(out, at + 4, len);
            words.iter().enumerate().for_each(|(i, w)| le(out, at + 8 + 4 * i, *w));
            at += 8 + 4 * words.len();
        };
        let id = u32::from_le_bytes;
        let done = movi != 0;
        let frames = if done { self.frames } else { 0 };
        let samples = if done { self.samples.unwrap_or(0) } else { 0 };
        let sound = self.samples.is_some();
        let size = (W * H) as u32;
        // a list: its size counts its name and everything in it
        let strl = |strf: u32| 4 + 8 + 56 + 8 + strf;
        let hdrl = 4 + 8 + 56 + 8 + strl(40) + if sound { 8 + strl(16) } else { 0 };
        put(b"RIFF", if done { self.size - 8 } else { 0 }, &[id(*b"AVI ")]);
        put(b"LIST", hdrl, &[id(*b"hdrl")]);
        let second = PICTURE_MAX as u32 * FPS + 2 * RATE;
        // has an index, and sound among the pictures
        put(b"avih", 56, &[1_000_000 / FPS, second, 0, 0x110, frames, 0, 1 + sound as u32, PICTURE_MAX as u32, W as u32, H as u32, 0, 0, 0, 0]);
        put(b"LIST", strl(40), &[id(*b"strl")]);
        put(b"strh", 56, &[id(*b"vids"), id(*b"MJPG"), 0, 0, 0, 1, FPS, 0, frames, PICTURE_MAX as u32, u32::MAX, 0, 0, (H << 16 | W) as u32]);
        put(b"strf", 40, &[40, W as u32, H as u32, 24 << 16 | 1, id(*b"MJPG"), size * 3, 0, 0, 0, 0]);
        if sound {
            put(b"LIST", strl(16), &[id(*b"strl")]);
            put(b"strh", 56, &[id(*b"auds"), 0, 0, 0, 0, 1, RATE, 0, samples, 2 * PIECE as u32, u32::MAX, 2, 0, 0]);
            put(b"strf", 16, &[1 << 16 | 1, RATE, 2 * RATE, 16 << 16 | 2]);
        }
        let start = 20 + hdrl as usize;
        put(b"JUNK", (HEAD - 12 - start - 8) as u32, &[]);
        out[HEAD - 12..HEAD - 8].copy_from_slice(b"LIST");
        le(out, HEAD - 8, if done { 4 + movi } else { 0 });
        out[HEAD - 4..].copy_from_slice(b"movi");
    }

    /// No room for more, or the film is as long as it can get.
    pub fn full(&self) -> bool {
        self.count + 8 > self.parts.len() || self.size > FILE_MAX
    }

    /// The number of the picture that belongs to this moment, from the sound that came with it.
    pub fn moment(&self) -> Option<u32> {
        self.samples.map(|s| (s as u64 * FPS as u64 / RATE as u64) as u32)
    }

    fn part(&mut self, id: &[u8; 4], data: &[u8], file: &mut dyn File) -> bool {
        let whole = 8 + data.len().next_multiple_of(2);
        let b = &mut self.buf[self.n..][..whole];
        b[..4].copy_from_slice(id);
        le(b, 4, data.len() as u32);
        b[whole - 1] = 0;
        b[8..][..data.len()].copy_from_slice(data);
        self.n += whole;
        self.size += whole as u32;
        self.write(file)
    }

    /// Write the whole blocks.
    fn write(&mut self, file: &mut dyn File) -> bool {
        let whole = self.n / BLOCK * BLOCK;
        if whole == 0 {
            return true;
        }
        let ok = file.append(&self.buf[..whole]);
        self.buf.copy_within(whole..self.n, 0);
        self.n -= whole;
        ok
    }

    fn frame(&mut self, jpeg: &[u8], file: &mut dyn File) -> bool {
        self.parts[self.count] = jpeg.len() as u16;
        self.count += 1;
        self.frames += 1;
        self.part(b"00dc", jpeg, file)
    }

    /// Have pictures up to number `moment`: where none came, the one before stays.
    fn fill(&mut self, moment: u32, file: &mut dyn File) -> bool {
        while self.frames < moment && !self.full() {
            if !self.frame(&[], file) {
                return false;
            }
        }
        true
    }

    /// A picture (a JPEG file) taken at `moment`. One that comes too early is left out. False: the card did not take it.
    pub fn picture(&mut self, jpeg: &[u8], moment: u32, file: &mut dyn File) -> bool {
        if jpeg.is_empty() || jpeg.len() > PICTURE_MAX || self.full() {
            return true;
        }
        // sound comes in lumps: one picture ahead of it is no sign that the camera is faster than the film
        self.fill(moment, file) && (self.frames > moment + 1 || self.frame(jpeg, file))
    }

    pub fn sound(&mut self, mut new: &[i16], file: &mut dyn File) -> bool {
        while !new.is_empty() && !self.full() {
            let n = new.len().min(PIECE - self.waiting);
            self.pcm[self.waiting..][..n].copy_from_slice(&new[..n]);
            new = &new[n..];
            self.waiting += n;
            self.samples = self.samples.map(|s| s + n as u32);
            if self.waiting == PIECE && !(self.fill(self.moment().unwrap_or(0), file) && self.piece(file)) {
                return false;
            }
        }
        true
    }

    fn piece(&mut self, file: &mut dyn File) -> bool {
        // SAFETY: samples are little-endian in the file as in memory, and any byte may be read
        let data = unsafe { core::slice::from_raw_parts(self.pcm.as_ptr().cast::<u8>(), 2 * self.waiting) };
        self.parts[self.count] = SOUND;
        self.count += 1;
        self.waiting = 0;
        self.part(b"01wb", data, file)
    }

    /// Write what is left, the index and the final head. False: something is missing, but what the card has can be played.
    pub fn finish(mut self, moment: u32, file: &mut dyn File) -> bool {
        let last = 2 * self.waiting as u32;
        let mut ok = self.fill(moment, file) && (last == 0 || self.piece(file));
        let movi = self.size - HEAD as u32;
        let sounds = self.parts[..self.count].iter().filter(|p| **p == SOUND).count();
        let (mut at, mut heard) = (4u32, 0);
        let (start, count) = (self.n, self.count);
        le(self.buf, start + 4, 16 * count as u32);
        self.buf[start..start + 4].copy_from_slice(b"idx1");
        self.n += 8;
        self.size += 8;
        for i in 0..count {
            let (id, len) = if self.parts[i] == SOUND {
                heard += 1;
                (b"01wb", if heard == sounds && last != 0 { last } else { 2 * PIECE as u32 })
            } else {
                (b"00dc", self.parts[i] as u32)
            };
            let e = &mut self.buf[self.n..][..16];
            e[..4].copy_from_slice(id);
            // every picture stands for itself
            le(e, 4, if len != 0 { 0x10 } else { 0 });
            le(e, 8, at);
            le(e, 12, len);
            at += 8 + len.next_multiple_of(2);
            self.n += 16;
            self.size += 16;
            ok = ok && self.write(file);
        }
        ok = ok && file.append(&self.buf[..self.n]);
        let mut head = [0; HEAD];
        self.head(movi, &mut head);
        // without the whole index the sizes would point past the end: the head of a film that was cut off stays
        ok && file.patch(0, &head)
    }
}
