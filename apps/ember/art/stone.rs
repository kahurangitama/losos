//! The stones of the dungeon, painted while the app is built: for each place a floor, a wall and the top of a wall.
//! From a height of each point come its slopes, from a colour with 24 bits the 32 best ones.

pub const PLACES: usize = 4;
pub struct Skin {
    pub wide: usize,
    pub high: usize,
    pub px: Vec<u16>,
    pub colours: [[u8; 3]; 32],
}
/// The last colours of each skin shine by themselves.
pub const GLOWING: usize = 4;

fn hash(x: i32, y: i32, s: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca6b) ^ s.wrapping_mul(0xc2b2_ae35);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.0
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// A step from 0 to 1 between `a` and `b`.
fn step(a: f32, b: f32, x: f32) -> f32 {
    smooth((x - a) / (b - a))
}
/// Noise that repeats after `n` x `m` lattice points.
fn noise(x: f32, y: f32, n: i32, m: i32, s: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (a, b) = (smooth(x - i), smooth(y - j));
    let at = |p: i32, q: i32| hash((i as i32 + p).rem_euclid(n), (j as i32 + q).rem_euclid(m), s);
    let up = at(0, 0) + (at(1, 0) - at(0, 0)) * a;
    let low = at(0, 1) + (at(1, 1) - at(0, 1)) * a;
    up + (low - up) * b
}
/// Some octaves of it over a skin of `w` x `h`; `cell`: size of the coarsest.
fn cloud(x: f32, y: f32, w: usize, h: usize, cell: usize, octaves: u32, s: u32) -> f32 {
    let (mut sum, mut all, mut a, mut c) = (0.0, 0.0, 1.0, cell as f32);
    for o in 0..octaves {
        sum += a * noise(x / c, y / c, (w as f32 / c) as i32, (h as f32 / c) as i32, s + o * 77);
        all += a;
        a *= 0.55;
        c /= 2.0;
        if c < 1.0 { break }
    }
    sum / all
}
/// Random points in cells of `c`: distance to the nearest one, to the border with the next, and which it is.
fn pebbles(x: f32, y: f32, w: usize, h: usize, c: f32, wild: f32, s: u32) -> (f32, f32, i32) {
    let (n, m) = ((w as f32 / c).round() as i32, (h as f32 / c).round() as i32);
    let (cx, cy) = ((x / c).floor() as i32, (y / c).floor() as i32);
    let (mut a, mut b, mut id) = (9.0f32, 9.0f32, 0);
    for j in -2..=2 {
        for i in -2..=2 {
            let (p, q) = (cx + i, cy + j);
            let (u, v) = (p.rem_euclid(n), q.rem_euclid(m));
            let px = p as f32 + 0.5 + (hash(u, v, s) - 0.5) * wild;
            let py = q as f32 + 0.5 + (hash(u, v, s + 1) - 0.5) * wild;
            let d = ((x / c - px).powi(2) + (y / c - py).powi(2)).sqrt();
            if d < a { (b, a, id) = (a, d, v * n + u) } else if d < b { b = d }
        }
    }
    (a, b - a, id)
}
/// Rectangular slabs: the size of the skin is cut again and again.
fn slabs(w: usize, h: usize, least: i32, s: u32) -> Vec<(i32, i32, i32, i32)> {
    let mut todo = vec![(0, 0, w as i32, h as i32)];
    let mut done = vec![];
    while let Some((x, y, a, b)) = todo.pop() {
        let r = hash(x * 7 + a, y * 13 + b, s);
        let cut = |n: i32| ((n as f32 * (0.36 + 0.28 * r)) as i32 + 1) / 2 * 2;
        let (fits_x, fits_y) = (cut(a) >= least && a - cut(a) >= least, cut(b) >= least && b - cut(b) >= least);
        let stop = a.max(b) <= least * 5 / 2 && hash(x, y, s + 5) < 0.45;
        if stop || !(fits_x || fits_y) {
            done.push((x, y, a, b));
        } else if fits_x && (a >= b || !fits_y) {
            todo.extend([(x, y, cut(a), b), (x + cut(a), y, a - cut(a), b)]);
        } else {
            todo.extend([(x, y, a, cut(b)), (x, y + cut(b), a, b - cut(b))]);
        }
    }
    done
}

