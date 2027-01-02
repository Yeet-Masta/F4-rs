//! Who belongs to which factions, and what people think of each other because of it.

pub mod friends;
pub mod relationships;
pub mod vendors;

use std::collections::HashMap;

use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    faction::Faction,
    leveled::LeveledCharacter,
    person::{Behavior, Person},
};
use f4_world::actor::{Actor, CrimeFaction};

use relationships::Values;

/// The rank of somebody who was thrown out of a faction, or left it.
pub const LEFT: i8 = -1;

/// What somebody does about somebody else if there is a fight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Attitude {
    /// Nothing.
    #[default]
    Neutral,
    /// Fights against them.
    Enemy,
    /// Fights for them.
    Ally,
    /// Fights for them if they are ready to help friends too, and not only allies.
    Friend,
}

impl Attitude {
    /// What a record means with a number. Numbers that the editor cannot write count as neutral.
    pub fn from_number(number: i32) -> Self {
        match number {
            1 => Self::Enemy,
            2 => Self::Ally,
            3 => Self::Friend,
            _ => Self::Neutral,
        }
    }

    /// What is left of it after one more pair of factions. The best one wins, and being neutral says nothing.
    fn and(self, other: Self) -> Self {
        match (self, other) {
            (Self::Neutral, _) | (Self::Enemy, Self::Ally | Self::Friend) | (Self::Friend, Self::Ally) => other,
            (Self::Enemy | Self::Friend | Self::Ally, _) => self,
        }
    }
}

/// What a faction does about the members of another one if there is a fight, as its record says.
pub fn attitude_of_faction(faction: Link<Faction>, other: Link<Faction>, forms: &Forms) -> Attitude {
    reaction(faction, other, forms).map_or(Attitude::Neutral, |reaction| Attitude::from_number(reaction.in_fight))
}

/// What a faction thinks of another one, or of itself: more is better, and 0 is nothing.
fn liking(faction: Link<Faction>, other: Link<Faction>, forms: &Forms) -> i32 {
    reaction(faction, other, forms).map_or(0, |reaction| reaction.reaction)
}

fn reaction(faction: Link<Faction>, other: Link<Faction>, forms: &Forms) -> Option<&f4_forms::faction::Reaction> {
    let to = Some(Link::<Any>::new(other.id));
    forms.get(faction)?.data.reactions.iter().find(|reaction| reaction.to == to)
}

/// The factions of a person, if the game changed them for everybody with this base.
#[derive(Clone, Debug, PartialEq)]
struct PersonFactions {
    ranks: Vec<(Link<Faction>, i8)>,
    crime_faction: Option<Link<Faction>>,
}

/// The factions of people of whom there is only one. What changes for such a person changes for their base, so that
/// whoever looks for somebody of a faction finds them even if they are not in the world now.
///
/// For all others it changes in [`Actor::faction_ranks`].
#[derive(Clone, Debug, Default)]
pub struct Factions {
    people: HashMap<FormId, PersonFactions>,
}

