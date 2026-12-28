use mkapp::{pinmap, plan};

fn table(pairs: &[(u32, u32)], junk_before: usize) -> Vec<u8> {
    let mut d = vec![0xAAu8; junk_before];
    for &(a, v) in pairs {
        d.extend(a.to_le_bytes());
        d.extend(v.to_le_bytes());
    }
    d.extend([0xff; 8]);
    d.extend([0x55; 16]);
    d
}

#[test]
fn pinmap_found_and_rendered() {
    let mut pairs: Vec<(u32, u32)> = vec![(0x8c00_0004, 0x43)];
    for i in 0..40u32 {
        pairs.push((0x8c00_0020 + i * 4, 0x2001));
    }
    pairs.push((0x8200_1104, 0x100));
    let d = table(&pairs, 64);
    let t = pinmap::extract(&d).unwrap();
    assert_eq!(t, pairs);
    let src = pinmap::to_rust(&t);
    assert!(src.contains("PINMAP: [(u32, u32); 42]") && src.contains("0x8c000004"));
}

#[test]
fn pinmap_missing_is_an_error() {
    assert!(pinmap::extract(&[0u8; 4096]).is_err());
}

#[test]
fn diff_ranges_merge_adjacent_sectors() {
    let a = vec![0u8; 0x10000];
    let mut b = a.clone();
    b[0x1000] = 1;
    b[0x2fff] = 1; // sectors 1 and 2 -> one merged range
    b[0x8000] = 1;
    assert_eq!(plan::diff_ranges(&a, &b).unwrap(), vec![(0x1000, 0x3000), (0x8000, 0x9000)]);
    assert!(plan::diff_ranges(&a, &b[..0x8000]).is_err());
}

#[test]
fn flash_hook_is_a_direct_branch_after_hardware_init() {
    use mkapp::flash::{patch, HOOK};
    let mut stock = vec![0xffu8; 4 << 20];
    stock[HOOK..HOOK + 4].copy_from_slice(&[0x52, 0xbe, 0xfd, 0xea]); // b 0x564
    let out = patch(&stock, &[1, 2, 3, 4], 0x100000).unwrap();
    let insn = u32::from_le_bytes(out[HOOK..HOOK + 4].try_into().unwrap());
    assert_eq!(insn >> 24, 0xea); // b, always
    let off = ((insn & 0xff_ffff) << 8) as i32 >> 6; // sign-extended word offset * 4
    assert_eq!((HOOK as i32 + 8 + off) as usize, 0x100000);
    assert_eq!(&out[0x100000..0x100004], &[1, 2, 3, 4]);
    assert_eq!(out.iter().zip(&stock).filter(|(a, b)| a != b).count() <= 8, true); // hook word + firmware only
    stock[HOOK] = 0;
    assert!(patch(&stock, &[0], 0x100000).is_err());
}

#[test]
fn own_start_replaces_the_reset_handler_only() {
    use mkapp::flash::{patch, HOOK, RESET};
    let mut stock = vec![0xffu8; 4 << 20];
    stock[HOOK..HOOK + 4].copy_from_slice(&[0x52, 0xbe, 0xfd, 0xea]);
    stock[RESET..RESET + 4].copy_from_slice(&[0x60, 0xc1, 0x1f, 0xe5]); // ldr ip, [pc, #-352]
    let fw = |boot: u32| {
        let mut fw = [0u8; 0x40];
        fw[0x24..0x28].copy_from_slice(b"BOOT");
        fw[0x28..0x2c].copy_from_slice(&boot.to_le_bytes());
        fw
    };
    let (vendor, own) = (patch(&stock, &fw(0), 0x100000).unwrap(), patch(&stock, &fw(0x100030), 0x100000).unwrap());
    assert_eq!(vendor[RESET..RESET + 4], stock[RESET..RESET + 4]);
    let insn = u32::from_le_bytes(own[RESET..RESET + 4].try_into().unwrap());
    assert_eq!(insn >> 24, 0xea);
    assert_eq!(RESET + 8 + (insn as usize & 0xff_ffff) * 4, 0x100030);
    assert!((0..own.len()).all(|i| own[i] == vendor[i] || (RESET..RESET + 4).contains(&i) || (0x100028..0x10002c).contains(&i)));
    for bad in [0xffffc, 0x100032, 0x100040] {
        assert!(patch(&stock, &fw(bad), 0x100000).is_err(), "{bad:#x}");
    }
    stock[RESET] = 0;
    assert!(patch(&stock, &fw(0x100030), 0x100000).is_err());
}

#[test]
fn a_flash_of_our_own_needs_nothing_of_the_vendor() {
    use mkapp::flash::standalone;
    let mut dump: Vec<u8> = (0..4usize << 20).map(|i| (i / 7) as u8).collect();
    dump[0x20..0x24].copy_from_slice(&0x3635_3632u32.to_le_bytes());
    let mut fw = vec![0x55u8; 0x2000];
    fw[0x24..0x28].copy_from_slice(b"BOOT");
    fw[0x28..0x2c].copy_from_slice(&0x10_0100u32.to_le_bytes());
    let o = standalone(&dump, &fw, 0x10_0000).unwrap();
    let word = |a: usize| u32::from_le_bytes(o[a..a + 4].try_into().unwrap());
    assert_eq!((word(0) >> 24, 8 + (word(0) & 0xff_ffff) * 4, word(0x20)), (0xea, 0x10_0100, 0x3635_3632));
    assert!(o[0x1000..0x10_0000] == dump[0x1000..0x10_0000] && o[0x10_2000..] == dump[0x10_2000..] && o[0x10_0000..0x10_2000] == fw);
    assert!(standalone(&dump, &fw, 0x10_0004).is_err());
    fw[0x28..0x2c].fill(0);
    assert!(standalone(&dump, &fw, 0x10_0000).is_err(), "a firmware that wants the vendor's start");
    dump[0x20] = 0;
    assert!(standalone(&dump, &fw, 0x10_0000).is_err());
}