#[derive(Clone, Copy)]
struct Dot {
    /// In texels
    height: f32,
    colour: [f32; 3],
    /// 0..1 of its own light
    glow: f32,
}
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn times(a: [f32; 3], t: f32) -> [f32; 3] {
    a.map(|c| c * t)
}
/// A thin crack through (x, y)? 1 = in its middle.
fn crack(x: f32, y: f32, w: usize, h: usize, cell: usize, width: f32, s: u32) -> f32 {
    let n = cloud(x, y, w, h, cell, 3, s) - 0.5;
    1.0 - step(0.0, width, n.abs())
}

/// Joint between slabs or bricks at distance `d` texels from the edge: 0 in the joint, 1 on the stone.
fn stone_edge(d: f32, wide: f32) -> f32 {
    step(0.2, wide, d)
}

fn slab_floor(x: f32, y: f32, w: usize, h: usize, all: &[(i32, i32, i32, i32)], s: u32, stone: [f32; 3], other: [f32; 3], joint: [f32; 3]) -> Dot {
    let (px, py) = (x as i32, y as i32);
    let &(a, b, c, d) = all.iter().find(|r| px >= r.0 && px < r.0 + r.2 && py >= r.1 && py < r.1 + r.3).unwrap();
    let r = |k: u32| hash(a, b, s + k);
    let wobble = (cloud(x, y, w, h, 8, 2, s + 9) - 0.5) * 1.6;
    let (ex, ey) = ((x + 0.5 - a as f32).min((a + c) as f32 - x - 0.5), (y + 0.5 - b as f32).min((b + d) as f32 - y - 0.5));
    let edge = ex.min(ey) + wobble;
    // corners are worn off
    let edge = edge.min((ex + ey) * 0.62 + wobble);
    let on = stone_edge(edge, 2.4);
    let rough = cloud(x, y, w, h, 16, 5, s + 20);
    let grain = cloud(x, y, w, h, 4, 3, s + 40);
    let broken = if r(3) < 0.4 { crack(x, y, w, h, 32, 0.035, s + 60) } else { 0.0 } * on;
    let tilt = (x - a as f32 - c as f32 / 2.0) * (r(1) - 0.5) * 0.10 + (y - b as f32 - d as f32 / 2.0) * (r(2) - 0.5) * 0.10;
    let height = on * (2.0 + tilt + r(4) * 0.7) + rough * 1.5 * on + grain * 0.55 - broken * 1.5;
    let tone = 0.72 + 0.34 * r(5) + (rough - 0.5) * 0.55 + (grain - 0.5) * 0.3;
    let colour = times(mix(stone, other, r(6) * 0.8 + (rough - 0.5) * 0.6), tone);
    let colour = mix(times(joint, 0.6 + grain * 0.6), colour, on);
    Dot { height, colour: times(colour, 1.0 - broken * 0.6), glow: 0.0 }
}

fn brick(x: f32, y: f32, w: usize, h: usize, wide: f32, high: f32, s: u32, stone: [f32; 3], other: [f32; 3], joint: [f32; 3]) -> Dot {
    let row = (y / high).floor();
    let shift = (row as i32 % 2) as f32 * wide / 2.0;
    let xx = (x + shift).rem_euclid(w as f32);
    let col = (xx / wide).floor();
    let (fx, fy) = (xx - col * wide + 0.5, y - row * high + 0.5);
    let r = |k: u32| hash(col as i32, row as i32, s + k);
    let wobble = (cloud(x, y, w, h, 8, 2, s + 9) - 0.5) * 1.5;
    let (ex, ey) = (fx.min(wide - fx), fy.min(high - fy));
    let on = stone_edge(ex.min(ey).min((ex + ey) * 0.6) + wobble, 1.9);
    let rough = cloud(x, y, w, h, 16, 5, s + 20);
    let grain = cloud(x, y, w, h, 4, 3, s + 40);
    let out = r(1);
    let height = on * (1.6 + out * 1.4) + rough * 1.3 + grain * 0.6;
    let tone = 0.70 + 0.4 * r(2) + (rough - 0.5) * 0.5 + (grain - 0.5) * 0.3;
    let colour = mix(times(joint, 0.6 + 0.6 * grain), times(mix(stone, other, r(3)), tone), on);
    Dot { height, colour, glow: 0.0 }
}

