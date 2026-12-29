//! The wallpapers: gradients the shell draws itself, and those an extension computes (`sc_kernel::ext::Engine`). The latter are too
//! slow for every redraw, so they are painted into a frame like a photo, again and again if they are to move.
use crate::draw::{Text, HIGH, WIDE};
use core::fmt::Write;
use core::ptr::{addr_of, addr_of_mut};
use sc_abi::{wallpaper as ask, WallpaperCall};
use sc_hal::{Display, Keypad, Platform, Storage};
use sc_image::{Frame, H, W};
use sc_kernel::{ext::STYLES, System};
use sc_nui::Obj;

/// Those of the shell, after the ones of the extension.
const OWN: [&str; 3] = ["Sunset", "Midnight", "Twilight"];
/// How the settings name the shell's own. The numbers are saved, so they never change their meaning: the others were styles when they
/// were part of the firmware (`OLD`), and #0 was a picture that is gone.
const TAGS: [&str; OWN.len()] = ["#2", "#4", "#8"];
const OLD: [(&str, &str); 5] = [("#1", "Aurora"), ("#3", "Ocean"), ("#5", "Plasma"), ("#6", "Orbs"), ("#7", "Crystal")];
/// The look of a wallpaper nobody chose.
const FIRST_LOOK: u32 = 42;

/// Top, middle and bottom colour of the first of `OWN`; the last one, that of a new phone, is the gradient of the design (56:971).
const GRADIENTS: [[u32; 3]; OWN.len() - 1] = [[0x2b1b4e, 0xb3486b, 0xe8935c], [0x05070f, 0x141c33, 0x2b3152]];

/// Names of the wallpapers of the extension, and how many there are.
static mut NAMES: ([Text; STYLES], usize) = ([const { Text::new() }; STYLES], 0);

fn names() -> &'static [Text] {
    // SAFETY: the UI runs on one thread; `set_styles` is called between two screens.
    let n = unsafe { &*addr_of!(NAMES) };
    &n.0[..n.1]
}

/// The extension has these wallpapers; none without one.
pub fn set_styles<'a>(all: impl Iterator<Item = &'a str>) {
    // SAFETY: as above.
    let n = unsafe { &mut *addr_of_mut!(NAMES) };
    n.1 = 0;
    for (to, name) in n.0.iter_mut().zip(all) {
        *to = Text::new();
        let _ = to.write_str(name);
        n.1 += 1;
    }
}

/// Wallpapers of the extension.
pub fn styles() -> usize {
    names().len()
}
/// All that are no pictures.
pub fn count() -> usize {
    styles() + OWN.len()
}
/// The one of a new phone.
pub fn default() -> usize {
    count() - 1
}
pub const DEFAULT_NAME: &str = OWN[OWN.len() - 1];

/// The name of wallpaper `n` in English.
pub fn name(n: usize) -> Option<&'static str> {
    names().get(n).map(|t| t.as_str()).or_else(|| OWN.get(n.checked_sub(styles())?).copied())
}

#[derive(Clone, Copy)]
pub enum Wallpaper {
    /// From the deep to the base colour of the theme.
    Theme,
    /// Top, middle and bottom colour.
    Gradient([u32; 3]),
    /// A full-screen RGB565 frame.
    Picture(&'static [u8]),
}

impl Wallpaper {
    /// What is shown until the runner has painted or loaded the chosen one.
    pub(crate) const PLAIN: Wallpaper = Wallpaper::Theme;

    /// Wallpaper `n`, if it needs no frame.
    pub fn gradient(n: usize) -> Option<Wallpaper> {
        let own = n.checked_sub(styles()).filter(|&i| i < OWN.len())?;
        Some(GRADIENTS.get(own).map_or(Wallpaper::Theme, |&g| Wallpaper::Gradient(g)))
    }

