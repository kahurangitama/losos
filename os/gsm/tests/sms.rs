use sc_gsm::relay::{self, Cp, Rp};
use sc_gsm::tpdu::*;
use sc_gsm::{bcd::Digits, gsm7};

fn hex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}
fn text(d: &Deliver) -> String {
    let mut s = String::new();
    d.text(&mut |c| s.push(c));
    s
}
/// Turn a SUBMIT into the DELIVER the receiver would get, to read it back with the parser.
fn as_deliver(s: &[u8]) -> Vec<u8> {
    let addr = 2 + (s[2] as usize).div_ceil(2);
    let mut d = vec![s[0] & 0x40];
    d.extend(&s[2..2 + addr]);
    d.extend(&s[2 + addr..4 + addr]); // PID, DCS
    d.extend([0x62, 0x21, 0x22, 0x31, 0x54, 0x00, 0x80]);
    d.extend(&s[5 + addr..]); // after the validity period
    d
}
fn round_trip(msg: &str) -> (Plan, String) {
    let to = Address::new("+380501234567").unwrap();
    let p = plan(msg).unwrap();
    let mut all = String::new();
    for part in 1..=p.parts {
        let s = submit(&to, msg, &p, part, part, 0x42, false).unwrap();
        let d = as_deliver(s.bytes());
        let d = Deliver::parse(&d).unwrap();
        assert_eq!(d.concat, (p.parts > 1).then_some(Concat { reference: 0x42, part, parts: p.parts }));
        all += &text(&d);
    }
    (p, all)
}

#[test]
fn packs_hellohello_like_the_well_known_example() {
    let to = Address::new("+46708251358").unwrap();
    let s = submit(&to, "hellohello", &plan("hellohello").unwrap(), 1, 0, 0, false).unwrap();
    assert_eq!(s.bytes(), hex("11000B916407281553F80000A70AE8329BFD4697D9EC37"));
}

#[test]
fn reads_a_deliver() {
    let pdu = hex("040B917283010010F500004210702154230005E8329BFD06");
    let d = Deliver::parse(&pdu).unwrap();
    let mut from = String::new();
    d.from.write(&mut |c| from.push(c));
    assert_eq!((from.as_str(), text(&d).as_str()), ("+27381000015", "hello"));
    assert_eq!(d.time, Timestamp { year: 24, month: 1, day: 7, hour: 12, minute: 45, second: 32, zone: 0 });
    for n in 0..pdu.len() {
        assert!(Deliver::parse(&pdu[..n]).is_none(), "cut at {n}");
    }
}

#[test]
fn reads_a_sender_name() {
    // "Kyivstar": 8 septets in 7 bytes, address length 14 semi-octets
    let mut name = [0u8; 7];
    "Kyivstar".chars().enumerate().for_each(|(i, c)| gsm7::put(&mut name, i, gsm7::encode(c).unwrap().0[0]));
    let mut pdu = vec![0, 14, 0xd0];
    pdu.extend(name);
    pdu.extend([0, 8, 0x62, 0x21, 0x22, 0x31, 0x54, 0, 0x2b, 4, 0x04, 0x22, 0x04, 0x30]);
    let d = Deliver::parse(&pdu).unwrap();
    let mut from = String::new();
    d.from.write(&mut |c| from.push(c));
    assert_eq!((from.as_str(), text(&d).as_str(), d.time.zone), ("Kyivstar", "Та", -32));
}

#[test]
fn splits_long_texts_without_tearing_characters() {
    for (msg, alphabet, parts) in [
        ("a".repeat(160), Alphabet::Gsm7, 1),
        ("a".repeat(161), Alphabet::Gsm7, 2),
        ("a".repeat(152) + "€" + &"b".repeat(20), Alphabet::Gsm7, 2), // the escape pair would straddle the border
        ("Привіт, їжаче! ".repeat(4), Alphabet::Ucs2, 1),
        ("Привіт, їжаче! ".repeat(5), Alphabet::Ucs2, 2),
        ("я".repeat(66) + "😀" + &"я".repeat(10), Alphabet::Ucs2, 2), // surrogate pair at the border
        (String::new(), Alphabet::Gsm7, 1),
    ] {
        let (p, back) = round_trip(&msg);
        assert_eq!((p.alphabet, p.parts), (alphabet, parts), "{msg}");
        assert_eq!(back, msg);
    }
    assert!(plan(&"a".repeat(153 * 255 + 1)).is_none());
}

