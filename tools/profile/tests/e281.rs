//! With a dump of an E281 in `STOCK_FLASH` (never in the repository): what is found by itself is what was once worked out by hand and proven on
//! the phone. Without one there is nothing to compare.
use phone_profile::panels::Step;

struct Heard(Vec<Step>);
impl sc_hal::LcdBus for Heard {
    fn write_cmd(&mut self, c: u8) { self.0.push(Step::Send(c, vec![])) }
    fn write_data(&mut self, d: &[u8]) {
        if let Some(Step::Send(_, all)) = self.0.iter_mut().rev().find(|s| matches!(s, Step::Send(..))) { all.extend(d) }
    }
    fn read(&mut self, _: u8, _: u8) -> u32 { 0 }
    fn delay_ms(&mut self, ms: u32) { self.0.push(Step::Wait(ms)) }
}

#[test]
fn the_panel_of_the_e281_gets_the_same_commands_as_from_our_driver() {
    let Some(dump) = std::env::var("STOCK_FLASH").ok().and_then(|p| std::fs::read(p).ok()) else { return println!("no STOCK_FLASH: skipped") };
    let p = phone_profile::read(&dump).unwrap();
    assert_eq!((p.missing().len(), p.start, phone_profile::keys::name(p.boot_key().unwrap())), (0, Some(0x90b34), Some("call")));
    let mut ours = Heard(vec![]);
    drv_lcd_gc9307::init(&mut ours, drv_lcd_gc9307::MADCTL);
    // our driver sets the window (2Ah, 2Bh, 2Ch) itself and the direction (36h) last: the order of that one does not matter
    let sends = |s: &[Step]| {
        let (mut turn, rest): (Vec<_>, Vec<_>) = s.iter().filter(|s| matches!(s, Step::Send(c, _) if !(0x2a..=0x2c).contains(c))).cloned().partition(|s| matches!(s, Step::Send(0x36, _)));
        turn.extend(rest);
        turn
    };
    let found: Vec<_> = p.panels.iter().filter_map(|p| p.init.as_ref().ok()).map(|s| sends(s)).collect();
    assert!(found.contains(&sends(&ours.0)), "{found:?}");
}
