//! The optimised renderers against the original one.
use tiny_kingdoms::{render::*, *};

fn worlds() -> Vec<Game> {
    let mut v = Vec::new();
    for (seed, house, turns, observer) in [
        (403, 0, 0, false),
        (42, 1, 25, false),
        (20261226, 2, 60, true),
        (99, 3, 40, false),
    ] {
        let mut g = Game::campaign(seed, house, 0);
        g.observer = true; // the AI plays our side too
        for _ in 0..turns {
            g.end_turn();
        }
        g.observer = observer;
        v.push(g);
    }
    v
}
fn home(g: &Game) -> u16 {
    g.cities
        .iter()
        .find(|c| c.owner == 0)
        .or(g.cities.iter().find(|c| c.owner != NONE))
        .unwrap()
        .pos
}

/// Recorded with the renderer of the desktop release 0.6.0: the reference must not drift.
#[test]
fn reference_frames_are_unchanged() {
    let mut out = Vec::new();
    for g in &worlds() {
        for tile in [16, 24, 32] {
            let mut h = 0xcbf29ce484222325u64;
            let mut f = Frame::animated(g, View::centered(home(g), tile, 240, 235, g.observer), 37);
            let mut row = [0u32; 240];
            for y in 0..235 {
                f.scanline(y, &mut row);
                for c in row {
                    h = (h ^ c as u64).wrapping_mul(0x100000001b3);
                }
            }
            out.push(h);
        }
    }
    assert_eq!(out, GOLDEN);
}
const GOLDEN: [u64; 12] = [
    586673192460062086,
    5539462928118485609,
    15511946489361136439,
    15829813103779780860,
    3754002695277606044,
    14600676698628504069,
    9254599291845808570,
    7244718795041916898,
    10704870947233555863,
    6745547047889260803,
    15473857451747593929,
    6259971691461953638,
];

fn same_as_reference(scene: &Scene, g: &Game, view: View, phase: u32) {
    let mut f = Frame::animated(g, view, phase);
    let mut row = [0u32; MAP_W];
    let mut out = vec![0u16; MAP_W * MAP_H];
    // In strips, as the phone draws it.
    for (i, strip) in out.chunks_mut(MAP_W * 16).enumerate() {
        scene.draw(i * 16, phase, strip, |_, _| {});
    }
    for y in 0..MAP_H {
        f.scanline(y, &mut row);
        for x in 0..MAP_W {
            let (a, b) = (row[x], out[y * MAP_W + x] as u32);
            // The ground is kept with 5 bits of red and blue, so blending may round apart.
            for (a, b) in [
                (a >> 17 & 31, b >> 11),
                (a >> 8 & 63, b >> 5 & 63),
                (a >> 1 & 31, b & 31),
            ] {
                assert!(a.abs_diff(b) <= 1, "{x},{y}: {a} {b}, tile {}", view.tile);
            }
        }
    }
}

#[test]
fn scene_matches_the_reference_after_scrolling_and_turns() {
    let mut scene = Box::new(Scene::new());
    for g in &mut worlds() {
        let mut cursor = home(g);
        for (step, (dx, dy)) in [
            (0, 0),
            (1, 0),
            (0, 1),
            (-3, -2),
            (4, -4),
            (0, 0),
            (9, 9),
            (-1, 1),
        ]
        .into_iter()
        .enumerate()
        {
            let (x, y) = xy(cursor);
            cursor = pos((x + dx).clamp(0, 31), (y + dy).clamp(0, 31)).unwrap();
            let tile = [32, 24, 24, 24, 32, 32, 16, 16][step];
            let mut view = View::centered(cursor, tile, MAP_W, MAP_H, g.observer);
            view.selected = g.units.iter().find(|u| u.owner == 0).map(|u| u.pos);
            let phase = step as u32 * 1013;
            // The water of the reference moves, so give the scene the same moment sometimes.
            let phase = if step % 3 == 2 {
                0
            } else {
                scene.set_water(phase);
                phase
            };
            if step % 3 == 2 {
                scene.set_water(0);
                scene.update(g, View::centered(home(g), tile, MAP_W, MAP_H, g.observer));
            }
            scene.update(g, view);
            scene.move_units(g, None);
            same_as_reference(&scene, g, view, phase);
            // Exploration and moves change a part of the cells: the rest must stay valid.
            if phase == 0 {
                for _ in 0..3 {
                    let was = g.observer;
                    g.observer = true;
                    g.end_turn();
                    g.observer = was;
                    scene.update(g, view);
                    scene.move_units(g, None);
                    same_as_reference(&scene, g, view, 0);
                }
            }
        }
    }
}

#[test]
fn scene_tweens_units_like_the_reference() {
    let mut g = Game::campaign(7, 0, 0);
    g.observer = true;
    let mut scene = Box::new(Scene::new());
    for _ in 0..12 {
        let before = Motion::capture(&g);
        g.end_turn();
        let view = View::centered(home(&g), 24, MAP_W, MAP_H, true);
        scene.update(&g, view);
        scene.move_units(&g, Some((&before, 90)));
        let mut f = Frame::new(&g, view).with_motion(&before, 90);
        let (mut row, mut out) = ([0u32; MAP_W], vec![0u16; MAP_W * MAP_H]);
        scene.draw(0, 0, &mut out, |_, _| {});
        for y in 0..MAP_H {
            f.scanline(y, &mut row);
            for x in 0..MAP_W {
                assert!((row[x] >> 8 & 63).abs_diff(out[y * MAP_W + x] as u32 >> 5 & 63) <= 1);
            }
        }
    }
}
