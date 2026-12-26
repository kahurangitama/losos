//! The wallpapers the firmware brings along. The `losos-wallpaper` styles are computed pixel by pixel, too slow for every
//! redraw, so they are painted into a frame like a photo, again and again if they are to move; the gradients are drawn straight into the display's frame.
use crate::draw::Text;
use core::fmt::Write;
use losos_wallpaper::{Config, Palette, Renderer, Rgb, Style, Work};
use sc_image::{Frame, H, W};
use sc_nui::Obj;

pub const BUILT_IN: [&str; 8] = ["Aurora", "Ocean", "Plasma", "Orbs", "Crystal", "Sunset", "Midnight", "Twilight"];
/// The one of a new phone: the gradient of the design (56:971).
pub const DEFAULT: usize = BUILT_IN.len() - 1;
/// How the settings name them; the numbers are saved, so they never change their meaning. `#0` was a picture that is gone:
/// whoever had it gets the first one.
pub const TAGS: [&str; 8] = ["#1", "#3", "#5", "#6", "#7", "#2", "#4", "#8"];
const STYLES: usize = Style::ALL.len();
/// The look of a wallpaper nobody chose.
const FIRST_LOOK: u32 = 42;

/// Top, middle and bottom colour of the entries after the styles.
const GRADIENTS: [[u32; 3]; DEFAULT - STYLES] = [[0x2b1b4e, 0xb3486b, 0xe8935c], [0x05070f, 0x141c33, 0x2b3152]];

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

    /// The built-in wallpaper `n`, if it needs no frame.
    pub fn gradient(n: usize) -> Option<Wallpaper> {
        if n == DEFAULT {
            return Some(Wallpaper::Theme);
        }
        GRADIENTS.get(n.checked_sub(STYLES)?).map(|&g| Wallpaper::Gradient(g))
    }

    pub(crate) fn show(self, root: Obj) {
        match self {
            Wallpaper::Theme => {
                root.rect(0, 0, 240, 320).fill(crate::draw::deep(), 0).gradient(crate::draw::bg());
            }
            Wallpaper::Gradient([top, middle, bottom]) => {
                root.rect(0, 0, 240, 160).fill(top, 0).gradient(middle);
                root.rect(0, 160, 240, 160).fill(middle, 0).gradient(bottom);
            }
            Wallpaper::Picture(px) => {
                root.image(240, 320, px);
            }
        }
    }
}

/// Colour themes for the styles. The numbers are saved, so new ones go to the end; the first one leaves each style its own.
pub const COLORS: [&str; 9] = ["Original", "Aurora", "Ocean", "Plasma", "Orbs", "Crystal", "Sunset", "Jade", "Ice"];
const PALETTES: [Palette; COLORS.len() - 1] = [
    Palette::AURORA,
    Palette::OCEAN,
    Palette::PLASMA,
    Palette::ORBS,
    Palette::CRYSTAL,
    Palette::SUNSET,
    Palette::JADE,
    Palette::ICE,
];

/// The main colours of a theme, to show it in a list.
pub fn swatch(colors: usize) -> Option<[u32; 4]> {
    let p = PALETTES.get(colors.checked_sub(1)?)?;
    Some([p.shadow, p.body, p.accent, p.light].map(|Rgb { r, g, b }| (r as u32) << 16 | (g as u32) << 8 | b as u32))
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

/// The built-in wallpaper `n` as it is saved: its tag and its look.
pub fn source(n: usize, look: u32) -> Text {
    let mut out = Text::new();
    let _ = match n < STYLES {
        true => write!(out, "{}:{look:08x}", TAGS[n]),
        false => write!(out, "{}", TAGS[n]),
    };
    out
}

/// What [`source`] was made of. Saves of older versions have no look.
pub fn parse(source: &str) -> (usize, u32) {
    let (tag, look) = source.split_once(':').unwrap_or((source, ""));
    (TAGS.iter().position(|&t| t == tag).unwrap_or(0), u32::from_str_radix(look, 16).unwrap_or(FIRST_LOOK << 16))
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

/// The style that is the built-in wallpaper `name`. Files are listed with their extension.
pub fn style(name: &str) -> Option<usize> {
    BUILT_IN[..STYLES].iter().position(|&n| n == name)
}

/// Paint the built-in wallpaper `n`, one of the styles, into `frame`.
pub fn paint(n: usize, colors: usize, look: u32, phase: u16, frame: &mut Frame, work: &mut [u8]) {
    let mut config = Config::new(Style::ALL[n], look >> 16);
    if let Some(&p) = colors.checked_sub(1).and_then(|i| PALETTES.get(i)) {
        config.palette = p;
    }
    let Ok(mut renderer) = Renderer::new(config, W, H) else { return };
    renderer.set_phase(phase);
    // SAFETY: `Work` is only integers, valid for any contents; `align_to_mut` takes care of the alignment.
    if let (_, [work, ..], _) = unsafe { work.align_to_mut::<Work>() } {
        let _ = renderer.frame565(work, frame);
    }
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
    fn looks_are_saved() {
        let look = new_look(1, 2);
        assert_ne!(look, new_look(look, 2));
        for n in 0..BUILT_IN.len() {
            assert_eq!(parse(source(n, look).as_str()), (n, if n < STYLES { look } else { FIRST_LOOK << 16 }));
        }
        assert_eq!(parse("#3"), (1, FIRST_LOOK << 16));
        assert_eq!(parse("#0"), (0, FIRST_LOOK << 16));
        assert_eq!(parse("#3:x"), (1, FIRST_LOOK << 16));
    }

    #[test]
    fn styles_paint_in_the_decoders_memory() {
        let mut work = [0xffu8; 65536];
        let mut frame = [0u16; W * H];
        for n in 0..STYLES {
            assert_eq!(style(BUILT_IN[n]), Some(n));
            frame.fill(0);
            paint(n, 0, n as u32 * 0x1234_5678, 0x8000, &mut frame, &mut work[1..]);
            assert!(frame.iter().filter(|&&p| p != 0).count() > W * H / 2, "{}", BUILT_IN[n]);
        }
        assert_eq!(style("Sunset"), None);
        let mut other = [0u16; W * H];
        paint(0, 1, 7, 0, &mut frame, &mut work);
        paint(0, 0, 7, 0, &mut other, &mut work);
        assert!(frame == other); // its own colours
        paint(0, 6, 7, 0, &mut other, &mut work);
        assert!(frame != other);
    }
}
