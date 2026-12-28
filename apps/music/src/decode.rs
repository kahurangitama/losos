//! One decoder for all supported formats. Output is always mono 16-bit at `Info::rate`, one codec frame per call.
use crate::mp4;
use crate::src::Src;
use crate::tags::id3v2_len;

mod ffi {
    #[repr(C)]
    #[derive(Default)]
    pub struct Mp3Info {
        pub bitrate: i32,
        pub channels: i32,
        pub rate: i32,
        pub bits: i32,
        pub samples: i32,
        pub layer: i32,
        pub version: i32,
    }
    #[repr(C)]
    #[derive(Default)]
    pub struct AacInfo {
        pub bitrate: i32,
        pub channels: i32,
        pub rate_core: i32,
        pub rate_out: i32,
        pub bits: i32,
        pub samples: i32,
        pub profile: i32,
        pub tns: i32,
        pub pns: i32,
    }
    extern "C" {
        pub fn MP3InitDecoder() -> *mut u8;
        pub fn MP3Decode(h: *mut u8, inbuf: *mut *mut u8, left: *mut i32, out: *mut i16, use_size: i32) -> i32;
        pub fn MP3GetLastFrameInfo(h: *mut u8, info: *mut Mp3Info);
        pub fn AACInitDecoder() -> *mut u8;
        pub fn AACDecode(h: *mut u8, inbuf: *mut *mut u8, left: *mut i32, out: *mut i16) -> i32;
        pub fn AACGetLastFrameInfo(h: *mut u8, info: *mut AacInfo);
        pub fn AACSetRawBlockParams(h: *mut u8, copy_last: i32, info: *mut AacInfo) -> i32;
        pub fn AACFlushCodec(h: *mut u8) -> i32;
    }
}

const HEAP_WORDS: usize = 12 * 1024;
static mut HEAP: [u64; HEAP_WORDS] = [0; HEAP_WORDS];
static mut USED: usize = 0;

/// malloc for the C decoders. Everything is released at once when the next track opens.
#[no_mangle]
pub extern "C" fn music_alloc(n: usize) -> *mut u8 {
    unsafe {
        let at = (USED + 7) & !7;
        if at + n > HEAP_WORDS * 8 {
            return core::ptr::null_mut();
        }
        USED = at + n;
        (core::ptr::addr_of_mut!(HEAP) as *mut u8).add(at)
    }
}

/// Largest output of one `Decoder::read`, in samples (before the downmix).
pub const FRAME_MAX: usize = 2304;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Mp3,
    Adts,
    M4a,
    Wav,
    /// Notes: the synthesizer extension makes the sound (`Notes`), not `Decoder`.
    Midi,
}

impl Kind {
    pub fn from_name(name: &str) -> Option<Kind> {
        let ext = name.rsplit_once('.')?.1;
        [("mp3", Kind::Mp3), ("aac", Kind::Adts), ("m4a", Kind::M4a), ("m4b", Kind::M4a), ("mp4", Kind::M4a), ("wav", Kind::Wav), ("wave", Kind::Wav), ("mid", Kind::Midi), ("midi", Kind::Midi), ("kar", Kind::Midi)]
            .into_iter()
            .find(|(e, _)| ext.eq_ignore_ascii_case(e))
            .map(|x| x.1)
    }
}

#[derive(Clone, Copy)]
pub struct Info {
    pub rate: u32,
    pub duration_ms: u32,
}

const WIN: usize = 16 * 1024;

/// Sliding window over the compressed stream.
struct Window {
    buf: [u8; WIN],
    start: usize,
    end: usize,
    /// file offset of buf[end]
    next: u32,
    limit: u32,
}

impl Window {
    fn reset(&mut self, at: u32) {
        (self.start, self.end, self.next) = (0, 0, at);
    }
    /// Make at least `want` bytes available if the file has them; returns how many are.
    fn fill<S: Src>(&mut self, s: &mut S, want: usize) -> usize {
        if self.end - self.start < want {
            self.buf.copy_within(self.start..self.end, 0);
            (self.start, self.end) = (0, self.end - self.start);
            let room = (WIN - self.end).min(8192).min(self.limit.saturating_sub(self.next) as usize);
            let n = s.read_at(self.next, &mut self.buf[self.end..self.end + room]);
            self.end += n;
            self.next += n as u32;
        }
        self.end - self.start
    }
}

