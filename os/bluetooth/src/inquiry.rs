//! BR/EDR inquiry events. Only an exact Complete Local Name match counts as the target.
pub const TARGET: &[u8] = b"OPPO Enco Buds3 Pro";
/// Devices kept for display; later ones are only counted.
pub const KEEP: usize = 6;

/// One responding device, for display only. A name is not proof of identity.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Found {
    pub addr: [u8; 6],
    pub class: [u8; 3],
    pub rssi: Option<i8>,
    pub name: [u8; 24],
    pub name_len: u8,
    pub short_name: bool,
    pub heard: u16,
    pub target: bool,
}

#[derive(Default)]
pub struct Inquiry {
    pub reports: u16,
    pub named: u16,
    pub matched: Option<[u8; 6]>,
    pub ambiguous: bool,
    pub accepted: bool,
    pub complete: Option<u8>,
    pub devices: [Found; KEEP],
    pub found: u8,
    pub dropped: u16,
}

/// Local name from an EIR list: the complete name (type 9) if present, else the shortened one (type 8).
fn eir_name(mut list: &[u8]) -> Option<(&[u8], bool)> {
    let mut short = None;
    while let Some((&size, rest)) = list.split_first() {
        if size == 0 {
            break;
        }
        let field = rest.get(..size as usize)?;
        let name = &field[1..];
        let name = name.iter().position(|&b| b == 0).map_or(name, |n| &name[..n]);
        match field[0] {
            9 => return Some((name, false)),
            8 if short.is_none() => short = Some((name, true)),
            _ => {}
        }
        list = &rest[size as usize..];
    }
    short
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
    fn note(&mut self, addr: &[u8], class: &[u8], rssi: Option<i8>, eir: Option<&[u8]>) {
        let mut a = [0; 6];
        a.copy_from_slice(addr);
        if a == [0; 6] || a == [255; 6] {
            return;
        }
        let n = self.found as usize;
        let slot = match self.devices[..n].iter().position(|d| d.addr == a) {
            Some(i) => i,
            None if n < KEEP => {
                self.found += 1;
                self.devices[n].addr = a;
                n
            }
            None => {
                self.dropped = self.dropped.saturating_add(1);
                return;
            }
        };
        let d = &mut self.devices[slot];
        d.heard = d.heard.saturating_add(1);
        d.class.copy_from_slice(class);
        if rssi.is_some() {
            d.rssi = rssi;
        }
        if let Some((name, short)) = eir.and_then(eir_name) {
            // Keep a complete name over a later shortened one.
            if !(short && d.name_len != 0 && !d.short_name) {
                let len = name.len().min(d.name.len());
                d.name = [0; 24];
                d.name[..len].copy_from_slice(&name[..len]);
                d.name_len = len as u8;
                d.short_name = short;
                d.target = !short && name.eq_ignore_ascii_case(TARGET);
            }
        }
    }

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
                self.note(&p[1..7], &p[9..12], Some(p[14] as i8), Some(&p[15..]));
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
            (kind @ (2 | 0x22), [count, rest @ ..])
                if self.accepted && rest.len() == 14 * (*count as usize) =>
            {
                // Each parameter is an array over all responses (HCI Inquiry Result layout).
                let n = *count as usize;
                self.reports = self.reports.saturating_add(n as u16);
                let class_at = if kind == 2 { 9 * n } else { 8 * n };
                for i in 0..n {
                    let rssi = (kind == 0x22).then(|| rest[13 * n + i] as i8);
                    let class = &rest[class_at + 3 * i..class_at + 3 * i + 3];
                    self.note(&rest[6 * i..6 * i + 6], class, rssi, None);
                }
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

#[test]
fn keeps_devices_for_display() {
    let mut scan = Inquiry::default();
    assert!(scan.event(&[4, 15, 4, 0, 1, 1, 4]));
    // Inquiry Result with RSSI, two responses, parameter arrays.
    let mut ev = [0u8; 3 + 1 + 28];
    ev[..4].copy_from_slice(&[4, 0x22, 29, 2]);
    let r = &mut ev[4..];
    r[..6].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
    r[6..12].copy_from_slice(&[7, 8, 9, 10, 11, 12]);
    r[16..19].copy_from_slice(&[0x04, 0x04, 0x24]);
    r[19..22].copy_from_slice(&[0x0c, 0x02, 0x5a]);
    r[26] = (-60i8) as u8;
    r[27] = (-80i8) as u8;
    assert!(scan.event(&ev));
    assert_eq!(scan.found, 2);
    assert_eq!(scan.devices[0].class, [0x04, 0x04, 0x24]);
    assert_eq!(scan.devices[1].rssi, Some(-80));
    // Extended result for the first device, with the target name.
    let mut e = [0u8; 258];
    e[..4].copy_from_slice(&[4, 0x2f, 255, 1]);
    e[4..10].copy_from_slice(&[1, 2, 3, 4, 5, 6]);
    e[12..15].copy_from_slice(&[0x04, 0x04, 0x24]);
    e[17] = (-55i8) as u8;
    e[18] = 1 + TARGET.len() as u8;
    e[19] = 9;
    e[20..20 + TARGET.len()].copy_from_slice(TARGET);
    assert!(scan.event(&e));
    let d = scan.devices[0];
    assert_eq!((d.heard, d.rssi, d.target, d.short_name), (2, Some(-55), true, false));
    assert_eq!(&d.name[..d.name_len as usize], &TARGET[..24.min(TARGET.len())]);
    assert_eq!(scan.found, 2);
    // A later shortened name does not replace the complete one.
    e[19] = 8;
    e[20] = b'X';
    assert!(scan.event(&e));
    assert!(scan.devices[0].target);
    // Zero addresses are never listed.
    e[4..10].copy_from_slice(&[0; 6]);
    assert!(scan.event(&e));
    assert_eq!(scan.found, 2);
}
