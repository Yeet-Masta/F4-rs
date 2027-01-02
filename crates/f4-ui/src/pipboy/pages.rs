//! The pages of the Pip-Boy, and which of them the player looked at last.

use f4_core::name::Name;

use super::{arm::Gesture, data::Group};

/// A page. Each has tabs, which its movie counts from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Page {
    /// The state of the player's body, SPECIAL and perks.
    #[default]
    Stats,
    /// The player's things, by kind.
    Inventory,
    /// Quests, settlements and statistics.
    Data,
    /// The world, and what is around the player.
    Map,
    /// Stations.
    Radio,
}

impl Page {
    /// All of them, in the order in which the movie counts them.
    pub const ALL: [Self; 5] = [Self::Stats, Self::Inventory, Self::Data, Self::Map, Self::Radio];

    /// The groups of values that it shows.
    pub fn groups(self) -> &'static [Group] {
        match self {
            Self::Stats => &[Group::Stats, Group::Special, Group::Perks],
            Self::Inventory => &[Group::Inventory],
            Self::Data => &[Group::Quests, Group::Workshops, Group::Log],
            Self::Map => &[Group::Map],
            Self::Radio => &[Group::Radio],
        }
    }

    /// How the player turns the knob to it.
    pub(super) fn gesture(self) -> Gesture {
        match self {
            Self::Stats => Gesture::Stats,
            Self::Inventory => Gesture::Inventory,
            Self::Data => Gesture::Data,
            Self::Map => Gesture::Map,
            Self::Radio => Gesture::Radio,
        }
    }

    /// What scripts of tutorials are told when the player leaves it.
    pub(super) fn left(self) -> &'static str {
        match self {
            Self::Stats => "OnExitPipBoyStatTab",
            Self::Inventory => "OnExitPipBoyInvTab",
            Self::Data => "OnExitPipBoyDataTab",
            Self::Map => "OnExitPipBoyMapTab",
            Self::Radio => "OnExitPipBoyRadioTab",
        }
    }
}

/// Where the player is in the Pip-Boy. It stays so while the Pip-Boy is closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    /// The page that is shown.
    pub page: Page,
    tabs: [u32; Page::ALL.len()],
}

impl Pages {
    /// The tab that is shown, or comes up when the player goes to the page.
    pub fn tab(&self, page: Page) -> u32 {
        self.tabs[page as usize]
    }

    /// Changes the tab of a page.
    pub fn set_tab(&mut self, page: Page, tab: u32) {
        self.tabs[page as usize] = tab;
    }

    /// Goes to the page for which there is a key, such as `QuickMap`. Any other key leaves the page as it is.
    pub fn choose(&mut self, action: Name) {
        const KEYS: [(&str, Page); 5] = [
            ("QuickStats", Page::Stats),
            ("QuickInventory", Page::Inventory),
            ("QuickData", Page::Data),
            ("QuickMap", Page::Map),
            ("QuickRadio", Page::Radio),
        ];
        if let Some((_, page)) = KEYS.iter().find(|(key, _)| action.eq_ignore_ascii_case(key)) {
            self.page = *page;
        }
    }

    /// What scripts of tutorials are told when the player arrives at the present tab, if they want to know.
    pub(super) fn entered(&self) -> Option<&'static str> {
        match (self.page, self.tab(self.page)) {
            (Page::Stats, 0) => Some("OnEnterPipBoyStatusPage"),
            (Page::Inventory, 0) => Some("OnEnterPipBoyInvWeaponsPage"),
            (Page::Inventory, 1) => Some("OnEnterPipBoyInvApparelPage"),
            (Page::Inventory, 2) => Some("OnEnterPipBoyInvAidPage"),
            (Page::Data, 0) => Some("OnEnterPipBoyDataQuestPage"),
            (Page::Map, 0) => Some("OnEnterPipBoyMapPage"),
            (Page::Radio, 0) => Some("OnEnterPipBoyRadioPage"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use f4_core::name::Name;

    use super::{Page, Pages};

    #[test]
    fn keys_go_to_their_page_however_they_are_spelled() {
        let mut pages = Pages::default();
        pages.choose(Name::new("quickMAP"));
        assert_eq!(pages.page, Page::Map);
        pages.choose(Name::new("Pipboy"));
        assert_eq!(pages.page, Page::Map);
    }
}
