//! Removing an app or an extension: the question from the menu and the one from Caviar are the same page. The data of an app goes only
//! if the user marks that, and says so twice.
use crate::draw::{fit, pick, WIDE, bad, card, ink, ink2, keys_danger, title};
#[cfg(feature = "store")]
use crate::launcher::app_tile;
use crate::sms::check_box;
use crate::{tr, Action, Host, Screen, Shell};
use sc_abi::key;
use sc_nui::{Align, Font, Obj, Ui};

/// What the question is about.
#[derive(Clone, Copy, Default)]
pub(crate) struct Removal {
    extension: bool,
    /// The app keeps files of its own (`sc_hal::card::data_folder`).
    has_data: bool,
    /// They are to go too.
    pub data: bool,
    /// The second question, about the data, is on the screen.
    sure: bool,
}

pub(crate) enum Answer {
    Wait,
    Again,
    Back,
    Remove,
}

impl Removal {
    pub fn of(id: &str, extension: bool) -> Self {
        Self { extension, has_data: !extension && sc_hal::card::data_folder(id).is_some(), ..Default::default() }
    }

    pub fn page(&self, root: Obj, name: &str, icon: impl FnOnce(Obj)) {
        if self.sure {
            title(root, "Delete the data?");
            root.label(10, pick(92, 50), WIDE - 20, Font::Headline, ink(), Align::Center, tr(name)).ellipsis(20);
            root.label(10, fit(124, 80, 74), WIDE - 20, Font::Body, bad(), Align::Center, tr("Its settings and saved games cannot be brought back.")).wrap();
            return keys_danger(root, "", "Delete", "Back");
        }
        title(root, if self.extension { "Delete extension?" } else { "Delete app?" });
        icon(root.rect(WIDE / 2 - 12, fit(68, 40, 39), 24, 24));
        root.label(10, fit(100, 66, 64), WIDE - 20, Font::Headline, ink(), Align::Center, tr(name)).ellipsis(20);
        let text = match self {
            Self { extension: true, .. } => "The phone will do without it.",
            Self { has_data: false, .. } => "Caviar can install it again.",
            Self { data: true, .. } => "Its settings and saved games go too. Photos and recordings stay.",
            _ => "Its settings and saved games stay on the card.",
        };
        root.label(10, fit(128, 86, 82), WIDE - 20, Font::Body, ink2(), Align::Center, tr(text)).wrap();
        if self.has_data {
            let r = root.rect(8, fit(206, 154, 114), WIDE - 16, 34).fill_opa(card(), 140, 8);
            check_box(r, 10, 10, self.data);
            r.label(34, 8, WIDE - 56, Font::Body, ink(), Align::Left, tr("Delete its data too")).ellipsis(18);
        }
        keys_danger(root, if !self.has_data { "" } else if self.data { "Unmark" } else { "Mark" }, "Delete", "Back")
    }

    pub fn key(&mut self, k: u16) -> Answer {
        match k {
            key::SOFT_L if self.has_data && !self.sure => self.data = !self.data,
            key::OK if self.data && !self.sure => self.sure = true,
            key::OK => return Answer::Remove,
            key::SOFT_R if self.sure => self.sure = false,
            key::SOFT_R => return Answer::Back,
            _ => return Answer::Wait,
        }
        Answer::Again
    }
}

impl Shell {
    /// The question from the options of a tile.
    pub(crate) fn delete_app_screen<H: Host>(&mut self, root: Obj, host: &H) {
        let Some(tile) = self.info_tile else { return };
        self.removal.page(root, tile.name(), |r| {
            self.tile_icon(host, r, &tile, 0, 24, 0, 0);
        });
    }

    pub(crate) fn delete_app_key<H: Host>(&mut self, ui: &mut Ui, host: &H, k: u16) -> Action {
        match self.removal.key(k) {
            Answer::Wait => {}
            Answer::Again => self.show(ui, host, Screen::DeleteApp, 0),
            Answer::Back => self.show(ui, host, Screen::Menu, self.menu_sel),
            Answer::Remove => return Action::Uninstall,
        }
        Action::None
    }

    /// The question from Caviar.
    #[cfg(feature = "store")]
    pub(crate) fn removal_page(&self, root: Obj, name: &str, icon: Option<&'static [u8]>) {
        self.removal.page(root, name, |r| app_tile(r, 0, 0, name, icon));
    }
}
