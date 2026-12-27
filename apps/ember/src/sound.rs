//! Which score belongs to what happens. They are in `music/`, made into MIDI files by `build.rs`.
use crate::game::sound as s;

macro_rules! score {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".mid"))
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tune {
    Camp,
    Deep,
    Guard,
}
impl Tune {
    pub fn file(self) -> &'static [u8] {
        match self {
            Tune::Camp => score!("camp"),
            Tune::Deep => score!("deep"),
            Tune::Guard => score!("guard"),
        }
    }
}

/// In order of weight: of several at once the first is heard.
pub const EFFECTS: [(u32, &[u8]); 14] = [
    (s::DEATH, score!("death")),
    (s::LEGEND, score!("legend")),
    (s::LEVEL, score!("level")),
    (s::BOSS, score!("boss")),
    (s::DARK, score!("dark")),
    (s::HURT, score!("hurt")),
    (s::CHEST, score!("chest")),
    (s::SKILL, score!("skill")),
    (s::ITEM, score!("thing")),
    (s::DRINK, score!("drink")),
    (s::LIGHT, score!("light")),
    (s::KILL, score!("kill")),
    (s::GOLD, score!("gold")),
    (s::HIT, score!("hit")),
];
