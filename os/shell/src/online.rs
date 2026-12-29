//! What the connection to the internet does right now: the page behind "Internet" in the service menu. It draws itself anew twice a
//! second while it is open.
use crate::draw::*;
use crate::Shell;
use core::fmt::Write;
use sc_hal::dsp::Online;
use sc_nui::{Align, Font, Obj};

/// Between two pictures.
pub(crate) const EVERY_MS: u32 = 500;

const GRAPH: (i32, i32, i32, i32) = (8, pick(114, 98), WIDE - 16, pick(42, 34));

/// Thousands of bits a second, in tenths, of `bytes` in `ms`.
fn speed(bytes: u32, ms: u32) -> u32 {
    if ms == 0 { 0 } else { (bytes as u64 * 80 / ms as u64) as u32 }
}

/// What goes on, in words.
fn stage(o: &Online) -> &'static str {
    match (o.running, o.step, o.end) {
        (false, 0, _) => "Waiting for the network",
        (true, ..) if o.quiet > 2000 => "The network is silent",
        (true, 0, _) => "Joining the data network",
        (true, 1, _) => "Connecting",
        (true, 2, _) => "Looking for the server",
        (true, 3 | 4, _) if o.file.0 == 0 => "Asking the server",
        (true, 3 | 4, _) => "Loading",
        (true, ..) => "Closing",
        (false, 6, _) => "Done",
        _ => "Failed",
    }
}

impl Shell {
    pub fn set_online(&mut self, now: Online, level: u8) {
        self.online = (now, level);
    }

    pub(crate) fn online_screen(&mut self, root: Obj) {
        let (o, level) = &self.online;
        title(root, "Internet");
        let silent = o.running && o.quiet > 2000;
        root.label(8, TOP + pick(8, 0), WIDE - 64, Font::S14, if silent { accent() } else { ink() }, Align::Left, tr(stage(o)));
        let mut t = Text::new();
        t.say("{} s", &[&(o.ms / 1000)]);
        root.label(WIDE - 68, TOP + pick(8, 0), 60, Font::S14, ink2(), Align::Right, t.as_str());

        // the last three whole seconds, and the mean of all with anything in them
        let end = Online::SECONDS - 1;
        let now = if o.running { speed(o.rate[end - 3..end].iter().map(|&b| b as u32).sum(), 3000) } else { 0 };
        let busy = o.rate.iter().filter(|&&b| b > 0).count() as u32;
        let mean = speed(o.rate.iter().map(|&b| b as u32).sum(), busy * 1000);
        let mut t = Text::new();
        t.say("{}.{}", &[&(now / 10), &(now % 10)]);
        root.label(8, pick(72, 58), 84, Font::S28, ink(), Align::Left, t.as_str());
        root.label(pick(92, 76), pick(87, 72), 50, Font::S12, ink2(), Align::Left, tr("kbit/s"));
        let mut t = Text::new();
        t.say("on average {}.{}", &[&(mean / 10), &(mean % 10)]);
        root.label(122, pick(87, 72), WIDE - 130, Font::S12, ink2(), Align::Right, t.as_str());

        let (x, y, w, h) = GRAPH;
        root.rect(x, y, w, h).fill_opa(card(), 140, 4);
        let top = o.rate.iter().copied().max().unwrap_or(0).max(1000) as i32;
        let step = w / Online::SECONDS as i32;
        for (i, &b) in o.rate.iter().enumerate().filter(|b| *b.1 > 0) {
            let high = (b as i32 * (h - 4) / top).max(1);
            root.rect(x + 2 + i as i32 * step, y + h - 2 - high, step - 1, high).fill(accent(), 0);
        }

        // the file
        let (have, all) = o.file;
        root.rect(8, pick(162, 138), WIDE - 16, 6).fill(off(), 3);
        if have > 0 && all > 0 {
            root.rect(8, pick(162, 138), (GRAPH.2 as u32 * have.min(all) / all).max(6) as i32, 6).fill(accent(), 3);
        }

        // the slots of the radio channel: ours full, the one we also send in with a mark
        for slot in 0..if COMPACT { 0 } else { 8 } {
            let x = 8 + slot * 28;
            let bit = 0x80 >> slot;
            let ours = (o.down | o.up) & bit != 0;
            let cell = root.rect(x, pick(174, 149), 26, 18).fill(if ours { accent() } else { off() }, 4);
            let mut t = Text::new();
            let _ = write!(t, "{slot}");
            if o.up & bit != 0 {
                cell.rect(5, 15, 16, 2).fill(ink(), 0);
            }
            cell.label(0, 2, 26, Font::S12, if ours { ink() } else { ink2() }, Align::Center, t.as_str());
        }

        let mut rows = [Text::new(), Text::new(), Text::new(), Text::new(), Text::new()];
        let heard = o.ours + o.others + o.bad;
        let part = |n: u32| (n * 100).checked_div(heard).unwrap_or(0);
        rows[0].say("{} of 63, class {}, CS-{}", &[level, &o.class, &o.coding]);
        rows[1].say("{}% ours, {}% bad", &[&part(o.ours), &part(o.bad)]);
        rows[2].say("{}, longest {}.{} s", &[&o.holes, &(o.longest / 1000), &(o.longest / 100 % 10)]);
        rows[3].say("{} times", &[&o.moves]);
        rows[4].say("{} KB, {} connections", &[&(o.total / 1024), &o.count]);
        for (i, (name, text)) in ["Signal", "Blocks", "Pauses", "Slot changed", "Since start"].into_iter().zip(&rows).enumerate().take(if FLAT { 0 } else if COMPACT { 2 } else { 5 }) {
            let y = pick(197, 150) + i as i32 * 18;
            root.label(8, y, pick(84, 50), Font::S12, ink2(), Align::Left, tr(name));
            root.label(pick(86, 52), y, WIDE - pick(94, 60), Font::S12, ink(), Align::Right, text.as_str());
        }
        softkeys(root, "Again", "Back");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speed_in_tenths_of_a_kilobit() {
        // 2,000 bytes a second are 16 kbit/s
        assert_eq!((speed(6000, 3000), speed(0, 3000), speed(5, 0)), (160, 0, 0));
        assert_eq!(speed(20_000_000, 1000), 1_600_000);
    }

    #[test]
    fn silence_is_told_only_while_it_runs() {
        let mut o = Online { running: true, step: 4, quiet: 2500, ..Online::NONE };
        assert_eq!(stage(&o), "The network is silent");
        o.quiet = 100;
        assert_eq!(stage(&o), "Asking the server");
        o.file = (10, 100);
        assert_eq!(stage(&o), "Loading");
        (o.running, o.step, o.end, o.quiet) = (false, 6, 1, 9000);
        assert_eq!(stage(&o), "Done");
        assert_eq!(stage(&Online { running: true, ..Online::NONE }), "Joining the data network");
        assert_eq!(stage(&Online::NONE), "Waiting for the network");
        o.step = 3;
        assert_eq!(stage(&o), "Failed");
    }
}
