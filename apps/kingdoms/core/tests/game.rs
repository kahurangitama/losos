use tiny_kingdoms::{
    input::Controller,
    render::{self, View},
    save, *,
};
#[test]
fn seeds_and_starts() {
    for seed in 0..40 {
        let g = Game::new(seed);
        assert!(g.validate());
        assert_eq!(g, Game::new(seed));
        for f in 0..4 {
            assert_eq!(g.count_cities(f), 1);
            assert_eq!(g.count_units(f), 2);
            assert!(g.visible(f, g.cities[f as usize].pos));
        }
    }
    assert_ne!(Game::new(1).map, Game::new(2).map);
}
#[test]
fn combat_requires_war_and_spends_action() {
    let mut g = Game::new(7);
    let p = g.units[1].pos;
    let q = neighbor(p, 1).unwrap();
    g.map[q as usize].terrain = 1;
    g.units[2].pos = q;
    assert_eq!(g.attack(0, 1, q), Err(Error::Peace));
    g.diplomacy(0, 1, 1).unwrap();
    let hp = g.units[2].hp;
    g.attack(0, 1, q).unwrap();
    assert!(g.units[2].hp < hp);
    assert_eq!(g.units[1].moves, 0);
    assert_eq!(g.attack(0, 1, q), Err(Error::NoMoves));
    assert!(g.validate());
}
#[test]
fn capture_city() {
    let mut g = Game::new(3);
    let p = g.cities[1].pos;
    let q = neighbor(p, 3).unwrap();
    g.map[q as usize].terrain = 1;
    g.units[1].pos = q;
    g.cities[1].hp = 1;
    g.diplomacy(0, 1, 1).unwrap();
    g.attack(0, 1, p).unwrap();
    assert_eq!(g.cities[1].owner, 0);
    assert!(g.validate());
}
#[test]
fn settle_and_movement() {
    let mut g = Game::new(5);
    let p = pos(10, 5).unwrap();
    let i = g.make_unit(0, 3, p).unwrap();
    g.units[i].moves = 2;
    g.found(0, i).unwrap();
    assert_eq!(g.count_cities(0), 2);
    assert_eq!(g.units[i], Unit::EMPTY);
    let u = g.units[0];
    assert_eq!(g.move_unit(0, 0, u.pos), Err(Error::TooFar));
    assert_eq!(g.move_unit(1, 0, p), Err(Error::NotOwned));
    assert!(g.validate());
}
#[test]
fn economy_research_trade() {
    let mut g = Game::new(1);
    assert_eq!(g.research(0, 4), Err(Error::Locked));
    g.kingdoms[0].science = TCOST[0];
    g.end_turn();
    assert_eq!(g.kingdoms[0].tech & 1, 1);
    g.project(0, 0, 4).unwrap();
    g.cities[0].progress = COST[4];
    g.kingdoms[0].wood = 30;
    g.end_turn();
    assert_eq!(g.cities[0].buildings & 1, 1);
    let a = g.kingdoms[0];
    let b = g.kingdoms[1];
    g.trade(0, 1, 0).unwrap();
    assert_eq!(g.kingdoms[0].wood, a.wood + 5);
    assert_eq!(g.kingdoms[1].wood, b.wood - 5);
    assert_eq!(g.kingdoms[0].gold + g.kingdoms[1].gold, a.gold + b.gold);
}
#[test]
fn save_roundtrip_and_corruption() {
    let mut g = Game::new(u64::MAX);
    g.observer = true;
    for _ in 0..30 {
        g.end_turn()
    }
    let mut b = [0; save::SAVE_SIZE];
    assert_eq!(save::encode(&g, &mut b).unwrap(), b.len());
    let mut other = save::decode(&b).unwrap();
    assert_eq!(g, other);
    g.end_turn();
    other.end_turn();
    assert_eq!(g, other);
    b[100] ^= 1;
    assert_eq!(save::decode(&b), Err(save::SaveError::Checksum));
    assert_eq!(save::decode(&b[..12]), Err(save::SaveError::Length));
}
#[test]
fn keypad_and_render() {
    let mut g = Game::new(3);
    let mut c = Controller::new(&g);
    c.key(&mut g, '#').unwrap();
    assert!(c.selected.is_some());
    c.key(&mut g, '*').unwrap();
    assert_eq!(c.tile, 16);
    c.key(&mut g, '0').unwrap();
    assert_eq!(g.turn, 2);
    for (w, h) in [(240, 320), (320, 240)] {
        let v = View::centered(c.cursor, c.tile, w, h, false);
        let mut r = [0; 320];
        for y in 0..h {
            render::scanline(&g, v, y, &mut r[..w]);
            assert!(r[..w].iter().all(|v| v & !0x3f3f3f == 0));
        }
    }
}
#[test]
fn simulation_1000_turns() {
    let mut a = Game::new(20261226);
    a.observer = true;
    let mut b = a.clone();
    for _ in 0..1000 {
        a.end_turn();
        assert!(a.validate());
        b.end_turn();
    }
    assert_eq!(a, b);
    assert_eq!(a.turn, 1001);
}
#[test]
fn fog_and_observer() {
    let g = Game::new(12);
    assert_eq!(g.map[pos(26, 26).unwrap() as usize].seen & 1, 0);
    let mut c = Controller::new(&g);
    let mut g = g;
    g.observer = true;
    assert_eq!(c.key(&mut g, '5'), Err(Error::Locked));
}
#[test]
fn numeric_menu() {
    let mut g = Game::new(6);
    let mut c = Controller::new(&g);
    c.key(&mut g, 'm').unwrap();
    c.key(&mut g, '2').unwrap();
    c.key(&mut g, '2').unwrap();
    assert_eq!(g.kingdoms[0].research, 1);
    c.key(&mut g, 'm').unwrap();
    c.key(&mut g, '3').unwrap();
    c.key(&mut g, '1').unwrap();
    c.key(&mut g, '2').unwrap();
    assert_eq!(g.relations[0][1], 1);
}

