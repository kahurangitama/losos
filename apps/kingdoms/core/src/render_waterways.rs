//! Bounded, seed-stable river drainage and visible settlement routes.
//! Four low bits are hydraulic connections; four high bits are road connections.
use super::{blend, h32, rgb, shade};
use crate::*;

const DIRS: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn original_terrain(seed: u64, p: usize) -> u8 {
    let (x, y) = xy(p as u16);
    let t = base_terrain(seed, x as usize, y as usize);
    for (a, b) in [(5, 5), (26, 5), (5, 26), (26, 26)] {
        if (x, y) == (a - 1, b) {
            return 2;
        }
        if (x, y) == (a, b - 1) {
            return 3;
        }
        if (x - a).abs() <= 2 && (y - b).abs() <= 2 && (t == 0 || t == 4) {
            return 1;
        }
    }
    if (t == 0 || t == 4)
        && (((x == 5 || x == 26) && (5..=26).contains(&y))
            || ((y == 5 || y == 26) && (5..=26).contains(&x)))
    {
        1
    } else {
        t
    }
}

fn link(m: &mut [u8; CELLS], p: u16, q: u16, d: usize, shift: usize) {
    m[p as usize] |= 1 << (d + shift);
    m[q as usize] |= 1 << ((d + 2) % 4 + shift);
}

pub(super) fn networks(g: &Game, flags: &[u8; CELLS], seed: u32) -> [u8; CELLS] {
    let mut mask = [0u8; CELLS];
    // Multi-source breadth-first drainage rank from sea. Lexicographic descent in (rank, seeded potential)
    // forbids cycles while allowing lateral meanders and lowland detours.
    let mut terrain = [0u8; CELLS];
    let mut rank = [255u8; CELLS];
    let mut queue = [0u16; CELLS];
    let mut tail = 0;
    for p in 0..CELLS {
        terrain[p] = original_terrain(g.seed, p);
        if terrain[p] == 0 {
            rank[p] = 0;
            queue[tail] = p as u16;
            tail += 1
        }
    }
    let mut head = 0;
    while head < tail {
        let p = queue[head];
        head += 1;
        for d in 0..4 {
            if let Some(q) = neighbor(p, d) {
                if rank[q as usize] == 255 {
                    rank[q as usize] = rank[p as usize] + 1;
                    queue[tail] = q;
                    tail += 1;
                }
            }
        }
    }
    // One headwater per regional catchment; favour hills and inland springs.
    for by in 0..4 {
        for bx in 0..4 {
            let mut best = None;
            let mut score = 0;
            for y in by * 8..by * 8 + 8 {
                for x in bx * 8..bx * 8 + 8 {
                    let p = y * SIDE + x;
                    if rank[p] < 3 || terrain[p] == 0 {
                        continue;
                    }
                    let t = terrain[p];
                    let s = rank[p] as i32 * 12
                        + t as i32 * 14
                        + (h32(seed ^ 0xbafe, x as i32, y as i32) & 63) as i32;
                    if s > score {
                        score = s;
                        best = Some(p as u16)
                    }
                }
            }
            let Some(mut p) = best else { continue };
            if mask[p as usize] & 15 != 0 {
                continue;
            }
            while rank[p as usize] > 0 {
                let mut best = None;
                let mut score = i32::MAX;
                let (px, py) = xy(p);
                let potential = h32(seed ^ 0x7219, px, py);
                for d in 0..4 {
                    if let Some(q) = neighbor(p, d) {
                        let (x, y) = xy(q);
                        let lateral = rank[q as usize] == rank[p as usize];
                        let target = h32(seed ^ 0x7219, x, y);
                        if rank[q as usize] < rank[p as usize]
                            || (lateral && (target < potential || mask[q as usize] & 15 != 0))
                        {
                            let s = terrain[q as usize] as i32 * 22
                                + (target & 63) as i32
                                + if lateral { 13 } else { 0 }
                                - if mask[q as usize] & 15 != 0 { 48 } else { 0 };
                            if s < score {
                                score = s;
                                best = Some((q, d))
                            }
                        }
                    }
                }
                let Some((q, d)) = best else { break };
                let tributary = mask[q as usize] & 15 != 0;
                link(&mut mask, p, q, d, 0);
                if tributary {
                    break;
                }
                p = q;
            }
        }
    }
    // Join each visible city to the nearest previously visible, reachable city.
    // BFS only traverses explored passable land; no route reveals hidden cities.
    let mut nodes = [0u16; CITIES];
    let mut count = 0;
    for c in &g.cities {
        if c.owner != NONE && flags[c.pos as usize] & 24 == 24 {
            nodes[count] = c.pos;
            count += 1;
        }
    }
    for i in 1..count {
        rank.fill(255); // predecessor direction (0..3), 4 = root
        let root = nodes[i];
        rank[root as usize] = 4;
        queue[0] = root;
        head = 0;
        tail = 1;
        let mut end = None;
        while head < tail {
            let p = queue[head];
            head += 1;
            if nodes[..i].contains(&p) {
                end = Some(p);
                break;
            }
            // Deterministic tie-break. Avoid arbitrary repeated zebra steps.
            let (x, y) = xy(p);
            let start = (h32(seed ^ 0x5a10, x / 3, y / 3) & 3) as usize;
            for k in 0..4 {
                let d = (k + start) % 4;
                if let Some(q) = neighbor(p, d) {
                    let f = flags[q as usize];
                    if rank[q as usize] == 255 && f & 8 != 0 && (1..=3).contains(&(f & 7)) {
                        rank[q as usize] = ((d + 2) % 4) as u8;
                        queue[tail] = q;
                        tail += 1;
                    }
                }
            }
        }
        if let Some(mut p) = end {
            while p != root {
                let d = rank[p as usize] as usize;
                let q = neighbor(p, d).unwrap();
                link(&mut mask, p, q, d, 4);
                p = q;
            }
        }
    }
    mask
}

