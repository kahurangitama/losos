//! The Bluetooth session against a controller and a card in memory.
use sc_hal::{BtController, BtPair, BtPart, BtSend, BtStatus, Error, Platform, Storage};
use sc_kernel::bluetooth::{Event, NotPaired, NotReceived, Refusal, Session, Stage, Wish};
use std::collections::{BTreeMap, VecDeque};

const ADDR: [u8; 6] = [1, 2, 3, 4, 5, 6];
const KEY: [u8; 16] = [7; 16];

#[derive(Default)]
struct Card {
    files: BTreeMap<String, Vec<u8>>,
    /// Bytes the card still takes.
    room: Option<usize>,
    /// Loses the last byte of everything written.
    lossy: bool,
}

impl Card {
    fn put(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        let data = &data[..data.len() - (self.lossy && !data.is_empty()) as usize];
        if let Some(room) = &mut self.room {
            *room = room.checked_sub(data.len()).ok_or(Error::Io)?;
        }
        self.files.get_mut(path).ok_or(Error::NotFound)?.extend(data);
        Ok(())
    }
}

impl Storage for Card {
    fn list(&mut self, _: &str, _: &mut dyn FnMut(&str, u32)) -> Result<(), Error> {
        Ok(())
    }
    fn read(&mut self, path: &str, at: u32, buf: &mut [u8]) -> Result<usize, Error> {
        let d = self.files.get(path).ok_or(Error::NotFound)?;
        let d = &d[(at as usize).min(d.len())..];
        let n = d.len().min(buf.len()).min(700); // short reads are allowed
        buf[..n].copy_from_slice(&d[..n]);
        Ok(n)
    }
    fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.files.insert(path.into(), Vec::new());
        self.put(path, data)
    }
    fn append(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.put(path, data)
    }
    fn remove(&mut self, path: &str) -> Result<(), Error> {
        self.files.remove(path).map(|_| ()).ok_or(Error::NotFound)
    }
}

