//! The panels the firmware can drive. The chip maker's structure of one: width, height, 1, 0, 2, then where its six times (ns) and its table of
//! functions are. The functions are run (`thumb`), so the commands come out whatever the controller is.
use crate::{thumb, word};

/// What is sent to a panel.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// A command and its data.
    Send(u8, Vec<u8>),
    Wait(u32),
}

#[derive(Debug, Clone)]
pub struct Panel {
    pub at: usize,
    pub width: u32,
    pub height: u32,
    /// rcss, rlpw, rhpw, wcss, wlpw, whpw.
    pub times: [u32; 6],
    /// Chip select of the bus.
    pub select: u32,
    /// Lines (GPIO, level) that choose this one of two panels on the same bus: each has one that is low while it listens.
    pub lines: Vec<(u32, u32)>,
    /// The GPIO that has to be high for the light to reach this panel, where two share one light.
    pub light: Option<u32>,
    /// What brings it up; or why that is not known.
    pub init: Result<Vec<Step>, String>,
    /// Names of controllers that stand in its driver.
    pub name: Option<String>,
}

/// Controllers that are told apart: name, what they answer to 04h (24 bits), and commands that only this one of those here gets.
const KINDS: [(&str, u32, &[u8]); 4] = [("GC9307", 0x00_9307, &[0xfe, 0xc3, 0xc9]), ("ST7789", 0x85_8552, &[0xb7, 0xbb, 0xc4]), ("GC9106", 0x00_9106, &[]), ("ST7735", 0x7c_89f0, &[])];

impl Panel {
    /// What this panel answers when it is asked who it is; None if its controller is not known here. Only a panel that gave this answer may
    /// get its commands: those of another could harm it.
    pub fn id(&self) -> Option<u32> {
        let steps = self.init.as_ref().ok()?;
        let sends = |c: &u8| steps.iter().any(|s| matches!(s, Step::Send(x, _) if x == c));
        KINDS.iter().find(|k| match &self.name {
            Some(n) => n.starts_with(k.0),
            None => !k.2.is_empty() && k.2.iter().all(sends),
        }).map(|k| k.1)
    }
}

const INIT: usize = 0;
const SLEEP: usize = 1;
const ASK: usize = 11;
const FUNCTIONS: usize = 12;

pub fn find(flash: &[u8]) -> Vec<Panel> {
    let mut all: Vec<Panel> = (0..flash.len().saturating_sub(28)).step_by(4).filter_map(|at| {
        let w: [u32; 7] = core::array::from_fn(|i| word(flash, at + i * 4).unwrap_or(0));
        let place = |p: u32| p >= 0x1000 && p % 4 == 0 && (p as usize) < flash.len();
        if !(64..=480).contains(&w[0]) || !(64..=480).contains(&w[1]) || w[2..5] != [1, 0, 2] || !place(w[5]) || !place(w[6]) {
            return None;
        }
        let times: [u32; 6] = core::array::from_fn(|i| word(flash, w[5] as usize + i * 4).unwrap_or(0));
        let calls: [u32; FUNCTIONS] = core::array::from_fn(|i| word(flash, w[6] as usize + i * 4).unwrap_or(0));
        // functions are Thumb code in the flash
        if !times.iter().all(|t| (1..2000).contains(t)) || calls[INIT] & 1 == 0 || calls[SLEEP] & 1 == 0 || calls.iter().any(|c| *c as usize >= flash.len()) {
            return None;
        }
        let (select, init) = match commands(flash, &calls) {
            Ok((s, i)) => (s, Ok(i)),
            Err(e) => (0, Err(e)),
        };
        Some(Panel { at, width: w[0], height: w[1], times, select, lines: lines(flash, &calls), light: None, init, name: name(flash, &calls) })
    }).collect();
    // the drivers of the other panel leave the lines to the library, which holds them the other way round
    if let Some(l) = all.iter().find(|p| !p.lines.is_empty()).map(|p| (p.select, p.lines.clone())) {
        let lights = crate::pins::lights(flash);
        all.iter_mut().for_each(|p| p.light = lights.map(|(main, second)| if p.select == 0 { main } else { second }));
        all.iter_mut().filter(|p| p.lines.is_empty() && p.select != l.0).for_each(|p| p.lines = l.1.iter().map(|(g, v)| (*g, 1 - v)).collect());
    }
    all
}