// Paths are in 1/256-cell coordinates. Shared side endpoints avoid seams;
// independently jittered control points yield irregular curves and junctions.
pub(super) fn distance(mask: u8, seed: u32, x: i32, y: i32, river: bool) -> i32 {
    if mask == 0 {
        return i32::MAX;
    }
    let tx = x.div_euclid(256);
    let ty = y.div_euclid(256);
    let px = x.rem_euclid(256);
    let py = y.rem_euclid(256);
    let r = h32(seed, tx, ty);
    // Roads have restrained wander, rivers wider continuous meanders.
    let amp = if river { 61 } else { 24 };
    let cx = 128 + ((r & 127) as i32 - 64) * amp / 64;
    let cy = 128 + (((r >> 8) & 127) as i32 - 64) * amp / 64;
    let mut best = i32::MAX;
    for (d, (vx, vy)) in DIRS.iter().copied().enumerate() {
        if mask & (1 << d) == 0 {
            continue;
        }
        // Hash edge coordinates independently of direction, same on both cells.
        let ex = tx + if d == 1 { 1 } else { 0 };
        let ey = ty + if d == 2 { 1 } else { 0 };
        let offset = 128
            + ((h32(seed ^ if d % 2 == 0 { 0x991 } else { 0xbe7 }, ex, ey) & 127) as i32 - 64)
                * amp
                / 64;
        let bx = if vx == 0 { offset } else { 128 + vx * 128 };
        let by = if vy == 0 { offset } else { 128 + vy * 128 };
        // Cubic Hermite curve: zero lateral slope at cell boundaries and
        // at the central junction. Only one divide per arm, not two segment projections.
        let (along, c, b, cross, ca, cb) = if vx == 0 {
            (py, cy, by, px, cx, bx)
        } else {
            (px, cx, bx, py, cy, by)
        };
        let t = ((along - c) * 256 / (b - c)).clamp(0, 256);
        let v = super::lerp(ca, cb, super::smooth(t));
        let outside = along - super::lerp(c, b, t);
        let delta = cross - v;
        best = best.min(delta * delta + outside * outside);
    }
    best
}

