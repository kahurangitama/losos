//! Explicit little-endian versioned codec; no raw struct layout, pointers or allocation.
use crate::*;
const LEGACY_SIZE: usize =
    4 + 2 + 8 + 4 + 3 + CELLS * 3 + UNITS * 6 + CITIES * 11 + FACTIONS * 11 + 16 + EVENTS * 9 + 4;
const V2_SIZE: usize = LEGACY_SIZE + FACTIONS * 6 + 39;
pub const SAVE_SIZE: usize = V2_SIZE + Politics::SERIAL_BYTES;
#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    Length,
    Header,
    Checksum,
    Invalid,
}
struct W<'a> {
    b: &'a mut [u8],
    i: usize,
}
impl W<'_> {
    fn u8(&mut self, v: u8) {
        self.b[self.i] = v;
        self.i += 1
    }
    fn u16(&mut self, v: u16) {
        for b in v.to_le_bytes() {
            self.u8(b)
        }
    }
    fn u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.u8(b)
        }
    }
    fn u64(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.u8(b)
        }
    }
}
struct R<'a> {
    b: &'a [u8],
    i: usize,
}
impl R<'_> {
    fn u8(&mut self) -> u8 {
        let v = self.b[self.i];
        self.i += 1;
        v
    }
    fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }
    fn u32(&mut self) -> u32 {
        u32::from_le_bytes(core::array::from_fn(|_| self.u8()))
    }
    fn u64(&mut self) -> u64 {
        u64::from_le_bytes(core::array::from_fn(|_| self.u8()))
    }
}
fn crc(b: &[u8]) -> u32 {
    let mut c = !0u32;
    for &v in b {
        c ^= v as u32;
        for _ in 0..8 {
            c = (c >> 1) ^ ((0u32.wrapping_sub(c & 1)) & 0xedb88320)
        }
    }
    !c
}
pub fn encode(g: &Game, b: &mut [u8]) -> core::result::Result<usize, SaveError> {
    if b.len() < SAVE_SIZE {
        return Err(SaveError::Length);
    }
    if !g.validate() {
        return Err(SaveError::Invalid);
    }
    let mut w = W { b, i: 0 };
    for v in *b"TKNG" {
        w.u8(v)
    }
    w.u16(3);
    w.u64(g.seed);
    w.u32(g.turn);
    w.u8(g.observer as u8);
    w.u8(g.event_head);
    w.u8(g.event_count);
    for t in &g.map {
        w.u8(t.terrain);
        w.u8(t.resource);
        w.u8(t.seen)
    }
    for u in &g.units {
        w.u8(u.owner);
        w.u8(u.kind);
        w.u16(u.pos);
        w.u8(u.hp);
        w.u8(u.moves)
    }
    for c in &g.cities {
        w.u8(c.owner);
        w.u16(c.pos);
        w.u8(c.pop);
        w.u16(c.food);
        w.u16(c.progress);
        w.u8(c.project);
        w.u8(c.buildings);
        w.u8(c.hp)
    }
    for k in &g.kingdoms {
        w.u16(k.gold);
        w.u16(k.wood);
        w.u16(k.ore);
        w.u16(k.science);
        w.u32(k.tech);
        w.u8(k.house);
        w.u16(k.traded);
        w.u8(k.research);
        w.u8(k.aggression)
    }
    for a in g.relations {
        for v in a {
            w.u8(v)
        }
    }
    for e in &g.events {
        w.u32(e.turn);
        w.u8(e.code);
        w.u8(e.a);
        w.u8(e.b);
        w.u16(e.pos)
    }
    w.u8(g.scenario);
    w.u8(g.victor);
    w.u8(g.victory);
    w.u32(g.victory_turn);
    for row in g.contracts {
        for v in row {
            w.u8(v)
        }
    }
    for row in g.market_used {
        for v in row {
            w.u8(v)
        }
    }
    for row in g.politics.trust {
        for v in row {
            w.u8(v as u8);
        }
    }
    for row in g.politics.betrayals {
        for v in row {
            w.u8(v);
        }
    }
    for v in g.politics.cooldown {
        w.u8(v);
    }
    for v in g.politics.stability {
        w.u8(v);
    }
    for v in g.politics.revolt {
        w.u8(v);
    }
    for h in g.politics.hazards {
        w.u16(h.center);
        w.u8(h.kind);
        w.u8(h.left);
    }
    let c = crc(&w.b[..w.i]);
    w.u32(c);
    debug_assert_eq!(w.i, SAVE_SIZE);
    Ok(w.i)
}
pub fn decode(b: &[u8]) -> core::result::Result<Game, SaveError> {
    let legacy = b.len() == LEGACY_SIZE;
    let v2 = b.len() == V2_SIZE;
    if !legacy && !v2 && b.len() != SAVE_SIZE {
        return Err(SaveError::Length);
    }
    if (legacy && &b[..6] != b"TKNG\x01\x00")
        || (v2 && &b[..6] != b"TKNG\x02\x00")
        || (!legacy && !v2 && &b[..6] != b"TKNG\x03\x00")
    {
        return Err(SaveError::Header);
    }
    if crc(&b[..b.len() - 4]) != u32::from_le_bytes(b[b.len() - 4..].try_into().unwrap()) {
        return Err(SaveError::Checksum);
    }
    let mut r = R { b, i: 6 };
    let seed = r.u64();
    let turn = r.u32();
    let mode = r.u8();
    if mode > 1 {
        return Err(SaveError::Invalid);
    }
    let event_head = r.u8();
    let event_count = r.u8();
    let map = core::array::from_fn(|_| Tile {
        terrain: r.u8(),
        resource: r.u8(),
        seen: r.u8(),
    });
    let units = core::array::from_fn(|_| Unit {
        owner: r.u8(),
        kind: r.u8(),
        pos: r.u16(),
        hp: r.u8(),
        moves: r.u8(),
    });
    let cities = core::array::from_fn(|_| City {
        owner: r.u8(),
        pos: r.u16(),
        pop: r.u8(),
        food: r.u16(),
        progress: r.u16(),
        project: r.u8(),
        buildings: r.u8(),
        hp: r.u8(),
    });
    let kingdoms = core::array::from_fn(|i| Kingdom {
        gold: r.u16(),
        wood: r.u16(),
        ore: r.u16(),
        science: r.u16(),
        tech: if legacy { r.u8() as u32 } else { r.u32() },
        house: if legacy { i as u8 } else { r.u8() },
        traded: if legacy { 0 } else { r.u16() },
        research: r.u8(),
        aggression: r.u8(),
    });
    let relations = core::array::from_fn(|_| core::array::from_fn(|_| r.u8()));
    let events = core::array::from_fn(|_| Event {
        turn: r.u32(),
        code: r.u8(),
        a: r.u8(),
        b: r.u8(),
        pos: r.u16(),
    });
    let (scenario, victor, victory, victory_turn, contracts) = if legacy {
        (0, NONE, NONE, 0, [[0; 4]; 4])
    } else {
        (
            r.u8(),
            r.u8(),
            r.u8(),
            r.u32(),
            core::array::from_fn(|_| core::array::from_fn(|_| r.u8())),
        )
    };
    let market_used = if legacy {
        [[0; 4]; 4]
    } else {
        core::array::from_fn(|_| core::array::from_fn(|_| r.u8()))
    };
    let politics = if legacy || v2 {
        Politics::EMPTY
    } else {
        Politics {
            trust: core::array::from_fn(|_| core::array::from_fn(|_| r.u8() as i8)),
            betrayals: core::array::from_fn(|_| core::array::from_fn(|_| r.u8())),
            cooldown: core::array::from_fn(|_| r.u8()),
            stability: core::array::from_fn(|_| r.u8()),
            revolt: core::array::from_fn(|_| r.u8()),
            hazards: core::array::from_fn(|_| Hazard {
                center: r.u16(),
                kind: r.u8(),
                left: r.u8(),
            }),
        }
    };
    let g = Game {
        seed,
        turn,
        map,
        units,
        cities,
        kingdoms,
        relations,
        events,
        event_head,
        event_count,
        observer: mode != 0,
        scenario,
        victor,
        victory,
        victory_turn,
        contracts,
        market_used,
        politics,
    };
    if !g.validate() {
        return Err(SaveError::Invalid);
    }
    Ok(g)
}