/// The function that asks a panel who it is sets the lines itself: one function is called with several GPIOs and 0 or 1 for each.
fn lines(flash: &[u8], calls: &[u32]) -> Vec<(u32, u32)> {
    let mut all = vec![];
    if calls[ASK] & 1 == 0 || thumb::run(flash, calls[ASK], [0; 2], piece(calls), |to, a, b| { all.push((to, a, b)); 0 }).is_err() {
        return vec![];
    }
    let of = |f: u32| {
        let mut set: Vec<(u32, u32)> = vec![];
        all.iter().filter(|c| c.0 == f).for_each(|c| if !set.contains(&(c.1, c.2)) { set.push((c.1, c.2)) });
        set
    };
    all.iter().map(|c| of(c.0)).find(|s| s.len() == 2 && s.iter().all(|(g, v)| (1..64).contains(g) && *v < 2) && s[0].0 != s[1].0 && s[0].1 != s[1].1).unwrap_or_default()
}

/// The code of a driver lies in one piece.
fn piece(calls: &[u32]) -> core::ops::Range<u32> {
    let c = || calls.iter().filter(|c| **c & 1 != 0).map(|c| c & !1);
    c().min().unwrap_or(0)..c().max().unwrap_or(0) + 0x100
}

/// Sleep sends 28h and 10h: this tells which function sends a command and which one waits. In `init` the third one sends data.
fn commands(flash: &[u8], calls: &[u32]) -> Result<(u32, Vec<Step>), String> {
    let inside = piece(calls);
    let told = |f: usize, arg: u32| {
        let mut all = vec![];
        thumb::run(flash, calls[f], [arg, 0], inside.clone(), |to, a, b| { all.push((to, a, b)); 0 }).map(|_| all).map_err(|e| format!("{e:x?}"))
    };
    let sleep = told(SLEEP, 1)?;
    let with = |v: u32| sleep.iter().find(|c| c.1 == v);
    let (Some(off), Some(down)) = (with(0x28), with(0x10)) else { return Err("no known way to sleep".into()) };
    if off.0 != down.0 {
        return Err("two functions send commands".into());
    }
    let (send, select) = (off.0, off.2);
    let wait = sleep.iter().find(|c| c.0 != send).map(|c| c.0);
    let mut steps: Vec<Step> = vec![];
    let mut data = None;
    for (to, a, b) in told(INIT, 0)? {
        if to == send {
            steps.push(Step::Send(a as u8, vec![]));
        } else if Some(to) == wait {
            steps.push(Step::Wait(a));
        } else if steps.iter().any(|s| matches!(s, Step::Send(..))) {
            // before the first command: resets and the like, not data
            if *data.get_or_insert(to) != to {
                return Err(format!("an unknown function at {to:#x}"));
            }
            if b != select || a > 0xff {
                return Err(format!("odd data {a:#x}, {b:#x}"));
            }
            match steps.iter_mut().rev().find(|s| matches!(s, Step::Send(..))) {
                // after 2Ch come pixels, which are no part of the start
                Some(Step::Send(0x2c, _)) => {}
                Some(Step::Send(_, d)) => d.push(a as u8),
                _ => unreachable!(),
            }
        }
    }
    let sends = |c: u8| steps.iter().any(|s| matches!(s, Step::Send(x, _) if *x == c));
    if !sends(0x11) || !sends(0x29) {
        return Err("it does not wake the panel".into());
    }
    Ok((select, steps))
}

fn name(flash: &[u8], calls: &[u32]) -> Option<String> {
    let r = piece(calls);
    let text = flash.get(r.start as usize..(r.end as usize + 0x100).min(flash.len()))?;
    let at = ["GC9", "ST7", "ILI9", "NV30", "HX8", "R61"].iter().find_map(|n| text.windows(n.len()).position(|w| w == n.as_bytes()))?;
    let s: String = text[at..].iter().take_while(|c| c.is_ascii_alphanumeric()).map(|c| *c as char).collect();
    (s.len() >= 5).then_some(s)
}
