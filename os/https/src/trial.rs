//! A download recorded from `openssl s_server` (test `record`): with the same seed and time the same bytes fit again, so everything is
//! computed for real, without a network. Keys and signatures as at GitHub Pages: RSA 2048 signed by 2048 signed by 4096 bits.
use crate::{Download, Link, Memory, Problem};
use pki_types::{Der, TrustAnchor};

pub const URL: &str = "https://store.test/file";
/// 2027-01-15.
pub const NOW: u64 = 1_800_000_000;
pub const SEED: [u8; 32] = [42; 32];
/// Length of the file; byte `i` is `i % 251`.
pub const SIZE: usize = 8000;
/// Everything the server sent.
pub static SERVER: &[u8] = include_bytes!("trial/server.bin");
/// Whom to believe here.
static NAME: &[u8] = include_bytes!("trial/root-name.der");
static KEY: &[u8] = include_bytes!("trial/root-key.der");
pub static ROOT: [TrustAnchor<'static>; 1] =
    [TrustAnchor { subject: Der::from_slice(NAME), subject_public_key_info: Der::from_slice(KEY), name_constraints: None }];

/// The recorded server. What it is sent does not matter. Every other time it has nothing yet, so `poll` returns between two reads.
pub struct Tape(pub &'static [u8], pub bool);
impl Link for Tape {
    fn recv(&mut self, to: &mut [u8]) -> Option<usize> {
        self.1 = !self.1;
        if self.1 {
            return None;
        }
        let n = to.len().min(self.0.len());
        to[..n].copy_from_slice(&self.0[..n]);
        self.0 = &self.0[n..];
        Some(n)
    }
    fn send(&mut self, data: &[u8]) -> Option<usize> {
        Some(data.len())
    }
}

pub fn start(memory: &mut Memory) -> Result<Download<'_>, Problem> {
    Download::start_with(&ROOT, memory, Tape(SERVER, false), URL, 0, NOW, SEED)
}
