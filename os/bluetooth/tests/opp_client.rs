use sc_bluetooth::opp::{Offer, Opp, Sink};
use sc_bluetooth::opp_client::{Client, Progress};

#[derive(Default)]
struct Mem {
    name: Vec<u8>,
    data: Vec<u8>,
    done: Option<bool>,
}
impl Sink for Mem {
    fn begin(&mut self, name: &[u8], _: Option<u32>) -> Offer {
        self.name = name.to_vec();
        Offer::Accept
    }
    fn data(&mut self, b: &[u8]) -> bool {
        self.data.extend_from_slice(b);
        true
    }
    fn end(&mut self, ok: bool) {
        self.done = Some(ok);
    }
}

fn run(file: &[u8]) -> (Client, Mem) {
    let (mut c, mut s, mut m) = (Client::new(), Opp::new(), Mem::default());
    c.begin("photo.jpg".as_bytes(), file.len());
    let mut buf = [0u8; 340];
    for _ in 0..10_000 {
        let mut idle = true;
        c.fill(if file.is_empty() { &[0] } else { file }, file.len());
        while let Some((cid, n)) = c.pop(&mut buf) {
            s.input(cid, &buf[..n], &mut m);
            idle = false;
        }
        while let Some((cid, n)) = s.pop(&mut buf) {
            c.input(cid, &buf[..n]);
            idle = false;
        }
        if idle {
            break;
        }
    }
    (c, m)
}

#[test]
fn sends_a_multi_packet_file() {
    let file: Vec<u8> = (0..5000u32).map(|i| (i * 7) as u8).collect();
    let (c, m) = run(&file);
    assert_eq!(c.progress(), Progress::Done);
    assert_eq!(m.name, b"photo.jpg");
    assert_eq!(m.data, file);
    assert_eq!(m.done, Some(true));
}

#[test]
fn sends_a_tiny_and_an_empty_file() {
    for file in [vec![1u8, 2, 3], vec![]] {
        let (c, m) = run(&file);
        assert_eq!(c.progress(), Progress::Done);
        assert_eq!(m.data, file);
    }
}

#[test]
fn longest_name_fits_the_smallest_first_packet() {
    // Name header, length header and an empty body header, in UTF-16.
    let n = sc_bluetooth::opp_client::NAME_MAX;
    assert!(3 + 3 + 2 * (n + 1) + 5 + 3 < 255);
}

/// A sink with a small buffer, like the phone's: full until it is emptied to the card.
#[derive(Default)]
struct Parts {
    buf: usize,
    data: Vec<u8>,
    done: Option<bool>,
}
impl Sink for Parts {
    fn begin(&mut self, _: &[u8], _: Option<u32>) -> Offer {
        Offer::Accept
    }
    fn data(&mut self, b: &[u8]) -> bool {
        assert!(self.ready(), "data while the buffer is full");
        self.buf += b.len();
        self.data.extend_from_slice(b);
        true
    }
    fn ready(&self) -> bool {
        self.buf < 32 * 1024
    }
    fn end(&mut self, ok: bool) {
        self.done = Some(ok);
    }
}

#[test]
fn a_big_file_waits_for_the_card() {
    let file: Vec<u8> = (0..1_500_000u32).map(|i| (i * 31 / 7) as u8).collect();
    let (mut c, mut s, mut m) = (Client::new(), Opp::new(), Parts::default());
    c.begin(b"track.mp3", file.len());
    let mut buf = [0u8; 340];
    let mut stalls = 0;
    while m.done.is_none() {
        let mut idle = true;
        c.fill(&file, file.len());
        while let Some((cid, n)) = c.pop(&mut buf) {
            s.input(cid, &buf[..n], &mut m);
            idle = false;
        }
        while let Some((cid, n)) = s.pop(&mut buf) {
            c.input(cid, &buf[..n]);
            idle = false;
        }
        if idle {
            assert!(!m.ready(), "stuck");
            m.buf = 0;
            s.resume();
            stalls += 1;
        }
    }
    assert_eq!(m.done, Some(true));
    assert!(m.data == file);
    assert!(stalls >= 40);
}

/// The phone's way of sending: a 64 KB ring, refilled from the card 32 KB at a time.
#[test]
fn a_big_file_goes_out_in_parts() {
    const PART: usize = 32 * 1024;
    let file: Vec<u8> = (0..1_500_000u32).map(|i| (i * 31 / 7) as u8).collect();
    let (mut c, mut s, mut m) = (Client::new(), Opp::new(), Mem::default());
    c.begin(b"track.mp3", file.len());
    let mut buf = [0u8; 340];
    let mut ring = vec![0u8; 2 * PART];
    let (mut loaded, mut dry) = (0, 0);
    while m.done.is_none() {
        let mut idle = true;
        c.fill(&ring, loaded);
        while let Some((cid, n)) = c.pop(&mut buf) {
            s.input(cid, &buf[..n], &mut m);
            idle = false;
        }
        while let Some((cid, n)) = s.pop(&mut buf) {
            c.input(cid, &buf[..n]);
            idle = false;
        }
        // The card is slow: first every byte in the ring goes out, then sometimes only half of them.
        let n = PART.min(file.len() - loaded);
        let room = loaded - c.sent() + n <= ring.len();
        if n > 0 && room && (idle || loaded / PART % 3 == 1) {
            let at = loaded % ring.len();
            ring[at..at + n].copy_from_slice(&file[loaded..loaded + n]);
            loaded += n;
            dry += idle as usize;
        } else {
            assert!(!idle, "stuck");
        }
    }
    assert_eq!(c.progress(), Progress::Done);
    assert_eq!(m.done, Some(true));
    assert!(m.data == file);
    assert!(dry >= 10);
}

#[test]
fn progress_of_a_huge_file_does_not_overflow() {
    let mut c = Client::new();
    c.begin(b"film.avi", u32::MAX as usize);
    assert_eq!(c.progress(), Progress::Working(0));
}