    pub(crate) fn show(self, root: Obj) {
        match self {
            Wallpaper::Theme => {
                root.rect(0, 0, WIDE, HIGH).fill(crate::draw::deep(), 0).gradient(crate::draw::bg());
            }
            Wallpaper::Gradient([top, middle, bottom]) => {
                root.rect(0, 0, WIDE, HIGH / 2).fill(top, 0).gradient(middle);
                root.rect(0, HIGH / 2, WIDE, HIGH - HIGH / 2).fill(middle, 0).gradient(bottom);
            }
            Wallpaper::Picture(px) => {
                root.image(sc_nui::W, sc_nui::H, px);
            }
        }
    }
}

/// Colour themes for the styles. The numbers are saved, so new ones go to the end; the first one leaves each style its own.
pub const COLORS: [&str; 9] = ["Original", "Aurora", "Ocean", "Plasma", "Orbs", "Crystal", "Sunset", "Jade", "Ice"];
/// Base, shadow, body, accent and light of the themes after the first.
const PALETTES: [[u32; 5]; COLORS.len() - 1] = [
    [0x05091c, 0x1a1658, 0x3836be, 0x0de2ae, 0xa9ffe0],
    [0x070d2d, 0x132170, 0x1259c6, 0x0cc2cc, 0xa6fbe2],
    [0x0f062a, 0x311483, 0x7326e1, 0xf03d9f, 0xffac6c],
    [0x060c1d, 0x21146a, 0x6d45e2, 0x0cd3d9, 0xdcf0ff],
    [0x090e27, 0x262274, 0x3757c8, 0x0cc9bf, 0xb9f6e7],
    [0x19082e, 0x551a6f, 0xcc306c, 0xff7143, 0xffe099],
    [0x041216, 0x083a45, 0x127574, 0x3fd688, 0xe0fea6],
    [0x091127, 0x1c2e72, 0x3579da, 0x5dcdf7, 0xe8faff],
];

/// The main colours of a theme, to show it in a list.
pub fn swatch(colors: usize) -> Option<[u32; 4]> {
    let [_, shadow, body, accent, light] = *PALETTES.get(colors.checked_sub(1)?)?;
    Some([shadow, body, accent, light])
}

/// Time between two frames of a moving wallpaper: painting takes 15-45 ms, sending it to the display 19 ms.
const FRAME_MS: u32 = 50;
/// How fast it moves, and how long one round takes. The numbers are saved.
pub const SPEEDS: [(&str, u32); 3] = [("Normal", 40_000), ("Slow", 80_000), ("Fast", 16_000)];
/// It stands still when no key was pressed for this long, also if the light stays on for ever.
const TIRED_MS: u32 = 60_000;

/// A look at random, from anything that differs from call to call: the seed of the shapes and, in its low half, the phase
/// the movement starts with or stands still at.
pub fn new_look(last: u32, noise: u32) -> u32 {
    let mut x = last.rotate_left(13).wrapping_add(noise).wrapping_mul(0x9e37_79b1);
    x = (x ^ x >> 16).wrapping_mul(0x85eb_ca6b);
    x ^ x >> 13
}

/// Wallpaper `n` as it is saved: its tag, or for one of the extension its name, and its look.
pub fn source(n: usize, look: u32) -> Text {
    let mut out = Text::new();
    let _ = match names().get(n) {
        Some(name) => write!(out, "#{}:{look:08x}", name.as_str()),
        None => write!(out, "{}", TAGS[(n - styles()).min(TAGS.len() - 1)]),
    };
    out
}

/// What [`source`] was made of. `None` for the wallpaper of an extension that is not there (now). Saves of older versions have no look.
pub fn parse(source: &str) -> (Option<usize>, u32) {
    let (tag, look) = source.split_once(':').unwrap_or((source, ""));
    let look = u32::from_str_radix(look, 16).unwrap_or(FIRST_LOOK << 16);
    let own = TAGS.iter().position(|&t| t == tag).map(|i| styles() + i);
    let named = OLD.iter().find(|o| o.0 == tag).map_or(tag.trim_start_matches('#'), |o| o.1);
    (own.or_else(|| style(named)), look)
}

/// Where the movement of the wallpaper is.
#[derive(Default)]
pub struct Motion {
    painted_at: u32,
    phase: u32,
}

impl Motion {
    /// The phase to paint now, if it is time for the next frame.
    pub fn next(&mut self, now: u32, idle_ms: u32, speed: usize) -> Option<u16> {
        let passed = now.wrapping_sub(self.painted_at);
        if passed < FRAME_MS || idle_ms >= TIRED_MS {
            return None;
        }
        self.painted_at = now;
        // after a pause it goes on from where it stood
        self.phase = self.phase.wrapping_add(passed.min(2 * FRAME_MS) * 65536 / SPEEDS[speed].1);
        Some(self.phase as u16)
    }

