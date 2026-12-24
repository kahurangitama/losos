use sc_bluetooth::avrcp::{Avrcp, Button};
use sc_bluetooth::opp::{Offer, Opp, Sink};

fn next(a: &mut Avrcp) -> (u16, Vec<u8>) {
    let mut b = [0; 336];
    let (cid, n) = a.pop(&mut b).expect("packet");
    (cid, b[..n].to_vec())
}

fn configure(a: &mut Avrcp, local: u8, remote: u8) {
    let (_, c) = next(a);
    assert_eq!((c[0], &c[4..10]), (4, &[remote, 0, 0, 0, 1, 2][..]));
    a.input(1, &[4, 9, 8, 0, local, 0, 0, 0, 1, 2, 0x9f, 2]);
    assert_eq!(next(a).1, [5, 9, 10, 0, remote, 0, 0, 0, 0, 0, 1, 2, 0x9f, 2]);
    assert!(!a.open());
    a.input(1, &[5, c[1], 6, 0, local, 0, 0, 0, 0, 0]);
    assert!(a.open());
}

/// The headphones open the channel.
fn opened() -> Avrcp {
    let mut a = Avrcp::new();
    a.input(1, &[2, 5, 4, 0, 0x17, 0, 0x44, 0]);
    assert_eq!(next(&mut a), (1, vec![3, 5, 8, 0, 0xa3, 0, 0x44, 0, 0, 0, 0, 0]));
    configure(&mut a, 0xa3, 0x44);
    a
}

#[test]
fn buttons_act_on_the_press_only() {
    let mut a = opened();
    for (key, button) in [(0x44, Button::Play), (0x45, Button::Stop), (0x46, Button::Pause), (0x4b, Button::Next), (0x4c, Button::Previous)] {
        a.input(0xa3, &[0x30, 0x11, 0x0e, 0, 0x48, 0x7c, key, 0]);
        assert_eq!(next(&mut a), (0x44, vec![0x32, 0x11, 0x0e, 9, 0x48, 0x7c, key, 0]));
        assert_eq!((a.button(), a.button()), (Some(button), None));
        a.input(0xa3, &[0x40, 0x11, 0x0e, 0, 0x48, 0x7c, key | 0x80, 0]);
        assert_eq!(next(&mut a).1, [0x42, 0x11, 0x0e, 9, 0x48, 0x7c, key | 0x80, 0]);
        assert_eq!(a.button(), None);
    }
}

#[test]
fn other_commands_get_an_answer() {
    let mut a = opened();
    a.input(0xa3, &[0, 0x11, 0x0e, 1, 0xff, 0x30, 0xff, 0xff, 0xff, 0xff, 0xff]);
    assert_eq!(next(&mut a).1, [2, 0x11, 0x0e, 12, 0xff, 0x30, 7, 0x48, 0xff, 0xff, 0xff]);
    // GetCapabilities belongs to later versions.
    a.input(0xa3, &[0x10, 0x11, 0x0e, 1, 0x48, 0, 0, 0x19, 0x58, 0x10, 0, 0, 1, 3]);
    assert_eq!(next(&mut a).1, [0x12, 0x11, 0x0e, 8, 0x48, 0, 0, 0x19, 0x58, 0x10, 0, 0, 1, 3]);
    // Volume up, an unknown profile, an oversized vendor command, a response, fragments and scraps.
    a.input(0xa3, &[0, 0x11, 0x0e, 0, 0x48, 0x7c, 0x41, 0]);
    assert_eq!(next(&mut a).1[3], 8);
    a.input(0xa3, &[0x50, 0x11, 0x0f, 0, 0x48, 0x7c, 0x44, 0]);
    assert_eq!(next(&mut a).1, [0x53, 0x11, 0x0f]);
    let mut long = vec![0, 0x11, 0x0e, 1, 0x48, 0];
    long.resize(300, 0);
    a.input(0xa3, &long);
    assert_eq!(next(&mut a).1.len(), 48);
    for b in [&[2, 0x11, 0x0e, 9, 0x48, 0x7c, 0x44, 0][..], &[4, 2, 0x11, 0x0e, 0, 0x48, 0x7c, 0x44], &[0, 0x11, 0x0e, 0], &[0], &[]] {
        a.input(0xa3, b);
    }
    assert!(a.pop(&mut [0; 336]).is_none() && a.button().is_none());
}