#[test]
fn modern_renderer_cache_matches_and_hides_unknown() {
    let mut g = Game::new(403);
    let mut other = g.clone();
    for (i, t) in other.map.iter_mut().enumerate() {
        if g.map[i].seen & 1 == 0 {
            t.terrain = (t.terrain + 1) % 5;
        }
    }
    let cursor = g.cities[0].pos;
    for tile in [8, 16, 24, 32] {
        let v = View::centered(cursor, tile, 320, 240, false);
        let mut f = render::Frame::new(&g, v);
        let mut a = [0; 320];
        let mut b = [0; 320];
        let mut c = [0; 320];
        for y in 0..240 {
            f.scanline(y, &mut a);
            render::scanline(&g, v, y, &mut b);
            render::scanline(&other, v, y, &mut c);
            assert_eq!(a, b);
            assert_eq!(a, c);
            assert!(a.iter().all(|x| x & !0x3f3f3f == 0));
        }
    }
    g.observer = true;
    let v = View::centered(0, 32, 320, 240, true);
    let mut f = render::Frame::new(&g, v);
    let mut a = [0; 320];
    let mut b = [0; 320];
    for y in [239, 0, 31, 32, 31, 0] {
        f.scanline(y, &mut a);
        render::scanline(&g, v, y, &mut b);
        assert_eq!(a, b);
    }
}

#[test]
fn landscape_camera_overlap_is_world_stable() {
    let g = Game::new(403);
    let mut a = View::centered(g.cities[0].pos, 32, 320, 240, true);
    a.x = 1;
    a.y = 1;
    a.cursor = 65535;
    let mut b = a;
    b.x += 1;
    let mut fa = render::Frame::new(&g, a);
    let mut fb = render::Frame::new(&g, b);
    let mut ra = [0u32; 320];
    let mut rb = [0u32; 288];
    // World placements, height and shading must be stable under panning.
    for y in [0, 15, 31, 63, 127, 191, 239] {
        fa.scanline(y, &mut ra);
        fb.scanline(y, &mut rb);
        assert_eq!(&ra[32..], &rb);
    }
}

