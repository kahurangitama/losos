//! Floors of the dungeon: made from a seed, always in one piece. And what is seen of them, and the ways through them.

pub const N: usize = 36;
pub const CELLS: usize = N * N;
pub const FAR: u16 = u16::MAX;

/// Repeats itself exactly from a seed: floors, monsters and loot of a code are the same on every phone.
#[derive(Clone, Copy)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32, stream: u32) -> Self {
        let mut z = seed.wrapping_mul(0x9e37_79b9) ^ stream.wrapping_mul(0x85eb_ca6b) ^ 0x5bd1_e995;
        z = (z ^ (z >> 16)).wrapping_mul(0x85eb_ca6b);
        z = (z ^ (z >> 13)).wrapping_mul(0xc2b2_ae35);
        Rng((z ^ (z >> 16)) | 1)
    }
    pub fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0.wrapping_mul(0x9e37_79b1)
    }
    /// 0..n
    pub fn below(&mut self, n: i32) -> i32 {
        ((self.next() as u64 * n.max(1) as u64) >> 32) as i32
    }
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.below(hi - lo + 1)
    }
    pub fn chance(&mut self, percent: i32) -> bool {
        self.below(100) < percent
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    Halls,
    Caves,
    Cells,
}

pub struct Map {
    /// 1 = floor
    pub open: [u8; CELLS],
    /// 1 = known, 2 = in sight now
    pub seen: [u8; CELLS],
    /// Steps to the hero.
    pub flow: [u16; CELLS],
    /// Steps from the start.
    pub from: [u16; CELLS],
    queue: [u16; CELLS],
}

pub const fn at(x: i32, z: i32) -> usize {
    (z * N as i32 + x) as usize
}
pub const fn xz(c: usize) -> (i32, i32) {
    ((c % N) as i32, (c / N) as i32)
}

impl Map {
    pub fn is_open(&self, x: i32, z: i32) -> bool {
        (0..N as i32).contains(&x) && (0..N as i32).contains(&z) && self.open[at(x, z)] != 0
    }

    /// A new floor. Returns the start and the way down, the farthest place from it.
    pub fn make(&mut self, r: &mut Rng, style: Style) -> (usize, usize) {
        self.seen.fill(0);
        for round in 0.. {
            self.open.fill(0);
            match style {
                Style::Caves if round < 20 => self.caves(r),
                Style::Cells => self.cells(r),
                _ => self.halls(r),
            }
            let Some(first) = self.open.iter().position(|o| *o != 0) else { continue };
            // the largest piece only
            let (mut best, mut size) = (first, 0);
            let mut done = [false; CELLS];
            for c in 0..CELLS {
                if self.open[c] != 0 && !done[c] {
                    let n = self.spread(c, false);
                    for (i, d) in done.iter_mut().enumerate() {
                        *d |= self.from[i] != FAR;
                    }
                    if n > size {
                        (best, size) = (c, n);
                    }
                }
            }
            if size < 260 {
                continue;
            }
            self.spread(best, false);
            for c in 0..CELLS {
                if self.from[c] == FAR {
                    self.open[c] = 0;
                }
            }
            // from a random end to the end farthest from it
            let start = self.farthest();
            self.spread(start, false);
            return (start, self.farthest());
        }
        unreachable!()
    }

    fn farthest(&self) -> usize {
        (0..CELLS).filter(|&c| self.from[c] != FAR).max_by_key(|&c| self.from[c]).unwrap_or(0)
    }

    /// Fill `flow` (or `from`) with the steps from `c`. Returns how many cells are reached.
    pub fn spread(&mut self, c: usize, flow: bool) -> usize {
        let to = if flow { &mut self.flow } else { &mut self.from };
        to.fill(FAR);
        to[c] = 0;
        self.queue[0] = c as u16;
        let (mut head, mut tail) = (0, 1);
        while head < tail {
            let c = self.queue[head] as usize;
            head += 1;
            // the edge is always wall
            for n in [c - 1, c + 1, c - N, c + N] {
                if self.open[n] != 0 && to[n] == FAR {
                    to[n] = to[c] + 1;
                    self.queue[tail] = n as u16;
                    tail += 1;
                }
            }
        }
        tail
    }

    fn carve(&mut self, x0: i32, z0: i32, x1: i32, z1: i32) {
        for z in z0.max(1)..=z1.min(N as i32 - 2) {
            for x in x0.max(1)..=x1.min(N as i32 - 2) {
                self.open[at(x, z)] = 1;
            }
        }
    }

    fn pillar(&mut self, x: i32, z: i32) {
        if (-1..=1).all(|a| (-1..=1).all(|b| self.is_open(x + a, z + b))) {
            self.open[at(x, z)] = 0;
        }
    }

    fn corridor(&mut self, r: &mut Rng, a: (i32, i32), b: (i32, i32)) {
        let wide = r.chance(35) as i32;
        let turn = if r.chance(50) { (a.0, b.1) } else { (b.0, a.1) };
        for (p, q) in [(a, turn), (turn, b)] {
            self.carve(p.0.min(q.0), p.1.min(q.1), p.0.max(q.0) + wide, p.1.max(q.1) + wide);
        }
    }