fn paint(place: usize, part: usize, x: f32, y: f32, w: usize, h: usize, cut: &[(i32, i32, i32, i32)]) -> Dot {
    let s = (place * 10 + part) as u32 * 1000 + 17;
    let rough = cloud(x, y, w, h, 32, 5, s + 300);
    let grain = cloud(x, y, w, h, 4, 3, s + 340);
    let deep = y / h as f32; // of a wall: 0 at its top
    match (place, part) {
        // an old crypt: worn flags, dust, a little moss
        (0, 0) => {
            let mut d = slab_floor(x, y, w, h, cut, s, [176.0, 156.0, 134.0], [142.0, 132.0, 126.0], [62.0, 50.0, 42.0]);
            let moss = step(0.60, 0.74, rough) * (0.5 + grain * 0.8);
            d.colour = mix(d.colour, [92.0, 104.0, 54.0], moss * 0.7);
            d.height += moss * 0.5;
            d
        }
        (0, 1) => {
            let mut d = brick(x, y, w, h, 16.0, 8.0, s, [178.0, 150.0, 122.0], [140.0, 124.0, 114.0], [54.0, 44.0, 40.0]);
            let wet = step(0.55, 0.8, cloud(x, y * 0.25, w, h, 16, 3, s + 500)) * (1.0 - deep * 0.5);
            d.colour = mix(times(d.colour, 1.08 - deep * 0.25), [70.0, 78.0, 48.0], wet * 0.55);
            d
        }
        // under the swamp: round stones, moss between them, mushrooms that shine
        (1, 0) => {
            let warp = (cloud(x, y, w, h, 16, 3, s + 1) - 0.5) * 7.0;
            let (_, gap, id) = pebbles((x + warp).rem_euclid(w as f32), (y - warp).rem_euclid(h as f32), w, h, 12.8, 0.85, s);
            let on = step(0.05, 0.42, gap);
            let r = hash(id, 3, s);
            let tone = 0.68 + r * 0.45 + (grain - 0.5) * 0.4;
            let stone = times(mix([150.0, 140.0, 104.0], [118.0, 124.0, 112.0], hash(id, 5, s)), tone);
            let green = times(mix([58.0, 84.0, 30.0], [96.0, 122.0, 44.0], grain), 0.95);
            let moss = (1.0 - on + step(0.52, 0.70, rough) * 0.9).min(1.0);
            let shine = if hash(x as i32 / 3, y as i32 / 3, s + 7) > 0.986 && moss > 0.6 { 1.0 } else { 0.0 };
            Dot { height: on * (2.4 + r * 1.2) + grain * 0.9 + moss * grain * 1.2, colour: if shine > 0.0 { [110.0, 255.0, 170.0] } else { mix(stone, green, moss) }, glow: shine }
        }
        (1, 1) => {
            let warp = (cloud(x, y, w, h, 16, 3, s + 1) - 0.5) * 5.0;
            let (_, gap, id) = pebbles((x + warp).rem_euclid(w as f32), y + warp * 0.6, w, h, 10.67, 0.8, s);
            let on = step(0.04, 0.4, gap);
            let tone = 0.66 + hash(id, 3, s) * 0.45 + (grain - 0.5) * 0.4;
            let stone = times(mix([146.0, 130.0, 92.0], [110.0, 112.0, 96.0], hash(id, 5, s)), tone * on.max(0.35));
            // it hangs down in strands
            let long = 0.18 + 0.75 * noise(x / 4.0, 0.0, w as i32 / 4, 1, s + 9) * noise(x / 16.0, 0.5, w as i32 / 16, 1, s + 8).max(0.35);
            let moss = 1.0 - step(long - 0.10, long + 0.03, deep);
            Dot { height: on * (2.6 + hash(id, 4, s)) + grain + moss * 1.6, colour: mix(stone, mix([48.0, 74.0, 26.0], [110.0, 138.0, 52.0], grain), moss), glow: 0.0 }
        }
        // the frozen halls: polished blocks, white cracks, snow in the joints
        (2, 0) => {
            let mut d = slab_floor(x, y, w, h, cut, s, [118.0, 150.0, 190.0], [92.0, 120.0, 168.0], [196.0, 214.0, 232.0]);
            let ice = step(0.50, 0.62, rough);
            let vein = crack(x, y, w, h, 32, 0.022, s + 700);
            d.height = d.height * (1.0 - ice * 0.55) + (1.0 - ice) * grain * 0.4;
            d.colour = mix(d.colour, [110.0, 178.0, 224.0], ice * 0.65);
            d.colour = mix(d.colour, [224.0, 242.0, 255.0], vein * (0.35 + ice * 0.5));
            let snow = step(0.62, 0.72, cloud(x, y, w, h, 16, 4, s + 800));
            d.colour = mix(d.colour, [214.0, 226.0, 240.0], snow * 0.8);
            d.height += snow * 1.1;
            d
        }
        (2, 1) => {
            let mut d = brick(x, y, w, h, 32.0, 16.0, s, [112.0, 146.0, 188.0], [88.0, 116.0, 162.0], [52.0, 70.0, 104.0]);
            let vein = crack(x, y, w, h, 16, 0.03, s + 700);
            d.colour = mix(d.colour, [210.0, 236.0, 255.0], vein * 0.6);
            let long = 0.10 + 0.6 * noise(x / 4.0, 0.0, w as i32 / 4, 1, s + 9).powi(2);
            let hang = 1.0 - step(long - 0.05, long + 0.03, deep);
            d.colour = mix(d.colour, [222.0, 240.0, 255.0], hang * 0.9);
            d.height += hang * 2.0;
            d
        }
        // the deep: black plates on fire
        (3, 0) => {
            let warp = (cloud(x, y, w, h, 16, 4, s + 1) - 0.5) * 11.0;
            let (_, gap, id) = pebbles((x + warp).rem_euclid(w as f32), (y - warp * 0.8).rem_euclid(h as f32), w, h, 21.34, 0.9, s);
            let open = step(0.42, 0.60, cloud(x, y, w, h, 64, 2, s + 90));
            let width = 0.05 + 0.11 * open;
            let fire = (1.0 - step(width * 0.5, width, gap)) * step(0.05, 0.4, open);
            let on = step(width, width + 0.22, gap);
            let tone = 0.62 + hash(id, 3, s) * 0.35 + (rough - 0.5) * 0.6 + (grain - 0.5) * 0.45;
            let stone = times(mix([146.0, 96.0, 84.0], [104.0, 84.0, 88.0], hash(id, 5, s)), tone);
            let near = (1.0 - step(width, width + 0.16, gap)) * open;
            let colour = mix(times(stone, 0.45 + 0.55 * on), [190.0, 60.0, 26.0], near * 0.55);
            Dot { height: on * 2.8 + rough * 1.6 + grain * 0.8, colour: if fire > 0.35 { mix([214.0, 50.0, 8.0], [255.0, 206.0, 84.0], fire * fire * (0.5 + grain * 0.8)) } else { colour }, glow: if fire > 0.35 { 1.0 } else { 0.0 } }
        }
        (3, 1) => {
            let mut d = brick(x, y, w, h, 16.0, 8.0, s, [168.0, 82.0, 64.0], [122.0, 66.0, 60.0], [40.0, 22.0, 24.0]);
            // signs that glow, one on each cell or so
            let cell = x as i32 / 32;
            if hash(cell, 1, s + 3) < 0.55 {
                let (gx, gy) = (x - cell as f32 * 32.0 - 15.5, y - 12.5);
                let ring = ((gx * gx + gy * gy).sqrt() - 6.0).abs();
                let bar = if hash(cell, 2, s) < 0.5 { gx.abs().max((gy + 1.0).abs() - 5.0) } else { (gx.abs() - gy.abs() * 0.7).abs().max(gy.abs() - 6.0) };
                let line = ring.min(bar.max(0.0));
                if line < 0.75 {
                    return Dot { height: 0.4, colour: mix([255.0, 170.0, 60.0], [214.0, 60.0, 10.0], line), glow: 1.0 };
                }
                d.height -= (1.0 - step(0.75, 2.4, line)) * 1.4;
                d.colour = mix(d.colour, [210.0, 70.0, 24.0], (1.0 - step(0.75, 2.6, line)) * 0.4);
            }
            d
        }
        // tops of the walls: broken rock, the darker for it
        (p, _) => {
            let (_, gap, id) = pebbles(x, y, w, h, 16.0, 0.95, s);
            let on = step(0.02, 0.35, gap);
            let base = [[104.0, 90.0, 84.0], [82.0, 86.0, 56.0], [104.0, 126.0, 156.0], [92.0, 56.0, 56.0]][p];
            let tone = 0.62 + hash(id, 3, s) * 0.4 + (rough - 0.5) * 0.8 + (grain - 0.5) * 0.5;
            let mut colour = times(base, tone * (0.6 + 0.4 * on));
            let mut height = on * 2.0 + rough * 4.0 + grain * 1.2;
            if p == 2 {
                let snow = step(0.42, 0.56, rough);
                colour = mix(colour, [206.0, 220.0, 238.0], snow);
                height += snow * 1.2;
            } else if p == 1 {
                colour = mix(colour, [70.0, 94.0, 36.0], step(0.45, 0.6, rough) * (0.4 + grain * 0.6));
            }
            Dot { height, colour, glow: 0.0 }
        }
    }
}

