use crate::System;
use sc_abi::{meta_size, Header, HeaderError, Layout, SysApi, HEADER_SIZE, META_MAX};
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
    /// `uri` is the launch intent ("" for a plain menu launch); it is passed NUL-terminated.
    pub fn run_app(&mut self, path: &str, uri: &str) -> Result<i32, LoadError> {
        // 1. Validate everything that can be validated from the file before touching RAM.
        let mut hb = [0u8; HEADER_SIZE];
        self.read_exact(path, 0, &mut hb)?;
        let total = u32::from_le_bytes([hb[8], hb[9], hb[10], hb[11]]);
        // `total_size` must equal the real file length: the byte before the end exists, the one after does not.
        let mut probe = [0u8; 1];
        if total == 0
            || self.storage.read(path, total - 1, &mut probe) != Ok(1)
            || self.storage.read(path, total, &mut probe) != Ok(0)
        {
            return Err(LoadError::Header(HeaderError::BadLayout));
        }
        let hdr = Header::parse(&hb, total).map_err(LoadError::Header)?;
        let mut mb = [0u8; 2];
        self.read_exact(path, HEADER_SIZE as u32, &mut mb)?;
        let msize = meta_size(mb).map_err(LoadError::Header)?;
        let mut meta = [0u8; META_MAX];
        self.read_exact(path, HEADER_SIZE as u32, &mut meta[..msize as usize])?;
        let requested = sc_abi::Meta::parse(&meta[..msize as usize]).map_err(LoadError::Header)?.permissions;
        let lay = hdr.layout(msize).map_err(LoadError::Header)?;

        let mem = hdr.mem_size().ok_or(LoadError::TooBig)? as usize;
        if mem > self.arena_bytes() {
            return Err(LoadError::TooBig);
        }

        // 2. Copy code + data, zero BSS, relocate.
        let base = self.arena.as_mut_ptr() as *mut u8;
        // SAFETY: arena is exclusively owned by `self`; `mem` was bounds-checked above.
        let mem_slice = unsafe { core::slice::from_raw_parts_mut(base, mem) };
        let img = lay.image_size as usize;
        self.read_exact(path, lay.exec_off, &mut mem_slice[..img])?;
        mem_slice[img..].fill(0);
        if hdr.reloc_count > 0 {
            self.relocate(path, &hdr, &lay, base)?;
        }
        self.platform.sync_code(base, mem);
        self.app_end = mem.div_ceil(4);

        // 3. Launch URI, NUL-terminated, on the stack: it only needs to outlive the call.
        let mut ub = [0u8; crate::MAX_URI + 1];
        let n = uri.len().min(crate::MAX_URI);
        ub[..n].copy_from_slice(&uri.as_bytes()[..n]);

        self.app_perms = requested & core::mem::take(&mut self.grants);
        let api = self.make_api();
        // SAFETY: image is loaded, zeroed, relocated and synced. `call_app` takes no `&mut` of
        // `self`; the app re-enters through `api.ctx` only.
        let code = unsafe { P::call_app(base, &hdr, &api as *const SysApi, ub.as_ptr()) };
        self.own_frame();
        self.app_end = self.arena_bytes() / 4;
        // The app may have left audio running: never let a finished app keep the speaker busy.
        self.app_perms = 0;
        if core::mem::take(&mut self.bt_len) != 0 {
            self.platform.bt_send_cancel();
        }
        self.platform.camera_close();
        self.platform.mic_close();
        self.platform.radio_close();
        self.platform.audio_close();
        (self.app_volume, self.app_radio) = (255, 0);
        if let Some(ui) = self.ui {
            (ui.end)();
        }
        Ok(code)
    }

    fn read_exact(&mut self, path: &str, off: u32, buf: &mut [u8]) -> Result<(), LoadError> {
        match self.storage.read(path, off, buf) {
            Ok(n) if n == buf.len() => Ok(()),
            _ => Err(LoadError::Io),
        }
    }

    fn relocate(&mut self, path: &str, hdr: &Header, lay: &Layout, base: *mut u8) -> Result<(), LoadError> {
        let base32 = u32::try_from(base as usize).map_err(|_| LoadError::Unsupported)?;
        let mut done = 0u32;
        let mut chunk = [0u8; 64 * 4];
        while done < hdr.reloc_count {
            let n = (hdr.reloc_count - done).min(64) as usize;
            self.read_exact(path, lay.reloc_off + done * 4, &mut chunk[..n * 4])?;
            for i in 0..n {
                let off = u32::from_le_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
                if off % 4 != 0 || off + 4 > lay.image_size as usize {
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
