//! Which package somebody has now.
//!
//! People look for something to do in this order: what the quests give them for whose aliases they stand, then their own
//! list, then the list of what anybody does. The first package that [can run](super::rules::can_run) is theirs. Fights
//! and other moments have lists of their own, which come first. [`Candidates`] has all of these lists.
//!
//! [`Errands`] is what somebody has to do: their package, one that interrupts it, what they had before, and what the
//! player told them. It says when they look for another one, and what happens then.

mod chosen;
mod commands;
mod daily;
mod errand;
mod errands;
mod evaluation;
mod extra;
mod interruptions;
mod saves;

use f4_forms::{Any, Form, Forms, Link, alias::AliasGifts, list::FormList, package::Package, person::Person};

pub use self::{
    chosen::{Chosen, Content, MadePackage},
    commands::{Command, CommandKind, CommandMode},
    daily::{Date, DoneToday, missed},
    errand::{Doing, Errand},
    errands::{Asked, Closeness, Errands, Marks, Moment, Posture, Request, Surroundings, Timing},
    interruptions::{Before, Priority},
};
use super::rules;

/// A moment for which people have packages that come before the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Occasion {
    /// There is something to watch.
    Spectacle,
    /// They see a dead body.
    Corpse,
    /// They guard something and have to warn somebody.
    GuardWarning,
    /// They fight.
    Combat,
    /// They follow somebody and get an order.
    FollowerOrder,
    /// They are in an elevator with the player.
    Elevator,
}

/// Where somebody can have packages from.
#[derive(Clone, Copy, Debug)]
pub struct Candidates<'a> {
    /// All forms.
    pub forms: &'a Forms,
    /// What the aliases give for which they stand, in the order in which these were filled.
    pub aliases: &'a [&'a AliasGifts],
    /// Their record. Those who were made from a template need the lists that they have from there.
    pub person: &'a Person,
    /// The list of what anybody does who has no list of their own for that.
    pub default: Option<Link<FormList>>,
}

impl<'a> Candidates<'a> {
    /// The package for this time of the day. `can_run` tells whether somebody can run one now.
    pub fn everyday(&self, mut can_run: impl FnMut(&Form<Package>) -> bool) -> Option<&'a Form<Package>> {
        let of_aliases = self.aliases.iter().flat_map(|gifts| gifts.packages.iter().flatten().copied());
        let own = rules::everyday(self.forms, &self.person.packages);
        // It is a list, although the field's type in `Person` says that it is a package.
        let default = self.person.special_packages.default.map(|list| Link::new(list.id)).or(self.default);
        let of_aliases = of_aliases.filter_map(|link| self.forms.get(link));
        of_aliases.chain(own).chain(self.packages_in(default)).find(|package| can_run(package))
    }

    /// The package for a moment. People who follow somebody, or are in an elevator, only have those of their record.
    pub fn special(
        &self,
        occasion: Occasion,
        mut can_run: impl FnMut(&Form<Package>) -> bool,
    ) -> Option<&'a Form<Package>> {
        let aliases = match occasion {
            Occasion::FollowerOrder | Occasion::Elevator => &[],
            Occasion::Spectacle | Occasion::Corpse | Occasion::GuardWarning | Occasion::Combat => self.aliases,
        };
        let special = aliases.iter().map(|gifts| &gifts.special_packages).chain([&self.person.special_packages]);
        let lists = special.map(|packages| match occasion {
            Occasion::Spectacle => packages.spectator,
            Occasion::Corpse => packages.sees_body,
            Occasion::GuardWarning => packages.guard_warns,
            Occasion::Combat => packages.enters_combat,
            Occasion::FollowerOrder => packages.follower_order,
            Occasion::Elevator => packages.elevator,
        });
        lists.flat_map(|list| self.packages_in(list)).find(|package| can_run(package))
    }

    /// The packages in a list. Anything else in it is left out.
    fn packages_in(&self, list: Option<Link<FormList>>) -> impl Iterator<Item = &'a Form<Package>> + use<'a> {
        let forms = self.forms;
        let list = list.and_then(|list| forms.get(list));
        let links = list.into_iter().flat_map(|list| list.data.forms.iter().flatten());
        links.filter_map(move |link: &Link<Any>| forms.packages.get(link.id))
    }
}
