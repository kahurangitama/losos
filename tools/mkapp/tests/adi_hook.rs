//! The ADI capture-hook patcher must refuse anything but the exact stock bytes and the free gap.
use mkapp::flash::{patch_adi_hook, ADI_WRITE, GAP};

fn dump() -> Vec<u8> {
    let mut d = vec![0xffu8; 4 << 20];
    d[ADI_WRITE..ADI_WRITE + 10].copy_from_slice(&[0xf8, 0xb5, 0x06, 0x00, 0x0f, 0x00, 0x0b, 0xf0, 0x4b, 0xfc]);
    d[0x10000] = 0x12; // unrelated data must survive
    d
}

#[test]
fn patches_only_the_ten_bytes_and_the_gap() {
    let fw = vec![0xaa; 64];
    let o = patch_adi_hook(&dump(), &fw, GAP.0, GAP.0 + 0x20).unwrap();
    let orig = dump();
    let changed: Vec<usize> = (0..o.len()).filter(|&i| o[i] != orig[i]).collect();
    assert!(changed.iter().all(|&i| (ADI_WRITE..ADI_WRITE + 10).contains(&i) || (GAP.0..GAP.0 + 64).contains(&i)));
    assert_eq!(&o[ADI_WRITE..ADI_WRITE + 4], &[0x01, 0x4b, 0x18, 0x47]); // ldr r3,[pc,#4]; bx r3
    assert_eq!(&o[ADI_WRITE + 6..ADI_WRITE + 10], &((GAP.0 as u32 + 0x20) | 1).to_le_bytes());
    assert_eq!(o[0x10000], 0x12);
}

#[test]
fn refuses_foreign_dumps_wrong_places_and_dirty_gap() {
    let fw = vec![0xaa; 64];
    let mut bad = dump();
    bad[ADI_WRITE] ^= 1;
    assert!(patch_adi_hook(&bad, &fw, GAP.0, GAP.0).is_err());
    assert!(patch_adi_hook(&dump(), &fw, 0x100000, 0x100000).is_err()); // would overwrite the vendor user image
    assert!(patch_adi_hook(&dump(), &vec![0; (GAP.1 - GAP.0) + 4], GAP.0, GAP.0).is_err()); // too big
    let mut dirty = dump();
    dirty[GAP.0 + 8] = 0;
    assert!(patch_adi_hook(&dirty, &fw, GAP.0, GAP.0).is_err());
    assert!(patch_adi_hook(&dump(), &fw, GAP.0, GAP.0 + 1000).is_err()); // stub outside the image
}