/// The best colours for `all` by moving means.
fn best(all: &[[f32; 3]], n: usize) -> Vec<[f32; 3]> {
    if all.is_empty() {
        return vec![[0.0; 3]; n];
    }
    let light = |c: &[f32; 3]| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    let mut by: Vec<_> = all.to_vec();
    by.sort_by(|a, b| light(a).total_cmp(&light(b)));
    let mut mean: Vec<[f32; 3]> = (0..n).map(|i| by[(i * 2 + 1) * by.len() / (2 * n)]).collect();
    let few: Vec<_> = all.iter().step_by((all.len() / 3000).max(1)).collect();
    for _ in 0..10 {
        let mut sum = vec![[0.0f32; 4]; n];
        for c in &few {
            let i = nearest(&mean, c);
            (0..3).for_each(|k| sum[i][k] += c[k]);
            sum[i][3] += 1.0;
        }
        for (m, s) in mean.iter_mut().zip(&sum).filter(|(_, s)| s[3] > 0.0) {
            *m = [s[0] / s[3], s[1] / s[3], s[2] / s[3]];
        }
    }
    mean
}
fn nearest(of: &[[f32; 3]], c: &[f32; 3]) -> usize {
    let far = |m: &[f32; 3]| (m[0] - c[0]).powi(2) + (m[1] - c[1]).powi(2) * 2.0 + (m[2] - c[2]).powi(2);
    (0..of.len()).min_by(|&a, &b| far(&of[a]).total_cmp(&far(&of[b]))).unwrap()
}