type Part = (&'static str, Vec<u8>, bool, Option<bool>);

#[derive(Default)]
struct Radio {
    stage: u8,
    /// The start stage that fails.
    broken: Option<u8>,
    pair: Option<BtPair>,
    bond: Option<([u8; 6], [u8; 16], bool)>,
    restored: Option<([u8; 6], [u8; 16], bool)>,
    offer: Option<(&'static str, Option<u32>)>,
    answers: Vec<bool>,
    parts: VecDeque<Part>,
    done: Vec<bool>,
    send: Option<usize>,
    sent: Vec<u8>,
    loads: Vec<bool>,
    buf: Vec<u8>,
    result: Option<BtSend>,
    cancelled: usize,
    refuse_visible: bool,
}

impl Platform for Radio {
    fn millis(&self) -> u32 {
        1234
    }
    fn idle(&mut self, _: u32) {}
    fn log(&mut self, _: &str) {}
    fn bt_start(&mut self) -> Option<[u32; 4]> {
        if self.broken != Some(self.stage + 1) {
            self.stage += 1;
        }
        Some([0; 4])
    }
    fn bt_status(&mut self) -> Option<BtStatus> {
        let failed = self.broken == Some(self.stage + 1);
        Some(BtStatus {
            stage: self.stage,
            error: failed as u8,
            controller: (self.stage >= 8).then(|| BtController { address_ok: true, ..Default::default() }),
            scan: None,
        })
    }
    fn bt_off(&mut self) {
        self.stage = 0;
        self.pair = None;
    }
    fn bt_visible(&mut self, _: bool) -> Option<Result<(), u16>> {
        Some(if self.refuse_visible { Err(0xc1a) } else { Ok(()) })
    }
    fn bt_pair_laptop(&mut self, _: [u8; 6]) -> Option<Result<(), u16>> {
        self.bt_visible(true)
    }
    fn bt_pair_poll(&mut self) -> Option<BtPair> {
        self.pair
    }
    fn bt_bond(&mut self) -> Option<([u8; 6], [u8; 16], bool)> {
        self.bond
    }
    fn bt_restore(&mut self, addr: [u8; 6], key: [u8; 16], audio: bool) -> bool {
        self.restored = Some((addr, key, audio));
        true
    }
    fn bt_file_offer(&mut self) -> Option<(&[u8], Option<u32>)> {
        self.offer.map(|(n, s)| (n.as_bytes(), s))
    }
    fn bt_file_answer(&mut self, accept: bool) {
        self.answers.push(accept);
        self.offer = None;
    }
    fn bt_file(&mut self) -> Option<BtPart<'_>> {
        self.parts.front().map(|p| BtPart { name: p.0.as_bytes(), data: &p.1, first: p.2, end: p.3 })
    }
    fn bt_file_done(&mut self, stored: bool) {
        self.parts.pop_front();
        self.done.push(stored);
    }
    fn bt_send_start(&mut self, _: &[u8], size: usize) -> bool {
        self.send.is_none() && {
            self.send = Some(size);
            true
        }
    }
    fn bt_send_cancel(&mut self) {
        self.cancelled += 1;
        self.send = None;
    }
    fn bt_send_want(&mut self) -> Option<(u32, &mut [u8])> {
        let left = self.send? - self.sent.len();
        if left == 0 || self.loads.last() == Some(&false) {
            return None;
        }
        self.buf = vec![0; left.min(1000)];
        Some((self.sent.len() as u32, &mut self.buf))
    }
    fn bt_send_loaded(&mut self, ok: bool) {
        self.loads.push(ok);
        if ok {
            self.sent.extend(&self.buf);
        }
    }
    fn bt_send_poll(&mut self) -> BtSend {
        match (self.result, self.send, self.loads.last()) {
            (Some(r), ..) => r,
            (_, _, Some(false)) => BtSend::Failed(6),
            (_, Some(n), _) if n == self.sent.len() => BtSend::Done,
            (_, Some(_), _) => BtSend::Busy(1),
            _ => BtSend::Idle,
        }
    }
}

struct Phone {
    s: Session,
    r: Radio,
    c: Card,
}

impl Phone {
    fn new() -> Self {
        Self { s: Session::new(), r: Radio::default(), c: Card::default() }
    }
    fn on() -> Self {
        let mut p = Self::new();
        p.ask(Wish::On).unwrap();
        p
    }
    fn ask(&mut self, w: Wish) -> Result<(), Refusal> {
        self.s.ask(w, &mut self.r, &mut self.c)
    }
    /// A file was offered and accepted.
    fn accepted() -> Self {
        let mut p = Self::on();
        p.r.offer = Some(("a.txt", Some(1000)));
        p.run();
        p.ask(Wish::Answer(true)).unwrap();
        p
    }
    fn stage(&self) -> Option<Stage> {
        self.s.state().incoming.map(|i| i.stage)
    }
    /// Everything that happens until nothing does.
    fn run(&mut self) -> Vec<Event> {
        let mut quiet = 0;
        let mut all = Vec::new();
        while quiet < 20 {
            match self.s.step(&mut self.r, &mut self.c) {
                Some(e) => all.push(e),
                None => quiet += 1,
            }
        }
        all
    }
    fn pair(&mut self, to: BtPair) -> Vec<Event> {
        self.r.pair = Some(to);
        self.run()
    }
    fn receive(&mut self, parts: Vec<Part>) -> Vec<Event> {
        self.r.parts = parts.into();
        self.run()
    }
}

fn noise(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7 + i / 251) as u8).collect()
}

#[test]
fn turns_on_through_all_stages() {
    let mut p = Phone::new();
    assert!(!p.s.state().ready());
    assert_eq!(p.ask(Wish::On), Ok(()));
    assert!(p.s.state().ready() && p.s.state().want);
    assert_eq!(p.r.stage, 12);
    p.ask(Wish::Off).unwrap();
    assert!(!p.s.state().ready() && !p.s.state().want);
}

#[test]
fn a_failed_start_ends_switched_off() {
    let mut p = Phone::new();
    p.r.broken = Some(5);
    assert_eq!(p.ask(Wish::On), Err(Refusal::Failed));
    assert!(!p.s.state().want);
    assert_eq!(p.r.stage, 0);
}

