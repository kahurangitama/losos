use sc_bluetooth::{
    avdtp::{Error, Source, State},
    hci,
};

fn negotiate() -> Source {
    let mut s = Source::new(0x12345678, 65535, 0xffffff00);
    let mut b = [0; 14];
    s.begin().unwrap();
    assert_eq!(s.command(&mut b).unwrap(), [0, 1]);
    assert_eq!(s.response(&[18, 1]), Err(Error::Stale));
    assert_eq!(s.response(&[2, 1, 4]), Err(Error::Malformed));
    // Ignore a source and a busy sink. First available sink supports only AAC.
    s.response(&[2, 1, 4, 0, 10, 8, 12, 8, 16, 8]).unwrap();
    assert_eq!(s.command(&mut b).unwrap(), [16, 2, 12]);
    s.response(&[18, 2, 1, 0, 7, 2, 0, 2]).unwrap();
    assert_eq!(s.command(&mut b).unwrap(), [32, 2, 16]);
    assert_eq!(s.response(&[34, 2, 7, 6, 0]), Err(Error::Malformed));
    s.response(&[34, 2, 1, 0, 7, 6, 0, 0, 0x3f, 0xff, 2, 60])
        .unwrap();
    assert_eq!(
        s.command(&mut b).unwrap(),
        [48, 3, 16, 4, 1, 0, 7, 6, 0, 0, 0x22, 0x15, 53, 53]
    );
    s.response(&[50, 3]).unwrap();
    assert_eq!(s.command(&mut b).unwrap(), [64, 6, 16]);
    s.response(&[66, 6]).unwrap();
    assert_eq!(s.state(), State::NeedMedia);
    assert_eq!(s.media_connected(130), Err(Error::Mtu));
    s.media_connected(249).unwrap();
    assert_eq!(s.command(&mut b).unwrap(), [80, 7, 16]);
    s.response(&[82, 7]).unwrap();
    s
}

#[test]
fn stereo_media_and_lifecycle() {
    let mut s = negotiate();
    let mut frame = [0; 118];
    frame[..4].copy_from_slice(&[0x9c, 0xb9, 53, 0x38]);
    let mut packet = [0; 300];
    let pair = [frame, frame].concat();
    assert_eq!(s.media(&pair, &mut packet[..248]), Err(Error::Mtu));
    let mut bad = frame;
    bad[4] ^= 1;
    assert_eq!(s.media(&bad, &mut packet), Err(Error::Malformed));
    assert_eq!(s.media(&pair, &mut packet), Ok(249));
    assert_eq!(
        &packet[..13],
        &[128, 96, 255, 255, 255, 255, 255, 0, 18, 52, 86, 120, 2]
    );
    assert_eq!(&packet[13..249], pair);
    s.suspend().unwrap();
    s.response(&[98, 9]).unwrap();
    assert_eq!(s.media(&frame, &mut packet), Err(Error::WrongState));
    s.resume().unwrap();
    s.response(&[114, 7]).unwrap();
    assert_eq!(s.media(&frame, &mut packet), Ok(131));
    assert_eq!(&packet[2..8], &[0; 6]);
    s.close().unwrap();
    s.response(&[130, 8]).unwrap();
    assert_eq!(s.state(), State::Idle);
}

#[test]
fn unsupported_sink_and_reject() {
    let mut s = Source::new(1, 2, 3);
    s.begin().unwrap();
    s.response(&[2, 1, 4, 8]).unwrap();
    assert_eq!(
        s.response(&[18, 2, 1, 0, 7, 6, 0, 0, 0x21, 0x15, 2, 53]),
        Err(Error::Unsupported)
    );
    s.begin().unwrap();
    assert_eq!(s.response(&[35, 1, 0x31]), Err(Error::Rejected));
    assert_eq!(s.state(), State::Idle);
}

#[test]
fn hci_reset_and_acl() {
    assert_eq!(
        hci::complete(&hci::RESET, &[14, 4, 1, 3, 12, 0]),
        Ok((1, &[][..]))
    );
    assert_eq!(
        hci::complete(&hci::RESET, &[14, 4, 1, 3, 12, 1]),
        Err(hci::Error::Status(1))
    );
    assert_eq!(
        hci::complete(&hci::RESET, &[14, 4, 1, 5, 16, 0]),
        Err(hci::Error::Unexpected)
    );
    let mut acl = hci::Acl::new(0x123, 0x41, &[1, 2, 3, 4, 5], 6).unwrap();
    let mut b = [0; 10];
    assert_eq!(acl.fragment(&mut b[..9]), Err(hci::Error::Capacity));
    assert_eq!(acl.fragment(&mut b), Ok(10));
    assert_eq!(b, [35, 33, 6, 0, 5, 0, 65, 0, 1, 2]);
    assert_eq!(acl.fragment(&mut b), Ok(7));
    assert_eq!(&b[..7], &[35, 17, 3, 0, 3, 4, 5]);
    assert_eq!(acl.fragment(&mut b), Ok(0));
}

#[test]
fn e281_mailbox_limits_and_backpressure() {
    // Device trace 20261221-021459-739a1953, excluding H4 type and padding.
    let event = [0x0e, 0x0b, 1, 5, 16, 0, 0xfd, 3, 0xb4, 5, 0, 9, 0];
    let mut link = hci::Link::from_buffer_size(0x123, &event, 500).unwrap();
    assert_eq!(link.credits(), 5);
    let mut out = [0; 500];
    let data = [0x55; 2472];
    let mut acl = link.sdu(0x43, &data).unwrap();
    assert_eq!(
        link.next(&mut acl, &mut out[..499]),
        Err(hci::Error::Capacity)
    );
    for i in 0..5 {
        assert_eq!(link.next(&mut acl, &mut out), Ok(500));
        assert_eq!(&out[..5], &[2, 35, if i == 0 { 33 } else { 17 }, 239, 1]);
    }
    assert_eq!(link.next(&mut acl, &mut out), Err(hci::Error::Capacity));
    assert_eq!(
        link.completed(&[19, 5, 1, 35, 1, 6, 0]),
        Err(hci::Error::Malformed)
    );
    assert_eq!(
        link.completed(&[19, 5, 1, 36, 1, 1, 0]),
        Err(hci::Error::Unexpected)
    );
    assert_eq!(link.credits(), 0);
    link.completed(&[19, 5, 1, 35, 1, 1, 0]).unwrap();
    assert_eq!(link.next(&mut acl, &mut out), Ok(6));
    assert_eq!(out[5], 0x55);
    assert_eq!(link.next(&mut acl, &mut out), Ok(0));
}