impl Factions {
    /// An actor with this base, as far as factions go.
    pub fn member<'a>(&'a self, person: &'a Form<Person>, actor: Option<&'a Actor>) -> Member<'a> {
        let (ranks, crime_faction) = match self.people.get(&person.id) {
            Some(changed) => (&changed.ranks, changed.crime_faction),
            None => (&person.data.factions, person.data.crime_faction),
        };
        Member { person: person.id, is_commanded: false, ranks, crime_faction, actor }
    }

    /// Lets somebody join a faction with this rank. If they are in it, or were, they have this rank from now on.
    pub fn join(&mut self, person: &Form<Person>, actor: &mut Actor, faction: Link<Faction>, rank: i8, forms: &Forms) {
        if is_one_of_a_kind(person, forms) {
            self.set_rank_of_base(person, faction, rank);
        } else {
            set_change(actor, faction, rank);
        }
    }

    /// Gives somebody a rank in a faction, as scripts do. With [`LEFT`], they leave it.
    ///
    /// As in the original, nothing happens if only their base says that they are in the faction, others can have the
    /// same base, and something else about their factions has changed before.
    pub fn set_rank(
        &mut self,
        person: &Form<Person>,
        actor: &mut Actor,
        faction: Link<Faction>,
        rank: i8,
        forms: &Forms,
    ) {
        if is_one_of_a_kind(person, forms) {
            self.set_rank_of_base(person, faction, rank);
            return;
        }
        let is_in = self.member(person, Some(actor)).factions().contains(&faction);
        let has_changes = !actor.faction_ranks.is_empty() || actor.crime_faction != CrimeFaction::AsBase;
        let is_changed = rank_in(&actor.faction_ranks, faction).is_some();
        if is_changed || !is_in || !has_changes || rank == LEFT {
            set_change(actor, faction, rank);
        }
    }

    /// Adds to somebody's rank in a faction that they are in. It does not get below 0.
    pub fn change_rank(
        &mut self,
        person: &Form<Person>,
        actor: &mut Actor,
        faction: Link<Faction>,
        by: i8,
        forms: &Forms,
    ) {
        let Some(rank) = self.member(person, Some(actor)).rank(faction).filter(|&rank| rank >= 0) else { return };
        // Beyond 127 it starts again at -128, as the original keeps ranks in a byte.
        let rank = (i32::from(rank) + i32::from(by)).max(0) as i8;
        self.set_rank(person, actor, faction, rank, forms);
    }

    /// Lets somebody leave a faction. If it was the one that hears of crimes against them, there is none any more.
    pub fn leave(&mut self, person: &Form<Person>, actor: &mut Actor, faction: Link<Faction>, forms: &Forms) {
        if is_one_of_a_kind(person, forms) {
            self.set_rank_of_base(person, faction, LEFT);
            let changed = self.change(person);
            changed.crime_faction = changed.crime_faction.filter(|&other| other != faction);
        } else {
            set_change(actor, faction, LEFT);
            if actor.crime_faction == CrimeFaction::Other(faction) {
                actor.crime_faction = CrimeFaction::AsBase;
            }
        }
        if self.member(person, Some(actor)).crime_faction() == Some(faction) {
            actor.crime_faction = CrimeFaction::Nobody;
        }
    }

    fn set_rank_of_base(&mut self, person: &Form<Person>, faction: Link<Faction>, rank: i8) {
        let ranks = &mut self.change(person).ranks;
        match ranks.iter().position(|&(other, _)| other == faction) {
            Some(place) if rank == LEFT => {
                ranks.remove(place);
            }
            Some(place) => ranks[place].1 = rank,
            None => ranks.push((faction, rank)),
        }
    }

    fn change(&mut self, person: &Form<Person>) -> &mut PersonFactions {
        self.people.entry(person.id).or_insert_with(|| PersonFactions {
            ranks: person.data.factions.clone(),
            crime_faction: person.data.crime_faction,
        })
    }
}

/// Whether there is only one of them, who is not put together from leveled lists.
fn is_one_of_a_kind(person: &Form<Person>, forms: &Forms) -> bool {
    let Person { stats, templates, .. } = &person.data;
    let parts = templates.parts.iter().flatten();
    let mut sources = parts.chain([&templates.base]).flatten();
    let is_from_list =
        stats.from_templates != 0 && sources.any(|source| forms.type_of(source.id) == Some(LeveledCharacter::TAG));
    is_unique(person) && !is_from_list
}

/// Whether there is only one actor with this base.
pub(crate) fn is_unique(person: &Form<Person>) -> bool {
    const IS_UNIQUE: u32 = 1 << 5;
    person.data.stats.flags & IS_UNIQUE != 0
}

fn set_change(actor: &mut Actor, faction: Link<Faction>, rank: i8) {
    match actor.faction_ranks.iter_mut().find(|(other, _)| *other == faction) {
        Some((_, old)) => *old = rank,
        None => actor.faction_ranks.push((faction, rank)),
    }
}

