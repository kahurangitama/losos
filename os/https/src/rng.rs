//! Random numbers for one connection, stretched from a seed that nobody else knows.
use rand_core::{CryptoRng, Error, RngCore};
use sha2::{Digest, Sha256};

pub struct Rng {
    seed: [u8; 32],
    turn: u64,
}

impl Rng {
    pub fn new(seed: [u8; 32]) -> Self {
        Self { seed, turn: 0 }
    }
}

impl RngCore for Rng {
    fn next_u32(&mut self) -> u32 {
        let mut b = [0; 4];
        self.fill_bytes(&mut b);
        u32::from_le_bytes(b)
    }
    fn next_u64(&mut self) -> u64 {
        let mut b = [0; 8];
        self.fill_bytes(&mut b);
        u64::from_le_bytes(b)
    }
    fn fill_bytes(&mut self, to: &mut [u8]) {
        for part in to.chunks_mut(32) {
            let block = Sha256::new().chain_update(self.seed).chain_update([0]).chain_update(self.turn.to_le_bytes()).finalize();
            part.copy_from_slice(&block[..part.len()]);
            self.turn += 1;
        }
        // what was given out cannot be computed from what is kept
        self.seed = Sha256::new().chain_update(self.seed).chain_update([1]).finalize().into();
    }
    fn try_fill_bytes(&mut self, to: &mut [u8]) -> Result<(), Error> {
        self.fill_bytes(to);
        Ok(())
    }
}
impl CryptoRng for Rng {}