/// `part`: 0 floor, 1 wall, 2 top of a wall.
pub fn skin(place: usize, part: usize) -> Skin {
    let (w, h) = [(128, 128), (128, 32), (128, 64)][part];
    let cut = slabs(w, h, if place == 2 { 20 } else { 12 }, place as u32 * 31 + 5);
    let dots: Vec<Dot> = (0..w * h).map(|i| {
        let mut d = paint(place, part, (i % w) as f32, (i / w) as f32, w, h, &cut);
        d.colour = d.colour.map(|c| c.clamp(0.0, 255.0));
        d
    }).collect();
    let dull: Vec<_> = dots.iter().filter(|d| d.glow < 0.5).map(|d| d.colour).collect();
    let hot: Vec<_> = dots.iter().filter(|d| d.glow >= 0.5).map(|d| d.colour).collect();
    let (dull, hot) = (best(&dull, 32 - GLOWING), best(&hot, GLOWING));
    let at = |x: usize, y: usize| dots[y % h * w + x % w].height;
    // a wall does not go on above its top
    let row = |y: usize, d: usize| if part == 1 { if d == 0 { y.saturating_sub(1) } else { (y + 1).min(h - 1) } } else if d == 0 { y + h - 1 } else { y + 1 };
    let px = (0..w * h).map(|i| {
        let (x, y) = (i % w, i / w);
        let slope = |a: f32, b: f32| ((a - b) * 6.0).round().clamp(-15.0, 15.0) as i32;
        let (u, v) = (slope(at(x + w - 1, y), at(x + 1, y)), slope(at(x, row(y, 0)), at(x, row(y, 1))));
        let d = &dots[i];
        let c = if d.glow < 0.5 { nearest(&dull, &d.colour) } else { 32 - GLOWING + nearest(&hot, &d.colour) };
        ((v & 31) << 11 | (u & 31) << 6 | (c as i32) << 1) as u16
    }).collect();
    let mut colours = [[0; 3]; 32];
    for (o, c) in colours.iter_mut().zip(dull.iter().chain(&hot)) {
        *o = c.map(|c| c as u8);
    }
    Skin { wide: w, high: h, px, colours }
}