    fn halls(&mut self, r: &mut Rng) {
        let mut rooms = [(0, 0, 0, 0); 10];
        let mut n = 0;
        for _ in 0..90 {
            let (w, h) = (r.range(3, 7), r.range(3, 7));
            let (x, z) = (r.range(1, N as i32 - 2 - w), r.range(1, N as i32 - 2 - h));
            if n < rooms.len() && rooms[..n].iter().all(|o| x > o.2 + 1 || x + w + 1 < o.0 || z > o.3 + 1 || z + h + 1 < o.1) {
                rooms[n] = (x, z, x + w, z + h);
                n += 1;
                self.carve(x, z, x + w, z + h);
            }
        }
        let middle = |o: (i32, i32, i32, i32)| ((o.0 + o.2) / 2, (o.1 + o.3) / 2);
        for i in 1..n {
            // the nearest of those already joined
            let m = middle(rooms[i]);
            let j = (0..i).min_by_key(|&j| (middle(rooms[j]).0 - m.0).abs() + (middle(rooms[j]).1 - m.1).abs()).unwrap_or(0);
            self.corridor(r, m, middle(rooms[j]));
        }
        for _ in 0..2 {
            let (i, j) = (r.below(n as i32) as usize, r.below(n as i32) as usize);
            self.corridor(r, middle(rooms[i]), middle(rooms[j]));
        }
        for o in &rooms[..n] {
            for _ in 0..r.below(4) {
                self.pillar(r.range(o.0, o.2), r.range(o.1, o.3));
            }
        }
    }

    fn caves(&mut self, r: &mut Rng) {
        for z in 1..N as i32 - 1 {
            for x in 1..N as i32 - 1 {
                self.open[at(x, z)] = r.chance(57) as u8;
            }
        }
        for _ in 0..4 {
            let old = self.open;
            for z in 1..N as i32 - 1 {
                for x in 1..N as i32 - 1 {
                    let near: u8 = (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))).map(|(a, b)| old[at(x + a, z + b)]).sum();
                    self.open[at(x, z)] = (near >= 5) as u8;
                }
            }
        }
    }

    /// Sixteen chambers, joined as a tree with a few doors more.
    fn cells(&mut self, r: &mut Rng) {
        const S: i32 = 8;
        let corner = |c: i32| (1 + c % 4 * S, 1 + c / 4 * S);
        for c in 0..16 {
            let (x, z) = corner(c);
            let (a, b) = (r.below(2), r.below(2));
            self.carve(x + a, z + b, x + S - 2 - r.below(2), z + S - 2 - r.below(2));
            for _ in 0..r.below(3) {
                self.pillar(x + r.range(1, 5), z + r.range(1, 5));
            }
        }
        let mut joined = 1u16;
        let mut extra = 4;
        let mut tries = 0;
        while (joined != u16::MAX || extra > 0) && tries < 4000 {
            tries += 1;
            let c = r.below(16);
            let right = r.chance(50);
            let o = if right { c + 1 } else { c + 4 };
            if (right && c % 4 == 3) || o > 15 {
                continue;
            }
            let (has, had) = (joined >> c & 1, joined >> o & 1);
            if has == had && (joined != u16::MAX || has == 0) {
                continue;
            }
            if has == had {
                extra -= 1;
            }
            joined |= 1 << c | 1 << o;
            let (x, z) = corner(c);
            let k = r.range(2, 4);
            if right { self.carve(x + 3, z + k, x + S + 3, z + k) } else { self.carve(x + k, z + 3, x + k, z + S + 3) }
        }
    }

    /// Nothing but floor between two cells; the ends do not count.
    pub fn sight(&self, a: (i32, i32), b: (i32, i32)) -> bool {
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let n = dx.abs().max(dz.abs());
        (1..n).all(|i| self.is_open((a.0 * 2 * n + 2 * dx * i + n) / (2 * n), (a.1 * 2 * n + 2 * dz * i + n) / (2 * n)))
    }

    /// The hero stands in `c` and sees `radius` cells far.
    pub fn look(&mut self, c: usize, radius: i32) {
        self.seen.iter_mut().for_each(|s| *s &= 1);
        let (x, z) = xz(c);
        for b in (z - radius).max(0)..=(z + radius).min(N as i32 - 1) {
            for a in (x - radius).max(0)..=(x + radius).min(N as i32 - 1) {
                if (a - x).pow(2) + (b - z).pow(2) <= radius * radius + 1 && self.sight((x, z), (a, b)) {
                    self.seen[at(a, b)] = 3;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_floor_is_in_one_piece_and_large_enough() {
        let mut m = Box::new(Map { open: [0; CELLS], seen: [0; CELLS], flow: [0; CELLS], from: [0; CELLS], queue: [0; CELLS] });
        for seed in 0..900 {
            let style = [Style::Halls, Style::Caves, Style::Cells][seed as usize % 3];
            let (start, exit) = m.make(&mut Rng::new(seed, 1), style);
            let open = m.open.iter().filter(|o| **o != 0).count();
            assert_eq!(m.spread(start, true), open, "{style:?} {seed}");
            assert!(open >= 260 && m.from[exit] >= 22, "{style:?} {seed}: {open}, {}", m.from[exit]);
            assert!((0..CELLS).all(|c| m.open[c] == 0 || { let (x, z) = xz(c); x > 0 && z > 0 && x < N as i32 - 1 && z < N as i32 - 1 }));
            let copy = m.open;
            m.make(&mut Rng::new(seed, 1), style);
            assert_eq!(copy, m.open, "the same again");
        }
    }
}
