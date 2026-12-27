//! A second volume shown as a folder in the root of the first.
use sc_hal::{Error, Storage};

pub struct Mounted<A, B> {
    main: A,
    name: &'static str,
    extra: Option<B>,
}

impl<A, B> Mounted<A, B> {
    /// Show `extra`, if there is one, as `/<name>`.
    pub fn new(main: A, name: &'static str, extra: Option<B>) -> Self {
        Mounted { main, name, extra }
    }

    /// The path inside the extra volume, if `path` points into it.
    fn inner<'p>(&self, path: &'p str) -> Option<&'p str> {
        self.extra.as_ref()?;
        let p = path.trim_start_matches('/');
        let head = p.split('/').next()?;
        head.eq_ignore_ascii_case(self.name).then(|| &p[head.len()..])
    }
}

fn is_root(path: &str) -> bool {
    path.bytes().all(|b| b == b'/')
}

impl<A: Storage, B: Storage> Storage for Mounted<A, B> {
    fn list(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        match (self.inner(dir), &mut self.extra) {
            (Some(p), Some(e)) => e.list(p, f),
            _ => self.main.list(dir, f),
        }
    }
    fn list_marked(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, u32)) -> Result<(), Error> {
        match (self.inner(dir), &mut self.extra) {
            (Some(p), Some(e)) => e.list_marked(p, f),
            _ => self.main.list_marked(dir, f),
        }
    }
    fn list_ex(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        match (self.inner(dir), &mut self.extra) {
            (Some(p), Some(e)) => e.list_ex(p, f),
            (_, e) => {
                // without a card the root still shows the phone memory
                let r = self.main.list_ex(dir, f);
                if e.is_some() && is_root(dir) {
                    f(self.name, 0, true);
                    return Ok(());
                }
                r
            }
        }
    }
    fn list_long(&mut self, dir: &str, f: &mut dyn FnMut(&str, u32, bool)) -> Result<(), Error> {
        match (self.inner(dir), &mut self.extra) {
            (Some(p), Some(e)) => e.list_long(p, f),
            (_, e) => {
                let r = self.main.list_long(dir, f);
                if e.is_some() && is_root(dir) {
                    f(self.name, 0, true);
                    return Ok(());
                }
                r
            }
        }
    }
    fn read(&mut self, path: &str, offset: u32, buf: &mut [u8]) -> Result<usize, Error> {
        match (self.inner(path), &mut self.extra) {
            (Some(p), Some(e)) => e.read(p, offset, buf),
            _ => self.main.read(path, offset, buf),
        }
    }
    fn raw_device(&mut self) -> Option<&mut dyn sc_hal::BlockDevice> {
        self.main.raw_device()
    }
    fn remount(&mut self) {
        self.main.remount();
        if let Some(e) = &mut self.extra {
            e.remount();
        }
    }
    fn card_missing(&self) -> bool {
        self.main.card_missing()
    }
    fn retry_mount(&mut self) -> bool {
        self.main.retry_mount()
    }
    fn space(&mut self, path: &str) -> Option<(u32, Option<u32>)> {
        match (self.inner(path), &mut self.extra) {
            (Some(p), Some(e)) => e.space(p),
            _ => self.main.space(path),
        }
    }
    // The extra volume is read-only: writes go to the main one, and inside the extra one they are refused.
    fn write_file_parts(&mut self, path: &str, head: &[u8], data: &[u8]) -> Result<(), Error> {
        match self.inner(path) {
            Some(_) => Err(Error::Unsupported),
            None => self.main.write_file_parts(path, head, data),
        }
    }
    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        match self.inner(path) {
            Some(_) => Err(Error::Unsupported),
            None => self.main.write_file(path, data),
        }
    }
    fn append(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        match self.inner(path) {
            Some(_) => Err(Error::Unsupported),
            None => self.main.append(path, data),
        }
    }
    fn patch(&mut self, path: &str, offset: u32, data: &[u8]) -> Result<(), Error> {
        match self.inner(path) {
            Some(_) => Err(Error::Unsupported),
            None => self.main.patch(path, offset, data),
        }
    }
    fn rename(&mut self, path: &str, name: &str) -> Result<(), Error> {
        match self.inner(path) {
            Some(_) => Err(Error::Unsupported),
            None => self.main.rename(path, name),
        }
    }
    fn relocate(&mut self, path: &str, to: &str) -> Result<(), Error> {
        match self.inner(path).or(self.inner(to)) {
            Some(_) => Err(Error::Unsupported),
            None => self.main.relocate(path, to),
        }
    }
    fn remove(&mut self, path: &str) -> Result<(), Error> {
        match self.inner(path) {
            Some(_) => Err(Error::Unsupported),
            None => self.main.remove(path),
        }
    }
    fn mkdir(&mut self, path: &str) -> Result<(), Error> {
        match self.inner(path) {
            Some(_) => Err(Error::Unsupported),
            None => self.main.mkdir(path),
        }
    }
}
