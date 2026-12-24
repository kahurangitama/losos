use sc_lzma::{pack, unpack, unpacked_len, HEADER};

fn packed(data: &[u8], chain: usize) -> Vec<u8> {
    let mut out = vec![0; data.len() * 9 / 8 + 64];
    let n = pack(data, &mut out, &mut vec![0; 4096], &mut vec![0; chain], 32).unwrap();
    out.truncate(n);
    out
}
fn noise(n: usize, mut s: u32, mask: u8) -> Vec<u8> {
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s >> 9) as u8 & mask
        })
        .collect()
}
fn round(data: &[u8]) -> usize {
    let mut n = 0;
    for chain in [100, 4096, 1 << 18] {
        let p = packed(data, chain);
        assert_eq!(unpacked_len(&p), Some(data.len()));
        let mut out = vec![0xaa; data.len()];
        assert_eq!(unpack(&p, &mut out), Some(data.len()));
        assert!(out == data);
        n = p.len();
    }
    n
}

#[test]
fn everything_comes_back() {
    for n in [0, 1, 2, 3, 4, 5, 31, 300] {
        round(&vec![7; n]);
        round(&noise(n, 5, 0xff));
        round(&noise(n, 9, 1));
    }
    assert!(round(&vec![0; 700_000]) < 400);
    round(&vec![0xff; 70_000]);
    assert!(round(&noise(100_000, 1, 0xff)) < 104_000);
    for (seed, mask) in [(2, 1), (3, 3), (4, 0x11), (6, 0x0f)] {
        round(&noise(60_000, seed, mask));
    }
    // repeats from every distance up to the whole window and beyond it
    let block = noise(300_000, 8, 0xff);
    let mut far = block.clone();
    for (i, d) in [1usize, 2, 5, 100, 130, 5000, 70_000, 262_143, 262_144, 262_145, 290_000].iter().enumerate() {
        far.extend_from_within(far.len() - d..far.len() - d + (20 + i).min(*d));
        far.push(i as u8);
    }
    round(&far);
    // records that differ in one field: old distances and single repeated bytes
    let records: Vec<u8> = (0..9000u32).flat_map(|i| [1, 2, (i >> 3) as u8, 4, i as u8, 6, 0, 0, 0, (i % 7) as u8, 9, 9]).collect();
    assert!(round(&records) < records.len() / 4);
    let text = include_bytes!("../src/lib.rs");
    assert!(round(text) < text.len() / 2);
}

#[test]
fn damage_is_noticed_or_harmless() {
    let data = include_bytes!("../src/pack.rs");
    let p = packed(data, 4096);
    let mut out = vec![0; data.len()];
    assert_eq!(unpack(&p, &mut out[1..]), None, "no room");
    assert_eq!(unpack(&p[..p.len() / 2], &mut out), None, "cut");
    assert_eq!(unpack(&p[..HEADER], &mut out), None);
    for i in 0..p.len() {
        let mut bad = p.clone();
        bad[i] ^= 0x41;
        let mut out = vec![0; data.len() + 9];
        let _ = unpack(&bad, &mut out);
        assert!(out[data.len()..].iter().all(|b| *b == 0) || i < HEADER);
    }
    assert_eq!(pack(data, &mut [0; 500], &mut [0; 64], &mut [0; 64], 4), None);
}
