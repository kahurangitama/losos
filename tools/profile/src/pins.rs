//! The table of the pins: a run of `(address, value)` pairs, pin registers from 0x8c00_0000 on and a few of the analog die, that ends with
//! two words of ones. And the table of the lines (GPIO) that the vendor's software sets right after it: what a board switches with them differs
//! from phone to phone.

fn is_entry(a: u32) -> bool {
    a & 3 == 0 && ((0x8c00_0000..0x8c00_0400).contains(&a) || (0x8200_1000..0x8200_2000).contains(&a))
}

/// The longest whole run that starts at the first pin register. Gives its place too.
pub fn find(flash: &[u8]) -> Option<(usize, Vec<(u32, u32)>)> {
    let pair = |o: usize| Some((crate::word(flash, o)?, crate::word(flash, o + 4)?));
    let mut best: Option<(usize, Vec<(u32, u32)>)> = None;
    for o in (0..flash.len()).step_by(4) {
        if crate::word(flash, o) != Some(0x8c00_0004) {
            continue;
        }
        let mut v = Vec::new();
        while let Some((a, x)) = pair(o + v.len() * 8) {
            if (a, x) == (u32::MAX, u32::MAX) {
                if v.len() >= 30 && best.as_ref().is_none_or(|b| v.len() > b.1.len()) {
                    best = Some((o, v));
                }
                break;
            }
            if !is_entry(a) || x > 0xff_ffff {
                break;
            }
            v.push((a, x));
        }
    }
    best
}

/// Lines that are set as outputs at the start: number and level. An entry is number and level (halfwords), 0 = output or 1 = input, and what
/// it is for; two words of ones stand before the first one, a number 0xffff behind the last. The longest such table counts.
pub fn lines(flash: &[u8]) -> Vec<(u32, u32)> {
    let mut best: Vec<(u32, u32)> = vec![];
    for o in (0..flash.len().saturating_sub(8)).step_by(4) {
        if crate::word(flash, o) != Some(u32::MAX) || crate::word(flash, o + 4) != Some(u32::MAX) {
            continue;
        }
        let (mut all, mut at) = (vec![], o + 8);
        while let (Some(a), Some(way), Some(kind)) = (crate::word(flash, at), crate::word(flash, at + 4), crate::word(flash, at + 8)) {
            let (line, level) = (a & 0xffff, a >> 16);
            if line == 0xffff {
                // two are the least that tell a table from chance
                if level == 0 && all.len() >= 2 && all.len() > best.len() {
                    best = all.iter().filter(|e: &&(u32, u32, u32)| e.2 == 0).map(|e| (e.0, e.1)).collect();
                }
                break;
            }
            if line >= 128 || level > 1 || way > 1 || kind > 8 || all.iter().any(|e| e.0 == line) {
                break;
            }
            all.push((line, level, way));
            at += 12;
        }
    }
    best
}

/// The lines that let the light through to the main and to the second panel. The vendor's table of what a board has: number, kind, polarity and
/// line (halfwords), function. The light is number 3 of kind 3; the second one follows somewhere with the same function and a line of its own.
pub fn lights(flash: &[u8]) -> Option<(u32, u32)> {
    let entry = |o: usize| -> Option<[u32; 4]> {
        let w: [u32; 4] = [crate::word(flash, o)?, crate::word(flash, o + 4)?, crate::word(flash, o + 8)?, crate::word(flash, o + 12)?];
        (w[0] < 128 && w[1] < 4 && w[2] & 0xffff < 2).then_some(w)
    };
    (0..flash.len()).step_by(4).filter_map(|o| entry(o).map(|e| (o, e))).find_map(|(o, e)| {
        let line = e[2] >> 16;
        if e[0] != 3 || e[1] != 3 || e[3] & 1 == 0 || e[3] as usize >= flash.len() || !(1..64).contains(&line) {
            return None;
        }
        (1..128).map_while(|i| entry(o + i * 16)).find(|n| n[3] == e[3] && n[1] == 3 && n[2] >> 16 != line && (1..64).contains(&(n[2] >> 16))).map(|n| (line, n[2] >> 16))
    })
}