pub struct Decoder {
    kind: Kind,
    handle: *mut u8,
    win: Window,
    mp4: mp4::Track,
    pub info: Info,
    /// first byte of audio data
    data: u32,
    /// samples (per channel) produced so far, counting from the start of the track
    pos: u64,
    // MP3 seek table from the Xing header
    toc: Option<[u8; 100]>,
    // WAV
    channels: u32,
    sample_bytes: u32,
    decimate: u32,
    file_rate: u32,
}

impl Decoder {
    pub const fn new() -> Decoder {
        Decoder {
            kind: Kind::Wav,
            handle: core::ptr::null_mut(),
            win: Window { buf: [0; WIN], start: 0, end: 0, next: 0, limit: 0 },
            mp4: mp4::Track::empty(),
            info: Info { rate: 0, duration_ms: 0 },
            data: 0,
            pos: 0,
            toc: None,
            channels: 0,
            sample_bytes: 0,
            decimate: 1,
            file_rate: 0,
        }
    }

    /// Prepare to play `s`. Only one decoder can be in use at a time (they share the C heap).
    pub fn open<S: Src>(&mut self, s: &mut S, named: Kind) -> Result<Info, &'static str> {
        // files are often misnamed (M4A saved as .mp3): the contents decide
        let mut h = [0u8; 12];
        let kind = match s.read_at(0, &mut h) {
            12 if &h[4..8] == b"ftyp" => Kind::M4a,
            12 if &h[..4] == b"RIFF" && &h[8..] == b"WAVE" => Kind::Wav,
            12 if &h[..3] == b"ID3" && named != Kind::Adts => Kind::Mp3,
            _ => named,
        };
        unsafe { USED = 0 };
        (self.kind, self.pos, self.toc, self.decimate, self.data) = (kind, 0, None, 1, 0);
        self.info = Info { rate: 0, duration_ms: 0 };
        self.win.limit = s.size();
        match kind {
            Kind::Mp3 => self.open_mp3(s)?,
            Kind::Adts => self.open_adts(s)?,
            Kind::M4a => self.open_m4a(s)?,
            Kind::Wav => self.open_wav(s)?,
            Kind::Midi => return Err("Unsupported file"),
        }
        if !sc_sdk::AUDIO_RATES.contains(&self.info.rate) {
            return Err("Unsupported sample rate");
        }
        Ok(self.info)
    }

    fn open_mp3<S: Src>(&mut self, s: &mut S) -> Result<(), &'static str> {
        self.handle = unsafe { ffi::MP3InitDecoder() };
        if self.handle.is_null() {
            return Err("Out of memory");
        }
        let mut at = id3v2_len(s, 0);
        // first real frame header: two bytes of sync and sane fields
        self.win.reset(at);
        let mut scanned = 0u32;
        let head = loop {
            let n = self.win.fill(s, 2048);
            if n < 4 || scanned > 256 * 1024 {
                return Err("No MP3 audio found");
            }
            let b = &self.win.buf[self.win.start..self.win.end];
            if let Some(h) = mp3_header(b) {
                break h;
            }
            self.win.start += 1;
            at += 1;
            scanned += 1;
        };
        let n = self.win.fill(s, 256);
        let b = &self.win.buf[self.win.start..self.win.start + n];
        let x = 4 + head.side_info;
        let mut frames = 0u32;
        let mut first = at;
        if b.len() >= x + 120 && (&b[x..x + 4] == b"Xing" || &b[x..x + 4] == b"Info") {
            let flags = b[x + 7];
            let mut i = x + 8;
            if flags & 1 != 0 {
                frames = u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
                i += 4;
            }
            if flags & 2 != 0 {
                i += 4;
            }
            if flags & 4 != 0 {
                self.toc = Some(b[i..i + 100].try_into().unwrap());
            }
            first += head.frame_len; // the header frame holds no audio
        }
        self.data = first;
        let bytes = s.size().saturating_sub(first);
        self.info = Info {
            rate: head.rate,
            duration_ms: if frames > 0 {
                (frames as u64 * head.samples as u64 * 1000 / head.rate as u64) as u32
            } else {
                (bytes as u64 * 8 / head.kbps as u64) as u32
            },
        };
        self.win.reset(first);
        Ok(())
    }

    fn open_adts<S: Src>(&mut self, s: &mut S) -> Result<(), &'static str> {
        self.handle = unsafe { ffi::AACInitDecoder() };
        if self.handle.is_null() {
            return Err("Out of memory");
        }
        let mut at = id3v2_len(s, 0);
        const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
        let mut h = [0u8; 7];
        if !s.exact(at, &mut h) || h[0] != 0xff || h[1] & 0xf6 != 0xf0 {
            return Err("No AAC audio found");
        }
        self.data = at;
        let rate = *RATES.get((h[2] >> 2 & 15) as usize).ok_or("Unsupported AAC rate")?;
        // duration: average size of the first frames, extrapolated
        let (mut frames, start) = (0u32, at);
        while frames < 64 && s.exact(at, &mut h) && h[0] == 0xff && h[1] & 0xf6 == 0xf0 {
            let len = ((h[3] as u32 & 3) << 11) | (h[4] as u32) << 3 | h[5] as u32 >> 5;
            if len < 7 {
                break;
            }
            at += len;
            frames += 1;
        }
        let avg = ((at - start) / frames.max(1)).max(1);
        let total = (s.size() - start) / avg;
        self.info = Info { rate, duration_ms: (total as u64 * 1024 * 1000 / rate as u64) as u32 };
        self.win.reset(start);
        Ok(())
    }

    fn open_m4a<S: Src>(&mut self, s: &mut S) -> Result<(), &'static str> {
        self.handle = unsafe { ffi::AACInitDecoder() };
        if self.handle.is_null() {
            return Err("Out of memory");
        }
        self.mp4.open(s)?;
        let mut p = ffi::AacInfo { channels: self.mp4.channels as i32, rate_core: self.mp4.rate as i32, profile: 1, ..Default::default() };
        if unsafe { ffi::AACSetRawBlockParams(self.handle, 0, &mut p) } != 0 {
            return Err("Unsupported AAC");
        }
        self.info = Info { rate: self.mp4.rate, duration_ms: self.mp4.duration_ms };
        Ok(())
    }

    fn open_wav<S: Src>(&mut self, s: &mut S) -> Result<(), &'static str> {
        let mut h = [0u8; 12];
        if !s.exact(0, &mut h) || &h[..4] != b"RIFF" || &h[8..] != b"WAVE" {
            return Err("Not a WAV file");
        }
        let mut at = 12u32;
        let mut fmt = false;
        for _ in 0..64 {
            let mut c = [0u8; 8];
            if !s.exact(at, &mut c) {
                break;
            }
            let len = u32::from_le_bytes([c[4], c[5], c[6], c[7]]);
            match &c[..4] {
                b"fmt " => {
                    let mut f = [0u8; 16];
                    if !s.exact(at + 8, &mut f) {
                        break;
                    }
                    let tag = u16::from_le_bytes([f[0], f[1]]);
                    self.channels = u16::from_le_bytes([f[2], f[3]]) as u32;
                    self.file_rate = u32::from_le_bytes([f[4], f[5], f[6], f[7]]);
                    let bits = u16::from_le_bytes([f[14], f[15]]) as u32;
                    if !matches!(tag, 1 | 0xfffe) || !matches!(bits, 8 | 16 | 24 | 32) || !(1..=2).contains(&self.channels) {
                        return Err("Unsupported WAV format");
                    }
                    self.sample_bytes = bits / 8;
                    fmt = true;
                }
                b"data" if fmt => {
                    self.data = at + 8;
                    self.win.limit = self.data.saturating_add(len).min(s.size());
                    self.decimate = if matches!(self.file_rate, 88200 | 96000) { 2 } else { 1 };
                    let frames = (self.win.limit - self.data) / (self.channels * self.sample_bytes);
                    self.info = Info {
                        rate: self.file_rate / self.decimate,
                        duration_ms: (frames as u64 * 1000 / self.file_rate.max(1) as u64) as u32,
                    };
                    self.win.reset(self.data);
                    return Ok(());
                }
                _ => {}
            }
            match at.checked_add(8).and_then(|a| a.checked_add(len)).and_then(|a| a.checked_add(len & 1)) {
                Some(n) => at = n,
                None => break,
            }
        }
        Err("Not a WAV file")
    }

    pub fn position_ms(&self) -> u32 {
        (self.pos * 1000 / self.info.rate.max(1) as u64) as u32
    }

    /// Decode the next frame into `out` as mono. `None` = end of track. `Some(0)` = nothing this time, call again.
    pub fn read<S: Src>(&mut self, s: &mut S, out: &mut [i16; FRAME_MAX]) -> Option<usize> {
        let (n, ch) = match self.kind {
            Kind::Mp3 => self.read_mp3(s, out)?,
            Kind::Adts => self.read_adts(s, out)?,
            Kind::M4a => self.read_m4a(s, out)?,
            Kind::Wav => return self.read_wav(s, out),
            Kind::Midi => return None,
        };
        let mono = if ch == 2 {
            for i in 0..n / 2 {
                out[i] = ((out[2 * i] as i32 + out[2 * i + 1] as i32) >> 1) as i16;
            }
            n / 2
        } else {
            n
        };
        self.pos += mono as u64;
        Some(mono)
    }

    fn read_mp3<S: Src>(&mut self, s: &mut S, out: &mut [i16; FRAME_MAX]) -> Option<(usize, i32)> {
        let avail = self.win.fill(s, 2048);
        if avail < 4 {
            return None;
        }
        let b = &self.win.buf[self.win.start..self.win.end];
        let Some(h) = mp3_header(b) else {
            self.win.start += 1;
            return Some((0, 1));
        };
        if avail < h.frame_len as usize {
            return None; // truncated last frame
        }
        let mut p = unsafe { self.win.buf.as_mut_ptr().add(self.win.start) };
        let mut left = avail as i32;
        let r = unsafe { ffi::MP3Decode(self.handle, &mut p, &mut left, out.as_mut_ptr(), 0) };
        let used = avail - left.max(0) as usize;
        match r {
            0 => {
                self.win.start += used.max(1);
                let mut i = ffi::Mp3Info::default();
                unsafe { ffi::MP3GetLastFrameInfo(self.handle, &mut i) };
                Some(((i.samples as usize).min(FRAME_MAX), i.channels))
            }
            // bit reservoir not filled yet (start of stream, after a seek)
            -2 => {
                self.win.start += used.max(1);
                Some((0, 1))
            }
            _ => {
                self.win.start += 1;
                Some((0, 1))
            }
        }
    }

    fn read_adts<S: Src>(&mut self, s: &mut S, out: &mut [i16; FRAME_MAX]) -> Option<(usize, i32)> {
        let avail = self.win.fill(s, 4096);
        if avail < 7 {
            return None;
        }
        let b = &self.win.buf[self.win.start..self.win.end];
        let len = ((b[3] as usize & 3) << 11) | (b[4] as usize) << 3 | b[5] as usize >> 5;
        if b[0] != 0xff || b[1] & 0xf6 != 0xf0 || len < 7 || b[6] & 3 != 0 {
            self.win.start += 1;
            return Some((0, 1));
        }
        if avail < len {
            return None;
        }
        let mut p = unsafe { self.win.buf.as_mut_ptr().add(self.win.start) };
        let mut left = len as i32;
        let r = unsafe { ffi::AACDecode(self.handle, &mut p, &mut left, out.as_mut_ptr()) };
        self.win.start += len;
        if r != 0 {
            return Some((0, 1));
        }
        let mut i = ffi::AacInfo::default();
        unsafe { ffi::AACGetLastFrameInfo(self.handle, &mut i) };
        Some(((i.samples as usize).min(FRAME_MAX), i.channels))
    }

    fn read_m4a<S: Src>(&mut self, s: &mut S, out: &mut [i16; FRAME_MAX]) -> Option<(usize, i32)> {
        let (at, len) = self.mp4.next(s)?;
        let len = len as usize;
        if len == 0 || len > WIN / 2 {
            return Some((0, 1));
        }
        // consecutive frames are usually contiguous: keep reading ahead through the window
        let have_from = self.win.next - (self.win.end - self.win.start) as u32;
        if at != have_from {
            self.win.reset(at);
        }
        if self.win.fill(s, len) < len {
            return None;
        }
        let mut p = unsafe { self.win.buf.as_mut_ptr().add(self.win.start) };
        let mut left = len as i32;
        let r = unsafe { ffi::AACDecode(self.handle, &mut p, &mut left, out.as_mut_ptr()) };
        self.win.start += len;
        if r != 0 {
            return Some((0, 1));
        }
        let mut i = ffi::AacInfo::default();
        unsafe { ffi::AACGetLastFrameInfo(self.handle, &mut i) };
        Some(((i.samples as usize).min(FRAME_MAX), i.channels))
    }

    fn read_wav<S: Src>(&mut self, s: &mut S, out: &mut [i16; FRAME_MAX]) -> Option<usize> {
        let (sb, ch, dec) = (self.sample_bytes as usize, self.channels as usize, self.decimate as usize);
        let step = sb * ch * dec;
        let avail = self.win.fill(s, 4096);
        let n = (avail / step).min(1024);
        if n == 0 {
            return None;
        }
        for (i, o) in out[..n].iter_mut().enumerate() {
            let mut sum = 0i32;
            for k in 0..ch * dec {
                let p = self.win.start + i * step + k * sb;
                let b = &self.win.buf[p..p + sb];
                sum += match sb {
                    1 => (b[0] as i32 - 128) << 8,
                    _ => i16::from_le_bytes([b[sb - 2], b[sb - 1]]) as i32,
                };
            }
            *o = (sum / (ch * dec) as i32) as i16;
        }
        self.win.start += n * step;
        self.pos += n as u64;
        Some(n)
    }

    /// Jump to about `ms` from the start.
    pub fn seek<S: Src>(&mut self, s: &mut S, ms: u32) {
        let dur = self.info.duration_ms.max(1);
        let ms = ms.min(dur.saturating_sub(500));
        let bytes = self.win.limit.saturating_sub(self.data) as u64;
        match self.kind {
            Kind::Midi => {}
            Kind::Wav => {
                let frame = (self.sample_bytes * self.channels * self.decimate) as u64;
                let n = ms as u64 * self.info.rate as u64 / 1000;
                self.win.reset(self.data + (n * frame).min(bytes) as u32);
            }
            Kind::M4a => {
                let _ = self.mp4.seek(s, (ms as u64 * self.info.rate as u64 / 1000 / 1024) as u32);
                unsafe { ffi::AACFlushCodec(self.handle) };
                self.win.reset(0);
            }
            Kind::Adts => {
                self.win.reset(self.data + (bytes * ms as u64 / dur as u64) as u32);
                unsafe { ffi::AACFlushCodec(self.handle) };
            }
            Kind::Mp3 => {
                let off = match &self.toc {
                    Some(t) => {
                        let x = ms as u64 * 100 * 256 / dur as u64; // percent, 8.8
                        let i = (x >> 8).min(99) as usize;
                        let a = t[i] as u64 * 256;
                        let b = t.get(i + 1).map_or(65536, |&v| v as u64 * 256);
                        bytes * (a + (b.saturating_sub(a) * (x & 255) >> 8)) / 65536
                    }
                    None => bytes * ms as u64 / dur as u64,
                };
                self.win.reset(self.data + off as u32);
            }
        }
        self.pos = ms as u64 * self.info.rate as u64 / 1000;
    }
}

