//! Which music and effects belong to what happens in the game. The scores are in `music/`, made into MIDI files by `build.rs`.
use tiny_kingdoms::{Event, Game, EVENTS};

macro_rules! score {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".mid"))
    };
}

/// What the player wants to hear.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Mode {
    #[default]
    All = 0,
    Effects = 1,
    Off = 2,
}

impl Mode {
    pub fn next(self) -> Self {
        [Mode::Effects, Mode::Off, Mode::All][self as usize]
    }
    pub fn from_byte(b: u8) -> Self {
        [Mode::All, Mode::Effects, Mode::Off][(b as usize).min(2)]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tune {
    Peace,
    War,
}

impl Tune {
    pub fn file(self) -> &'static [u8] {
        match self {
            Tune::Peace => score!("peace"),
            Tune::War => score!("war"),
        }
    }
    /// War while the player fights somebody.
    pub fn of(g: &Game) -> Self {
        let war = !g.observer && g.alive(0) && (1..4).any(|o| g.relations[0][o as usize] == 1 && g.alive(o));
        if war { Tune::War } else { Tune::Peace }
    }
}

/// In order of weight: of several things at once the last one is heard.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Effect {
    Step,
    Select,
    Refused,
    Turn,
    Trade,
    Battle,
    Built,
    Research,
    Treaty,
    Trouble,
    Victory,
    Loss,
    City,
    WarDeclared,
    Defeat,
    Triumph,
}

impl Effect {
    pub const ALL: [(Effect, &'static [u8]); 16] = [
        (Effect::Step, score!("step")),
        (Effect::Select, score!("select")),
        (Effect::Refused, score!("refused")),
        (Effect::Turn, score!("turn")),
        (Effect::Trade, score!("trade")),
        (Effect::Battle, score!("battle")),
        (Effect::Built, score!("built")),
        (Effect::Research, score!("research")),
        (Effect::Treaty, score!("treaty")),
        (Effect::Trouble, score!("trouble")),
        (Effect::Victory, score!("victory")),
        (Effect::Loss, score!("loss")),
        (Effect::City, score!("city")),
        (Effect::WarDeclared, score!("war_declared")),
        (Effect::Defeat, score!("defeat")),
        (Effect::Triumph, score!("triumph")),
    ];
    pub fn file(self) -> &'static [u8] {
        Self::ALL[self as usize].1
    }

    /// Of an entry of the chronicle, if it is about the player.
    fn of(e: &Event) -> Option<Self> {
        let (we, us) = (e.a == 0, e.b == 0);
        Some(match e.code {
            1 if we => Effect::City,
            2 if we => Effect::Built,
            3 if we => Effect::Victory,
            4 if we => Effect::City,
            3 | 4 if us => Effect::Loss,
            5 if we || us => if e.pos == 1 { Effect::WarDeclared } else { Effect::Treaty },
            6 if we => Effect::Research,
            // of the world: harvests and finds, but also hunger, plague and storm
            8 | 12 | 13 if we => Effect::Trouble,
            7..=14 if we => Effect::Trade,
            15 if we || us => Effect::Trade,
            16 | 19 | 21 if we => Effect::Treaty,
            17 | 18 | 22 if we => Effect::Trouble,
            _ => return None,
        })
    }
}

/// What the game looked like before something was done.
#[derive(Clone, Copy)]
pub struct Before {
    head: u8,
    turn: u32,
    victor: u8,
    gold: u16,
    /// Of all units and cities: battles leave less of it.
    health: u32,
    places: u32,
}

impl Before {
    pub fn new(g: &Game) -> Self {
        let health = g.units.iter().map(|u| u.hp as u32).sum::<u32>() + g.cities.iter().map(|c| c.hp as u32).sum::<u32>();
        let places = g.units.iter().filter(|u| u.owner == 0).map(|u| u.pos as u32).sum();
        Before { head: g.event_head, turn: g.turn, victor: g.victor, gold: g.kingdoms[0].gold, health, places }
    }

    /// The effect for what is different now.
    pub fn heard(&self, g: &Game) -> Option<Effect> {
        if g.victor != self.victor {
            return Some(if g.victor == 0 { Effect::Triumph } else { Effect::Defeat });
        }
        let new = (g.event_head as usize + EVENTS - self.head as usize) % EVENTS;
        let told = (0..new).filter_map(|i| Effect::of(&g.events[(self.head as usize + i) % EVENTS])).max();
        let now = Before::new(g);
        let seen = if now.turn != self.turn {
            Some(Effect::Turn)
        } else if now.health < self.health {
            Some(Effect::Battle)
        } else if now.gold != self.gold {
            Some(Effect::Trade)
        } else {
            (now.places != self.places).then_some(Effect::Step)
        };
        told.max(seen)
    }
}
