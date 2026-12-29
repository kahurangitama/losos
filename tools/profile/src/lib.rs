//! What a phone with an SC6531E is made of, read from its own firmware: a dump of 4 to 16 MiB goes in, a `Profile` comes out. Nothing in here
//! knows a model; whatever is not found is said so, never guessed. The same code runs in `mkapp profile` and, as WebAssembly, in the installer.
//! `Profile::passport` packs it for our system (`sc_hal::phone`).
pub mod keys;
pub mod own;
pub mod panels;
pub mod pins;
pub mod thumb;

use panels::{Panel, Step};
use std::fmt::Write;

pub(crate) fn word(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().unwrap()))
}

/// The boot ROM starts the flash only with this word at 0x20.
const HEADER: u32 = 0x3635_3632;
const MIB: usize = 1 << 20;
/// Sizes that our screens are drawn for, each in an image of its own.
const SCREENS: [(u32, u32); 4] = [(240, 320), (128, 160), (120, 160), (160, 128)];

pub struct Profile {
    /// Bytes of the chip; the dump may repeat it.
    pub flash: usize,
    pub chip: Option<String>,
    /// From the first on the flash holds what is the phone's own, never to be written; at the second begin its calibration and numbers.
    pub own: Option<(usize, usize)>,
    /// Where the vendor's software begins to run.
    pub start: Option<u32>,
    pub pins: Option<(usize, Vec<(u32, u32)>)>,
    /// GPIOs and their levels at the start; empty if there is no such table.
    pub lines: Vec<(u32, u32)>,
    pub keys: Option<(usize, [u16; keys::PLACES])>,
    pub panels: Vec<Panel>,
    /// Names of cameras in the firmware. A hint only: the E281 has another one than its firmware names.
    pub cameras: Vec<String>,
}

/// A dump that is too long repeats itself.
fn size(d: &[u8]) -> usize {
    let mut n = d.len();
    while n > MIB && n % 2 == 0 && d[..n / 2] == d[n / 2..n] {
        n /= 2;
    }
    n
}

pub fn read(dump: &[u8]) -> Result<Profile, String> {
    if dump.len() < MIB || dump.len() > 64 * MIB {
        return Err("this is not a whole copy of a phone's flash".into());
    }
    if word(dump, 0x20) != Some(HEADER) {
        return Err("this is not the software of an SC6531E phone".into());
    }
    let flash = size(dump);
    let d = &dump[..flash];
    let start = word(d, 0x24).filter(|a| a % 4 == 0 && (0x40..flash as u32).contains(a));
    Ok(Profile {
        flash,
        chip: text(d, |s| s.find("SC6531").map(|i| s[i..].to_string())).into_iter().next(),
        own: own::line(d),
        start,
        pins: pins::find(d),
        lines: pins::lines(d),
        keys: keys::find(d),
        panels: panels::find(d),
        cameras: text(d, |s| {
            let known = ["GC0", "GC6", "BF3", "BF2", "OV7", "SP0", "HI70", "SIV1"].iter().any(|p| s.starts_with(p));
            (known && (6..=7).contains(&s.len()) && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())).then(|| s.to_string())
        }),
    })
}

/// Words of the firmware that `pick` takes, each once.
fn text(d: &[u8], pick: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for s in d.split(|c| !(0x20..0x7f).contains(c)).filter(|s| s.len() >= 6) {
        if let Some(t) = pick(core::str::from_utf8(s).unwrap()) {
            if !all.contains(&t) { all.push(t) }
        }
    }
    all
}

impl Profile {
    /// The key that has to be held for the download, by the vendor's code.
    pub fn boot_key(&self) -> Option<u16> {
        self.keys.map(|(_, t)| t[0]).filter(|k| *k != 0xffff)
    }

