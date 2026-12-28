//! The map renderer of the phone. `Frame` computes every pixel anew, which a CPU of a
//! feature phone needs a large part of a second for. `Scene` keeps the ground
//! (terrain, rivers, roads) of the viewport and computes only cells that came into view
//! or changed; sprites, clouds, fog and the cursor go over it on every frame.
//! The picture is that of `Frame`, except that the water stands still.
use super::*;

pub const MAP_W: usize = 240;
pub const MAP_H: usize = 235;
const SCENERY: usize = 1536;
const FOG: u32 = rgb(20, 39, 51);
const DITHER: [i32; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
/// Extents of the tallest sprite around its anchor, in world subunits, with a margin.
const ABOVE: i32 = 400;
const BELOW: i32 = 150;

/// RGB666 of the renderer to RGB565 of the display.
#[inline(always)]
pub fn pack(c: u32) -> u16 {
    ((c >> 6 & 0xf800) | (c >> 3 & 0x07e0) | (c >> 1 & 0x1f)) as u16
}
#[inline(always)]
fn unpack(c: u16) -> u32 {
    let c = c as u32;
    let (r, b) = (c >> 11, c & 31);
    (r << 17 | r >> 4 << 16) | (c >> 5 & 63) << 8 | (b << 1 | b >> 4)
}

/// About 135 KiB: meant for a static. Its initial value is all zeroes.
pub struct Scene {
    ground: [u16; MAP_W * MAP_H],
    flags: [u8; CELLS],
    paths: [u8; CELLS],
    /// Unexplored neighbours of explored cells.
    fog: [u8; CELLS],
    scenery: [Obj; SCENERY],
    scenery_len: usize,
    units: [Obj; UNITS],
    units_len: usize,
    view: View,
    seed: u32,
    cities: u32,
    valid: bool,
    /// Phase the water was painted at.
    water: u32,
}

impl Scene {
    pub const fn new() -> Self {
        const NOTHING: Obj = Obj {
            x: 0,
            y: 0,
            size: 0,
            id: 0,
            hp: 0,
            dim: false,
        };
        Self {
            ground: [0; MAP_W * MAP_H],
            flags: [0; CELLS],
            paths: [0; CELLS],
            fog: [0; CELLS],
            scenery: [NOTHING; SCENERY],
            scenery_len: 0,
            units: [NOTHING; UNITS],
            units_len: 0,
            view: View {
                x: 0,
                y: 0,
                tile: 0,
                cursor: 0,
                selected: None,
                faction: 0,
                observer: false,
            },
            seed: 0,
            cities: 0,
            valid: false,
            water: 0,
        }
    }
    /// Repaints all water at `phase` with the next `update`.
    pub fn set_water(&mut self, phase: u32) {
        self.water = phase;
        self.valid = false;
    }
    /// Call after any change of the game or the view, then `move_units`.
    pub fn update(&mut self, game: &Game, view: View) {
        self.update_with(game, view, &mut || {});
    }

    /// `between` is called every few rows of cells, for what cannot wait half a second.
    pub fn update_with(&mut self, game: &Game, view: View, between: &mut dyn FnMut()) {
        let old = self.view;
        let seed = (game.seed ^ (game.seed >> 32)) as u32;
        let flags = visibility(game, &view);
        between();
        let mut cities = 0;
        for c in &game.cities {
            if c.owner != NONE && flags[c.pos as usize] & 24 == 24 {
                cities = h32(cities, c.pos as i32, 1);
            }
        }
        let known = self.valid && self.seed == seed;
        let mut dirty = [!known; CELLS];
        if !known || flags != self.flags || cities != self.cities {
            let paths = waterways::networks(game, &flags, seed);
            if known {
                for p in 0..CELLS {
                    if flags[p] & 15 != self.flags[p] & 15 {
                        // Terrain is interpolated between the centres of cells.
                        let (x, y) = xy(p as u16);
                        for (dx, dy) in AROUND {
                            if let Some(q) = pos(x + dx, y + dy) {
                                dirty[q as usize] = true;
                            }
                        }
                    }
                    if flags[p] != self.flags[p] || paths[p] != self.paths[p] {
                        dirty[p] = true;
                    }
                }
            }
            self.paths = paths;
            self.flags = flags;
            for p in 0..CELLS {
                let (x, y) = xy(p as u16);
                self.fog[p] = unknown_around(&self.flags, x, y);
            }
            between();
        }
        self.seed = seed;
        self.cities = cities;
        self.view = view;
        self.valid = true;

        let n = view.tile.clamp(8, 32) as i32;
        let mut kept = None;
        if known && old.tile == view.tile {
            let dx = (view.x as i32 - old.x as i32) * n;
            let dy = (view.y as i32 - old.y as i32) * n;
            if dx.abs() < MAP_W as i32 && dy.abs() < MAP_H as i32 {
                let shift = dy * MAP_W as i32 + dx;
                let by = shift.unsigned_abs() as usize;
                if shift > 0 {
                    self.ground.copy_within(by.., 0);
                } else if shift < 0 {
                    self.ground.copy_within(..MAP_W * MAP_H - by, by);
                }
                kept = Some((dx, dy));
            }
        }
        let mut layers = Layers::NONE;
        let (w, h) = (MAP_W as i32, MAP_H as i32);
        for cy in 0..(h + n - 1) / n {
            between();
            for cx in 0..(w + n - 1) / n {
                let (x0, y0) = (cx * n, cy * n);
                let (x1, y1) = ((x0 + n).min(w), (y0 + n).min(h));
                let was_shown = kept.map_or(false, |(dx, dy)| {
                    x0 + dx >= 0 && y0 + dy >= 0 && x1 + dx <= w && y1 + dy <= h
                });
                let cell = pos(view.x as i32 + cx, view.y as i32 + cy);
                if was_shown && cell.map_or(true, |p| !dirty[p as usize]) {
                    continue;
                }
                self.paint_cell(&mut layers, cell, n, (x0, y0, x1, y1));
            }
        }
        self.plant(game, n);
    }
    fn paint_cell(
        &mut self,
        layers: &mut Layers,
        cell: Option<u16>,
        n: i32,
        (x0, y0, x1, y1): (i32, i32, i32, i32),
    ) {
        let state = cell.map_or(0, |p| self.flags[p as usize]);
        let mask = cell.map_or(0, |p| self.paths[p as usize]);
        let scale = Scale::new(n);
        for y in y0..y1 {
            let row = &mut self.ground[y as usize * MAP_W..][x0 as usize..x1 as usize];
            if state & 8 == 0 && cell.is_some() {
                // Lies under full fog.
                row.fill(pack(FOG));
                continue;
            }
            let wy = self.view.y as i32 * 256 + scale.at(y);
            for (x, out) in (x0..x1).zip(row) {
                let wx = self.view.x as i32 * 256 + scale.at(x);
                let d = DITHER[((y & 3) * 4 + (x & 3)) as usize];
                let mut c = ground(layers, &self.flags, self.seed, wx, wy, d, self.water);
                if mask != 0 {
                    c = waterways::paint(c, mask, state, self.seed, wx, wy, self.water, d);
                }
                *out = pack(c);
            }
        }
    }
    fn area(&self, n: i32) -> Area {
        let (x0, y0) = (self.view.x as i32 * 256, self.view.y as i32 * 256);
        Area {
            x0,
            x1: x0 + (MAP_W as i32 * 256 + n - 1) / n,
            y0,
            y1: y0 + (MAP_H as i32 * 256 + n - 1) / n,
        }
    }
    /// Cities, deposits and trees: everything that stands still.
    fn plant(&mut self, game: &Game, n: i32) {
        let area = self.area(n);
        let world = World {
            game,
            flags: &self.flags,
            paths: &self.paths,
            seed: self.seed,
        };
        let (scenery, mut len) = (&mut self.scenery, 0);
        let mut add = |o: Obj| {
            if len < SCENERY && area.touches(o) {
                scenery[len] = o;
                len += 1;
            }
        };
        world.cities(&mut add);
        world.deposits(area, &mut add);
        world.trees(area, &mut add);
        scenery[..len].sort_unstable_by_key(|o| o.key());
        self.scenery_len = len;
    }
    /// Places the units, `motion` as in `Frame::with_motion`.
    pub fn move_units(&mut self, game: &Game, motion: Option<(&Motion, u16)>) {
        let area = self.area(self.view.tile.clamp(8, 32) as i32);
        let world = World {
            game,
            flags: &self.flags,
            paths: &self.paths,
            seed: self.seed,
        };
        let (units, mut len) = (&mut self.units, 0);
        world.units(motion, &mut |o| {
            if len < UNITS && area.touches(o) {
                units[len] = o;
                len += 1;
            }
        });
        units[..len].sort_unstable_by_key(|o| o.key());
        self.units_len = len;
    }
    /// Rows `y..` of the viewport, as many as fit `out`; `phase` is a 10 Hz clock.
    /// `over` may paint on each row before it is packed.
    pub fn draw(
        &self,
        y: usize,
        phase: u32,
        out: &mut [u16],
        mut over: impl FnMut(usize, &mut [u32]),
    ) {
        let mut row = [0u32; MAP_W];
        let n = self.view.tile.clamp(8, 32) as i32;
        // Objects are sorted from north to south: a row meets only a window of them.
        let mut scenery = &self.scenery[..self.scenery_len];
        let mut units = &self.units[..self.units_len];
        for (y, out) in (y..MAP_H).zip(out.chunks_exact_mut(MAP_W)) {
            self.scanline(y as i32, n, phase, &mut row, &mut scenery, &mut units);
            over(y, &mut row);
            for (o, c) in out.iter_mut().zip(row) {
                *o = pack(c);
            }
        }
    }
    fn scanline<'s>(
        &'s self,
        y: i32,
        n: i32,
        phase: u32,
        row: &mut [u32; MAP_W],
        scenery: &mut &'s [Obj],
        units: &mut &'s [Obj],
    ) {
        let view = &self.view;
        let scale = Scale::new(n);
        let wy = view.y as i32 * 256 + scale.at(y);
        for (c, &g) in row
            .iter_mut()
            .zip(&self.ground[y as usize * MAP_W..][..MAP_W])
        {
            *c = unpack(g);
        }
        cloud_layer(row, *view, wy, n, self.seed, phase, true);
        for list in [&mut *scenery, &mut *units] {
            while list.first().map_or(false, |o| (o.y as i32) + BELOW < wy) {
                *list = &list[1..];
            }
        }
        let (mut a, mut b) = (scenery.iter().peekable(), units.iter().peekable());
        loop {
            let first = match (a.peek(), b.peek()) {
                (Some(s), Some(u)) if s.key() <= u.key() => a.next(),
                (_, Some(_)) => b.next(),
                _ => a.next(),
            };
            let Some(&o) = first.filter(|o| o.y as i32 - ABOVE <= wy) else {
                break;
            };
            sprite(row, o, view, y, (n, scale), &self.flags, phase);
        }
        cloud_layer(row, *view, wy, n, self.seed, phase, false);
        if !view.observer {
            for (i, cells) in row.chunks_mut(n as usize).enumerate() {
                let Some(p) = pos(view.x as i32 + i as i32, wy >> 8) else {
                    continue;
                };
                if self.flags[p as usize] & 8 == 0 {
                    cells.fill(FOG);
                } else if self.fog[p as usize] != 0 {
                    for (k, c) in cells.iter_mut().enumerate() {
                        let f = fog_at(self.fog[p as usize], scale.at(k as i32), wy & 255);
                        if f < 64 {
                            *c = blend(FOG, *c, f);
                        }
                    }
                }
            }
        }
        ring(row, view, y, n);
    }
}
