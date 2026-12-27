//! The app store without its screens (`docs/STORE.md`): the list of apps, a download that can be continued, the check of the
//! signature and the installation. Works on any `Storage` and any `Platform` that can fetch a URL.
#![cfg_attr(not(test), no_std)]

mod job;
mod list;
mod media;

pub use job::{clean, verify, Job, Problem, Step};
pub use list::{Entry, List, LIST_MAX, MAX_APPS, MAX_SHOTS};
pub use media::{Media, THUMB};

use sha2::{Digest, Sha256};

/// Where the apps come from and whose signature they must carry (any of the keys).
#[derive(Clone, Copy)]
pub struct Source {
    /// Ends with `/`.
    pub url: &'static str,
    pub keys: &'static [[u8; 32]],
}

/// The keys of the public store: the one in use and the spare one.
pub const KEYS: [[u8; 32]; 2] = [*include_bytes!("../keys/main.pub"), *include_bytes!("../keys/spare.pub")];

/// The hash that is signed. The prefix keeps a signature of an app from being valid for anything else.
pub fn hasher() -> Sha256 {
    Sha256::new_with_prefix(b"caviar app 1\0")
}

/// Text put together in place; what does not fit is an error of the caller.
pub struct Line<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Line<N> {
    pub fn new(args: core::fmt::Arguments) -> Self {
        let mut s = Self { buf: [0; N], len: 0 };
        let fits = core::fmt::Write::write_fmt(&mut s, args).is_ok();
        debug_assert!(fits);
        s
    }
}

impl<const N: usize> core::ops::Deref for Line<N> {
    type Target = str;
    fn deref(&self) -> &str {
        // only whole `&str`s were added
        core::str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }
}

impl<const N: usize> core::fmt::Write for Line<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let to = self.buf.get_mut(self.len..self.len + s.len()).ok_or(core::fmt::Error)?;
        to.copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}