    /// What stands between this phone and our system.
    pub fn missing(&self) -> Vec<&'static str> {
        let mut m = vec![];
        if self.start.is_none() { m.push("start") }
        if self.own.is_none() { m.push("own") }
        if self.pins.is_none() { m.push("pins") }
        if self.keys.is_none() { m.push("keys") }
        if self.panels.is_empty() { m.push("panel") } else {
            if !self.panels.iter().any(|p| p.init.is_ok()) { m.push("panel_commands") }
            // The firmware knows panels of other phones too. As long as the phone was not asked which one it has, each could be it. Of two
            // panels on one bus the first is the main one.
            let two = self.panels.iter().any(|p| !p.lines.is_empty());
            if self.panels.iter().filter(|p| !two || p.select == 0).any(|p| !SCREENS.contains(&(p.width, p.height))) { m.push("screen_size") }
        }
        m
    }

    /// What our system has to know of this phone, for the place in its image. No part is allowed that nobody has tried on such a board: that is
    /// not to be read from the firmware.
    pub fn passport(&self) -> Result<Vec<u32>, String> {
        use sc_hal::phone;
        let (Some((_, pins)), Some((_, keys))) = (&self.pins, &self.keys) else { return Err(format!("not known of this phone: {}", self.missing().join(", "))) };
        // no torch, no power bank: the numbers of the vendor's table mean other things on other boards
        let mut w = vec![phone::MAGIC, 0, 0, 0, u32::MAX, pins.len() as u32];
        w.extend(pins.iter().flat_map(|p| [p.0, p.1]));
        // the main one only, chosen and with the light on it
        let main: Vec<(&Panel, u32, &Vec<Step>)> = self.panels.iter().filter(|p| p.select == 0 && SCREENS.contains(&(p.width, p.height)))
            .filter_map(|p| Some((p, p.id()?, p.init.as_ref().ok()?))).collect();
        let Some((first, ..)) = main.first() else { return Err("none of its panels is known".into()) };
        let mut own = first.lines.clone();
        if let Some(l) = first.light {
            own.extend(self.panels.iter().filter_map(|p| p.light).filter(|o| *o != l).map(|o| (o, 0)).take(1));
            own.push((l, 1));
        }
        let all = self.lines.iter().filter(|l| l.0 < 80 && !own.iter().any(|o| o.0 == l.0)).chain(&own);
        let lines: Vec<u32> = all.map(|l| l.0 | l.1 << 8).collect();
        w.push(lines.len() as u32);
        w.extend(lines);
        w.extend(keys.chunks(2).map(|k| k[0] as u32 | (k[1] as u32) << 16));
        w.push(main.len() as u32);
        for (p, id, steps) in main {
            let t = p.times;
            w.extend([id, p.width | p.height << 16, p.select, t[0] | t[1] << 16, t[2] | t[3] << 16, t[4] | t[5] << 16]);
            let mut b: Vec<u8> = vec![];
            for s in steps {
                match s {
                    Step::Wait(ms) => b.extend([0, *ms as u8, (*ms >> 8) as u8]),
                    Step::Send(c, d) => { b.extend([d.len() as u8 + 1, *c]); b.extend(d) }
                }
            }
            w.push(b.len() as u32);
            b.resize(b.len().next_multiple_of(4), 0);
            w.extend(b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())));
        }
        if w.len() > phone::WORDS {
            return Err("this phone's description is too long".into());
        }
        w[1] = w.len() as u32;
        w[2] = phone::sum(&w[3..]);
        phone::Phone::new(&w).ok_or("this phone's description does not read back")?;
        Ok(w)
    }

    pub fn json(&self) -> String {
        let mut s = String::from("{\n");
        let text = |t: &Option<String>| t.as_ref().map_or("null".into(), |t| format!("{t:?}"));
        let key = |k: u16| keys::name(k).map_or(format!("\"{k:#04x}\""), |n| format!("{n:?}"));
        let _ = writeln!(s, "  \"format\": 1,\n  \"flash_bytes\": {},\n  \"chip\": {},", self.flash, text(&self.chip));
        let _ = writeln!(s, "  \"start\": {},", self.start.map_or("null".into(), |a| format!("\"{a:#x}\"")));
        let _ = writeln!(s, "  \"own\": {},", self.own.map_or("null".into(), |a| format!("[{}, {}]", a.0, a.1)));
        let _ = writeln!(s, "  \"boot_key\": {},", self.boot_key().map_or("null".into(), key));
        let _ = writeln!(s, "  \"missing\": {:?},", self.missing());
        let _ = writeln!(s, "  \"cameras_named\": {:?},", self.cameras);
        let keys: Vec<String> = self.keys.iter().flat_map(|(_, t)| t.iter().enumerate().filter(|k| *k.1 != 0xffff).map(|(i, k)| format!("\"{i}\": {}", key(*k)))).collect();
        let _ = writeln!(s, "  \"keys\": {{{}}},", keys.join(", "));
        let pins: Vec<String> = self.pins.iter().flat_map(|(_, t)| t.iter().map(|(a, v)| format!("[\"{a:#x}\", {v}]"))).collect();
        let _ = writeln!(s, "  \"pins\": [{}],", pins.join(", "));
        let _ = writeln!(s, "  \"lines\": {},", format!("{:?}", self.lines).replace('(', "[").replace(')', "]"));
        s.push_str("  \"panels\": [");
        for (i, p) in self.panels.iter().enumerate() {
            let _ = write!(s, "{}\n    {{\"at\": \"{:#x}\", \"name\": {}, \"width\": {}, \"height\": {}, \"times\": {:?}, \"select\": {}, \"id\": {}, \"lines\": {}, \"light\": {}, ", if i > 0 { "," } else { "" }, p.at, text(&p.name), p.width, p.height, p.times, p.select, p.id().map_or("null".into(), |i| i.to_string()), format!("{:?}", p.lines).replace('(', "[").replace(')', "]"), p.light.map_or("null".into(), |l| l.to_string()));
            match &p.init {
                Ok(steps) => {
                    let steps: Vec<String> = steps.iter().map(|s| match s {
                        Step::Send(c, d) => format!("[{}]", core::iter::once(c).chain(d).map(|b| b.to_string()).collect::<Vec<_>>().join(",")),
                        Step::Wait(ms) => format!("{{\"wait\":{ms}}}"),
                    }).collect();
                    let _ = write!(s, "\"init\": [{}]}}", steps.join(","));
                }
                Err(e) => { let _ = write!(s, "\"init\": null, \"why\": {e:?}}}"); }
            }
        }
        s.push_str("\n  ]\n}\n");
        s
    }
}