#[test]
fn a_new_bond_is_kept_and_used_after_the_next_start() {
    for audio in [false, true] {
        let mut p = Phone::on();
        p.r.bond = Some((ADDR, KEY, audio));
        p.ask(Wish::Pair { addr: ADDR, name: "Ноутбук" }).unwrap();
        assert_eq!(p.s.state().pair, Some(BtPair::Connecting));
        assert_eq!(p.pair(BtPair::Confirm(123456)), [Event::Changed]);
        assert_eq!(p.pair(BtPair::Paired), [Event::Paired]);
        assert!(!p.s.state().is_visible());
        // the format on the card: address, key, name length with the headset bit, name
        let b = p.s.bond().unwrap();
        assert_eq!(b.len(), 47);
        assert_eq!((&b[..6], &b[6..22]), (&ADDR[..], &KEY[..]));
        assert_eq!(b[22], 14 | (audio as u8) << 7);
        assert_eq!(&b[23..37], "Ноутбук".as_bytes());

        let mut q = Phone::new();
        q.s.set_bond(Some(b));
        q.ask(Wish::On).unwrap();
        assert_eq!(q.r.restored, Some((ADDR, KEY, audio)));
        assert!(q.s.state().paired());
        assert_eq!(q.s.state().peer, Some(ADDR));
        assert_eq!(q.s.state().peer_name.get(), Some("Ноутбук"));

        q.ask(Wish::Unpair).unwrap();
        assert!(q.s.bond().is_none() && !q.s.state().paired());
        assert_eq!((q.s.state().peer, q.s.state().peer_name.get()), (None, None));
    }
}

#[test]
fn a_damaged_bond_is_ignored() {
    let mut long = [0; 47];
    long[22] = 25;
    {
        let mut p = Phone::new();
        p.s.set_bond(Some(long));
        assert_eq!(p.ask(Wish::On), Ok(()));
        assert_eq!(p.r.restored, None);
        assert!(!p.s.state().paired());
    }
}

#[test]
fn says_why_pairing_ended() {
    let failed = [
        (BtPair::Waiting, 0xff, NotPaired::Hidden),
        (BtPair::Confirm(1), 0xff, NotPaired::Cancelled),
        (BtPair::Confirm(1), 5, NotPaired::Cancelled),
        (BtPair::Connecting, 0xff, NotPaired::TimedOut),
        (BtPair::Connecting, 5, NotPaired::Failed),
    ];
    for (from, code, why) in failed {
        let mut p = Phone::on();
        p.ask(Wish::Visible(true)).unwrap();
        assert_eq!(p.s.state().visible, Some(Ok(1234)));
        p.run();
        p.pair(from);
        assert_eq!(p.pair(BtPair::Failed(code)), [Event::NotPaired(why)], "{from:?} {code}");
        assert!(!p.s.state().is_visible());
        assert!(p.c.files.is_empty());
    }
}

#[test]
fn a_refused_visibility_keeps_the_reason() {
    let mut p = Phone::on();
    p.r.refuse_visible = true;
    assert_eq!(p.ask(Wish::Visible(true)), Err(Refusal::Failed));
    assert_eq!(p.s.state().visible, Some(Err(0xc1a)));
    assert_eq!(p.ask(Wish::Pair { addr: ADDR, name: "" }), Err(Refusal::Failed));
    assert_eq!(p.s.state().pair, None);
}

#[test]
fn an_offer_waits_for_the_answer() {
    let mut p = Phone::on();
    p.r.offer = Some(("фото.jpg", Some(5000)));
    assert_eq!(p.run(), [Event::Offer]);
    let o = p.s.state().incoming.unwrap().offer;
    assert_eq!((o.name.get(), o.size), (Some("фото.jpg"), Some(5000)));
    p.ask(Wish::Answer(true)).unwrap();
    assert_eq!((p.stage(), p.r.answers.as_slice()), (Some(Stage::Moving(0)), &[true][..]));
    assert_eq!(p.run(), []);
    // the other side takes the next one back
    p.r.offer = Some(("b", None));
    assert_eq!(p.run(), [Event::Offer]);
    p.r.offer = None;
    assert_eq!(p.run(), [Event::Offer]);
    assert_eq!(p.stage(), None);
}

