use crate::System;
use sc_abi::{AppHeader, HeaderError, SysApi, FLAG_SIM_NATIVE, HEADER_SIZE};
use sc_hal::{Display, Keypad, Platform, Storage};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LoadError {
    Io,
    Header(HeaderError),
    /// Image + bss larger than the app arena.
    TooBig,
    BadReloc,
    /// Relocations need a 32-bit address space.
    Unsupported,
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// Load `path` into the arena, relocate, and run it to completion. Returns its exit code.
    pub fn run_app(&mut self, path: &str) -> Result<i32, LoadError> {
        let mut hb = [0u8; HEADER_SIZE];
        self.read_exact(path, 0, &mut hb)?;
        let hdr = AppHeader::parse(&hb).map_err(LoadError::Header)?;
        let mem = hdr.mem_size as usize;
        if mem > self.arena_bytes() {
            return Err(LoadError::TooBig);
        }
        let base = self.arena.as_mut_ptr() as *mut u8;
        // SAFETY: arena is exclusively owned by `self`; `mem` was bounds-checked above.
        let mem_slice = unsafe { core::slice::from_raw_parts_mut(base, mem) };
        let img = hdr.image_size as usize;
        self.read_exact_into(path, HEADER_SIZE as u32, img, mem_slice)?;
        mem_slice[img..].fill(0);

        if hdr.reloc_count > 0 {
            self.relocate(path, &hdr, base)?;
        }
        self.platform.sync_code(base, mem);

        let api = self.make_api();
        // SAFETY: image is loaded, zeroed, relocated and synced. `call_app` takes no `&mut` of
        // `self`; the app re-enters through `api.ctx` only.
        let _ = FLAG_SIM_NATIVE; // sim platforms interpret this flag in their own `call_app`
        Ok(unsafe { P::call_app(base, &hdr, &api as *const SysApi) })
    }

    fn read_exact(&mut self, path: &str, off: u32, buf: &mut [u8]) -> Result<(), LoadError> {
        match self.storage.read(path, off, buf) {
            Ok(n) if n == buf.len() => Ok(()),
            _ => Err(LoadError::Io),
        }
    }

    fn read_exact_into(&mut self, path: &str, off: u32, len: usize, dst: &mut [u8]) -> Result<(), LoadError> {
        self.read_exact(path, off, &mut dst[..len])
    }

    fn relocate(&mut self, path: &str, hdr: &AppHeader, base: *mut u8) -> Result<(), LoadError> {
        let base32 = u32::try_from(base as usize).map_err(|_| LoadError::Unsupported)?;
        let table = HEADER_SIZE as u32 + hdr.image_size;
        let mut done = 0u32;
        let mut chunk = [0u8; 64 * 4];
        while done < hdr.reloc_count {
            let n = (hdr.reloc_count - done).min(64) as usize;
            self.read_exact(path, table + done * 4, &mut chunk[..n * 4])?;
            for i in 0..n {
                let off = u32::from_le_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
                if off % 4 != 0 || off + 4 > hdr.image_size as usize {
                    return Err(LoadError::BadReloc);
                }
                // SAFETY: bounds checked against image_size <= arena size; 4-aligned; arena is word-aligned.
                unsafe {
                    let p = base.add(off) as *mut u32;
                    p.write(p.read().wrapping_add(base32));
                }
            }
            done += n as u32;
        }
        Ok(())
    }
}
