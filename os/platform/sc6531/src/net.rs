//! HTTPS downloads over the packet network (`Platform::http_get`): `sc_https` in the main program, `dsp::line` below it.
use crate::{dsp::line, hw::millis};
use sc_hal::{Http, HttpProblem, Want};
use sc_https::{Calls, Download, Memory, Stream};

/// The clock on the wall: seconds since 1970, and our milliseconds then.
static mut TIME: Option<(u64, u32)> = None;
static mut URL: [u8; 512] = [0; 512];
/// Never leaves the phone; each connection starts from another value.
static mut POOL: [u8; 32] = [0; 32];

/// One download. Its memory is the camera's picture buffer, so there is only one, and none while the camera is open.
pub struct Load(Result<Download<'static>, HttpProblem>);

pub fn tell_time(seconds: u64) {
    // SAFETY: main program only
    unsafe { TIME = Some((seconds, millis())) }
}

/// Nobody may guess these: what the last bits of the battery converter and the CPU's pace against the system counter happen to be.
/// The pace is the noisier one: the loop is held up by refresh, by the job and by interrupts.
fn seed() -> [u8; 32] {
    // SAFETY: main program only
    let pool = unsafe { &mut *(&raw mut POOL) };
    sc_https::mix(pool, &crate::power::rtc_seconds().unwrap_or(0).to_le_bytes());
    let level = crate::dsp::service::net();
    sc_https::mix(pool, &[level.level, level.channel as u8, level.data.tries]);
    for _ in 0..64 {
        let (t, mut loops) = (millis(), 0u32);
        while millis() == t {
            loops = loops.wrapping_add(1);
        }
        let mut sample = [0; 12];
        sample[..4].copy_from_slice(&loops.to_le_bytes());
        for (to, r) in sample[4..].chunks_exact_mut(2).zip(crate::power::battery_registers()) {
            to.copy_from_slice(&r.to_le_bytes());
        }
        sc_https::mix(pool, &sample);
    }
    let seed = *pool;
    sc_https::mix(pool, b"next");
    seed
}

impl Load {
    /// The caller has dropped the load before and keeps the camera closed as long as this one lives. `None` = no network.
    /// A file, from that byte on.
    pub fn file(url: &str, from: u32) -> Option<Self> {
        Self::start(url, Err(from))
    }
    /// A web page or a picture, also over `http://`.
    pub fn page(url: &str, want: Want) -> Option<Self> {
        Self::start(url, Ok(want))
    }
    fn start(url: &str, what: Result<Want, u32>) -> Option<Self> {
        use sc_hal::dsp::NetState;
        let Some(now) = now() else { return Some(Self(Err(HttpProblem::Date))) };
        // SAFETY: the load that used it is gone
        let kept = unsafe { &mut *(&raw mut URL) };
        let Some(room) = kept.get_mut(..url.len()) else { return Some(Self(Err(HttpProblem::Address))) };
        room.copy_from_slice(url.as_bytes());
        let url: &'static str = core::str::from_utf8(room).ok()?;
        let to = if what.is_ok() { sc_https::page_parts(url) } else { sc_https::parts(url).map(|(h, p)| (h, p, 443)) };
        let Some((host, _, port)) = to.filter(|t| t.0.len() <= line::HOST) else { return Some(Self(Err(HttpProblem::Address))) };
        if matches!(crate::dsp::service::net().state, NetState::Off | NetState::Starting | NetState::Broken) || !line::open(host, port) {
            return None;
        }
        // SAFETY: see above; the buffer is larger and aligned to a cache line
        let memory = unsafe { Memory::at(crate::camera::spare(size_of::<Memory>())) };
        let link = Calls { recv: line::recv, send: line::send };
        Some(Self(match what {
            Err(from) => Download::over(memory, link, url, from, now, seed()),
            Ok(want) => Download::page(memory, link, url, want, now, seed()),
        }))
    }
    pub fn poll(&mut self, to: &mut [u8]) -> Http {
        let Ok(d) = &mut self.0 else { return Http::Failed(self.0.as_ref().err().copied().unwrap_or(HttpProblem::Network)) };
        let began = millis();
        let r = d.poll(to);
        line::worked(millis().wrapping_sub(began));
        if d.secured() {
            line::mark(6);
        }
        match r {
            Http::Waiting => {}
            Http::Data(_) => line::mark(7),
            Http::End | Http::Failed(_) => line::mark(line::OVER),
        }
        r
    }
}
/// A secure connection both ways, in the place of the download.
pub struct Talk(Result<Stream<'static>, HttpProblem>);

impl Talk {
    /// As for `Load`.
    pub fn to(host: &str, port: u16) -> Option<Self> {
        use sc_hal::dsp::NetState;
        let Some(now) = now() else { return Some(Self(Err(HttpProblem::Date))) };
        // SAFETY: whatever used it is gone
        let kept = unsafe { &mut *(&raw mut URL) };
        let Some(room) = kept.get_mut(..host.len()).filter(|r| !r.is_empty() && r.len() <= line::HOST) else { return Some(Self(Err(HttpProblem::Address))) };
        room.copy_from_slice(host.as_bytes());
        let host: &'static str = core::str::from_utf8(room).ok()?;
        if matches!(crate::dsp::service::net().state, NetState::Off | NetState::Starting | NetState::Broken) || !line::open(host, port) {
            return None;
        }
        // SAFETY: as for `Load`
        let memory = unsafe { Memory::at(crate::camera::spare(size_of::<Memory>())) };
        Some(Self(Stream::over(memory, Calls { recv: line::recv, send: line::send }, host, now, seed())))
    }
    pub fn send(&mut self, data: &[u8]) -> usize {
        self.0.as_mut().map_or(0, |s| s.send(data))
    }
    pub fn recv(&mut self, to: &mut [u8]) -> Http {
        let s = match &mut self.0 {
            Ok(s) => s,
            Err(p) => return Http::Failed(*p),
        };
        let began = millis();
        let r = s.recv(to);
        line::worked(millis().wrapping_sub(began));
        if s.secured() {
            line::mark(6);
        }
        match r {
            Http::Waiting => {}
            Http::Data(_) => line::mark(7),
            Http::End | Http::Failed(_) => line::mark(line::OVER),
        }
        r
    }
}
impl Drop for Talk {
    fn drop(&mut self) {
        line::mark(line::OVER);
        line::close();
    }
}

/// Seconds since 1970, if the clock is set.
fn now() -> Option<u64> {
    // SAFETY: main program only
    unsafe { TIME }.map(|(then, at)| then + (millis().wrapping_sub(at) / 1000) as u64)
}

pub fn new_key() -> [u8; 32] {
    seed()
}
pub fn seal(key: &[u8; 32], whose: &[u8], data: &mut [u8], len: usize) -> Option<usize> {
    let mut nonce = [0; 12];
    nonce.copy_from_slice(&seed()[..12]);
    sc_https::seal(key, nonce, whose, data, len)
}

/// Where the download is, see `Platform::http_step`.
pub fn step() -> u32 {
    line::step()
}
#[cfg(feature = "usb-debug")]
pub fn logs() -> [line::Log; 4] {
    line::logs()
}

impl Drop for Load {
    fn drop(&mut self) {
        line::mark(line::OVER);
        line::close();
    }
}
