use sc_hal::{BlockDevice, Error, Storage};

struct Mem(Vec<u8>);
impl BlockDevice for Mem {
    fn read_block(&mut self, lba: u32, buf: &mut [u8; 512]) -> Result<(), Error> {
        let o = lba as usize * 512;
        buf.copy_from_slice(self.0.get(o..o + 512).ok_or(Error::Io)?);
        Ok(())
    }
}

fn pattern(n: usize, seed: u8) -> Vec<u8> {
    (0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

#[test]
fn builder_and_reader_agree() {
    let (a, b) = (pattern(5000, 1), pattern(100, 2));
    let img = mkapp::fatimg::build(&[("counter.app", &a), ("Tiny.APP", &b)]).unwrap();
    let mut fat = sc_fat::Fat::new(Mem(img)).unwrap();

    let mut names = vec![];
    fat.list("/apps", &mut |n, s| names.push((n.to_string(), s))).unwrap();
    names.sort();
    assert_eq!(names, vec![("COUNTER.APP".to_string(), 5000), ("TINY.APP".to_string(), 100)]);

    // whole file, case-insensitive path
    let mut buf = vec![0u8; 5000];
    assert_eq!(fat.read("/Apps/counter.app", 0, &mut buf).unwrap(), 5000);
    assert_eq!(buf, a);
    // unaligned window across sector boundaries
    let mut w = vec![0u8; 700];
    assert_eq!(fat.read("/apps/counter.app", 333, &mut w).unwrap(), 700);
    assert_eq!(w, a[333..1033]);
    // read past EOF is clipped
    let mut t = vec![0u8; 50];
    assert_eq!(fat.read("/apps/tiny.app", 80, &mut t).unwrap(), 20);
    assert_eq!(fat.read("/apps/tiny.app", 100, &mut t).unwrap(), 0);
    assert_eq!(fat.read("/apps/nope.app", 0, &mut t), Err(Error::NotFound));
    assert!(fat.list("/missing", &mut |_, _| {}).is_err());
}

#[test]
fn rejects_non_fat32() {
    assert!(sc_fat::Fat::new(Mem(vec![0u8; 512 * 64])).is_err());
}