#[test]
fn an_accepted_file_is_followed_to_its_end() {
    let part = |n, first, end| ("a.txt", noise(n), first, end);
    let mut p = Phone::accepted();
    assert_eq!(p.receive(vec![part(700, true, None)]), []);
    assert_eq!(p.stage(), Some(Stage::Moving(700)));
    assert_eq!(p.receive(vec![part(300, false, Some(true))]), [Event::Received]);
    assert_eq!(p.stage(), Some(Stage::Received));
    p.ask(Wish::Answer(false)).unwrap();
    assert_eq!((p.stage(), p.r.answers.len()), (None, 1));

    // lost before the first part
    let mut p = Phone::accepted();
    assert_eq!(p.receive(vec![part(0, true, Some(false))]), [Event::NotReceived(NotReceived::Interrupted)]);
    assert_eq!(p.stage(), Some(Stage::NotReceived(NotReceived::Interrupted)));
    assert!(p.c.files.is_empty());

    // a new offer takes the place of a result nobody put away
    p.r.offer = Some(("b", None));
    assert_eq!(p.run(), [Event::Offer]);
    assert_eq!(p.stage(), Some(Stage::Asked));
}

#[test]
fn a_file_on_its_way_can_be_stopped() {
    let mut p = Phone::accepted();
    p.receive(vec![("a.txt", noise(700), true, None)]);
    p.ask(Wish::Answer(false)).unwrap();
    assert_eq!((p.stage(), p.c.files.len(), p.r.answers.len()), (None, 0, 1));
    assert_eq!(p.receive(vec![("a.txt", noise(700), false, None)]), []);
    assert_eq!(p.r.done, [true, false]);
    assert!(p.c.files.is_empty());
    // the next one is taken
    p.r.offer = Some(("b.txt", None));
    p.run();
    p.ask(Wish::Answer(true)).unwrap();
    assert_eq!(p.receive(vec![("b.txt", noise(9), true, Some(true))]), [Event::Received]);
}

#[test]
fn switching_off_leaves_no_half_file() {
    let mut p = Phone::accepted();
    p.receive(vec![("a.txt", noise(700), true, None)]);
    p.ask(Wish::Off).unwrap();
    assert_eq!((p.stage(), p.c.files.len()), (None, 0));
}

#[test]
fn stores_a_file_in_parts_under_the_first_free_name() {
    let d = noise(5000);
    let mut p = Phone::on();
    p.c.files.insert("/Received/BT0001.JPG".into(), vec![1]);
    let parts = vec![
        ("a.b.jpeg", d[..2000].to_vec(), true, None),
        ("a.b.jpeg", d[2000..4999].to_vec(), false, None),
        ("a.b.jpeg", d[4999..].to_vec(), false, None),
        ("a.b.jpeg", vec![], false, Some(true)),
    ];
    // ".jpeg" is cut to three letters, so it is not the file that is there
    assert_eq!(p.receive(parts), [Event::Received]);
    assert_eq!(p.c.files["/Received/BT0001.JPE"], d);
    assert_eq!(p.receive(vec![("x.jpg", d.clone(), true, Some(true))]), [Event::Received]);
    assert_eq!(p.c.files["/Received/BT0002.JPG"], d);
    assert_eq!(p.c.files["/Received/BT0001.JPG"], [1]);
    assert_eq!(p.r.done, [true; 5]);
}

#[test]
fn names_without_a_usable_extension_become_dat() {
    for (name, path) in [("photo", "/Received/BT0001.DAT"), ("a.", "/Received/BT0001.DAT"), ("a.я", "/Received/BT0001.DAT"), ("a.x/y", "/Received/BT0001.DAT"), ("a.c", "/Received/BT0001.C"), ("a.7z", "/Received/BT0001.7Z")] {
        let mut p = Phone::on();
        assert_eq!(p.receive(vec![(name, vec![1, 2], true, Some(true))]), [Event::Received]);
        assert_eq!(p.c.files.keys().collect::<Vec<_>>(), [path], "{name}");
    }
}

#[test]
fn a_broken_off_file_is_deleted() {
    let mut p = Phone::on();
    let parts = vec![("a.txt", noise(900), true, None), ("a.txt", vec![], false, Some(false))];
    assert_eq!(p.receive(parts), [Event::NotReceived(NotReceived::Interrupted)]);
    assert!(p.c.files.is_empty());
    assert_eq!(p.r.done, [true, false]);
}

