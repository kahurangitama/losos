use sc_bluetooth::{
    a2dp::{A2dp, Link},
    avdtp::State,
};

fn next(a: &mut A2dp) -> (u16, Vec<u8>) {
    let mut b = [0; 336];
    let (cid, n) = a.pop(&mut b).expect("packet");
    (cid, b[..n].to_vec())
}

/// Answers one channel's connection and configuration as the headphones do.
fn open(a: &mut A2dp, local: u8, remote: u8, mtu: u16) {
    let (cid, c) = next(a);
    assert_eq!((cid, c[0], &c[2..]), (1, 2, &[4, 0, 0x19, 0, local, 0][..]));
    a.input(1, &[3, c[1], 8, 0, 0, 0, local, 0, 1, 0, 2, 0]);
    a.input(1, &[3, c[1], 8, 0, remote, 0, local, 0, 0, 0, 0, 0]);
    let (_, c) = next(a);
    assert_eq!((c[0], &c[4..10]), (4, &[remote, 0, 0, 0, 1, 2][..]));
    let m = mtu.to_le_bytes();
    a.input(1, &[4, 9, 8, 0, local, 0, 0, 0, 1, 2, m[0], m[1]]);
    assert_eq!(next(a).1, [5, 9, 10, 0, remote, 0, 0, 0, 0, 0, 1, 2, m[0], m[1]]);
    a.input(1, &[5, c[1], 6, 0, local, 0, 0, 0, 0, 0]);
}

fn streaming() -> A2dp {
    let mut a = A2dp::new(1);
    a.begin();
    open(&mut a, 0xa0, 0x41, 672);
    assert_eq!(next(&mut a), (0x41, vec![0, 1]));
    // The peer's own discovery in the middle of ours.
    a.input(0xa0, &[0x50, 1]);
    assert_eq!(next(&mut a), (0x41, vec![0x52, 1, 4, 0]));
    a.input(0xa0, &[2, 1, 4, 8]);
    assert_eq!(next(&mut a).1, [16, 2, 4]);
    a.input(0xa0, &[18, 2, 1, 0, 7, 6, 0, 0, 0x3f, 0xff, 2, 53]);
    assert_eq!(next(&mut a).1[..4], [32, 3, 4, 4]);
    a.input(0xa0, &[34, 3]);
    assert_eq!(next(&mut a).1, [48, 6, 4]);
    a.input(0xa0, &[50, 6]);
    assert_eq!(a.link(), Link::Media);
    open(&mut a, 0xa1, 0x42, 895);
    assert_eq!(next(&mut a), (0x41, vec![64, 7, 4]));
    a.input(0xa0, &[66, 7]);
    assert_eq!((a.link(), a.state(), a.busy()), (Link::Streaming, State::Streaming, false));
    a
}

#[test]
fn reaches_streaming_and_follows_the_peer() {
    let mut a = streaming();
    a.input(0xa0, &[0x10, 9, 4]);
    assert_eq!(next(&mut a).1, [0x12, 9]);
    assert_eq!(a.link(), Link::Suspended);
    a.input(0xa0, &[0x20, 9, 4]);
    assert_eq!(next(&mut a).1, [0x23, 9, 4, 0x31]);
    a.input(0xa0, &[0x30, 7, 4]);
    assert_eq!(next(&mut a).1, [0x32, 7]);
    assert_eq!(a.link(), Link::Streaming);
    a.input(1, &[6, 3, 4, 0, 0xa1, 0, 0x42, 0]);
    assert_eq!(next(&mut a).1, [7, 3, 4, 0, 0xa1, 0, 0x42, 0]);
    assert_eq!(a.link(), Link::Failed(0x21));
}

#[test]
fn refusals_and_foreign_channels() {
    let mut a = A2dp::new(1);
    a.input(1, &[3, 1, 8, 0, 0x41, 0, 0xa0, 0, 0, 0, 0, 0]);
    assert_eq!(a.link(), Link::Idle);
    a.begin();
    let _ = next(&mut a);
    a.input(1, &[3, 1, 8, 0, 0x41, 0, 0x90, 0, 0, 0, 0, 0]);
    a.input(1, &[4, 1, 4, 0, 0x40, 0, 0, 0, 1]);
    assert!(a.pop(&mut [0; 336]).is_none());
    a.input(1, &[3, 1, 8, 0, 0, 0, 0xa0, 0, 3, 0, 0, 0]);
    assert_eq!(a.link(), Link::Failed(0x13));
}
