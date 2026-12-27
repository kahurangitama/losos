//! Walks the screens with the keys, as a person would.

extern crate std;
use sc_abi::key;
use sc_hal::dsp::PhoneCall;
use sc_nui::Ui;
use std::boxed::Box;

use crate::{calls, clock, sms, Action, Calls, Contacts, Host, Messages, Screen, Shell};

/// The widget tree is global: a test that shows screens holds this.
pub static TREE: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Phone {
    contacts: Contacts,
    calls: Box<Calls>,
    messages: Box<Messages>,
}
impl Host for Phone {
    fn contacts(&self) -> &Contacts {
        &self.contacts
    }
    fn calls(&self) -> Option<&Calls> {
        Some(&self.calls)
    }
    fn messages(&self) -> Option<&Messages> {
        Some(&self.messages)
    }
}

const MUM: &str = "+380501112233";
const DAD: &str = "+380671234567";
const NOW: clock::DateTime = clock::DateTime { year: 2026, month: 12, day: 22, hour: 20, minute: 36, ..clock::DEFAULT };

/// The last action of the keys pressed one after another.
fn press(sh: &mut Shell, ui: &mut Ui, phone: &mut Phone, keys: &[u16]) -> Action {
    keys.iter().fold(Action::None, |_, &k| sh.key(ui, phone, k))
}

#[test]
fn the_keys_lead_through_the_screens() {
    let _tree = TREE.lock();
    // SAFETY: `TREE` is held
    let ui = &mut unsafe { Ui::init() };
    clock::set(NOW, 0);
    let phone = &mut Phone { contacts: Contacts::new(), calls: Box::new(Calls::new()), messages: Box::new(Messages::new()) };
    for (name, number, digit) in [("Mum", MUM, 2), ("Dad", DAD, 3)] {
        let i = phone.contacts.put(None, name, number).unwrap();
        phone.contacts.set_key(i, digit);
    }
    for (kind, number) in [(calls::Kind::Ours, DAD), (calls::Kind::New, MUM)] {
        let mut call = PhoneCall { incoming: kind == calls::Kind::New, len: number.len() as u8, ..Default::default() };
        call.number[..number.len()].copy_from_slice(number.as_bytes());
        phone.calls.add(kind, &call, Some(NOW));
    }
    phone.messages.sending(MUM, "Hello", Some(NOW)).unwrap();
    let sh = &mut Shell::new();

    // the favourites of Home
    sh.show(ui, phone, Screen::Home, 0);
    assert!(press(sh, ui, phone, &[key::UP, key::RIGHT, key::CALL]) == Action::Dial);
    assert_eq!(sh.dialled(), DAD);
    sh.show(ui, phone, Screen::Home, 0);
    assert!(press(sh, ui, phone, &[key::DOWN, key::UP, key::RIGHT, key::RIGHT, key::CALL]) == Action::Dial);
    assert_eq!(sh.dialled(), MUM, "the choice goes round");
    sh.show(ui, phone, Screen::Home, 0);
    press(sh, ui, phone, &[key::UP, key::DOWN, key::RIGHT]);
    assert!(sh.screen() == Screen::Menu, "Down closes them");

    // the call log: the newest first, OK calls, the search finds the other number
    sh.show(ui, phone, Screen::Calls, 0);
    assert!(press(sh, ui, phone, &[key::OK]) == Action::Dial);
    assert_eq!(sh.dialled(), MUM);
    sh.show(ui, phone, Screen::Calls, 0);
    assert!(press(sh, ui, phone, &[key::DIGIT0 + 6, key::DIGIT0 + 7, key::OK]) == Action::Dial);
    assert_eq!(sh.dialled(), DAD);
    sh.show(ui, phone, Screen::Calls, 0);
    press(sh, ui, phone, &[key::SOFT_R, key::SOFT_R]);
    sh.show(ui, phone, Screen::Calls, 0);
    press(sh, ui, phone, &[key::SOFT_L]);
    assert!(sh.screen() == Screen::CallMenu);
    // Delete is the fifth
    press(sh, ui, phone, &[key::DIGIT0 + 5]);
    assert!(sh.screen() == Screen::AskCalls);
    assert!(press(sh, ui, phone, &[key::OK]) == Action::ChangeCalls(calls::Edit::Delete(1)));

    // the messages: a conversation, its reply, and the question before it goes
    sh.show(ui, phone, Screen::Messages, 0);
    assert!(press(sh, ui, phone, &[key::OK]) == Action::ChangeMessages(sms::Edit::Read));
    assert!(sh.screen() == Screen::Message);
    press(sh, ui, phone, &[key::SOFT_L]);
    assert!(sh.screen() == Screen::MessageMenu);
    press(sh, ui, phone, &[key::SOFT_R]);
    assert!(sh.screen() == Screen::Message);
    press(sh, ui, phone, &[key::SOFT_R]);
    assert!(sh.screen() == Screen::Messages);
    press(sh, ui, phone, &[key::STAR]);
    assert!(sh.screen() == Screen::WriteMessage);

    // the contacts: the list, the card, its options
    sh.show(ui, phone, Screen::Contacts, 0);
    press(sh, ui, phone, &[key::OK]);
    assert!(sh.screen() == Screen::Contact);
    press(sh, ui, phone, &[key::SOFT_L]);
    assert!(sh.screen() == Screen::ContactMenu);
    press(sh, ui, phone, &[key::SOFT_R, key::SOFT_R]);
    assert!(sh.screen() == Screen::Contacts);

    // the lock opens with Left and *, and with nothing else
    sh.show(ui, phone, Screen::Lock, 0);
    press(sh, ui, phone, &[key::STAR, key::SOFT_L, key::DIGIT0 + 5, key::STAR]);
    assert!(sh.screen() == Screen::Lock);
    press(sh, ui, phone, &[key::SOFT_L, key::STAR]);
    assert!(sh.screen() != Screen::Lock);
}

#[test]
fn keys_change_the_picture_within_its_range() {
    use sc_hal::Picture;
    let _tree = TREE.lock();
    // SAFETY: `TREE` is held
    let ui = &mut unsafe { Ui::init() };
    let phone = &mut Phone { contacts: Contacts::new(), calls: Box::new(Calls::new()), messages: Box::new(Messages::new()) };
    let sh = &mut Shell::new();
    sh.show(ui, phone, Screen::Settings, crate::menus::DISPLAY);
    press(sh, ui, phone, &[key::OK, key::DOWN, key::DOWN, key::OK]);
    assert!(sh.screen() == Screen::Picture);
    press(sh, ui, phone, &[key::DOWN]);
    press(sh, ui, phone, &[key::RIGHT; 9]);
    assert_eq!(sh.picture, Picture { soft: false, contrast: 4, tones: 0 });
    // OK goes round
    press(sh, ui, phone, &[key::OK, key::DOWN, key::LEFT, key::UP, key::UP, key::OK]);
    assert_eq!((sh.picture, sh.picture_name()), (Picture { soft: true, contrast: -4, tones: -1 }, "Adjusted"));
    press(sh, ui, phone, &[key::DOWN, key::DOWN, key::DOWN, key::OK]);
    assert_eq!((sh.picture, sh.picture_name()), (Picture::default(), "Factory"));
    press(sh, ui, phone, &[key::SOFT_R]);
    assert!(sh.screen() == Screen::Group && sh.sel == 2);
}