#[test]
fn a_full_or_lying_card_leaves_nothing() {
    for (room, lossy) in [(Some(100), false), (Some(1000), false), (None, true)] {
        let mut p = Phone::on();
        p.c.files.insert("/Received/BT0001.TXT".into(), vec![9]);
        (p.c.room, p.c.lossy) = (room, lossy);
        let mut all = p.receive(vec![("a.txt", noise(900), true, None)]);
        if all.is_empty() {
            all = p.receive(vec![("a.txt", noise(900), false, None)]);
        }
        assert_eq!(all, [Event::NotReceived(NotReceived::NotStored)]);
        assert_eq!(p.c.files.keys().collect::<Vec<_>>(), ["/Received/BT0001.TXT"]);
        assert_eq!(p.r.done.last(), Some(&false));
        // and the next one is taken again
        (p.c.room, p.c.lossy) = (None, false);
        assert_eq!(p.receive(vec![("b.txt", vec![1], true, Some(true))]), [Event::Received]);
    }
}

#[test]
fn sends_a_file_from_the_card() {
    let mut p = Phone::on();
    p.c.files.insert("/DCIM/A.JPG".into(), noise(3500));
    let wish = |size| Wish::Send { path: "/DCIM/A.JPG", name: "A.JPG", size };
    assert_eq!(p.ask(wish(0)), Err(Refusal::Failed));
    assert_eq!(p.ask(wish(3500)), Ok(()));
    assert_eq!(p.s.state().sending, Some(0));
    assert_eq!(p.ask(wish(3500)), Err(Refusal::Busy));
    assert_eq!(p.run(), [Event::Sent]);
    assert_eq!(p.r.sent, noise(3500));
    assert_eq!((p.s.state().sending, p.s.state().last), (None, Some(0)));
}

#[test]
fn a_send_that_fails_says_how() {
    let mut p = Phone::on();
    p.c.files.insert("/A".into(), noise(10));
    p.ask(Wish::Send { path: "/A", name: "A", size: 10 }).unwrap();
    p.r.result = Some(BtSend::Failed(5));
    assert_eq!(p.run(), [Event::NotSent(5)]);
    assert_eq!(p.s.state().last, Some(5));
    // the file is shorter than it was said to be
    let mut p = Phone::on();
    p.c.files.insert("/A".into(), noise(10));
    p.ask(Wish::Send { path: "/A", name: "A", size: 11 }).unwrap();
    assert_eq!(p.run(), [Event::NotSent(6)]);
}

#[test]
fn a_send_ends_when_cancelled_or_switched_off() {
    for off in [false, true] {
        let mut p = Phone::on();
        p.c.files.insert("/A".into(), noise(9000));
        p.ask(Wish::Send { path: "/A", name: "A", size: 9000 }).unwrap();
        p.s.step(&mut p.r, &mut p.c);
        if off {
            p.ask(Wish::Off).unwrap();
            p.r.send = None;
            assert_eq!(p.run(), [Event::NotSent(1)]);
        } else {
            p.ask(Wish::Cancel).unwrap();
            assert_eq!((p.run(), p.r.cancelled, p.s.state().last), (vec![], 1, None));
        }
        assert_eq!(p.s.state().sending, None);
    }
}

#[test]
fn the_shell_hears_after_an_app_how_the_file_ended() {
    for lost in [false, true] {
        let mut p = Phone::on();
        p.c.files.insert("/A".into(), noise(9000));
        p.ask(Wish::Send { path: "/A", name: "A", size: 9000 }).unwrap();
        for i in 0..30 {
            if lost && i == 3 {
                (p.r.pair, p.r.send) = (Some(BtPair::Failed(8)), None);
            }
            p.s.step_under_app(&mut p.r, &mut p.c);
        }
        assert_eq!(p.s.state().sending, None);
        let events = p.run();
        assert_eq!(events.iter().filter(|e| **e == if lost { Event::NotSent(1) } else { Event::Sent }).count(), 1, "{events:?}");
    }
}
