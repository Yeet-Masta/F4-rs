//! Who may use a thing, and when it is a crime.

use f4_core::settings::settings;
use f4_formats::plugin::Tag;
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    activator::{Activator, Furniture, Terminal},
    faction::Faction,
    furnishing::{Container, Door},
};
use f4_world::ownership::{Ownership, Who};

use super::law::as_faction;
use crate::factions::{
    Member,
    friends::OwnerFriends,
    relationships::{Favors, Relationships},
};

settings! {
    /// What nobody cares about.
    pub struct Trifles {
        /// The player may take things that are not worth more, in caps.
        value: i32 = Game("iCrimeStealDontCareValue", 3),
    }
}

/// Something that somebody wants to use or take.
#[derive(Clone, Copy, Debug)]
pub struct Thing<'a> {
    /// What kind of form its base is.
    pub tag: Tag,
    /// What one of it is worth, in caps. -1 if it has no value.
    pub value: i32,
    /// What it says itself about whose it is.
    pub own: Option<&'a Ownership>,
    /// What its cell says.
    pub cell: Option<&'a Ownership>,
    /// Whether it is power armor.
    pub is_power_armor: bool,
    /// Whether it is locked, and whoever wants to use it has the key.
    pub opens_with_key: bool,
}

/// Somebody who wants to use something.
#[derive(Clone, Copy, Debug)]
pub struct User<'a> {
    /// Their number.
    pub id: FormId,
    /// Their factions.
    pub member: Member<'a>,
    /// Whom the player pretends to be. Then the factions of that one count, but things of the player are still their own.
    pub identity: Option<Member<'a>>,
    /// Whether it is the player.
    pub is_player: bool,
    /// Whether they follow the player, or do something that the player tells them.
    pub acts_for_player: bool,
    /// Whether they work in a settlement because the player wants it. Then they may use everything.
    pub works_for_player: bool,
}

/// What the player has to do with owners.
#[derive(Clone, Copy, Debug)]
pub struct Ties<'a> {
    /// The factions of the player, or of whoever they pretend to be.
    pub player: Member<'a>,
    /// The base of the player.
    pub base: FormId,
    /// Friends of the player in factions.
    pub friends: &'a OwnerFriends,
    /// What people are to each other.
    pub relationships: &'a Relationships,
    /// What friends allow.
    pub favors: &'a Favors,
    /// What the plugins say.
    pub forms: &'a Forms,
}

impl Ties<'_> {
    /// Whether the player may use something of an owner that is worth so much: it is theirs, or that of a faction or
    /// friend who likes them enough.
    pub fn allow(&self, owner: Link<Any>, value: i32) -> bool {
        // A favor of a single cap does not count.
        let allows = |favor: i32| favor > 1 && value <= favor;
        if owner.id == self.base {
            return true;
        }
        match as_faction(owner, self.forms) {
            Some(faction) => allows(self.friends.favor(faction, self.favors, self.forms)) || self.player.is_in(faction),
            None => allows(self.favors.value(self.relationships.level([self.base, owner.id]))),
        }
    }
}

impl Trifles {
    /// Whether somebody may use something.
    ///
    /// `by_faction` says whether it is enough to be in the faction that owns it, and `needs_owner` whether things
    /// without an owner are for nobody.
    pub fn may_use(
        &self,
        thing: &Thing<'_>,
        user: &User<'_>,
        ties: &Ties<'_>,
        by_faction: bool,
        needs_owner: bool,
    ) -> bool {
        /// What the player can put into the inventory.
        const ITEMS: [&[u8; 4]; 10] =
            [b"ARMO", b"BOOK", b"INGR", b"LIGH", b"MISC", b"WEAP", b"AMMO", b"KEYM", b"ALCH", b"NOTE"];
        let is_trifle = user.is_player && thing.value != -1 && thing.value <= self.value;
        if user.works_for_player || is_trifle && ITEMS.contains(&&thing.tag.0) {
            return true;
        }
        if thing.opens_with_key && [Container::TAG, Door::TAG].contains(&thing.tag) {
            return true;
        }
        let Some(owner) = thing.owner() else { return !needs_owner };
        match owner {
            Who::Actor(actor) => actor == user.id,
            Who::Base(owner) => may_use_of(owner, thing, user, ties, by_faction, needs_owner),
        }
    }
}

fn may_use_of(
    owner: Link<Any>,
    thing: &Thing<'_>,
    user: &User<'_>,
    ties: &Ties<'_>,
    by_faction: bool,
    needs_owner: bool,
) -> bool {
    if owner.id == user.member.person {
        return true;
    }
    let faction = as_faction(owner, ties.forms);
    let is_one_of_them = if by_faction {
        let member = user.identity.unwrap_or(user.member);
        faction.is_some_and(|faction| member.is_in(faction) && user.has_rank(faction, thing))
    } else {
        // As in the original, things of others count like those of nobody then.
        !needs_owner
    };
    is_one_of_them || (user.acts_for_player || user.is_player && faction.is_some()) && ties.allow(owner, thing.value)
}

impl User<'_> {
    /// Whether their rank in a faction is high enough for a thing. The player needs none, as the original lets them use
    /// what belongs to any faction that they are in.
    fn has_rank(&self, faction: Link<Faction>, thing: &Thing<'_>) -> bool {
        let Some(needed) = thing.own.and_then(|own| own.rank).filter(|_| !self.is_player) else { return true };
        self.member.rank(faction).is_some_and(|rank| i32::from(rank) >= needed)
    }
}

impl Thing<'_> {
    /// Whom it belongs to: it says so itself, or else its cell, but not for what one only uses.
    fn owner(&self) -> Option<Who> {
        let own = self.own.and_then(|own| own.owner);
        let is_only_used = [Furniture::TAG, Terminal::TAG].contains(&self.tag) && !self.is_power_armor;
        let of_cell = || self.cell.filter(|_| !is_only_used && self.tag != Activator::TAG)?.owner;
        own.or_else(of_cell).map(|owner| owner.who)
    }
}