pub(super) fn paint(
    mut col: u32,
    mask: u8,
    state: u8,
    seed: u32,
    x: i32,
    y: i32,
    phase: u32,
    dither: i32,
) -> u32 {
    if state & 8 == 0 || state & 7 == 0 || mask == 0 {
        return col;
    }
    let original = col;
    let river = distance(mask & 15, seed ^ 0x66a, x, y, true);
    let road = distance(mask >> 4, seed ^ 0x883, x, y, false);
    let count = (mask & 15).count_ones() as i32;
    let width = if count == 1 {
        let (dx, dy) = match (mask & 15).trailing_zeros() {
            0 => (0, -1),
            1 => (1, 0),
            2 => (0, 1),
            _ => (-1, 0),
        };
        let from = (x.rem_euclid(256) - 128) * dx + (y.rem_euclid(256) - 128) * dy;
        9 + from.clamp(0, 128) * 13 / 128
    } else {
        18 + count * 3
    };
    let bank = width + 10;
    if river < bank * bank {
        let t = ((bank * bank - river) * 64 / (bank * bank - width * width)).clamp(0, 64);
        col = blend(col, rgb(139, 166, 111), t);
        let inner = width - 5;
        if river < width * width {
            let t = ((width * width - river) * 64 / (width * width - inner * inner)).clamp(0, 64);
            let ripple = ((x * 2 + y * 3 - (phase % 8192) as i32 * 5).rem_euclid(101) - 50).abs();
            let water = blend(
                rgb(29, 123, 147),
                rgb(94, 192, 179),
                ((river * 45 / (width * width)) + if ripple < 7 { 12 } else { 0 }).min(64),
            );
            col = blend(col, shade(water, 0, dither), t);
        }
    }
    if road < 19 * 19 {
        let alpha = ((361 - road) * 64 / 150).clamp(0, 64);
        let bridge = river < (width + 2) * (width + 2);
        let dirt = if bridge {
            if (x + y).rem_euclid(24) < 5 {
                rgb(106, 78, 47)
            } else {
                rgb(206, 178, 119)
            }
        } else if road < 9 * 9 {
            rgb(215, 192, 138)
        } else {
            rgb(164, 141, 91)
        };
        col = blend(col, dirt, alpha);
    }
    if state & 16 == 0 && col != original {
        col = blend(col, original, 34)
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drainage_matches_seed_terrain_and_links_are_reciprocal() {
        for seed in [0, 42, 403, 20261226, u64::MAX] {
            let g = Game::new(seed);
            let flags = g.map.map(|t| t.terrain | 24);
            for p in 0..CELLS {
                assert_eq!(original_terrain(seed, p), g.map[p].terrain)
            }
            let m = networks(&g, &flags, seed as u32);
            assert!(m.iter().any(|v| v & 15 != 0));
            assert!(m.iter().any(|v| v >> 4 != 0));
            for p in 0..CELLS {
                for d in 0..4 {
                    for shift in [0, 4] {
                        if m[p] & (1 << (d + shift)) != 0 {
                            let q = neighbor(p as u16, d).unwrap() as usize;
                            assert_ne!(m[q] & (1 << ((d + 2) % 4 + shift)), 0);
                            if shift == 4 {
                                assert!(passable(g.map[p]));
                                assert!(passable(g.map[q]))
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn hidden_city_never_changes_visible_routes() {
        let mut g = Game::new(403);
        let flags = g
            .map
            .map(|t| t.terrain | if t.seen & 1 != 0 { 24 } else { 0 });
        let a = networks(&g, &flags, 403);
        g.cities[1].pos = pos(27, 27).unwrap();
        let b = networks(&g, &flags, 403);
        assert_eq!(a, b);
    }
}
