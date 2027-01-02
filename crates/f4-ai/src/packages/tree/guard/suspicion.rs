//! Whom a guard suspects, and whom they have to warn.

use f4_forms::{
    Any, FormType, Forms, Link, faction::Faction, keyword::Keyword, list::FormList, package::PackageTarget,
    package::TargetChoice, person::Person,
};
use f4_world::{ReferenceKey, time::Clock};

use super::{Others, there, watch::Watcher};
use crate::{
    detection::{Awareness, Levels},
    life::{KnockedDown, LifeState},
    packages::places::{Area, Finder},
};

/// What guards have to know of others.
pub trait Strangers: Others {
    /// Whether somebody is up and about.
    fn bearing(&self, person: ReferenceKey) -> Bearing;

    /// Whether somebody has a keyword.
    fn has_keyword(&self, person: ReferenceKey, keyword: Link<Keyword>) -> bool;

    /// The rank of somebody in a faction, or nothing if they are in no way a member. It can be below zero.
    fn faction_rank(&self, person: ReferenceKey, faction: Link<Faction>) -> Option<i32>;

    /// Who or what has a thing with them, or in them.
    fn holder(&self, thing: ReferenceKey) -> Option<ReferenceKey>;

    /// Whether a thing belongs to anybody.
    fn is_owned(&self, thing: ReferenceKey) -> bool;

    /// Whether a thing belongs to somebody.
    fn is_owner(&self, thing: ReferenceKey, person: ReferenceKey) -> bool;
}

/// Whether somebody can do anything now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bearing {
    /// How much they live.
    pub life: LifeState,
    /// Whether something knocked them down.
    pub knocked_down: KnockedDown,
    /// Whether they are paralyzed.
    pub is_paralyzed: bool,
}

impl Bearing {
    /// Whether guards have to mind somebody. They do not if they are dead, cannot move, or are falling or getting up.
    /// Somebody who [lies](KnockedDown::Down) still counts, as in the original.
    pub fn matters(self) -> bool {
        let is_out = self.life.is_dead() || self.life == LifeState::Unconscious;
        !is_out && !self.is_paralyzed && matches!(self.knocked_down, KnockedDown::No | KnockedDown::Down)
    }
}

/// Whom a guard suspects, by what the package says.
pub struct Suspicion<'a, W> {
    /// Whom. Without it, they suspect everybody.
    pub of: Option<PackageTarget>,
    /// The guard, and who is meant by an alias or a link.
    pub finder: &'a Finder<'a, W>,
    /// All forms.
    pub forms: &'a Forms,
}

impl<W: Strangers> Suspicion<'_, W> {
    /// Whether the guard suspects somebody. If nobody is there whom the package means, that is everybody.
    pub fn is_about(&self, person: ReferenceKey) -> bool {
        let Some(target) = self.of else { return true };
        match target.who {
            TargetChoice::Reference(_)
            | TargetChoice::Linked(_)
            | TargetChoice::Alias(_)
            | TargetChoice::Myself
            | TargetChoice::Aliases(_) => {
                let meant = there(self.finder.target(&target), self.finder.world);
                meant.is_none_or(|(meant, _)| meant == person)
            }
            TargetChoice::Object(form) | TargetChoice::Keyword(form) => {
                form.is_some_and(|form| self.fits(person, form, MOST_LISTS))
            }
            TargetChoice::Kind(_) => true,
            TargetChoice::Interrupt(_) | TargetChoice::Nobody => false,
        }
    }

    /// Whether somebody has a keyword, is in a faction, is this person, or fits any form of a list.
    fn fits(&self, person: ReferenceKey, form: Link<Any>, lists_left: u32) -> bool {
        let world = self.finder.world;
        match self.forms.type_of(form.id) {
            Some(Keyword::TAG) => world.has_keyword(person, Link::new(form.id)),
            Some(Faction::TAG) => world.faction_rank(person, Link::new(form.id)).is_some_and(|rank| rank >= 0),
            Some(Person::TAG) => world.presence(person).is_some_and(|presence| presence.base == Some(form)),
            Some(FormList::TAG) => {
                let list = self.forms.get(Link::<FormList>::new(form.id));
                lists_left > 0
                    && list.is_some_and(|list| {
                        list.data.forms.iter().flatten().any(|&form| self.fits(person, form, lists_left - 1))
                    })
            }
            _ => false,
        }
    }
}

/// How many lists can be in each other. The original would crash if a list is in itself.
const MOST_LISTS: u32 = 16;

/// How long a guard remembers somebody, in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attention {
    /// How long ago they may have noticed somebody at most.
    pub seconds: f32,
    /// The time now.
    pub clock: Clock,
}

impl Attention {
    /// Whether the guard notices somebody now, or did a short time ago.
    pub(super) fn holds(&self, awareness: &Awareness) -> bool {
        let Levels { sight, sound } = awareness.levels;
        sight.max(sound) > 0 || awareness.noticed_at.elapsed(self.clock) < self.seconds
    }
}

/// Looks for somebody whom a guard has to warn.
pub struct Search<'a, W> {
    /// Whom the guard suspects.
    pub suspicion: &'a Suspicion<'a, W>,
    /// What they guard.
    pub guarded: Option<ReferenceKey>,
    /// Where they also warn somebody.
    pub warned_area: Option<Area>,
    /// Where they warn somebody, and attack them later.
    pub guarded_area: Option<Area>,
    /// Whom they warn already. Others only count if they are closer.
    pub warned: Option<ReferenceKey>,
    /// How long they remember somebody.
    pub attention: Attention,
}

impl<W: Strangers> Search<'_, W> {
    /// The first one of whom the guard knows and whom they have to warn.
    pub fn find(&self, guard: &mut impl Watcher) -> Option<ReferenceKey> {
        let world = self.suspicion.finder.world;
        let owned = self.guarded.filter(|&guarded| world.is_owned(guarded));
        let nearest = self.warned.zip(self.guarded_area).map(|(warned, area)| self.distance_squared(area, warned));
        let is_near_enough =
            |area, person| self.warned.is_none() || self.distance_squared(area, person) < nearest.unwrap_or(0.0);
        guard.known().into_iter().find(|&person| {
            there(Some(person), world).is_some()
                && Some(person) != self.guarded
                && world.bearing(person).matters()
                && self.suspicion.is_about(person)
                && guard.notice(person).is_some_and(|awareness| self.attention.holds(&awareness))
                && self.area_around(person).is_some_and(|area| is_near_enough(area, person))
                && !owned.is_some_and(|owned| world.is_owner(owned, person))
                && guard.is_enemy(person)
        })
    }

    /// The area in which somebody is where they should not be.
    fn area_around(&self, person: ReferenceKey) -> Option<Area> {
        let areas = [self.guarded_area, self.warned_area];
        areas.into_iter().flatten().find(|area| area.contains(person, self.suspicion.finder.world))
    }

    /// How far somebody is from the middle of an area along the ground, squared.
    fn distance_squared(&self, mut area: Area, person: ReferenceKey) -> f32 {
        let world = self.suspicion.finder.world;
        let (Some(middle), Some(person)) = (area.find_position(world), world.presence(person)) else {
            return f32::INFINITY;
        };
        (middle - person.position).truncate().length_squared()
    }
}
