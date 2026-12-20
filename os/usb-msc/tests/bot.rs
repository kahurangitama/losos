use sc_usb_msc::*;

struct Ram(Vec<u8>, bool);
impl BlockStore for Ram {
    fn block_count(&self) -> u32 {
        (self.0.len() / BLOCK) as u32
    }
    fn read_block(&mut self, lba: u32, b: &mut [u8; BLOCK]) -> bool {
        b.copy_from_slice(&self.0[lba as usize * BLOCK..][..BLOCK]);
        true
    }
    fn write_block(&mut self, lba: u32, b: &[u8; BLOCK]) -> bool {
        self.0[lba as usize * BLOCK..][..BLOCK].copy_from_slice(b);
        true
    }
    fn writable(&self) -> bool {
        self.1
    }
}

fn cbw(tag: u32, len: u32, dir_in: bool, cb: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&0x4342_5355u32.to_le_bytes());
    v.extend_from_slice(&tag.to_le_bytes());
    v.extend_from_slice(&len.to_le_bytes());
    v.push(if dir_in { 0x80 } else { 0 });
    v.push(0);
    v.push(cb.len() as u8);
    let mut c = [0u8; 16];
    c[..cb.len()].copy_from_slice(cb);
    v.extend_from_slice(&c);
    v
}

/// Drain IN packets until the CSW; returns (data, csw).
fn drain(m: &mut Msc, s: &mut Ram) -> (Vec<u8>, Vec<u8>) {
    let mut data = Vec::new();
    loop {
        let mut p = [0u8; PKT];
        let n = m.next_in(s, &mut p).expect("device stalled");
        if n == 13 && &p[..4] == b"USBS" {
            return (data, p[..13].to_vec());
        }
        assert!(n <= PKT);
        data.extend_from_slice(&p[..n]);
    }
}

#[test]
fn control_descriptors() {
    let mut m = Msc::new(0x83, 0x02);
    assert!(matches!(m.control([0x80, 6, 0, 1, 0, 0, 64, 0]), Control::Data(d) if d.len() == 18 && d[1] == 1));
    assert!(matches!(m.control([0x80, 6, 0, 1, 0, 0, 8, 0]), Control::Data(d) if d.len() == 8));
    assert!(matches!(m.control([0x80, 6, 0, 2, 0, 0, 255, 0]), Control::Data(d) if d.len() == 32 && d[2] == 32));
    assert_eq!(m.control([0x80, 6, 0, 3, 0, 0, 255, 0]), Control::Stall);
    assert_eq!(m.control([0x00, 9, 1, 0, 0, 0, 0, 0]), Control::Ack);
    assert!(m.configured);
    assert!(matches!(m.control([0xa1, 0xfe, 0, 0, 0, 0, 1, 0]), Control::Data([0])));
}

#[test]
fn inquiry_capacity_and_read() {
    let mut s = Ram((0..16 * BLOCK).map(|i| (i / BLOCK) as u8 ^ (i as u8)).collect(), true);
    let mut m = Msc::new(0x83, 0x02);
    m.on_out(&mut s, &cbw(1, 36, true, &[0x12, 0, 0, 0, 36, 0]));
    let (d, csw) = drain(&mut m, &mut s);
    assert_eq!(d.len(), 36);
    assert_eq!(&d[8..15], b"SC6531E");
    assert_eq!(csw[8..12], [0, 0, 0, 0]);
    assert_eq!(csw[12], 0);

    m.on_out(&mut s, &cbw(2, 8, true, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    let (d, _) = drain(&mut m, &mut s);
    assert_eq!(d, [0, 0, 0, 15, 0, 0, 2, 0]);

    // READ(10) lba 3, 2 blocks
    m.on_out(&mut s, &cbw(3, 1024, true, &[0x28, 0, 0, 0, 0, 3, 0, 0, 2, 0]));
    let (d, csw) = drain(&mut m, &mut s);
    assert_eq!(d, s.0[3 * BLOCK..5 * BLOCK]);
    assert_eq!(csw[12], 0);
    assert!(!m.busy());
}

#[test]
fn write_then_read_back() {
    let mut s = Ram(vec![0; 8 * BLOCK], true);
    let mut m = Msc::new(0x83, 0x02);
    let payload: Vec<u8> = (0..2 * BLOCK).map(|i| (i * 7) as u8).collect();
    m.on_out(&mut s, &cbw(9, 1024, false, &[0x2a, 0, 0, 0, 0, 1, 0, 0, 2, 0]));
    for ch in payload.chunks(PKT) {
        m.on_out(&mut s, ch);
    }
    let (d, csw) = drain(&mut m, &mut s);
    assert!(d.is_empty());
    assert_eq!(csw[12], 0);
    assert_eq!(&s.0[BLOCK..3 * BLOCK], &payload[..]);
    assert!(s.0[..BLOCK].iter().all(|&b| b == 0));
}

#[test]
fn errors_report_sense() {
    let mut s = Ram(vec![0; 4 * BLOCK], true);
    let mut m = Msc::new(0x83, 0x02);
    // out of range read
    m.on_out(&mut s, &cbw(1, 512, true, &[0x28, 0, 0, 0, 0, 9, 0, 0, 1, 0]));
    let (_, csw) = drain(&mut m, &mut s);
    assert_eq!(csw[12], 1);
    m.on_out(&mut s, &cbw(2, 18, true, &[0x03, 0, 0, 0, 18, 0]));
    let (d, csw) = drain(&mut m, &mut s);
    assert_eq!((d[2], d[12]), (5, 0x21));
    assert_eq!(csw[12], 0);
    // unknown opcode
    m.on_out(&mut s, &cbw(3, 0, false, &[0xee, 0, 0, 0, 0, 0]));
    let (_, csw) = drain(&mut m, &mut s);
    assert_eq!(csw[12], 1);
    // write-protected store
    let mut ro = Ram(vec![0; 4 * BLOCK], false);
    m.on_out(&mut ro, &cbw(4, 512, false, &[0x2a, 0, 0, 0, 0, 0, 0, 0, 1, 0]));
    for ch in [0xaau8; 512].chunks(PKT) {
        m.on_out(&mut ro, ch);
    }
    let (_, csw) = drain(&mut m, &mut ro);
    assert_eq!(csw[12], 1);
    assert!(ro.0.iter().all(|&b| b == 0));
}

#[test]
fn eject_marks_the_session_done() {
    let mut m = Msc::new(0x83, 0x02);
    let mut s = Ram(vec![0; BLOCK * 8], true);
    // START STOP UNIT with Start = 1 (load) is not an eject
    m.on_out(&mut s, &cbw(1, 0, false, &[0x1b, 0, 0, 0, 1, 0]));
    let (_, csw) = drain(&mut m, &mut s);
    assert_eq!(csw[12], 0);
    assert!(!m.ejected);
    m.on_out(&mut s, &cbw(2, 0, false, &[0x1b, 0, 0, 0, 2, 0]));
    assert!(m.ejected && m.busy(), "the CSW is still owed");
    let (_, csw) = drain(&mut m, &mut s);
    assert_eq!(csw[12], 0);
    assert!(!m.busy());
}
