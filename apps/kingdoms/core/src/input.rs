use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Map,
    Main,
    Projects,
    Research,
    ProjectPage(u8),
    ResearchPage(u8),
    House,
    Scenario(u8),
    Goals,
    Governance,
    History,
    Contract(u8),
    Diplomacy,
    Relation(u8),
    Trade,
    Goods(u8),
    Chronicle,
    Overview,
    System,
    Inspect,
    /// How to play; `start`: opened from the choice of a kingdom.
    Guide { page: u8, start: bool },
}
impl Menu {
    /// Where Back leads.
    pub fn parent(self) -> Self {
        match self {
            Self::Map | Self::Main | Self::Inspect | Self::Governance => Self::Map,
            Self::Relation(_) => Self::Diplomacy,
            Self::Goods(_) => Self::Trade,
            Self::Contract(o) => Self::Goods(o),
            Self::House | Self::Goals => Self::System,
            Self::Scenario(_) | Self::Guide { start: true, .. } => Self::House,
            Self::Guide { .. } => Self::System,
            Self::History => Self::Governance,
            _ => Self::Main,
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Self::Map => "M: menu | G: governance",
            Self::Main => "1 Build | 2 Research | 3 Diplomacy | 4 Trade | 5 Found | 6 Observer | 7 Chronicle | 8 Kingdoms | 9 Save/load | 0 Inspect",
            Self::Projects => "1 Scout | 2 Guard | 3 Archer | 4 Settler | 5 Farm | 6 Market | 9 More",
            Self::ProjectPage(_) => "1-6 Build | 9 Next page | 8 Previous",
            Self::ResearchPage(_) => "1-6 Research | 9 Next page | 8 Previous",
            Self::House=>"1-4 Choose faction",Self::Scenario(_)=>"1-6 Choose victory scenario",Self::Goals=>"Victory objectives",Self::Contract(_)=>"1 Import timber | 2 Import ore | 3 Cancel",
            Self::Research => {
                "1 Farming | 2 Masonry | 3 Archery | 4 Trade | 5 Engineering | 6 Scholarship | 9 More"
            }
            Self::Diplomacy | Self::Trade => "1 Verdant | 2 Thalassic | 3 Ember",
            Self::Relation(_) => "1 Peace | 2 War | 3 Alliance",
            Self::Goods(_) => "1 Buy timber | 2 Buy ore | 3 Sell timber | 4 Sell ore | 5/6 Buy 10 | 7/8 Sell 10 | 9 Contracts",
            Self::Chronicle => "Chronicle | S Close",
            Self::Overview => "Kingdoms | S Close",
            Self::System => "1 Save | 2 Load | 3 New campaign | 4 Goals | 5 Governance | 7 Sound | S Close",
            Self::Governance => "1 Decree | 2 Festival | 3 Relief | 4 History | S Close",
            Self::History => "World history | S Close",
            Self::Inspect => "1 Construction | S Close",
            Self::Guide { .. } => "9 Next page | 8 Previous",
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Controller {
    pub cursor: u16,
    pub selected: Option<usize>,
    pub tile: u8,
    pub menu: Menu,
    /// What the shell plays, for the menu: 0 music and effects, 1 only effects, 2 nothing, 3 it cannot.
    pub sound: u8,
}
impl Controller {
    pub fn new(g: &Game) -> Self {
        Self {
            cursor: g.cities.iter().find(|c| c.owner == 0).map_or(0, |c| c.pos),
            selected: None,
            tile: 32,
            menu: Menu::Map,
            sound: 0,
        }
    }
    pub fn key(&mut self, g: &mut Game, key: char) -> Result<()> {
        if key == 'g' && self.menu == Menu::Map {
            self.menu = Menu::Governance;
            return Ok(());
        }
        if key == 'i' && self.menu == Menu::Map {
            self.menu = Menu::Inspect;
            return Ok(());
        }
        if key == 'm' {
            self.menu = if self.menu == Menu::Map {
                Menu::Main
            } else {
                Menu::Map
            };
            return Ok(());
        }
        if self.menu != Menu::Map {
            if key == 's' {
                self.menu = Menu::Map;
                return Ok(());
            }
            let n = key.to_digit(10).filter(|&n| n <= 9).ok_or(Error::Invalid)? as u8;
            let m = self.menu;
            if m == Menu::Main {
                self.menu = match n {
                    0 => Menu::Inspect,
                    1 => Menu::Projects,
                    2 => Menu::Research,
                    3 => Menu::Diplomacy,
                    4 => Menu::Trade,
                    5 | 6 => Menu::Map,
                    7 => Menu::Chronicle,
                    8 => Menu::Overview,
                    9 => Menu::System,
                    _ => return Err(Error::Invalid),
                };
                if n == 5 {
                    return self.key(g, 'f');
                }
                if n == 6 {
                    g.observer = !g.observer;
                    self.selected = None;
                }
                return Ok(());
            }
            if m == Menu::System && n == 3 {
                self.menu = Menu::House;
                return Ok(());
            }
            if m == Menu::System && n == 4 {
                self.menu = Menu::Goals;
                return Ok(());
            }
            if m == Menu::System && n == 6 || m == Menu::House && n == 5 {
                self.menu = Menu::Guide { page: 0, start: m == Menu::House };
                return Ok(());
            }
            if let Menu::Guide { page, start } = m {
                let all = guide::PAGES as u8;
                let page = match n {
                    8 => (page + all - 1) % all,
                    9 => (page + 1) % all,
                    _ => return Err(Error::Invalid),
                };
                self.menu = Menu::Guide { page, start };
                return Ok(());
            }
            if m == Menu::System && n == 5 {
                self.menu = Menu::Governance;
                return Ok(());
            }
            if m == Menu::Governance {
                if n == 4 {
                    self.menu = Menu::History;
                    return Ok(());
                }
                if g.observer {
                    return Err(Error::Locked);
                }
                match n {
                    1 => g.use_power(0)?,
                    2 => g.festival(0, g.city_at(self.cursor).ok_or(Error::NoTarget)?)?,
                    3 => g.relief(0)?,
                    _ => return Err(Error::Invalid),
                }
                return Ok(());
            }
            if m == Menu::House && n >= 1 && n <= 4 {
                self.menu = Menu::Scenario(n - 1);
                return Ok(());
            }
            if let Menu::Scenario(house) = m {
                if n >= 1 && n <= 6 {
                    *g = Game::campaign(hash(g.seed ^ g.turn as u64 ^ 0x774433), house, n - 1);
                    *self = Controller::new(g);
                    return Ok(());
                }
            }
            if matches!(
                m,
                Menu::Projects | Menu::ProjectPage(_) | Menu::Research | Menu::ResearchPage(_)
            ) {
                let page = match m {
                    Menu::ProjectPage(p) | Menu::ResearchPage(p) => p,
                    _ => 0,
                };
                let project = matches!(m, Menu::Projects | Menu::ProjectPage(_));
                if n == 8 || n == 9 {
                    let next = if n == 9 {
                        (page + 1) % 3
                    } else {
                        (page + 2) % 3
                    };
                    self.menu = if project {
                        Menu::ProjectPage(next)
                    } else {
                        Menu::ResearchPage(next)
                    };
                    return Ok(());
                }
            }
            if let Menu::Goods(o) = m {
                if g.observer {
                    return Err(Error::Locked);
                }
                if n == 9 {
                    self.menu = Menu::Contract(o);
                    return Ok(());
                }
                if (1..=8).contains(&n) {
                    let kind = (n - 1) % 2;
                    let amount = if n <= 4 { 5 } else { 10 };
                    let buy = matches!(n, 1 | 2 | 5 | 6);
                    let (b, s) = if buy { (0, o) } else { (o, 0) };
                    g.exchange(b, s, kind, amount)?;
                    self.menu = Menu::Map;
                    return Ok(());
                }
            }
            if let Menu::Contract(o) = m {
                if !g.observer && (1..=3).contains(&n) {
                    g.contract(0, o, if n == 3 { 0 } else { n })?;
                    self.menu = Menu::Map;
                    return Ok(());
                }
            }
            if m == Menu::Inspect
                && n == 1
                && !g.observer
                && g.city_at(self.cursor)
                    .map_or(false, |i| g.cities[i].owner == 0)
            {
                self.menu = Menu::Projects;
                return Ok(());
            }
            if n < 1
                || n > 6
                || matches!(
                    m,
                    Menu::Chronicle
                        | Menu::Overview
                        | Menu::System
                        | Menu::Inspect
                        | Menu::House
                        | Menu::Scenario(_)
                        | Menu::Goals
                        | Menu::Governance
                        | Menu::History
                        | Menu::Contract(_)
                )
            {
                return Err(Error::Invalid);
            }
            if g.observer {
                return Err(Error::Locked);
            }
            match m {
                Menu::Projects | Menu::ProjectPage(_) => {
                    let page = if let Menu::ProjectPage(p) = m { p } else { 0 };
                    g.project(
                        0,
                        g.city_at(self.cursor).ok_or(Error::NoTarget)?,
                        page * 6 + n - 1,
                    )?
                }
                Menu::Research | Menu::ResearchPage(_) => {
                    let page = if let Menu::ResearchPage(p) = m { p } else { 0 };
                    g.research(0, page * 6 + n - 1)?
                }
                Menu::Diplomacy if n <= 3 => {
                    self.menu = Menu::Relation(n);
                    return Ok(());
                }
                Menu::Trade if n <= 3 => {
                    self.menu = Menu::Goods(n);
                    return Ok(());
                }
                Menu::Relation(o) if n <= 3 => g.diplomacy(0, o, n - 1)?,
                Menu::Goods(o) if n <= 2 => g.trade(0, o, n - 1)?,
                _ => return Err(Error::Invalid),
            }
            self.menu = Menu::Map;
            return Ok(());
        }
        if let Some((dx, dy)) = match key {
            '1' => Some((-1, -1)),
            '2' => Some((0, -1)),
            '3' => Some((1, -1)),
            '4' => Some((-1, 0)),
            '6' => Some((1, 0)),
            '7' => Some((-1, 1)),
            '8' => Some((0, 1)),
            '9' => Some((1, 1)),
            _ => None,
        } {
            let (x, y) = xy(self.cursor);
            self.cursor = pos(
                (x + dx).clamp(0, SIDE as i32 - 1),
                (y + dy).clamp(0, SIDE as i32 - 1),
            )
            .unwrap();
            return Ok(());
        }
        match key {
            '0' => {
                g.end_turn();
                self.selected = None;
                Ok(())
            }
            '*' => {
                self.tile = if self.tile == 16 {
                    24
                } else if self.tile == 24 {
                    32
                } else {
                    16
                };
                Ok(())
            }
            '#' => {
                let start = self.selected.map_or(0, |i| (i + 1) % UNITS);
                for j in 0..UNITS {
                    let i = (start + j) % UNITS;
                    let u = g.units[i];
                    if u.owner == 0 && u.moves > 0 {
                        self.cursor = u.pos;
                        self.selected = Some(i);
                        return Ok(());
                    }
                }
                Err(Error::NoTarget)
            }
            's' => {
                self.selected = None;
                Ok(())
            }
            'f' => {
                if g.observer {
                    return Err(Error::Locked);
                }
                let i = self
                    .selected
                    .or_else(|| g.unit_at(self.cursor))
                    .ok_or(Error::NoTarget)?;
                g.found(0, i)?;
                self.selected = None;
                Ok(())
            }
            '5' => {
                if g.observer {
                    return Err(Error::Locked);
                }
                if let Some(i) = self.selected {
                    if g.units[i].owner != 0 {
                        self.selected = None;
                        return Err(Error::NotOwned);
                    }
                    if g.units[i].pos == self.cursor {
                        self.selected = None;
                        return Ok(());
                    }
                    if g.unit_at(self.cursor)
                        .map_or(false, |j| g.units[j].owner == 0)
                    {
                        self.selected = g.unit_at(self.cursor);
                        return Ok(());
                    }
                    if dist(g.units[i].pos, self.cursor) == 1 {
                        g.move_unit(0, i, self.cursor)
                    } else {
                        g.attack(0, i, self.cursor)
                    }
                } else if let Some(i) = g.unit_at(self.cursor) {
                    if g.units[i].owner == 0 {
                        self.selected = Some(i);
                        Ok(())
                    } else {
                        Err(Error::NotOwned)
                    }
                } else {
                    Err(Error::NoTarget)
                }
            }
            _ => Err(Error::Invalid),
        }
    }
}
