use tiny_kingdoms::{
    input::{Controller, Menu},
    ui::Screen,
    *,
};

#[test]
fn seeded_pre_history_persists_across_player_choice() {
    let g = Game::new(773);
    let b = Game::campaign(773, 2, 0);
    let c = Game::new(774);
    assert_ne!(g.history(), c.history());
    for (a, z) in g.history().iter().zip(b.history()) {
        assert_eq!(
            (
                a.kind,
                a.years_ago,
                g.kingdoms[a.a as usize].house,
                g.kingdoms[a.b as usize].house
            ),
            (
                z.kind,
                z.years_ago,
                b.kingdoms[z.a as usize].house,
                b.kingdoms[z.b as usize].house
            )
        );
    }
    assert_ne!(g.politics.trust, [[0; 4]; 4]);
    assert_eq!(g, Game::new(773));
}
#[test]
fn powers_are_asymmetric_paid_and_cool_down() {
    for h in 0..4u8 {
        let mut g = Game::campaign(403, h, 0);
        g.kingdoms[0].gold = 100;
        g.politics.stability[0] = 40;
        if h == 3 {
            assert!(!g.power_available(0));
            g.diplomacy(0, 1, 1).unwrap();
            g.units[1].moves = 0;
        }
        let old = g.clone();
        g.use_power(0).unwrap();
        assert_eq!(g.kingdoms[0].gold, 70);
        assert_eq!(g.politics.cooldown[0], POWER_COOLDOWN);
        assert_eq!(g.use_power(0), Err(Error::Locked));
        match h {
            0 => assert!(g.cities[0].progress > old.cities[0].progress),
            1 => {
                assert_eq!(g.cities[0].food, 24);
                assert_eq!(g.politics.stability[0], 55);
            }
            2 => {
                assert_eq!(g.kingdoms[0].science, old.kingdoms[0].science + 16);
                assert!(g.opinion(1, 0) > old.opinion(1, 0));
            }
            _ => assert_eq!(g.units[1].moves, MOV[g.units[1].kind as usize]),
        }
        g.end_turn();
        assert_eq!(g.politics.cooldown[0], POWER_COOLDOWN - 1);
        assert!(g.validate());
    }
}
#[test]
fn memory_records_betrayal_and_controls_refusals() {
    let mut g = Game::new(403);
    g.politics.trust = [[0; 4]; 4];
    g.kingdoms[1].aggression = 10;
    g.diplomacy(0, 1, 2).unwrap();
    let before = g.opinion(1, 0);
    g.diplomacy(0, 1, 1).unwrap();
    assert_eq!(g.politics.betrayals[1][0], 1);
    assert!(g.opinion(1, 0) < before);
    g.diplomacy(0, 1, 0).unwrap();
    g.politics.trust[1][0] = -90;
    assert_eq!(g.diplomacy(0, 1, 2), Err(Error::Refused));
    let old = g.opinion(1, 0);
    g.kingdoms[0].gold = 200;
    g.kingdoms[1].wood = 100;
    g.exchange(0, 1, 0, 20).unwrap();
    assert!(g.opinion(1, 0) > old);
    assert_eq!(g.politics.betrayals[1][0], 1);
}
#[test]
fn revolt_halts_construction_and_festival_reduces_duration() {
    let mut g = Game::new(403);
    g.politics.stability[0] = 0;
    g.cities[0].hp = 3;
    g.kingdoms[0].gold = 200;
    g.diplomacy(0, 1, 1).unwrap();
    g.end_turn();
    assert_eq!(g.politics.revolt[0], 4);
    let p = g.cities[0].progress;
    assert_eq!(g.yields(g.cities[0]).1, 0);
    g.end_turn();
    assert_eq!(g.cities[0].progress, p);
    assert_eq!(g.politics.revolt[0], 3);
    g.festival(0, 0).unwrap();
    assert_eq!(g.politics.revolt[0], 2);
    assert!(g.politics.stability[0] >= 25);
    for _ in 0..2 {
        g.end_turn();
    }
    assert_eq!(g.politics.revolt[0], 0);
}
#[test]
fn disasters_are_regional_and_relief_changes_duration() {
    let mut g = Game::new(403);
    let before = g.yields(g.cities[0]);
    g.politics.hazards[0] = Hazard {
        center: g.cities[0].pos,
        kind: 1,
        left: 4,
    };
    assert!(g.yields(g.cities[0]).0 < before.0);
    assert_eq!(g.local_hazard(g.cities[1].pos), 0);
    g.kingdoms[0].gold = 100;
    g.relief(0).unwrap();
    assert_eq!(g.politics.hazards[0].left, 2);
    g.relief(0).unwrap();
    assert_eq!(g.politics.hazards[0], Hazard::NONE);
    assert_eq!(g.yields(g.cities[0]), before);
    g.turn = 11;
    g.end_turn();
    assert!(g.politics.hazards.iter().any(|h| h.left > 0));
    assert!(g.events.iter().any(|e| e.code == 20));
    assert!(g.validate());
}
#[test]
fn version3_roundtrip_and_version2_migration() {
    let old = save::decode(include_bytes!("legacy-v2.bin")).unwrap();
    assert_eq!(old.politics, Politics::EMPTY);
    let mut g = Game::new(403);
    g.use_power(0).unwrap();
    g.politics.betrayals[1][0] = 3;
    g.politics.hazards[0] = Hazard {
        center: g.cities[0].pos,
        kind: 4,
        left: 4,
    };
    g.politics.revolt[0] = 2;
    let mut buf = [0; save::SAVE_SIZE];
    save::encode(&g, &mut buf).unwrap();
    assert_eq!(&buf[..6], b"TKNG\x03\x00");
    assert_eq!(save::decode(&buf).unwrap(), g);
}
#[test]
fn numeric_council_and_history_observer_safe() {
    let mut g = Game::new(403);
    let mut c = Controller::new(&g);
    for k in ['m', '9', '5'] {
        c.key(&mut g, k).unwrap();
    }
    assert_eq!(c.menu, Menu::Governance);
    for (w, h) in [(320, 240), (240, 320)] {
        let screen = Screen::new(&g, &c, w, h, "Ready");
        assert!((0..h).any(|y| (0..w).any(|x| screen.hit(x, y) == Some('4'))));
    }
    c.key(&mut g, '4').unwrap();
    assert_eq!(c.menu, Menu::History);
    c.key(&mut g, 's').unwrap();
    c.key(&mut g, 'g').unwrap();
    g.observer = true;
    assert_eq!(c.key(&mut g, '1'), Err(Error::Locked));
}
