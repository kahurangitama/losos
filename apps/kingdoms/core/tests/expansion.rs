use tiny_kingdoms::{
    input::{Controller, Menu},
    render::{Frame, View},
    ui::Screen,
    *,
};
#[test]
fn migration_v1_and_exact_v2() {
    let old = save::decode(include_bytes!("legacy-v1.bin")).unwrap();
    assert!(old.validate());
    assert_eq!(old.scenario, 0);
    assert_eq!(old.kingdoms[2].house, 2);
    let mut b = [0; save::SAVE_SIZE];
    save::encode(&old, &mut b).unwrap();
    assert_eq!(&b[..6], b"TKNG\x03\x00");
    assert_eq!(save::decode(&b).unwrap(), old);
}
#[test]
fn four_factions_have_real_bonuses_and_scenario_profiles() {
    let a = Game::campaign(403, 0, 0);
    let v = Game::campaign(403, 1, 0);
    let t = Game::campaign(403, 2, 0);
    let e = Game::campaign(403, 3, 0);
    assert_eq!(v.faction_name(0), "Verdant");
    assert_eq!(v.faction_name(1), "Aurelian");
    let ya = a.yields(a.cities[0]);
    let yv = v.yields(v.cities[0]);
    let yt = t.yields(t.cities[0]);
    let ye = e.yields(e.cities[0]);
    assert_eq!(ya.1, yv.1 + 1);
    assert_eq!(yv.0, ya.0 + 2);
    assert_eq!(yv.2, ya.2 + 1);
    assert_eq!(yt.4, ya.4 + 2);
    assert_eq!(ye.3, ya.3 + 1);
    assert!(t.supply_range(0) > a.supply_range(0));
    for h in 0..4 {
        for s in 0..6 {
            let g = Game::campaign(17, h, s);
            assert!(g.validate());
            assert_eq!((g.kingdoms[0].house, g.scenario), (h, s));
        }
    }
    assert!(Game::campaign(403, 0, 3).kingdoms[0].science > a.kingdoms[0].science);
}
#[test]
fn all_technologies_reachable_and_all_projects_unlock() {
    let mut g = Game::new(403);
    for _ in 0..18 {
        let t = (0..18).find(|&t| g.research_available(0, t)).unwrap();
        g.research(0, t).unwrap();
        // Artificial stock to exercise dependency and acquisition path without hundreds of turns.
        g.kingdoms[0].science = TCOST[t as usize];
        g.end_turn();
        assert_ne!(g.kingdoms[0].tech & (1 << t), 0);
    }
    assert_eq!(g.kingdoms[0].tech, FULL_TECH);
    for p in 0..16 {
        assert!(g.project_available(0, g.cities[0], p))
    }
}
#[test]
fn special_units_and_infrastructure_change_rules() {
    let mut g = Game::new(403);
    g.kingdoms[0].tech = FULL_TECH;
    for p in [10, 11, 12, 13, 14, 15] {
        g.project(0, 0, p).unwrap();
        g.cities[0].progress = COST[p as usize];
        g.kingdoms[0].gold = 100;
        g.kingdoms[0].wood = 100;
        g.kingdoms[0].ore = 100;
        g.end_turn();
        assert_ne!(g.cities[0].buildings & building_bit(p), 0);
    }
    let range = g.supply_range(0);
    assert!(range >= 13);
    for k in 4..8 {
        let p = (0..CELLS as u16)
            .find(|&p| {
                passable(g.map[p as usize]) && g.unit_at(p).is_none() && g.city_at(p).is_none()
            })
            .unwrap();
        let i = g.make_unit(0, k, p).unwrap();
        g.units[i].moves = MOV[k as usize];
    }
    assert!(g.validate());
    let v = View::centered(g.units[8].pos, 32, 320, 240, true);
    let mut frame = Frame::new(&g, v);
    let mut row = [0; 320];
    for y in 0..240 {
        frame.scanline(y, &mut row);
        assert!(row.iter().all(|p| p & !0x3f3f3f == 0))
    }
}
#[test]
fn market_bidirectional_conservation_quota_blockade_contract() {
    let mut g = Game::new(403);
    for k in &mut g.kingdoms {
        k.gold = 100;
        k.wood = 60;
        k.ore = 60;
    }
    let gold: u32 = g.kingdoms.iter().map(|k| k.gold as u32).sum();
    let wood: u32 = g.kingdoms.iter().map(|k| k.wood as u32).sum();
    let p = g.exchange(0, 1, 0, 10).unwrap();
    assert_eq!(g.kingdoms[0].gold, 100 - p);
    g.exchange(1, 0, 0, 10).unwrap();
    assert_eq!(gold, g.kingdoms.iter().map(|k| k.gold as u32).sum());
    assert_eq!(wood, g.kingdoms.iter().map(|k| k.wood as u32).sum());
    assert_eq!(g.exchange(0, 1, 0, 5), Err(Error::Limit));
    g.kingdoms[0].tech |= 8;
    g.contract(0, 1, 2).unwrap();
    assert_eq!(g.contracts[0][1], 2);
    g.market_used = [[0; 4]; 4];
    g.turn = 5;
    let n = g.kingdoms[0].traded;
    g.end_turn();
    assert!(g.kingdoms[0].traded >= n + 5);
    g.diplomacy(0, 1, 1).unwrap();
    assert!(g.commercial_distance(0, 1).is_none());
    assert!(g.exchange(0, 1, 0, 5).is_err());
    g.contract(0, 1, 0).unwrap();
    assert_eq!(g.contracts[0][1], 0);
}
#[test]
fn supply_bfs_cut_and_attrition() {
    let mut g = Game::new(403);
    let p = g.cities[0].pos;
    let supply = g.supply_map(0);
    assert_eq!(supply[p as usize], 0);
    let distant = (0..CELLS as u16)
        .find(|&q| {
            passable(g.map[q as usize])
                && dist(p, q) > 20
                && g.unit_at(q).is_none()
                && g.city_at(q).is_none()
        })
        .unwrap();
    let i = g.make_unit(0, 4, distant).unwrap();
    g.units[i].moves = 4;
    assert!(!g.supplied(g.units[i], &supply));
    g.end_turn();
    assert_eq!(g.units[i].hp, HP[4] - 1);
    assert_eq!(g.units[i].moves, MOV[4] - 1);
    // Every exit of capital blocked by water: no supply through impassable tiles.
    for j in 0..4 {
        let q = neighbor(p, j).unwrap();
        if let Some(i) = g.unit_at(q) {
            g.units[i] = Unit::EMPTY
        }
        g.map[q as usize].terrain = 0;
    }
    let d = g.supply_map(0);
    assert_eq!(d[p as usize], 0);
    assert_eq!(d.iter().filter(|&&v| v < 254).count(), 1);
}
#[test]
fn victory_scenarios_and_latch() {
    let mut g = Game::campaign(403, 0, 3);
    g.kingdoms[0].tech = FULL_TECH;
    g.cities[0].buildings |= 128;
    let p = (0..CELLS as u16)
        .find(|&p| passable(g.map[p as usize]) && g.unit_at(p).is_none() && g.city_at(p).is_none())
        .unwrap();
    g.cities[4] = City {
        pos: p,
        ..g.cities[0]
    };
    assert_eq!(g.victory_candidate(), Some((0, 2)));
    g.end_turn();
    assert_eq!(g.winner(), Some((0, 2)));
    let turn = g.victory_turn;
    g.cities[4] = City::EMPTY;
    g.end_turn();
    assert_eq!(g.winner(), Some((0, 2)));
    assert_eq!(g.victory_turn, turn);
    let mut race = Game::campaign(403, 2, 5);
    race.turn = 119;
    race.end_turn();
    assert_eq!(race.winner().unwrap().1, 4);
}
#[test]
fn seeded_events_replay_and_menu_pages() {
    let mut g = Game::new(403);
    let mut c = Controller::new(&g);
    c.key(&mut g, 'm').unwrap();
    c.key(&mut g, '2').unwrap();
    c.key(&mut g, '9').unwrap();
    assert_eq!(c.menu, Menu::ResearchPage(1));
    c.key(&mut g, '9').unwrap();
    assert_eq!(c.menu, Menu::ResearchPage(2));
    let screen = Screen::new(&g, &c, 240, 320, "Ready");
    assert!((0..320).any(|y| (0..240).any(|x| screen.hit(x, y) == Some('9'))));
    c.key(&mut g, 's').unwrap();
    c.key(&mut g, 'm').unwrap();
    c.key(&mut g, '9').unwrap();
    c.key(&mut g, '3').unwrap();
    c.key(&mut g, '4').unwrap();
    c.key(&mut g, '6').unwrap();
    assert_eq!((g.kingdoms[0].house, g.scenario), (3, 5));
    assert_eq!(g.turn, 1);
    let mut a = Game::campaign(403, 1, 0);
    let mut b = a.clone();
    a.observer = true;
    b.observer = true;
    let mut seen = false;
    for _ in 0..80 {
        a.end_turn();
        b.end_turn();
        assert!(a.validate());
        assert_eq!(a, b);
        seen |= a.events.iter().any(|e| (7..=14).contains(&e.code))
    }
    assert!(seen);
}

#[test]
fn prosperity_concord_domination_candidates() {
    let mut g = Game::campaign(403, 0, 2);
    g.kingdoms[0].gold = 700;
    g.kingdoms[0].traded = 80;
    g.kingdoms[0].tech |= 1 << 9;
    for j in 4..8 {
        let p = (0..CELLS as u16)
            .find(|&p| {
                passable(g.map[p as usize]) && g.city_at(p).is_none() && g.unit_at(p).is_none()
            })
            .unwrap();
        g.cities[j] = City {
            pos: p,
            ..g.cities[0]
        };
    }
    assert_eq!(g.victory_candidate(), Some((0, 1)));
    g.scenario = 4;
    g.kingdoms[0].tech |= 1 << 17;
    g.kingdoms[0].traded = 100;
    for o in 1..4 {
        g.diplomacy(0, o, 2).unwrap()
    }
    assert_eq!(g.victory_candidate(), Some((0, 3)));
    g.scenario = 1;
    for c in &mut g.cities {
        if c.owner != 0 {
            *c = City::EMPTY
        }
    }
    for u in &mut g.units {
        if u.owner != 0 {
            *u = Unit::EMPTY
        }
    }
    assert_eq!(g.victory_candidate(), Some((0, 0)));
}