/// What figures are made of: cloth, metal, bone and skin, wood, fur, rock; then light: a round glow, a ray, a ring. 64x64 each.
pub const DETAILS: usize = 9;
pub fn detail(n: usize) -> Vec<i8> {
    (0..4096).map(|i| {
        let (x, y) = ((i % 64) as f32, (i / 64) as f32);
        let grain = cloud(x, y, 64, 64, 4, 3, 90 + n as u32) - 0.5;
        let rough = cloud(x, y, 64, 64, 16, 4, 190 + n as u32) - 0.5;
        let (cx, cy) = (x - 31.5, y - 31.5);
        let far = (cx * cx + cy * cy).sqrt() / 31.5;
        let v = match n {
            0 => ((x * 0.785).sin() * (y * 0.785).sin()) * 5.0 + rough * 26.0 + grain * 10.0,
            1 => {
                let scratch = noise(x / 1.0, y / 12.8, 64, 5, 5) - 0.5;
                scratch * 22.0 + rough * 24.0 - if crack(x, y, 64, 64, 16, 0.02, 9) > 0.5 { 14.0 } else { 0.0 }
            }
            2 => rough * 22.0 + grain * 14.0 - crack(x, y, 64, 64, 16, 0.03, 19) * 18.0,
            3 => ((x + rough * 14.0) * 1.18).sin() * 9.0 + grain * 16.0 + noise(x / 4.0, y / 16.0, 16, 4, 7) * 14.0 - 7.0,
            4 => (noise(x / 2.0, y / 5.333, 32, 12, 3) - 0.5) * 44.0 + rough * 16.0,
            5 => rough * 40.0 + grain * 26.0 - crack(x, y, 64, 64, 32, 0.03, 29) * 24.0,
            6 => 127.0 * (1.0 - far).max(0.0).powf(1.6),
            7 => 127.0 * (1.0 - (cx / 31.5).abs()).powf(1.8) * smooth(y / 63.0),
            _ => 127.0 * (1.0 - ((far - 0.80) / 0.17).abs()).max(0.0).powf(1.3),
        };
        v.clamp(-60.0, 127.0) as i8
    }).collect()
}