    /// Go on from the frame `paint` draws for `look`.
    pub fn start(&mut self, look: u32) {
        self.phase = look & 0xffff;
    }
}

/// The wallpaper `name` of the extension. Files are listed with their extension.
pub fn style(name: &str) -> Option<usize> {
    names().iter().position(|n| n.as_str() == name)
}

/// Let the extension paint its wallpaper `n` into `frame`. False if it did not.
pub fn paint<D: Display, K: Keypad, S: Storage, P: Platform>(sys: &mut System<D, K, S, P>, n: usize, colors: usize, look: u32, phase: u16, frame: &mut Frame, work: &mut [u8]) -> bool {
    let colors = colors.checked_sub(1).and_then(|i| PALETTES.get(i)).copied().unwrap_or([ask::OWN; 5]);
    let skip = work.as_ptr().align_offset(8).min(work.len());
    let work = &mut work[skip..];
    sys.call_engine(&mut WallpaperCall {
        op: ask::PAINT, index: n as u32, name: [0; 24], colors, seed: look >> 16, phase: phase as u32,
        width: W as u32, height: H as u32, frame: frame.as_mut_ptr(), work: work.as_mut_ptr(), work_len: work.len() as u32,
    })
}

/// Darken a photo a little, so that the white clock and labels stay readable on it.
pub fn darken(frame: &mut Frame) {
    for p in frame.iter_mut() {
        let (r, g, b) = (*p >> 11, *p >> 5 & 63, *p & 31);
        *p = (r * 3 / 4) << 11 | (g * 3 / 4) << 5 | b * 3 / 4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motion_is_steady_and_rests() {
        let mut m = Motion::default();
        assert_eq!(m.next(FRAME_MS - 1, 0, 0), None);
        let first = m.next(FRAME_MS, 0, 0).unwrap();
        assert_eq!(m.next(FRAME_MS + 1, 0, 0), None);
        let second = m.next(2 * FRAME_MS, 0, 0).unwrap();
        assert_eq!(second - first, first);
        assert_eq!(m.next(3 * FRAME_MS, TIRED_MS, 0), None);
        // no jump after the pause
        let third = m.next(900_000, 0, 0).unwrap();
        assert!(third - second <= 2 * first + 1);
        let slow = m.next(900_000 + FRAME_MS, 0, 1).unwrap() - third;
        assert!(slow < first && slow > 0);
    }

    #[test]
    fn choices_are_saved_and_outlive_the_extension() {
        let look = new_look(1, 2);
        assert_ne!(look, new_look(look, 2));
        set_styles(["Aurora", "Ocean"].into_iter());
        assert_eq!((count(), name(1), name(2), name(4), name(5)), (5, Some("Ocean"), Some("Sunset"), Some(DEFAULT_NAME), None));
        for n in 0..count() {
            assert_eq!(parse(source(n, look).as_str()), (Some(n), if n < 2 { look } else { FIRST_LOOK << 16 }));
            assert_eq!(Wallpaper::gradient(n).is_some(), n >= 2);
        }
        // saves of the firmware that had them built in
        assert_eq!((parse("#3"), parse("#1:0000002a"), parse("#3:x").0), ((Some(1), FIRST_LOOK << 16), (Some(0), 42), Some(1)));
        assert_eq!((parse("#0").0, parse("#5").0, parse("").0), (None, None, None));
        let saved = source(1, look);
        set_styles(core::iter::empty());
        assert_eq!((count(), name(default()), parse(saved.as_str()), parse("#8").0), (3, Some(DEFAULT_NAME), (None, look), Some(2)));
        assert!(Wallpaper::gradient(3).is_none());
    }
}
