//! A FAT volume on a card that may be missing: the phone works without it and picks it up later.
use crate::Fat;
use sc_hal::{BlockDevice, Error, Storage};

/// How soon a failed mount may be tried again: looking for an absent card takes about a second.
const RETRY_GAP_MS: u32 = 20_000;

pub struct Removable<D: BlockDevice> {
    fat: Option<Fat<D>>,
    make: fn() -> D,
    clock: fn() -> u32,
    last_try: u32,
}

impl<D: BlockDevice> Removable<D> {
    /// Try to mount the card now (`make` brings the card interface up; `clock` is milliseconds).
    pub fn new(make: fn() -> D, clock: fn() -> u32) -> Self {
        let mut r = Removable { fat: None, make, clock, last_try: 0 };
        r.mount();
        r
    }

    fn mount(&mut self) -> bool {
        self.last_try = (self.clock)();
        self.fat = Fat::new((self.make)()).ok();
        self.fat.is_some()
    }

    pub fn present(&self) -> bool {
        self.fat.is_some()
    }
}

/// Run `$op` on the mounted volume, or fail like a missing folder.
macro_rules! on_card {
    ($self:ident, $f:ident => $op:expr) => {
        match &mut $self.fat {
            Some($f) => $op,
            None => Err(Error::NotFound),
        }
    };
}

impl<D: BlockDevice> Storage for Removable<D> {
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        on_card!(self, v => v.list(dir, f))
    }
    fn list_marked(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, u32)) -> Result<(), Error> {
        on_card!(self, v => v.list_marked(dir, f))
    }
    fn list_ex(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        on_card!(self, v => v.list_ex(dir, f))
    }
    fn list_long(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        on_card!(self, v => v.list_long(dir, f))
    }
    fn read(&mut self, path: &str, offset: u32, buf: &mut [u8]) -> Result<usize, Error> {
        on_card!(self, v => v.read(path, offset, buf))
    }
    fn space(&mut self, path: &str) -> Option<(u32, Option<u32>)> {
        self.fat.as_mut()?.space(path)
    }
    fn write_file_parts(&mut self, path: &str, head: &[u8], data: &[u8]) -> Result<(), Error> {
        on_card!(self, v => v.write_file_parts(path, head, data))
    }
    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        on_card!(self, v => v.write_file(path, data))
    }
    fn append(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        on_card!(self, v => v.append(path, data))
    }
    fn patch(&mut self, path: &str, offset: u32, data: &[u8]) -> Result<(), Error> {
        on_card!(self, v => v.patch(path, offset, data))
    }
    fn rename(&mut self, path: &str, name: &str) -> Result<(), Error> {
        on_card!(self, v => v.rename(path, name))
    }
    fn relocate(&mut self, path: &str, to: &str) -> Result<(), Error> {
        on_card!(self, v => v.relocate(path, to))
    }
    fn remove(&mut self, path: &str) -> Result<(), Error> {
        on_card!(self, v => v.remove(path))
    }
    fn mkdir(&mut self, path: &str) -> Result<(), Error> {
        on_card!(self, v => v.mkdir(path))
    }
    fn raw_device(&mut self) -> Option<&mut dyn BlockDevice> {
        self.fat.as_mut()?.raw_device()
    }
    fn remount(&mut self) {
        match &mut self.fat {
            Some(v) => v.remount(),
            None => {
                self.mount();
            }
        }
    }
    fn card_missing(&self) -> bool {
        self.fat.is_none()
    }
    fn retry_mount(&mut self) -> bool {
        if self.fat.is_some() || (self.clock)().wrapping_sub(self.last_try) < RETRY_GAP_MS {
            return false;
        }
        self.mount()
    }
}
