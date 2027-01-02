//! What the menu sees of the game for a moment.

use f4_forms::{FormId, Forms};

use super::{Access, Companion, Container, Line, Load, Mode, Side, Transfer, Visit};
use crate::items::{
    Judge, KnownForms, Thing,
    card::{Comparison, Numbers, Ratings, Writer, worn_like},
    list::{Entry, Rules},
    order::SortBy,
    shown::Viewer,
};

/// What the player and the container have at the moment, with all that decides about it.
pub struct View<'a> {
    /// What the player has. Stacks of the same form are beside each other, in both.
    pub own: &'a [Thing<'a>],
    /// What is in the container.
    pub inside: &'a [Thing<'a>],
    /// The player.
    pub judge: &'a dyn Judge,
    /// All forms.
    pub forms: &'a Forms,
    /// Those that decide about lists.
    pub known: &'a KnownForms,
    /// What the container is.
    pub container: Container<'a>,
    /// What decides about clothes, if the container is somebody.
    pub companion: Option<Companion>,
    /// What somebody carries, if the container is somebody.
    pub load: Load,
    /// Whether the player is in jail.
    pub is_in_jail: bool,
    /// Whether somebody is aware of the player.
    pub is_detected: bool,
    /// Whether the perk `CanPlantExplosive` lets the player plant a grenade, nothing makes the other one invulnerable, and
    /// there is no grenade in their pocket yet.
    pub can_plant: bool,
    /// Whether perks let the player take something worn out of pockets.
    pub can_steal_worn: &'a dyn Fn(&Thing<'_>) -> bool,
    /// Whether two stacks of one kind look the same, which are on this side.
    pub looks_same: &'a dyn Fn(Side, &Thing<'_>, &Thing<'_>) -> bool,
    /// Whether the player steals who takes something of this price out of the container.
    pub is_stolen: &'a dyn Fn(&Thing<'_>, i32) -> bool,
    /// Whether the player looks for a thing, or for something that it is made of.
    pub is_tagged: &'a dyn Fn(FormId) -> bool,
    /// `sInventoryPlayerMoneySingularList`, the name of a single cap.
    pub one_cap: &'a str,
    /// `sItemCardMax`, in which `%s` stands for the name of health or action points.
    pub at_most: &'a str,
    /// When something counts as better.
    pub ratings: &'a Ratings,
    /// Numbers on cards.
    pub numbers: &'a Numbers,
}

impl<'a> View<'a> {
    /// The things on a side.
    pub(super) fn things(&self, side: Side) -> &'a [Thing<'a>] {
        match side {
            Side::Player => self.own,
            Side::Container => self.inside,
        }
    }

    /// Does something with the rules of a list.
    pub(super) fn with_rules<R>(
        &self,
        mode: Mode,
        side: Side,
        sort: SortBy,
        action: impl FnOnce(&Rules<'a, '_>) -> R,
    ) -> R {
        let looks_same = |one: &Thing<'_>, other: &Thing<'_>| (self.looks_same)(side, one, other);
        let access = Access {
            mode,
            side,
            is_in_jail: self.is_in_jail,
            is_detected: self.is_detected,
            companion: self.companion.filter(|_| side == Side::Container),
            can_steal_worn: self.can_steal_worn,
            looks_same: &looks_same,
            known: self.known,
            forms: self.forms,
        };
        let things = self.things(side);
        action(&Rules {
            is_shown: &|thing| access.shows(thing, things),
            looks_same: &looks_same,
            compare: &|one, other| sort.compare(one, other, self.judge, self.forms),
        })
    }

    /// What decides about moving things.
    pub(super) fn transfer(&self, mode: Mode) -> Transfer<'a> {
        Transfer { mode, container: self.container, can_plant: self.can_plant, known: self.known, forms: self.forms }
    }

    /// What a list shows of an entry, unless it is gone.
    ///
    /// `load` is what the one carries who would get it.
    pub(super) fn line(&self, entry: &Entry, (mode, side): (Mode, Side), load: Load, visit: &Visit) -> Option<Line> {
        let things = self.things(side);
        let first = entry.first(things)?;
        let (judge, forms, known) = (self.judge, self.forms, self.known);
        let viewer = Viewer { judge, forms, known, own: self.own, one_cap: self.one_cap, is_tagged: self.is_tagged };
        let writer =
            Writer { judge, forms, known, ratings: self.ratings, numbers: self.numbers, at_most: self.at_most };
        let worn: Vec<_> = worn_like(first.object, self.own).cloned().collect();
        let card = writer.card(first, Comparison { worn: &worn, ..Comparison::default() });
        let is_stolen =
            side == Side::Container && entry.things(things).any(|thing| (self.is_stolen)(thing, first.price));
        let is_to_plant = side == Side::Player && self.transfer(mode).is_to_plant(first, visit);
        let shown = viewer.show(entry, things)?;
        Some(Line::new((shown, card), first, (mode, side), load, is_stolen, is_to_plant))
    }
}
