//! MP3 out (Shine) and in (Helix). Only one of the two is open at a time: they share the heap.
use core::ptr::addr_of_mut;

const HEAP: usize = 64 * 1024;
#[repr(align(8))]
struct Heap(#[allow(dead_code)] [u8; HEAP]);
static mut MEM: Heap = Heap([0; HEAP]);
static mut USED: usize = 0;

/// Called by the C code. The size is kept in the 8 bytes before the block, for `rec_realloc`.
#[no_mangle]
extern "C" fn rec_alloc(n: usize) -> *mut u8 {
    // SAFETY: single thread; the block stays inside MEM.
    unsafe {
        let at = USED + 8;
        if n > HEAP || at + n > HEAP {
            return core::ptr::null_mut();
        }
        USED = (at + n + 7) & !7;
        let p = (addr_of_mut!(MEM) as *mut u8).add(at);
        (p.sub(8) as *mut usize).write(n);
        p
    }
}

/// ERR_MP3_MAINDATA_UNDERFLOW
const UNDERFLOW: i32 = -2;

#[repr(C)]
#[derive(Default)]
struct Info {
    kbps: i32,
    channels: i32,
    rate: i32,
    bits: i32,
    samples: i32,
    layer: i32,
    version: i32,
}

extern "C" {
    fn rec_mp3_open(rate: i32, kbps: i32) -> *mut u8;
    fn shine_samples_per_pass(s: *mut u8) -> i32;
    fn shine_encode_buffer_interleaved(s: *mut u8, pcm: *const i16, written: *mut i32) -> *mut u8;
    fn shine_flush(s: *mut u8, written: *mut i32) -> *mut u8;
    fn MP3InitDecoder() -> *mut u8;
    fn MP3Decode(h: *mut u8, inbuf: *mut *const u8, left: *mut i32, out: *mut i16, use_size: i32) -> i32;
    fn MP3GetLastFrameInfo(h: *mut u8, info: *mut Info);
}

/// Tests that use the shared heap take turns.
#[cfg(test)]
pub static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Bytes of heap in use.
#[cfg(test)]
pub fn heap_used() -> usize {
    unsafe { USED }
}

pub struct Encoder {
    h: *mut u8,
    /// Samples each `frame` takes.
    pub pass: usize,
}

impl Encoder {
    /// Ends any other encoder or decoder.
    pub fn open(rate: u32, kbps: u32) -> Option<Self> {
        unsafe {
            USED = 0;
            let h = rec_mp3_open(rate as i32, kbps as i32);
            (!h.is_null()).then(|| Encoder { h, pass: shine_samples_per_pass(h) as usize })
        }
    }
    /// Encodes `pass` samples.
    pub fn frame(&mut self, pcm: &[i16]) -> &[u8] {
        assert!(pcm.len() >= self.pass);
        let mut n = 0;
        unsafe {
            let p = shine_encode_buffer_interleaved(self.h, pcm.as_ptr(), &mut n);
            core::slice::from_raw_parts(p, n.max(0) as usize)
        }
    }
    /// The rest of the stream.
    pub fn finish(self) -> &'static [u8] {
        let mut n = 0;
        unsafe {
            let p = shine_flush(self.h, &mut n);
            core::slice::from_raw_parts(p, n.max(0) as usize)
        }
    }
}

pub struct Decoder(*mut u8);

impl Decoder {
    /// Ends any other encoder or decoder.
    pub fn open() -> Option<Self> {
        unsafe {
            USED = 0;
            let h = MP3InitDecoder();
            (!h.is_null()).then_some(Decoder(h))
        }
    }
    /// Decodes the frame `data` starts with: bytes used, samples written. The first frames after a jump may give no samples: they
    /// need the ones before.
    pub fn frame(&mut self, data: &[u8], out: &mut [i16; 1152]) -> Option<(usize, usize)> {
        let (mut p, mut left, mut info) = (data.as_ptr(), data.len() as i32, Info::default());
        unsafe {
            if data.len() < 4 || data[3] >> 6 != 3 {
                return None;
            }
            match MP3Decode(self.0, &mut p, &mut left, out.as_mut_ptr(), 0) {
                0 => {}
                UNDERFLOW => return Some((data.len() - left as usize, 0)),
                _ => return None,
            }
            MP3GetLastFrameInfo(self.0, &mut info);
        }
        Some((data.len() - left as usize, info.samples as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, at: usize) -> i16 {
        ((at as f32 * 440.0 * core::f32::consts::TAU / rate as f32).sin() * 8000.0) as i16
    }

    #[test]
    fn a_tone_survives() {
        let _one = ONE.lock();
        for (rate, kbps) in [(16_000, 32), (32_000, 64), (48_000, 128)] {
            let mut e = Encoder::open(rate, kbps).unwrap();
            let pcm: Vec<i16> = (0..rate as usize * 2).map(|i| tone(rate, i)).collect();
            let mut mp3 = vec![];
            for f in pcm.chunks_exact(e.pass) {
                mp3.extend_from_slice(e.frame(f));
            }
            mp3.extend_from_slice(e.finish());
            assert!((mp3.len() as i32 - kbps as i32 * 250).abs() < 1000, "{rate}: {}", mp3.len());
            println!("{rate} {kbps}: heap {}", heap_used());
            let (mut d, mut out, mut at, mut frame) = (Decoder::open().unwrap(), vec![], 0, [0i16; 1152]);
            while let Some((used, n)) = d.frame(&mp3[at..], &mut frame) {
                at += used;
                out.extend_from_slice(&frame[..n]);
            }
            println!("decoder heap {}", heap_used());
            // Encoder and decoder delay: 528 + 529 samples.
            let worst = (4000..rate as usize).map(|i| (out[i + 1057] as i32 - pcm[i] as i32).abs()).max().unwrap();
            assert!(worst < 400, "{rate}: off by {worst}");
        }
    }
}