/// Somebody, as far as factions go: what their base says, and what is different about them.
#[derive(Clone, Copy, Debug)]
pub struct Member<'a> {
    /// Their base.
    pub person: FormId,
    /// Whether somebody commands them, such as after a spell. Then no faction hears of crimes against them.
    pub is_commanded: bool,
    ranks: &'a [(Link<Faction>, i8)],
    crime_faction: Option<Link<Faction>>,
    actor: Option<&'a Actor>,
}

impl Member<'_> {
    fn changes(&self) -> &[(Link<Faction>, i8)] {
        self.actor.map_or(&[], |actor| &actor.faction_ranks)
    }

    fn change(&self, faction: Link<Faction>) -> Option<i8> {
        rank_in(self.changes(), faction)
    }

    /// The factions that they are in. What [`liking`](Self::liking) finds can depend on their order.
    pub fn factions(&self) -> Vec<Link<Faction>> {
        let mut factions: Vec<_> =
            self.ranks.iter().filter(|&&(_, rank)| rank != LEFT).map(|&(faction, _)| faction).collect();
        for &(faction, rank) in self.changes() {
            match factions.iter().position(|&other| other == faction) {
                // The last one takes its place.
                Some(place) if rank == LEFT => {
                    factions.swap_remove(place);
                }
                None if rank != LEFT => factions.push(faction),
                _ => {}
            }
        }
        factions
    }

    /// Their rank in a faction, which is [`LEFT`] if they are not in it any more, and nothing if they never were.
    pub fn rank(&self, faction: Link<Faction>) -> Option<i8> {
        self.change(faction).or_else(|| rank_in(self.ranks, faction))
    }

    /// Whether their base says that they are in a faction.
    pub fn is_in_by_base(&self, faction: Link<Faction>) -> bool {
        rank_in(self.ranks, faction).is_some_and(|rank| rank > LEFT)
    }

    /// The player's rank in a faction. What their base says does not count for factions with a certain flag, whose
    /// purpose is not known.
    pub fn rank_of_player(&self, faction: Link<Faction>, forms: &Forms) -> Option<i8> {
        const NOT_FOR_PLAYER: u32 = 1 << 2;
        self.change(faction).or_else(|| {
            let counts = !forms.get(faction).is_some_and(|faction| faction.data.flags & NOT_FOR_PLAYER != 0);
            rank_in(self.ranks, faction).filter(|_| counts)
        })
    }

    /// Whether they are in a faction. Everybody is in the one that hears of crimes against them.
    pub fn is_in(&self, faction: Link<Faction>) -> bool {
        let is_in = match self.change(faction) {
            Some(rank) => rank != LEFT,
            None => rank_in(self.ranks, faction).is_some_and(|rank| rank > LEFT),
        };
        is_in || self.crime_faction() == Some(faction)
    }

    /// The faction that hears of crimes against them, if they are still in it.
    pub fn crime_faction(&self) -> Option<Link<Faction>> {
        if self.is_commanded {
            return None;
        }
        let faction = match self.actor.map_or(CrimeFaction::AsBase, |actor| actor.crime_faction) {
            CrimeFaction::AsBase => self.crime_faction?,
            CrimeFaction::Nobody => return None,
            CrimeFaction::Other(faction) => faction,
        };
        self.rank(faction).is_some_and(|rank| rank >= 0).then_some(faction)
    }

    /// Whether their faction that hears of crimes shares those against this one.
    pub fn cares_about_crimes(&self, against: Link<Faction>, forms: &Forms) -> bool {
        self.crime_faction().is_some_and(|faction| faction == against || shares_crimes(faction, against, forms))
    }

    /// What they do about members of these factions in a fight, if `before` is known for another reason.
    fn attitude_by_factions(&self, before: Attitude, others: &[Link<Faction>], forms: &Forms) -> Attitude {
        let mut attitude = before;
        for mine in self.factions() {
            for &other in others {
                attitude = attitude.and(attitude_of_faction(mine, other, forms));
            }
        }
        attitude
    }

    /// What they do about somebody else who is not the player, if there is a fight. `liking` is the
    /// [value](relationships::Values::value) of what the two are to each other.
    ///
    /// For somebody whom the player pretends to be, ask about that one instead. They themselves are an ally.
    pub fn attitude(&self, other: &Member<'_>, liking: i32, values: &Values, forms: &Forms) -> Attitude {
        match values.attitude(liking) {
            Attitude::Ally => Attitude::Ally,
            before => self.attitude_by_factions(before, &other.factions(), forms),
        }
    }

    /// What a faction does about them if there is a fight, for the best or the worst of their own factions: an enemy
    /// of any of them is an enemy.
    pub fn attitude_of(&self, faction: Link<Faction>, forms: &Forms) -> Attitude {
        let mut attitude = Attitude::Neutral;
        for mine in self.factions() {
            match attitude_of_faction(faction, mine, forms) {
                Attitude::Enemy => return Attitude::Enemy,
                _ if attitude == Attitude::Ally => {}
                other => attitude = other,
            }
        }
        attitude
    }

    /// How much they like somebody because of two factions, and which ones these are. If they have factions in common,
    /// it is the one that likes its own members best, and otherwise the two that like each other least.
    pub fn liking(&self, other: &Member<'_>, forms: &Forms) -> Option<Liking> {
        /// What is not further from 0 does not count.
        const LIMIT: i32 = 100_000;
        let (mut best, mut worst) = (-LIMIT, LIMIT);
        let mut found = None;
        let others = other.factions();
        for mine in self.factions() {
            for &theirs in &others {
                if mine != theirs && best != -LIMIT {
                    continue;
                }
                let value = liking(mine, theirs, forms);
                let limit = if mine == theirs { &mut best } else { &mut worst };
                let counts = if mine == theirs { value > *limit } else { value < *limit };
                if counts {
                    *limit = value;
                    found = Some(Liking { value, factions: [mine, theirs] });
                }
            }
        }
        found
    }
}