#[test]
fn every_gsm_character_survives_every_packing_offset() {
    let all: String = (0..128u8).filter(|&s| s != 0x1b).map(|s| { let mut o = '?'; gsm7::decode(&[s], &mut |c| o = c); o }).chain("^{}\\[~]|€".chars()).collect();
    for pad in 0..8 {
        let msg = "x".repeat(pad) + &all;
        assert_eq!(round_trip(&msg).1, msg);
    }
}

#[test]
fn addresses() {
    assert!(Address::new("").is_none() && Address::new("+").is_none() && Address::new("12a").is_none());
    assert!(Digits::new(&"1".repeat(21)).is_none());
    let sc = Address::new("+380672021111").unwrap();
    let mut b = [0; 12];
    let n = sc.to_smsc(&mut b).unwrap();
    assert_eq!(&b[..n], hex("0791836027201111").as_slice());
    assert_eq!(Address::from_smsc(&b), Some((sc, n)));
    assert!(Address::from_smsc(&[0xff; 12]).is_none());
}

#[test]
fn relay_layer_round_trip() {
    let sc = Address::new("+380672021111").unwrap();
    let m = relay::send(1, 7, &sc, &[1, 2, 3]).unwrap();
    let (ti, Cp::Data(rp)) = relay::parse_cp(m.bytes()).unwrap() else { panic!() };
    assert_eq!(ti, 1);
    assert_eq!(rp, [&hex("000700") as &[u8], &hex("0791836027201111"), &[3, 1, 2, 3]].concat());
    // network to phone: originator = centre, empty destination
    let mt = [&[1u8, 9] as &[u8], &hex("0791836027201111"), &[0, 2, 0xaa, 0xbb]].concat();
    assert_eq!(relay::parse_rp(&mt), Some(Rp::Data { reference: 9, centre: Some(sc), tpdu: &[0xaa, 0xbb] }));
    for n in 0..mt.len() {
        assert!(relay::parse_rp(&mt[..n]).is_none());
    }
    assert_eq!(relay::parse_rp(&[5, 9, 1, 38]), Some(Rp::Error { reference: 9, cause: 38 }));
    assert_eq!(relay::parse_rp(&[3, 9]), Some(Rp::Ack { reference: 9 }));
    assert_eq!(relay::acknowledge(9, 3).unwrap().bytes(), [0x99, 1, 2, 2, 3]);
    assert_eq!(relay::cp_ack(9), [0x99, 4]);
    // the longest possible SUBMIT still fits
    let to = Address::new("12345678901234567890").unwrap();
    let long = "a".repeat(160);
    let s = submit(&to, &long, &plan(&long).unwrap(), 1, 0, 0, true).unwrap();
    assert!(relay::send(0, 0, &Address::new("+12345678901234567890").unwrap(), s.bytes()).is_some());
}

#[test]
fn garbage_never_panics() {
    let mut x = 1u32;
    for _ in 0..200_000 {
        let mut b = [0u8; 48];
        for v in b.iter_mut() {
            x ^= x << 13; x ^= x >> 17; x ^= x << 5;
            *v = x as u8;
        }
        let m = &b[1..1 + b[0] as usize % 47];
        if let Some(d) = Deliver::parse(m) {
            d.from.write(&mut |_| ());
            text(&d);
            d.data();
        }
        relay::parse_rp(m);
        relay::parse_cp(m);
        sim_record(m);
        sc_gsm::sim::alpha(m, &mut |_| ());
        sc_gsm::sim::parse_imsi(m);
        let mut a = sc_gsm::atr::Atr::default();
        for &v in [0x3b].iter().chain(m) {
            if a.push(v) != Ok(false) { break; }
        }
    }
}

#[test]
fn a_word_to_a_service_number() {
    let text = "INTERNET";
    let m = submit(&Address::new("123").unwrap(), text, &plan(text).unwrap(), 1, 1, 0, false).unwrap();
    // number of unknown type, 3 digits; valid for a day; 8 letters in 7 octets
    assert_eq!(m.bytes()[1..], [1, 3, 0x81, 0x21, 0xf3, 0, 0, 0xa7, 8, 0x49, 0x27, 0xb5, 0x28, 0x75, 0x16, 0xa9]);
}