/// For the installer: `buffer(n)` gives room for a dump, `profile(at, n)` takes it back and gives the place of a text: its length, 1 if it is a
/// profile or 0 if it says what is wrong, then the bytes.
#[cfg(target_arch = "wasm32")]
mod web {
    #[no_mangle]
    pub extern "C" fn buffer(n: usize) -> *mut u8 {
        Box::into_raw(vec![0u8; n].into_boxed_slice()) as *mut u8
    }
    fn told(r: Result<Vec<u8>, String>) -> *const u8 {
        let (good, s) = match r { Ok(b) => (1u32, b), Err(e) => (0, e.into_bytes()) };
        let mut out = (s.len() as u32).to_le_bytes().to_vec();
        out.extend(good.to_le_bytes());
        out.extend(s);
        Box::leak(out.into_boxed_slice()).as_ptr()
    }
    /// # Safety
    /// `at` comes from `buffer(n)` and is not used again.
    #[no_mangle]
    pub unsafe extern "C" fn profile(at: *mut u8, n: usize) -> *const u8 {
        // SAFETY: the box that `buffer` gave away.
        let dump = unsafe { Box::from_raw(core::ptr::slice_from_raw_parts_mut(at, n)) };
        told(crate::read(&dump).map(|p| p.json().into_bytes()))
    }
    /// The same for the passport.
    ///
    /// # Safety
    /// As `profile`.
    #[no_mangle]
    pub unsafe extern "C" fn passport(at: *mut u8, n: usize) -> *const u8 {
        // SAFETY: the box that `buffer` gave away.
        let dump = unsafe { Box::from_raw(core::ptr::slice_from_raw_parts_mut(at, n)) };
        told(crate::read(&dump).and_then(|p| p.passport()).map(|w| w.iter().flat_map(|w| w.to_le_bytes()).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(d: &mut [u8], at: usize, w: &[u32]) {
        w.iter().enumerate().for_each(|(i, w)| d[at + i * 4..at + i * 4 + 4].copy_from_slice(&w.to_le_bytes()));
    }
    fn code(d: &mut [u8], at: usize, ops: &[u16]) {
        ops.iter().enumerate().for_each(|(i, o)| d[at + i * 2..at + i * 2 + 2].copy_from_slice(&o.to_le_bytes()));
    }
    /// `bl` from `at` to `to`.
    fn bl(at: usize, to: usize) -> [u16; 2] {
        let by = to as i32 - at as i32 - 4;
        [0xf000 | (by >> 12 & 0x7ff) as u16, 0xf800 | (by >> 1 & 0x7ff) as u16]
    }
    /// A made-up phone: no byte of a real one.
    fn made_up() -> Vec<u8> {
        let mut d = vec![0u8; 2 * MIB];
        put(&mut d, 0x20, &[HEADER, 0x5000]);
        d[0x6000..0x600b].copy_from_slice(b"\0SC6531EFM\0");
        let pins: Vec<u32> = (0..40).flat_map(|i| [0x8c00_0004 + i * 4, 0x2000 + i]).chain([u32::MAX; 2]).collect();
        put(&mut d, 0x7000, &pins);
        put(&mut d, 0x7800, &[u32::MAX, u32::MAX, 0, 1, 0, 3, 0, 4, 1 | 1 << 16, 0, 4, 0xffff, 2, 5]);
        let keys: [u16; 40] = core::array::from_fn(|i| match i { 0 => 0x0d, 1 => 1, 2..=11 => 0x2e + i as u16, 12 => 0x23, 13 => 0x2a, 20 => 0x2c, _ => 0xffff });
        code(&mut d, 0x8002, &keys);
        // the driver: init at 0x9000, sleep at 0x9100; elsewhere 0x20001 sends, 0x20101 sends data, 0x20201 waits
        let mut at = 0x9000;
        code(&mut d, at, &[0xb510]);
        at += 2;
        for (f, a) in [(0x20200, 20), (0x20000, 0x11), (0x20200, 120), (0x20000, 0x36), (0x20100, 0xc8), (0x20000, 0x29)] {
            code(&mut d, at, &[0x2101, 0x2000 | a]);
            code(&mut d, at + 4, &bl(at + 4, f));
            at += 8;
        }
        code(&mut d, at, &[0xbd10]);
        at = 0x9100;
        code(&mut d, at, &[0xb510]);
        at += 2;
        for (f, a) in [(0x20000, 0x28), (0x20200, 20), (0x20000, 0x10)] {
            code(&mut d, at, &[0x2101, 0x2000 | a]);
            code(&mut d, at + 4, &bl(at + 4, f));
            at += 8;
        }
        code(&mut d, at, &[0xbd10]);
        put(&mut d, 0xa000, &[60, 120, 120, 40, 50, 50, 128, 160, 1, 0, 2, 0xa000, 0xa040]);
        put(&mut d, 0xa040, &[0x9001, 0x9101, 0x9001, 0x9001, 0x9001, 0x9001, 0x9001, 0x9001, 0x9001, 0x9001, 0, 0x9001]);
        d[MIB + 5] = 1; // the halves differ
        put(&mut d, 0x3d8, &[0x1d_0000, 2 << 20, 0x1c_0000, 0x1c_8000]);
        (1..=45).for_each(|id| put(&mut d, 0x1c_0004 + (id as usize - 1) * 8, &[id | 4 << 16, 7]));
        put(&mut d, 0x1c_0004 + 45 * 8, &[u32::MAX]);
        d
    }

    #[test]
    fn everything_of_a_phone_is_found() {
        let d = made_up();
        let p = read(&d).unwrap();
        assert_eq!((p.flash, p.chip.as_deref(), p.start), (2 * MIB, Some("SC6531EFM"), Some(0x5000)));
        assert_eq!(p.own, Some((0x1c_0000, 0x1c_0000)));
        assert_eq!(p.pins.as_ref().map(|p| (p.0, p.1.len(), p.1[3])), Some((0x7000, 40, (0x8c00_0010, 0x2003))));
        assert_eq!(p.lines, [(3, 0), (1, 1)], "only what is an output");
        assert_eq!((p.keys.unwrap().0, p.boot_key()), (0x8002, Some(0x0d)));
        let [panel] = &p.panels[..] else { panic!("{:?}", p.panels) };
        assert_eq!((panel.width, panel.height, panel.select), (128, 160, 1));
        let steps = [Step::Wait(20), Step::Send(0x11, vec![]), Step::Wait(120), Step::Send(0x36, vec![0xc8]), Step::Send(0x29, vec![])];
        assert_eq!(panel.init.as_ref().unwrap()[..], steps);
        assert!(p.missing().is_empty(), "there is a design for this size");
        let mut other = d.clone();
        put(&mut other, 0xa000 + 24, &[176, 220]);
        assert_eq!(read(&other).unwrap().missing(), ["screen_size"]);
        let j = p.json();
        assert!(j.contains("\"boot_key\": \"ok\"") && j.contains("[54,200]") && j.contains("\"20\": \"0x2c\""), "{j}");
    }

    #[test]
    fn two_panels_on_one_bus_are_told_apart() {
        let mut d = made_up();
        // the one that is there asks with GPIO 22 low and 28 high; a second one at chip select 0 has the plain driver
        code(&mut d, 0x9180, &[0xb510]);
        let mut at = 0x9182;
        for (f, a, b) in [(0x20000, 0xdb, 1), (0x20300, 22, 0), (0x20300, 28, 1), (0x20300, 28, 1), (0x20300, 22, 0)] {
            code(&mut d, at, &[0x2100 | b, 0x2000 | a]);
            code(&mut d, at + 4, &bl(at + 4, f));
            at += 8;
        }
        code(&mut d, at, &[0xbd10]);
        put(&mut d, 0xa040 + 44, &[0x9181]);
        let mut main = d[0x9000..0x9180].to_vec();
        main.chunks_exact_mut(2).filter(|c| *c == [1, 0x21]).for_each(|c| c[0] = 0);
        d[0xb000..0xb180].copy_from_slice(&main);
        for (from, n) in [(0xb000, 6), (0xb100, 3)] {
            (0..n).for_each(|i| { let at = from + 2 + i * 8 + 4; let to = [[0x20200, 0x20000, 0x20200, 0x20000, 0x20100, 0x20000], [0x20000, 0x20200, 0x20000, 0, 0, 0]][(n == 3) as usize][i]; code(&mut d, at, &bl(at, to)) });
        }
        put(&mut d, 0xa100, &[60, 120, 120, 40, 50, 50, 240, 320, 1, 0, 2, 0xa100, 0xa140]);
        put(&mut d, 0xa140, &[0xb001, 0xb101, 0xb001, 0xb001, 0xb001, 0xb001, 0xb001, 0xb001, 0xb001, 0xb001, 0, 0xb001]);
        put(&mut d, 0xc000, &[1, 0, 0xffff_0001, 0, 3, 3, 1 << 16 | 1, 0x9101, 9, 0, 3 << 16 | 1, 0, 90, 3, 24 << 16 | 1, 0x9101, 91]);
        let p = read(&d).unwrap();
        assert_eq!(p.panels.iter().map(|p| p.light).collect::<Vec<_>>(), [Some(24), Some(1)]);
        let told: Vec<_> = p.panels.iter().map(|p| (p.width, p.select, p.lines.clone())).collect();
        assert_eq!(told, [(128, 1, vec![(22, 0), (28, 1)]), (240, 0, vec![(22, 1), (28, 0)])]);
        assert!(p.missing().is_empty(), "the main one fits");
        // its controller is not known: no passport. With commands of a known one there is
        assert!(p.passport().is_err());
        let mut p = p;
        p.panels[1].init = Ok(vec![Step::Wait(300), Step::Send(0xfe, vec![]), Step::Send(0xc3, vec![1]), Step::Send(0xc9, vec![2, 3])]);
        let w = p.passport().unwrap();
        let q = sc_hal::phone::Phone::new(&w).unwrap();
        assert_eq!((q.pins().count(), q.pins().nth(3), q.lines().collect::<Vec<_>>()), (40, Some((0x8c00_0010, 0x2003)), vec![(3, false), (22, true), (28, false), (24, false), (1, true)]));
        assert_eq!((q.key(0), q.key(20), q.key(30), q.matrix()), (Some(0x0d), Some(0x2c), None, (0x1f, 0x17)));
        struct Heard(Vec<Step>);
        impl sc_hal::LcdBus for Heard {
            fn write_cmd(&mut self, c: u8) { self.0.push(Step::Send(c, vec![])) }
            fn write_data(&mut self, d: &[u8]) { if let Some(Step::Send(_, all)) = self.0.last_mut() { all.extend(d) } }
            fn read(&mut self, _: u8, _: u8) -> u32 { 0 }
            fn delay_ms(&mut self, ms: u32) { self.0.push(Step::Wait(ms)) }
        }
        let (mut heard, panel) = (Heard(vec![]), q.panels().next().unwrap());
        panel.init(&mut heard);
        assert_eq!((panel.id, panel.width, panel.timing.rlpw, &heard.0), (0x9307, 240, 120, p.panels[1].init.as_ref().unwrap()));
        assert!(p.json().contains("\"lines\": [[22, 1], [28, 0]]"));
    }

    #[test]
    fn a_dump_that_repeats_is_one_chip() {
        let d = made_up();
        assert_eq!(read(&[&d[..], &d[..]].concat()).unwrap().flash, 2 * MIB);
    }

    #[test]
    fn what_is_not_there_is_said() {
        let mut d = made_up();
        d[0x7000..0xa100].fill(0);
        assert_eq!(read(&d).unwrap().missing(), ["pins", "keys", "panel"]);
        assert!(read(&d[..1000]).is_err());
        d[0x20] = 0;
        assert!(read(&d).is_err());
    }
}
