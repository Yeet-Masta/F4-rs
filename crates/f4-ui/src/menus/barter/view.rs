//! What the menu sees of the game for a moment.

use f4_core::formulas::trade::Deal;
use f4_forms::{FormId, Forms};

use crate::{
    items::{
        Judge, KnownForms, Thing,
        card::{Card, Comparison, Numbers, Ratings, Writer, worn_like},
        list::{Entry, Rules, is_listed},
        order::SortBy,
        shown::{Shown, Viewer},
    },
    menus::container::Side,
};

/// What the player has and the merchant offers at the moment, with all that decides about it.
pub struct View<'a> {
    /// What the player has, with what they get for it. Stacks of the same form are beside each other, in both.
    pub own: &'a [Thing<'a>],
    /// What the merchant offers, with what the player pays for it.
    pub offered: &'a [Thing<'a>],
    /// The price of something if the player sold it, or bought it, whoever has it.
    pub price: &'a dyn Fn(&Thing<'_>, Deal) -> i32,
    /// The player.
    pub judge: &'a dyn Judge,
    /// All forms.
    pub forms: &'a Forms,
    /// Those that decide about lists.
    pub known: &'a KnownForms,
    /// Whether the player is in jail.
    pub is_in_jail: bool,
    /// Whether two stacks of one kind look the same, which are on this side.
    pub looks_same: &'a dyn Fn(Side, &Thing<'_>, &Thing<'_>) -> bool,
    /// Whether the merchant trades such a thing at all. The last argument says whether the player sells something stolen.
    pub will_trade: &'a dyn Fn(FormId, Deal, bool) -> bool,
    /// Whether a stack of this price belongs to somebody who minds that the player has it.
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

/// What the player does with the things of a side.
fn deal_of(owner: Side) -> Deal {
    match owner {
        Side::Player => Deal::Sell,
        Side::Container => Deal::Buy,
    }
}

impl<'a> View<'a> {
    /// The things on a side.
    pub(super) fn things(&self, owner: Side) -> &'a [Thing<'a>] {
        match owner {
            Side::Player => self.own,
            Side::Container => self.offered,
        }
    }

    /// Does something with the rules of a list.
    pub(super) fn with_rules<R>(&self, owner: Side, sort: SortBy, action: impl FnOnce(&Rules<'a, '_>) -> R) -> R {
        action(&Rules {
            is_shown: &|thing| self.can_be_traded(owner, thing),
            looks_same: &|one, other| (self.looks_same)(owner, one, other),
            compare: &|one, other| sort.compare(one, other, self.judge, self.forms),
        })
    }

    fn can_be_traded(&self, owner: Side, thing: &Thing<'_>) -> bool {
        if !is_listed(thing, self.is_in_jail, self.known, self.forms) {
            return false;
        }
        let object = thing.object.id();
        let mut of_kind = self.things(owner).iter().filter(|other| other.object.id() == object);
        match owner {
            Side::Player => {
                let is_needed = of_kind.clone().next().is_some_and(|first| first.is_needed_by_quest);
                let is_stolen = of_kind.any(|other| (self.is_stolen)(other, other.price));
                !is_needed && (self.will_trade)(object, Deal::Sell, is_stolen)
            }
            Side::Container => (self.will_trade)(object, Deal::Buy, false),
        }
    }

    /// What the list of `side` shows of an entry with things of `owner`, unless it is gone.
    ///
    /// As in the original, the card of something in the basket has the price for which it could be bought or sold back.
    pub(super) fn line(&self, entry: &Entry, owner: Side, side: Side) -> Option<(Shown, Card)> {
        let things = self.things(owner);
        let first = entry.first(things)?;
        let (judge, forms, known) = (self.judge, self.forms, self.known);
        let viewer = Viewer { judge, forms, known, own: self.own, one_cap: self.one_cap, is_tagged: self.is_tagged };
        let writer =
            Writer { judge, forms, known, ratings: self.ratings, numbers: self.numbers, at_most: self.at_most };
        let priced = |thing: &Thing<'a>| Thing { price: (self.price)(thing, deal_of(side)), ..thing.clone() };
        let worn: Vec<_> = worn_like(first.object, self.own).map(priced).collect();
        let card = writer.card(&priced(first), Comparison { worn: &worn, ..Comparison::default() });
        Some((viewer.show(entry, things)?, card))
    }
}
