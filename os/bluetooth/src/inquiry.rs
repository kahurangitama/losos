//! BR/EDR inquiry events. Only retain an exact Complete Local Name match.
pub const TARGET: &[u8] = b"OPPO Enco Buds3 Pro";

#[derive(Default)]
pub struct Inquiry {
    pub reports: u16,
    pub named: u16,
    pub matched: Option<[u8; 6]>,
    pub ambiguous: bool,
    pub accepted: bool,
    pub complete: Option<u8>,
}

fn target_name(mut list: &[u8]) -> Option<bool> {
    while let Some((&size, rest)) = list.split_first() {
        if size == 0 {
            break;
        }
        let field = rest.get(..size as usize)?;
        if field[0] == 9 {
            let name = &field[1..];
            return Some(
                name.strip_suffix(&[0])
                    .unwrap_or(name)
                    .eq_ignore_ascii_case(TARGET),
            );
        }
        list = &rest[size as usize..];
    }
    None
}

impl Inquiry {
    /// Accept one complete H4 event. Never treat a name as authentication.
    pub fn event(&mut self, b: &[u8]) -> bool {
        if b.len() < 3 || b[0] != 4 || b.len() != b[2] as usize + 3 || self.complete.is_some() {
            return false;
        }
        match (b[1], &b[3..]) {
            (0x0f, [status, _, 1, 4]) => {
                if *status == 0 {
                    self.accepted = true
                } else {
                    self.complete = Some(*status)
                }
            }
            (1, [status]) if self.accepted => self.complete = Some(*status),
            (0x2f, p) if self.accepted && p.len() == 255 && p[0] == 1 => {
                self.reports = self.reports.saturating_add(1);
                if let Some(hit) = target_name(&p[15..]) {
                    self.named = self.named.saturating_add(1);
                    if hit {
                        let mut addr = [0; 6];
                        addr.copy_from_slice(&p[1..7]);
                        if addr == [0; 6] || addr == [255; 6] {
                            return false;
                        }
                        if self.matched.is_some_and(|a| a != addr) {
                            self.ambiguous = true;
                        } else {
                            self.matched = Some(addr);
                        }
                    }
                }
            }
            (2 | 0x22, [count, rest @ ..])
                if self.accepted && rest.len() == 14 * (*count as usize) =>
            {
                self.reports = self.reports.saturating_add(*count as u16);
            }
            _ => return false,
        }
        true
    }
}

#[test]
fn bounded_complete_names() {
    let mut scan = Inquiry::default();
    let mut ev = [0; 258];
    ev[..5].copy_from_slice(&[4, 47, 255, 1, 2]);
    assert!(!scan.event(&ev));
    assert!(scan.event(&[4, 15, 4, 0, 1, 1, 4]));
    ev[18] = 255;
    assert!(scan.event(&ev));
    assert_eq!(scan.named, 0);
    ev[18] = 1 + TARGET.len() as u8;
    ev[19] = 8;
    ev[20..20 + TARGET.len()].copy_from_slice(TARGET);
    assert!(scan.event(&ev));
    assert!(scan.matched.is_none());
    ev[19] = 9;
    assert!(scan.event(&ev));
    assert!(scan.event(&ev));
    assert!(!scan.ambiguous);
    assert!(scan.matched.is_some());
    ev[4] = 3;
    assert!(scan.event(&ev));
    assert!(scan.ambiguous);
    assert!(scan.event(&[4, 1, 1, 0]));
    assert!(!scan.event(&ev));
}

#[test]
fn rejects_truncation_and_wrong_transaction() {
    let mut scan = Inquiry::default();
    assert!(!scan.event(&[4, 1, 1, 0]));
    assert!(!scan.event(&[4, 15, 4, 0, 1, 2, 4]));
    assert!(scan.event(&[4, 15, 4, 0, 1, 1, 4]));
    let mut event = [0; 258];
    event[..5].copy_from_slice(&[4, 47, 255, 1, 1]);
    for len in 0..event.len() {
        assert!(!scan.event(&event[..len]));
    }
    assert_eq!(scan.reports, 0);
    event[18..22].copy_from_slice(&[3, 3, 0x0b, 0x11]);
    event[22] = TARGET.len() as u8 + 2;
    event[23] = 9;
    event[24..24 + TARGET.len()].copy_from_slice(TARGET);
    event[24 + TARGET.len()] = b'X';
    assert!(scan.event(&event));
    assert_eq!(scan.named, 1);
    assert!(scan.matched.is_none());
    event[24 + TARGET.len()] = 0;
    assert!(scan.event(&event));
    assert_eq!(scan.matched, Some([1, 0, 0, 0, 0, 0]));
}

/// Event-only H4 stream for the discovery phase (no ACL link yet).
pub struct Stream {
    frame: [u8; 258],
    used: usize,
    pub frames: u32,
    pub results: u32,
    pub ignored: u32,
    pub stray: u32,
}

impl Stream {
    pub const fn new() -> Self {
        Self {
            frame: [0; 258],
            used: 0,
            frames: 0,
            results: 0,
            ignored: 0,
            stray: 0,
        }
    }
    pub fn pending(&self) -> usize {
        self.used
    }
    pub fn feed(&mut self, scan: &mut Inquiry, bytes: &[u8]) {
        for &byte in bytes {
            if self.used == 0 && byte != 4 {
                self.stray += 1;
                continue;
            }
            self.frame[self.used] = byte;
            self.used += 1;
            if self.used >= 3 && self.used == 3 + self.frame[2] as usize {
                self.frames += 1;
                if matches!(self.frame[1], 2 | 0x22 | 0x2f) {
                    self.results += 1
                }
                if !scan.event(&self.frame[..self.used]) {
                    self.ignored += 1
                }
                self.used = 0;
            }
        }
    }
}

#[test]
fn fragmented_events_and_counts() {
    let mut bytes = [0; 29];
    bytes[..7].copy_from_slice(&[4, 15, 4, 0, 1, 1, 4]);
    bytes[7..11].copy_from_slice(&[4, 2, 15, 1]);
    bytes[25..].copy_from_slice(&[4, 1, 1, 0]);
    for split in 0..=bytes.len() {
        let mut stream = Stream::new();
        let mut scan = Inquiry::default();
        stream.feed(&mut scan, &bytes[..split]);
        stream.feed(&mut scan, &bytes[split..]);
        assert_eq!(
            (
                stream.frames,
                stream.results,
                stream.ignored,
                stream.stray,
                stream.pending()
            ),
            (3, 1, 0, 0, 0)
        );
        assert_eq!(scan.complete, Some(0));
        assert_eq!(scan.reports, 1);
    }
}