struct Mp3Head {
    rate: u32,
    kbps: u32,
    samples: u32,
    frame_len: u32,
    side_info: usize,
}

/// Parse a Layer III frame header.
fn mp3_header(b: &[u8]) -> Option<Mp3Head> {
    if b.len() < 4 || b[0] != 0xff || b[1] & 0xe0 != 0xe0 {
        return None;
    }
    let (ver, layer) = (b[1] >> 3 & 3, b[1] >> 1 & 3);
    let (br, sr) = ((b[2] >> 4) as usize, (b[2] >> 2 & 3) as usize);
    if ver == 1 || layer != 1 || br == 0 || br == 15 || sr == 3 {
        return None;
    }
    let v1 = ver == 3;
    let kbps = if v1 {
        [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][br]
    } else {
        [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][br]
    };
    let rate = [44100u32, 48000, 32000][sr] >> match ver {
        3 => 0,
        2 => 1,
        _ => 2,
    };
    let samples = if v1 { 1152 } else { 576 };
    let mono = b[3] >> 6 == 3;
    Some(Mp3Head {
        rate,
        kbps,
        samples,
        frame_len: samples / 8 * kbps * 1000 / rate + (b[2] >> 1 & 1) as u32,
        side_info: match (v1, mono) {
            (true, false) => 32,
            (true, true) | (false, false) => 17,
            (false, true) => 9,
        },
    })
}
