use crate::System;
use sc_abi::{crc32, meta_size, Header, HeaderError, Layout, SysApi};
use sc_hal::{Display, Error, Keypad, Platform, Storage};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum LoadError {
    /// Drawn for a larger display than this one.
    Screen,
    Io,
    Header(HeaderError),
    /// Image + bss larger than the app arena.
    TooBig,
    BadReloc,
    /// The executable is not what was packed.
    Damaged,
    /// Relocations need a 32-bit address space.
    Unsupported,
}

/// Where an app package lies.
#[derive(Clone, Copy)]
pub enum Package<'a> {
    /// A file, by its path.
    File(&'a str),
    /// Part of the firmware.
    Rom(&'static [u8]),
}

impl Package<'_> {
    /// How much of `buf` could be filled from `off` on.
    pub fn read(&self, st: &mut impl Storage, off: u32, buf: &mut [u8]) -> Result<usize, Error> {
        match self {
            Package::File(path) => st.read(path, off, buf),
            Package::Rom(all) => {
                let rest = &all[(off as usize).min(all.len())..];
                let n = rest.len().min(buf.len());
                buf[..n].copy_from_slice(&rest[..n]);
                Ok(n)
            }
        }
    }

    /// Fill all of `buf`.
    pub fn fill(&self, st: &mut impl Storage, off: u32, buf: &mut [u8]) -> bool {
        self.read(st, off, buf) == Ok(buf.len())
    }
}

fn read_exact(st: &mut impl Storage, app: Package, off: u32, buf: &mut [u8]) -> Result<(), LoadError> {
    app.fill(st, off, buf).then_some(()).ok_or(LoadError::Io)
}

