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
    press(sh, ui, phone, &[key::OK, key::DOWN, key::DOWN, key::DOWN, key::OK]);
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
    assert!(sh.screen() == Screen::Group && sh.sel == 3);
}

fn phone() -> Phone {
    Phone { contacts: Contacts::new(), calls: Box::new(Calls::new()), messages: Box::new(Messages::new()) }
}

#[test]
fn left_and_right_change_the_folder() {
    use crate::sms::Folder;
    let _tree = TREE.lock();
    // SAFETY: `TREE` is held
    let (ui, phone, sh) = (&mut unsafe { Ui::init() }, &mut phone(), &mut Shell::new());
    sh.open_messages(ui, phone);
    for folder in [Some(Folder::Received), Some(Folder::Sent), None, Some(Folder::Unsent), Some(Folder::Talks)] {
        press(sh, ui, phone, &[key::RIGHT]);
        assert!(match folder {
            Some(f) => sh.screen() == Screen::Messages && sh.sms.folder == f,
            None => sh.screen() == Screen::Drafts,
        });
    }
    press(sh, ui, phone, &[key::LEFT, key::LEFT]);
    assert!(sh.screen() == Screen::Drafts);
    press(sh, ui, phone, &[key::SOFT_R]);
    assert!(sh.screen() == Screen::Menu, "back does not lead to folders that were not open");
    // from the folders it does
    sh.open_messages(ui, phone);
    sh.show(ui, phone, Screen::Folders, 3);
    press(sh, ui, phone, &[key::OK, key::SOFT_R]);
    assert!(sh.screen() == Screen::Folders);
}

#[test]
fn templates_are_added_changed_and_deleted() {
    let _tree = TREE.lock();
    // SAFETY: `TREE` is held
    let (ui, phone, sh) = (&mut unsafe { Ui::init() }, &mut phone(), &mut Shell::new());
    let write = |sh: &mut Shell, ui: &mut Ui, phone: &mut Phone, text: &str| {
        assert!(sh.screen() == Screen::WriteMessage);
        sh.written().text.set(text);
        assert!(!sh.is_writing(), "it is not kept as a draft");
        assert!(press(sh, ui, phone, &[key::OK]) == Action::None);
        assert!(sh.screen() == Screen::Templates);
    };
    sh.open_templates(ui, phone, Screen::Folders);
    press(sh, ui, phone, &[key::SOFT_L, key::DIGIT0 + 1]);
    write(sh, ui, phone, "In the shop");
    assert_eq!((sh.templates.count(), sh.sel, sh.templates.get(7)), (8, 7, Some("In the shop")));
    press(sh, ui, phone, &[key::SOFT_L, key::DIGIT0 + 2]);
    assert_eq!(sh.written().text.as_str(), "In the shop");
    write(sh, ui, phone, "At home");
    assert_eq!((sh.templates.count(), sh.templates.get(7)), (8, Some("At home")));
    // nothing written: nothing changes
    press(sh, ui, phone, &[key::SOFT_L, key::DIGIT0 + 2]);
    write(sh, ui, phone, "");
    assert_eq!(sh.templates.get(7), Some("At home"));
    // it goes into a message
    press(sh, ui, phone, &[key::OK]);
    assert!(sh.screen() == Screen::WriteMessage && sh.is_writing());
    assert_eq!(sh.written().text.as_str(), "At home");
    // a message that is being written is safe: its templates cannot be edited
    sh.open_templates(ui, phone, Screen::WriteMessage);
    press(sh, ui, phone, &[key::SOFT_L]);
    assert!(sh.screen() == Screen::Templates && sh.is_writing());
    sh.open_templates(ui, phone, Screen::Folders);
    let ask = press(sh, ui, phone, &[key::SOFT_L, key::DIGIT0 + 3, key::OK]);
    let Action::ChangeMessages(what) = ask else { panic!() };
    sh.change_messages(&mut phone.messages, what);
    sh.messages_changed(ui, phone, what);
    assert_eq!((sh.templates.count(), sh.templates.get(0)), (7, Some("On my way, I will be there soon")));
    press(sh, ui, phone, &[key::SOFT_L, key::DIGIT0 + 4]);
    assert_eq!((sh.templates.count(), sh.templates.get(0)), (7, Some("I will call you back later")));
    // there is an end to the room
    let long = "x".repeat(320);
    assert_eq!((0..9).filter(|_| sh.templates.put(None, &long)).count(), 4);
}

#[test]
fn the_phone_is_switched_off_from_the_control_panel() {
    let _tree = TREE.lock();
    // SAFETY: `TREE` is held
    let (ui, phone, sh) = (&mut unsafe { Ui::init() }, &mut phone(), &mut Shell::new());
    sh.open_control(ui, phone);
    press(sh, ui, phone, &[key::DOWN; 4]);
    assert!(press(sh, ui, phone, &[key::OK]) == Action::None);
    assert!(press(sh, ui, phone, &[key::UP, key::DOWN, key::OK]) == Action::None, "another key between");
    assert!(press(sh, ui, phone, &[key::OK]) == Action::PowerOff);
}

#[test]
fn a_message_is_shown_whole_at_every_text_size() {
    let _tree = TREE.lock();
    let text = "Your order 40512 has arrived. Take it before Friday, 28 Main Street, 9:00 to 20:00. ".repeat(4);
    for px in sc_nui::TEXT_SIZES {
        sc_nui::set_text_size(px);
        let (lines, _) = crate::sms::measure(&text);
        let mut shown = std::string::String::new();
        let mut n = 0;
        sc_nui::wrap_lines(sc_nui::Font::Row, text.as_bytes(), crate::sms::wrap(), &mut |i, l| {
            n = i as i32 + 1;
            shown += core::str::from_utf8(l).unwrap();
            shown += " ";
        });
        assert_eq!(n, lines);
        assert_eq!(shown.split_whitespace().collect::<std::vec::Vec<_>>(), text.split_whitespace().collect::<std::vec::Vec<_>>());
    }
    sc_nui::set_text_size(sc_nui::TEXT_SIZE);
}
