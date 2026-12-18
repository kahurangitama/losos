//! Random-access byte source: a file on the SD card on the phone, a slice or a host file in tests.

pub trait Src {
    fn size(&self) -> u32;
    /// Read up to `buf.len()` bytes at `off`; returns how many were read (less only at the end or on error).
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize;

    fn exact(&mut self, off: u32, buf: &mut [u8]) -> bool {
        self.read_at(off, buf) == buf.len()
    }
    fn be32(&mut self, off: u32) -> Option<u32> {
        let mut b = [0; 4];
        self.exact(off, &mut b).then(|| u32::from_be_bytes(b))
    }
}

/// Time spent reading the card (ms): worst single read, total, number of reads. Diagnostics for the player.
pub static mut SD_MAX: u32 = 0;
pub static mut SD_SUM: u32 = 0;
pub static mut SD_N: u32 = 0;

pub struct SdFile<'a> {
    pub sys: sc_sdk::Sys<'a>,
    pub path: &'a str,
    pub size: u32,
}

impl Src for SdFile<'_> {
    fn size(&self) -> u32 {
        self.size
    }
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize {
        let t0 = self.sys.millis();
        let r = self.sys.read_file(self.path, off, buf).unwrap_or(0);
        let dt = self.sys.millis().wrapping_sub(t0);
        // SAFETY: single-threaded; plain counters for the playback health line.
        unsafe {
            SD_MAX = SD_MAX.max(dt);
            SD_SUM = SD_SUM.wrapping_add(dt);
            SD_N = SD_N.wrapping_add(1);
        }
        r
    }
}

impl Src for &[u8] {
    fn size(&self) -> u32 {
        self.len() as u32
    }
    fn read_at(&mut self, off: u32, buf: &mut [u8]) -> usize {
        let Some(s) = self.get(off as usize..) else { return 0 };
        let n = s.len().min(buf.len());
        buf[..n].copy_from_slice(&s[..n]);
        n
    }
}