/// Code + data of the package to the start of `arena`, which has room for them; what is after them is working memory.
#[inline(never)] // so that its stack is free again while the app runs
fn load(st: &mut impl Storage, platform: &mut impl Platform, app: Package, lay: &Layout, arena: &mut [u8]) -> Result<(), LoadError> {
    let (stored, body) = (lay.stored as usize, lay.body as usize);
    if body == 0 {
        return Ok(()); // a simulator package
    }
    // the hardware wants both on 32 bytes
    let at = arena.len().checked_sub(stored).ok_or(LoadError::TooBig)? & !31;
    let room = body.next_multiple_of(32);
    if room > at {
        return Err(LoadError::TooBig);
    }
    let (out, packed) = arena.split_at_mut(at);
    let (out, packed) = (&mut out[..room], &mut packed[..stored]);
    read_exact(st, app, lay.exec_off, packed)?;
    // software when the hardware is missing, refuses or makes something else of it
    let good = |n: Option<usize>, out: &[u8]| n == Some(body) && lay.crc == crc32(0, &out[..body]);
    if !good(platform.lzma_unpack(packed, out).ok(), out) && !good(sc_lzma::unpack(packed, out), out) {
        return Err(LoadError::Damaged);
    }
    lay.spread(arena);
    Ok(())
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    /// Load `app` into the arena, relocate, and run it to completion. Returns its exit code.
    /// `uri` is the launch intent ("" for a plain menu launch); it is passed NUL-terminated.
    pub fn run_app(&mut self, app: Package, uri: &str) -> Result<i32, LoadError> {
        // 1. Validate everything that can be validated from the file before touching RAM.
        let (hdr, meta, lay) = self.look_into(app)?;
        let about = sc_abi::Meta::parse(&meta[..meta_size([meta[0], meta[1]]).map_err(LoadError::Header)? as usize]).map_err(LoadError::Header)?;
        if about.kind.is_extension() || hdr.is_data() {
            return Err(LoadError::Header(HeaderError::BadFlags)); // nothing to start
        }
        // all apps were drawn for 240x320; on a smaller display only those run that name it
        let (w, h) = (self.display.width(), self.display.height());
        if (w < 240 || h < 320) && !about.screens().any(|s| s == (w, h)) {
            return Err(LoadError::Screen);
        }
        let (requested, language) = (about.permissions, about.language_for(self.language));
        let (mut id, id_len) = ([0; sc_abi::STR_MAX], about.id.len());
        id[..id_len].copy_from_slice(about.id.as_bytes());

        let mem = hdr.mem_size().ok_or(LoadError::TooBig)? as usize;
        if mem > self.arena_bytes() {
            return Err(LoadError::TooBig);
        }

        // 2. Code + data to their places, zero BSS, relocate.
        self.synth = None; // a tone of the phone
        let base = self.arena.as_mut_ptr() as *mut u8;
        self.unpack(app, &lay)?[lay.image_size as usize..mem].fill(0);
        if hdr.reloc_count > 0 {
            self.relocate(app, &hdr, &lay, base)?;
        }
        self.platform.sync_code(base, mem);
        self.app_end = mem.div_ceil(4);

        // 3. Launch URI, NUL-terminated, on the stack: it only needs to outlive the call.
        let mut ub = [0u8; crate::MAX_URI + 1];
        let n = uri.len().min(crate::MAX_URI);
        ub[..n].copy_from_slice(&uri.as_bytes()[..n]);

        self.app_language = language;
        self.app_id = [0; sc_abi::STR_MAX];
        self.app_id[..id_len].copy_from_slice(&id[..id_len]);
        self.app_perms = requested & core::mem::take(&mut self.grants);
        let api = self.make_api();
        // SAFETY: image is loaded, zeroed, relocated and synced. `call_app` takes no `&mut` of
        // `self`; the app re-enters through `api.ctx` only.
        let code = unsafe { P::call_app(base, &hdr, &api as *const SysApi, ub.as_ptr()) };
        self.own_frame();
        self.synth = None;
        self.app_end = self.arena_bytes() / 4;
        // The app may have left audio running: never let a finished app keep the speaker busy.
        if self.app_perms & sc_abi::perm::INTERNET != 0 {
            self.platform.http_stop();
        }
        self.app_perms = 0;
        self.bt.app_cancel(&mut self.platform);
        (self.mic, self.busy_at) = (false, None);
        self.platform.camera_close();
        self.platform.mic_close();
        self.platform.radio_close();
        self.sound_close();
        (self.app_volume, self.app_radio) = (255, 0);
        if let Some(ui) = self.ui {
            (ui.end)();
        }
        Ok(code)
    }

    /// Code and data to the start of the arena, all of which is returned.
    pub(crate) fn unpack(&mut self, app: Package, lay: &Layout) -> Result<&mut [u8], LoadError> {
        self.unpack_at(app, lay, 0)
    }

    /// The same behind the first `words` of the arena, which stay as they are; 32-byte aligned.
    pub(crate) fn unpack_at(&mut self, app: Package, lay: &Layout, words: usize) -> Result<&mut [u8], LoadError> {
        // SAFETY: arena is exclusively owned by `self`; these are all of its bytes.
        let all = unsafe { core::slice::from_raw_parts_mut(self.arena.as_mut_ptr() as *mut u8, self.arena.len() * 4) };
        let all = all.get_mut(words * 4..).ok_or(LoadError::TooBig)?;
        load(&mut self.storage, &mut self.platform, app, lay, all)?;
        Ok(all)
    }

    pub(crate) fn read_exact(&mut self, app: Package, off: u32, buf: &mut [u8]) -> Result<(), LoadError> {
        read_exact(&mut self.storage, app, off, buf)
    }

    /// `base` is where the image is: the arena, or the memory of an extension, both word aligned and larger than the image.
    pub(crate) fn relocate(&mut self, app: Package, hdr: &Header, lay: &Layout, base: *mut u8) -> Result<(), LoadError> {
        let base32 = u32::try_from(base as usize).map_err(|_| LoadError::Unsupported)?;
        let mut done = 0u32;
        let mut chunk = [0u8; 64 * 4];
        while done < hdr.reloc_count {
            let n = (hdr.reloc_count - done).min(64) as usize;
            self.read_exact(app, lay.reloc_off + done * 4, &mut chunk[..n * 4])?;
            for i in 0..n {
                let off = u32::from_le_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap()) as usize;
                if off % 4 != 0 || off + 4 > lay.image_size as usize {
                    return Err(LoadError::BadReloc);
                }
                // SAFETY: bounds checked against image_size <= arena size; 4-aligned; `base` is word-aligned.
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

#[cfg(test)]
mod tests {
    use super::*;

    struct Card(Vec<u8>);
    impl Storage for Card {
        fn list(&mut self, _: &str, _: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
            Ok(())
        }
        fn read(&mut self, _: &str, at: u32, buf: &mut [u8]) -> Result<usize, Error> {
            let d = &self.0[(at as usize).min(self.0.len())..];
            let n = d.len().min(buf.len());
            buf[..n].copy_from_slice(&d[..n]);
            Ok(n)
        }
    }

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Chip {
        Missing,
        Good,
        /// Reports success and leaves something else.
        Wrong,
        Fails,
    }
    struct Board(Chip, usize);
    impl Platform for Board {
        fn millis(&self) -> u32 {
            0
        }
        fn idle(&mut self, _: u32) {}
        fn log(&mut self, _: &str) {}
        unsafe fn call_app(_: *mut u8, _: &Header, _: *const SysApi, _: *const u8) -> i32 {
            0
        }
        fn lzma_unpack(&mut self, packed: &[u8], out: &mut [u8]) -> Result<usize, u32> {
            self.1 += 1;
            assert!(packed.as_ptr() as usize % 32 == 0 && out.as_ptr() as usize % 32 == 0 && out.len() % 32 == 0);
            if self.0 == Chip::Missing {
                return Err(0);
            }
            let n = sc_lzma::unpack(packed, out).ok_or(2u32)?;
            match self.0 {
                Chip::Good => Ok(n),
                Chip::Wrong => {
                    out[n / 2] ^= 1;
                    Ok(n)
                }
                _ => {
                    out.fill(0x55);
                    Err(3)
                }
            }
        }
    }

    #[repr(C, align(32))]
    #[derive(Clone, Copy)]
    struct Line([u8; 32]);
    fn arena(of: &mut Vec<Line>) -> &mut [u8] {
        of.resize(1 << 15, Line([0xAA; 32]));
        // SAFETY: the lines are plain bytes without gaps.
        unsafe { core::slice::from_raw_parts_mut(of.as_mut_ptr() as *mut u8, of.len() * 32) }
    }

    /// The smallest ELF with one executable segment.
    fn elf(image: &[u8]) -> Vec<u8> {
        let mut e = vec![0; 84];
        e[..6].copy_from_slice(b"\x7fELF\x01\x01");
        let mut put = |at: usize, v: u32| e[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0x10, 40 << 16);
        put(0x1c, 52);
        put(0x28, 32 << 16);
        put(0x2c, 1);
        let n = image.len() as u32;
        [1, 84, 0, 0, n, n, 5].iter().enumerate().for_each(|(i, v)| put(52 + i * 4, *v));
        e.extend_from_slice(image);
        e
    }
    fn package(image: &[u8]) -> (Vec<u8>, mkapp::Report) {
        let spec = mkapp::AppSpec { id: "com.x.app".into(), name: "App".into(), ..Default::default() };
        mkapp::elf_app(&spec, &elf(image)).unwrap()
    }
    fn noise(n: usize) -> Vec<u8> {
        let mut s = 9u32;
        std::iter::repeat_with(|| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            ((s >> 9) as u8).max(1)
        })
        .take(n)
        .collect()
    }
    fn layout(p: &[u8]) -> Layout {
        let h = Header::parse(p, p.len() as u32).unwrap();
        let mut card = Card(p.to_vec());
        h.layout(meta_size([p[32], p[33]]).unwrap(), |o, b| card.read("", o, b) == Ok(b.len())).unwrap()
    }
    fn run(p: &[u8], lay: &Layout, chip: Chip, arena: &mut [u8]) -> (Result<(), LoadError>, usize) {
        let mut board = Board(chip, 0);
        (load(&mut Card(p.to_vec()), &mut board, Package::File(""), lay, arena), board.1)
    }

    #[test]
    fn packed_executables_come_back() {
        let mut lines = vec![];
        let arena = arena(&mut lines);
        let (hard, soft) = (noise(10_000), b"the same words again ".repeat(400));
        let gap = |n| vec![0u8; n];
        for (image, holes) in [
            (noise(4000), 0),
            ([&hard[..5000], &gap(300_000), &hard[5000..]].concat(), 1),
            ([&gap(1000)[..], &hard[..5000], &gap(9000), &hard[5000..], &gap(700)].concat(), 3),
            (soft.clone(), 0),
            ([&soft[..], &gap(400_000), &soft, &gap(600)].concat(), 2),
            // more runs than the table holds: the longest are left out, LZMA takes the rest
            ((0..40).flat_map(|i| [&hard[..100], &gap(300 + i * 8)[..]].concat()).collect(), 32),
        ] {
            let mut image = image;
            image.resize(image.len().next_multiple_of(4), 7);
            let (p, r) = package(&image);
            assert_eq!(r.holes, holes, "{} of {}", r.stored, image.len());
            // noise does not get smaller
            assert!(p.len() < image.len() + image.len() / 50 + 200);
            let lay = layout(&p);
            for chip in [Chip::Good, Chip::Missing, Chip::Wrong, Chip::Fails] {
                arena.fill(0xAA);
                assert_eq!(run(&p, &lay, chip, arena), (Ok(()), 1), "{chip:?}");
                assert!(arena[..image.len()] == image[..]);
            }
            // damage is seen by the checksum
            for at in [0, 5, lay.stored / 2, lay.stored - 9] {
                let mut bad = p.clone();
                bad[(lay.exec_off + at) as usize] ^= 4;
                assert_eq!(run(&bad, &lay, Chip::Good, arena).0, Err(LoadError::Damaged), "{at}");
            }
            let mut bad = p.clone();
            bad.truncate((lay.exec_off + lay.stored - 1) as usize);
            assert_eq!(run(&bad, &lay, Chip::Good, arena).0, Err(LoadError::Io));
        }
    }

    #[test]
    fn no_room_to_unpack_is_an_error() {
        let image = b"the same words again ".repeat(400);
        let (p, r) = package(&image);
        let lay = layout(&p);
        let mut lines = vec![];
        let arena = arena(&mut lines);
        let room = image.len().next_multiple_of(32);
        assert!(image.len() % 4 == 0);
        assert_eq!(run(&p, &lay, Chip::Good, &mut arena[..room]).0, Err(LoadError::TooBig));
        assert_eq!(run(&p, &lay, Chip::Good, &mut arena[..room + (r.stored as usize).next_multiple_of(32)]).0, Ok(()));
    }
}