#[test]
fn we_open_it_when_the_headphones_do_not() {
    let mut a = Avrcp::new();
    a.begin();
    let (cid, c) = next(&mut a);
    assert_eq!((cid, c[0], &c[2..]), (1, 2, &[4, 0, 0x17, 0, 0xa2, 0][..]));
    a.input(1, &[3, c[1], 8, 0, 0, 0, 0xa2, 0, 1, 0, 2, 0]);
    a.input(1, &[3, c[1], 8, 0, 0x45, 0, 0xa2, 0, 0, 0, 0, 0]);
    configure(&mut a, 0xa2, 0x45);
    a.begin();
    assert!(a.pop(&mut [0; 336]).is_none());
    a.input(1, &[6, 3, 4, 0, 0xa2, 0, 0x45, 0]);
    assert_eq!(next(&mut a).1, [7, 3, 4, 0, 0xa2, 0, 0x45, 0]);
    assert!(!a.open());
}

#[test]
fn a_refusal_and_foreign_channels_change_nothing() {
    let mut a = Avrcp::new();
    a.begin();
    let (_, c) = next(&mut a);
    a.input(1, &[3, c[1], 8, 0, 0, 0, 0xa2, 0, 2, 0, 0, 0]);
    a.input(1, &[2, 5, 4, 0, 1, 0, 0x44, 0]);
    a.input(1, &[4, 9, 4, 0, 0xa0, 0, 0, 0]);
    a.input(1, &[6, 3, 4, 0, 0xa1, 0, 0x42, 0]);
    a.input(0xa2, &[0, 0x11, 0x0e, 0, 0x48, 0x7c, 0x44, 0]);
    assert!(!a.open() && a.pop(&mut [0; 336]).is_none() && a.button().is_none());
}

struct Nothing;
impl Sink for Nothing {
    fn begin(&mut self, _: &[u8], _: Option<u32>) -> Offer {
        Offer::Refuse
    }
    fn data(&mut self, _: &[u8]) -> bool {
        false
    }
    fn end(&mut self, _: bool) {}
}

fn drain(o: &mut Opp) -> Vec<Vec<u8>> {
    let mut b = [0; 336];
    std::iter::from_fn(|| o.pop(&mut b).map(|(_, n)| b[..n].to_vec())).collect()
}

/// Answer of the service directory to a search for `uuid` with all attributes.
fn search(remote: bool, uuid: u16) -> Vec<u8> {
    let (mut o, u) = (Opp::new(), uuid.to_be_bytes());
    o.remote = remote;
    o.input(1, &[2, 1, 4, 0, 1, 0, 0x41, 0], &mut Nothing);
    let local = u16::from_le_bytes([drain(&mut o)[0][4], 0]);
    o.input(local, &[6, 0, 9, 0, 15, 0x35, 3, 0x19, u[0], u[1], 0xff, 0xff, 0x35, 5, 0x0a, 0, 0, 0xff, 0xff, 0], &mut Nothing);
    drain(&mut o).remove(0)
}

#[test]
fn the_directory_lists_the_remote_control_for_headphones_only() {
    let has = |r: &[u8], class: [u8; 2]| r.windows(5).any(|w| w == [0x35, 3, 0x19, class[0], class[1]]);
    let r = search(true, 0x110c);
    assert!(has(&r, [0x11, 0x0c]) && !has(&r, [0x11, 0x05]));
    // The lengths of the reply, of the outer list and of its only record.
    let n = r.len();
    assert_eq!((r[4] as usize, r[6] as usize, r[7], r[8] as usize, r[9], r[10] as usize), (n - 5, n - 8, 0x35, n - 10, 0x35, n - 12));
    assert_eq!(search(false, 0x110c)[7..], [0x35, 0, 0]);
    assert!(has(&search(true, 0x1105), [0x11, 0x05]));
    let both = search(true, 0x0100);
    assert!(has(&both, [0x11, 0x0c]) && has(&both, [0x11, 0x05]));
    assert!(!has(&search(false, 0x0100), [0x11, 0x0c]));
}

#[test]
fn the_channel_is_refused_unless_the_peer_is_headphones() {
    for remote in [false, true] {
        let mut o = Opp::new();
        o.remote = remote;
        o.input(1, &[2, 1, 4, 0, 0x17, 0, 0x41, 0], &mut Nothing);
        let r = drain(&mut o);
        assert_eq!(r.first().map(|r| r[8]), if remote { None } else { Some(2) });
    }
}