/// One of the three distances around somebody in which others are too close. Their lengths are in
/// [`Behavior::radii`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radius {
    /// Whoever is inside is warned.
    Warn,
    /// Whoever is inside is warned, and attacked if they stay.
    WarnAndAttack,
    /// Whoever is inside is attacked.
    Attack,
}

/// Whether somebody at this distance, whose square is given, is too close: inside a radius, or the largest one.
///
/// It is the caller's work to know if the package of whoever it is about turns all of this off.
pub fn is_too_close(behavior: &Behavior, radius: Option<Radius>, distance_squared: f32) -> bool {
    let length = match radius {
        Some(radius) => behavior.radii[radius as usize],
        None => behavior.radii.into_iter().max().unwrap_or(0),
    };
    let length = u32::from(length);
    behavior.has_radii && length != 0 && distance_squared < length.wrapping_mul(length) as f32
}

/// Whether somebody attacks somebody else who did nothing to them, by their aggression. `is_hostile` says whether
/// the other one attacks on sight, and `leaves_player_alone` whether the other one is the player or follows them, and
/// those who attack everybody spare them for now.
pub fn attacks_for_nothing(aggression: i32, attitude: Attitude, is_hostile: bool, leaves_player_alone: bool) -> bool {
    match aggression {
        0 => attitude == Attitude::Enemy && is_hostile,
        1 => attitude == Attitude::Enemy,
        2 => matches!(attitude, Attitude::Enemy | Attitude::Neutral),
        3 => !leaves_player_alone,
        _ => false,
    }
}

/// How much somebody likes somebody else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Liking {
    /// More is better.
    pub value: i32,
    /// The faction of the one and of the other that it comes from.
    pub factions: [Link<Faction>; 2],
}

/// Whether the first faction shares the crimes against the other one.
pub fn shares_crimes(faction: Link<Faction>, other: Link<Faction>, forms: &Forms) -> bool {
    let group = forms.get(faction).and_then(|faction| forms.get(faction.data.crime.group?));
    let other = Some(Link::<Any>::new(other.id));
    group.is_some_and(|group| group.data.forms.contains(&other))
}

fn rank_in(ranks: &[(Link<Faction>, i8)], faction: Link<Faction>) -> Option<i8> {
    ranks.iter().find(|&&(other, _)| other == faction).map(|&(_, rank)| rank)
}