#[test]
fn diorama_visual_clock_and_motion_do_not_mutate_game() {
    let mut g = Game::new(403);
    let p = g.cities[0].pos;
    let view = View::centered(p, 32, 320, 240, true);
    let snapshot = g.clone();
    let mut a = render::Frame::animated(&g, view, 0);
    let mut b = render::Frame::animated(&g, view, 19);
    let mut c = render::Frame::animated(&g, view, 19);
    let (mut ra, mut rb, mut rc) = ([0; 320], [0; 320], [0; 320]);
    let mut changed = 0;
    for y in 0..240 {
        a.scanline(y, &mut ra);
        b.scanline(y, &mut rb);
        c.scanline(y, &mut rc);
        assert_eq!(rb, rc);
        assert!(rb.iter().all(|p| p & !0x3f3f3f == 0));
        changed += ra.iter().zip(rb).filter(|(a, b)| **a != *b).count();
    }
    assert!(changed > 100);
    a.set_phase(19);
    for y in [0, 31, 100, 239] {
        a.scanline(y, &mut ra);
        b.scanline(y, &mut rb);
        assert_eq!(ra, rb);
    }
    assert_eq!(g, snapshot);
    let snapshot = render::Motion::capture(&g);
    let u = g.units.iter().position(|u| u.owner == 0).unwrap();
    let start = g.units[u].pos;
    let end = (0..4)
        .filter_map(|d| neighbor(start, d))
        .find(|&q| passable(g.map[q as usize]) && g.unit_at(q).is_none() && g.city_at(q).is_none())
        .unwrap();
    g.units[u].pos = end;
    let moved = g.clone();
    let mut f = render::Frame::animated(&g, view, 11).with_motion(&snapshot, 0);
    let mut h = render::Frame::animated(&g, view, 11).with_motion(&snapshot, 256);
    let mut changes = 0;
    for y in 0..240 {
        f.scanline(y, &mut ra);
        h.scanline(y, &mut rb);
        changes += ra.iter().zip(rb).filter(|(a, b)| **a != *b).count();
    }
    assert!(changes > 0);
    assert_eq!(g, moved);
}

#[test]
fn native_ui_trade_dialog_and_keypad() {
    use tiny_kingdoms::{
        input::Menu,
        ui::{platform_command, PlatformCommand, Screen},
    };
    let mut g = Game::new(403);
    let mut c = Controller::new(&g);
    c.key(&mut g, 'm').unwrap();
    assert_eq!(c.menu, Menu::Main);
    let screen = Screen::new(&g, &c, 320, 240, "Ready");
    let find = |s: &Screen, k| (0..240).any(|y| (0..320).any(|x| s.hit(x, y) == Some(k)));
    assert!(find(&screen, '4'));
    assert!(find(&screen, '0'));
    c.key(&mut g, '4').unwrap();
    c.key(&mut g, '1').unwrap();
    assert_eq!(c.menu, Menu::Goods(1));
    let screen = Screen::new(&g, &c, 320, 240, "Ready");
    assert!(find(&screen, '1'));
    assert!(find(&screen, '2'));
    let before = g.kingdoms[0];
    let price = g.quote(0, 1, 0, 5).unwrap();
    c.key(&mut g, '1').unwrap();
    assert_eq!(g.kingdoms[0].gold, before.gold - price);
    assert_eq!(g.kingdoms[0].wood, before.wood + 5);
    c.menu = Menu::Goods(1);
    g.kingdoms[0].gold = 0;
    let screen = Screen::new(&g, &c, 320, 240, "Ready");
    assert!(!find(&screen, '1'));
    assert!(!find(&screen, '2'));
    assert_eq!(c.key(&mut g, '1'), Err(Error::Poor));
    c.menu = Menu::System;
    assert_eq!(platform_command(&c, '1'), Some(PlatformCommand::Save));
    assert_eq!(platform_command(&c, '2'), Some(PlatformCommand::Load));
    c.menu = Menu::Map;
    c.key(&mut g, 'i').unwrap();
    assert_eq!(c.menu, Menu::Inspect);
    c.key(&mut g, '1').unwrap();
    assert_eq!(c.menu, Menu::Projects);
    for (w, h) in [(320, 240), (240, 320)] {
        for menu in [
            Menu::Map,
            Menu::Main,
            Menu::Inspect,
            Menu::Research,
            Menu::Projects,
            Menu::Trade,
            Menu::Goods(1),
            Menu::Diplomacy,
            Menu::Relation(1),
            Menu::Overview,
            Menu::Chronicle,
            Menu::System,
            Menu::ProjectPage(1),
            Menu::ProjectPage(2),
            Menu::ResearchPage(1),
            Menu::ResearchPage(2),
            Menu::House,
            Menu::Scenario(1),
            Menu::Goals,
            Menu::Contract(1),
        ] {
            c.menu = menu;
            let screen = Screen::new(&g, &c, w, h, "Ready");
            let mut row = [render::rgb(115, 155, 99); 320];
            for y in 0..h {
                screen.scanline(y, &mut row[..w]);
                assert!(row[..w].iter().all(|p| p & !0x3f3f3f == 0))
            }
        }
    }
}
