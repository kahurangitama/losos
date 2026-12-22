use sc_bluetooth::hci::packet_types;

#[test]
fn packet_types_follow_the_peer() {
    // Nothing reported: single-slot basic rate only.
    assert_eq!(packet_types(&[0; 8]), 0x331e);
    // Basic rate with 3 and 5 slot packets.
    assert_eq!(packet_types(&[0x03, 0, 0, 0, 0, 0, 0, 0]), 0xff1e);
    // 2 Mb only, all lengths.
    assert_eq!(packet_types(&[0x03, 0, 0, 0x02, 0x80, 0x01, 0, 0]), 0xee1c);
    // 2 and 3 Mb, all lengths.
    assert_eq!(packet_types(&[0x03, 0, 0, 0x06, 0x80, 0x01, 0, 0]), 0xcc18);
    // EDR limited to one slot.
    assert_eq!(packet_types(&[0x03, 0, 0, 0x06, 0, 0, 0, 0]), 0xff18);
    // 3 Mb without 2 Mb is not a valid combination.
    assert_eq!(packet_types(&[0x03, 0, 0, 0x04, 0x80, 0x01, 0, 0]), 0xff1e);
}
