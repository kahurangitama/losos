use sc_bluetooth::opp::{fcs, Offer, Opp, Sink};

#[derive(Default)]
struct Mem {
    name: Vec<u8>,
    data: Vec<u8>,
    done: Option<bool>,
    ask: bool,
}
impl Sink for Mem {
    fn begin(&mut self, name: &[u8], _: Option<u32>) -> Offer {
        self.name = name.to_vec();
        if self.ask { Offer::Ask } else { Offer::Accept }
    }
    fn data(&mut self, b: &[u8]) -> bool {
        self.data.extend_from_slice(b);
        true
    }
    fn end(&mut self, ok: bool) {
        self.done = Some(ok);
    }
}

fn drain(o: &mut Opp) -> Vec<(u16, Vec<u8>)> {
    let mut v = vec![];
    let mut b = [0u8; 300];
    while let Some((cid, n)) = o.pop(&mut b) {
        v.push((cid, b[..n].to_vec()));
    }
    v
}

fn frame(addr: u8, ctrl: u8, data: &[u8], len_fcs: bool) -> Vec<u8> {
    let mut f = vec![addr, ctrl, (data.len() << 1) as u8 | 1];
    let c = if len_fcs { fcs(&f) } else { fcs(&f[..2]) };
    f.extend_from_slice(data);
    f.push(c);
    f
}

#[test]
fn fcs_known() {
    assert_eq!(fcs(&[3, 0x3f, 1]), 0x1c);
    assert_eq!(fcs(&[3, 0x73, 1]), 0xd7);
}

#[test]
fn full_put() {
    let (mut o, mut m) = (Opp::new(), Mem::default());
    // L2CAP: connect RFCOMM and SDP
    o.input(1, &[2, 1, 4, 0, 3, 0, 0x41, 0], &mut m);
    let r = drain(&mut o);
    assert_eq!(r[0].1[..4], [3, 1, 8, 0]);
    let local = u16::from_le_bytes([r[0].1[4], r[0].1[5]]);
    assert_eq!(r[0].1[8..10], [0, 0]);
    o.input(1, &[4, 9, 8, 0, local as u8, 0, 0, 0, 1, 2, 0x00, 0x03], &mut m);
    let r = drain(&mut o);
    assert_eq!(r[0].1[..4], [5, 9, 10, 0]);
    // SDP
    o.input(1, &[2, 2, 4, 0, 1, 0, 0x40, 0], &mut m);
    let sdp = u16::from_le_bytes([drain(&mut o)[0].1[4], 0]);
    let q = [6, 0, 7, 0, 0x14, 0x35, 3, 0x19, 0x11, 5, 0xff, 0xff, 0x35, 5, 0x0a, 0, 0, 0xff, 0xff, 0];
    o.input(sdp, &q, &mut m);
    let r = drain(&mut o);
    assert_eq!(r[0].1[0], 7);
    let len = u16::from_be_bytes([r[0].1[3], r[0].1[4]]) as usize;
    assert_eq!(r[0].1.len(), 5 + len);
    assert!(r[0].1.windows(5).any(|w| w == [0x35, 5, 0x19, 0, 3] || w == [0x19, 0, 3, 8, 1]));
    let s2 = [2, 0, 8, 0, 8, 0x35, 3, 0x19, 0x11, 5, 0, 5, 0];
    o.input(sdp, &s2, &mut m);
    let r = drain(&mut o);
    assert_eq!(r[0].1, [3, 0, 8, 0, 9, 0, 1, 0, 1, 0, 1, 0, 0, 0]);
    let s4 = [4, 0, 9, 0, 0xd, 0, 1, 0, 0, 0, 0xff, 0x35, 3, 9, 0, 4, 0];
    o.input(sdp, &s4, &mut m);
    let r = drain(&mut o);
    assert_eq!(r[0].1[0], 5);
    assert_eq!(*r[0].1.last().unwrap(), 0);
    // RFCOMM
    let rf = |o: &mut Opp, m: &mut Mem, f: Vec<u8>| {
        o.input(local, &f, m);
        drain(o)
    };
    let r = rf(&mut o, &mut m, frame(3, 0x3f, &[], true));
    assert_eq!(r[0].1, [3, 0x73, 1, 0xd7]);
    let pn = [0x83, 0x11, 4, 0xf0, 0, 0, 0xf0, 0, 0, 3];
    let r = rf(&mut o, &mut m, frame(3, 0xef, &pn, false));
    assert_eq!(r[0].1[3..5], [0x81, 0x11]);
    assert_eq!(r[0].1[5], 4);
    assert_eq!(r[0].1[6] >> 4, 0);
    let r = rf(&mut o, &mut m, frame(0x0b, 0x3f, &[], true));
    assert_eq!(r[0].1[1], 0x73);
    assert_eq!(r.len(), 2); // UA + our MSC
    let r = rf(&mut o, &mut m, frame(3, 0xef, &[0xe3, 7, 0x0b, 0x8d, 0], false));
    assert_eq!(r[0].1[3..8], [0xe1, 7, 0x0b, 0x8d, 0]);
    // OBEX connect
    let mut d = vec![0x80u8, 0, 7, 0x10, 0, 0x20, 0];
    let r = rf(&mut o, &mut m, frame(0x0b, 0xef, &d, false));
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].1[3..10], [0xa0, 0, 7, 0x10, 0, 16, 0]);
    // Put in two packets
    let name: Vec<u8> = "pic.jpg\0".encode_utf16().flat_map(|c| c.to_be_bytes()).collect();
    let mut p = vec![0x02, 0, 0, 0x01, 0, (3 + name.len()) as u8];
    p.extend(&name);
    p.extend([0xc3, 0, 0, 0, 6, 0x48, 0, 6, 1, 2, 3]);
    let n = p.len() as u16;
    p[1..3].copy_from_slice(&n.to_be_bytes());
    let r = rf(&mut o, &mut m, frame(0x0b, 0xef, &p, false));
    assert_eq!(r[0].1[3], 0x90);
    let p = [0x82, 0, 9, 0x49, 0, 6, 4, 5, 6];
    let r = rf(&mut o, &mut m, frame(0x0b, 0xef, &p, false));
    assert_eq!(r[0].1[3], 0xa0);
    assert_eq!(m.name, b"pic.jpg");
    assert_eq!(m.data, [1, 2, 3, 4, 5, 6]);
    assert_eq!(m.done, Some(true));
}

