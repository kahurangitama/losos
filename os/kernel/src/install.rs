//! A package somewhere on the card becomes an installed one.
use crate::{ext::Place, Package, System};
use sc_abi::{crc32, install, meta_size, Meta, Version, STR_MAX};
use sc_hal::{card::{folders, APPS}, Display, Keypad, Platform, Storage};

struct About {
    id: [u8; STR_MAX],
    len: usize,
    version: Version,
    kind: i32,
}

impl About {
    fn id(&self) -> &[u8] {
        &self.id[..self.len]
    }
}

fn is_package(name: &str) -> bool {
    !name.starts_with('.') && name.rsplit_once('.').is_some_and(|(_, e)| e.eq_ignore_ascii_case("cvr"))
}

impl<D: Display, K: Keypad, S: Storage, P: Platform> System<D, K, S, P> {
    fn about(&mut self, path: &str) -> Option<About> {
        let (_, meta, _) = self.look_into(Package::File(path)).ok()?;
        let m = Meta::parse(meta.get(..meta_size([meta[0], meta[1]]).ok()? as usize)?).ok()?;
        let mut a = About { id: [0; STR_MAX], len: m.id.len(), version: m.version, kind: m.kind as i32 };
        a.id[..a.len].copy_from_slice(m.id.as_bytes());
        Some(a)
    }

    /// Package `n` of the installed ones.
    fn nth_package(&mut self, n: usize) -> Option<Place> {
        let (mut found, mut i) = (None, 0);
        let _ = self.storage.list(APPS, &mut |name, size| {
            if is_package(name) {
                if i == n {
                    found = Place::new(APPS, name, 0, size);
                }
                i += 1;
            }
        });
        found
    }

    /// Move the package at `path` to the installed ones, and remove an older one of the same id: `SysApi::package_install`.
    pub(crate) fn install(&mut self, path: &str) -> i32 {
        let Some(new) = self.about(path) else { return install::NOT_A_PACKAGE };
        folders(&mut self.storage);
        // of versions left behind there may be several
        let mut old = [None; 4];
        let (mut n, mut found) = (0, 0);
        while let Some(p) = self.nth_package(n) {
            n += 1;
            let Some(a) = self.about(p.path()).filter(|a| a.id() == new.id()) else { continue };
            if a.version >= new.version && a.version.0 != 0 {
                return install::HAVE_NEWER;
            }
            if found < old.len() {
                old[found] = Some(p);
                found += 1;
            }
        }
        // a name of its own: the old package goes only when the new one is in its place
        let mut target = *b"/.losos/apps/00000000.cvr";
        let mut sum = crc32(crc32(0, new.id()), &new.version.0.to_le_bytes());
        loop {
            for (i, c) in target[APPS.len() + 1..][..8].iter_mut().enumerate() {
                *c = b"0123456789ABCDEF"[(sum >> (28 - 4 * i) & 15) as usize];
            }
            let to = core::str::from_utf8(&target).unwrap_or("");
            if self.storage.read(to, 0, &mut [0]).is_err() {
                break;
            }
            sum = sum.wrapping_add(1);
        }
        if self.storage.relocate(path, core::str::from_utf8(&target).unwrap_or("")).is_err() {
            return install::CARD;
        }
        for p in old.iter().flatten() {
            let _ = self.storage.remove(p.path());
        }
        self.packages_changed = true;
        new.kind
    }

    /// Delete every version of the app or extension with this id. False if there is none, or one could not be deleted.
    pub fn uninstall(&mut self, id: &str) -> bool {
        let (mut n, mut any, mut all) = (0, false, true);
        while let Some(p) = self.nth_package(n) {
            if self.about(p.path()).is_some_and(|a| a.id() == id.as_bytes()) {
                any = true;
                if self.storage.remove(p.path()).is_ok() {
                    continue; // the next one has its number now
                }
                all = false;
            }
            n += 1;
        }
        any && all
    }

    /// An app has installed something since the last call.
    pub fn take_installed(&mut self) -> bool {
        core::mem::take(&mut self.packages_changed)
    }
}