#[test]
fn ask_then_accept_or_refuse() {
    for accept in [true, false] {
        let (mut o, mut m) = (Opp::new(), Mem { ask: true, ..Default::default() });
        o.input(1, &[2, 1, 4, 0, 3, 0, 0x41, 0], &mut m);
        let local = u16::from_le_bytes([drain(&mut o)[0].1[4], 0]);
        let rf = |o: &mut Opp, m: &mut Mem, f: Vec<u8>| {
            o.input(local, &f, m);
            drain(o)
        };
        rf(&mut o, &mut m, frame(3, 0x3f, &[], true));
        rf(&mut o, &mut m, frame(3, 0xef, &[0x83, 0x11, 4, 0xf0, 0, 0, 0xf0, 0, 0, 3], false));
        rf(&mut o, &mut m, frame(0x0b, 0x3f, &[], true));
        let name: Vec<u8> = "a.txt\0".encode_utf16().flat_map(|c| c.to_be_bytes()).collect();
        let mut p = vec![0x82, 0, 0, 0x01, 0, (3 + name.len()) as u8];
        p.extend(&name);
        p.extend([0xc3, 0, 0, 0, 3, 0x49, 0, 6, 7, 8, 9]);
        let n = p.len() as u16;
        p[1..3].copy_from_slice(&n.to_be_bytes());
        assert!(rf(&mut o, &mut m, frame(0x0b, 0xef, &p, false)).iter().all(|f| f.1.len() < 8 || f.1[3] != 0xa0));
        assert!(o.asking());
        o.answer(accept, &mut m);
        let r = drain(&mut o);
        assert_eq!(r[0].1[3], if accept { 0xa0 } else { 0xc3 });
        assert_eq!(m.data, if accept { vec![7, 8, 9] } else { vec![] });
    }
}
