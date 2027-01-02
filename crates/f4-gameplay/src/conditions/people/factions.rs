//! Questions about factions and ranks.

use f4_ai::conditions::{
    ParameterKind::{Form, Reference},
    Question,
};
use f4_forms::{Link, faction::Faction};
use f4_world::ActorKey;

use super::{Function, Player, actor, both, form, one, subject, two};

/// The rank of somebody who left a faction.
const LEFT: i8 = -1;
/// The rank that conditions have for somebody who never was in a faction.
const NEVER_IN: i8 = -2;

/// What these questions have to know.
///
/// A rank is nothing for who never was in a faction, and -1 for who left it.
pub trait Factions: Player {
    /// Whether somebody is in a faction now.
    fn is_in(&self, actor: ActorKey, faction: Link<Faction>) -> bool;

    /// The faction that hears of crimes against somebody.
    fn crime_faction(&self, actor: ActorKey) -> Option<Link<Faction>>;

    /// The rank of somebody in a faction now.
    fn rank(&self, actor: ActorKey, faction: Link<Faction>) -> Option<i8>;

    /// The factions of somebody's base, in its order.
    fn factions_of_base(&self, actor: ActorKey) -> Vec<Link<Faction>>;

    /// The rank of somebody in a faction, as far as their base knows.
    fn rank_of_base(&self, actor: ActorKey, faction: Link<Faction>) -> Option<i8>;

    /// What somebody does about somebody else in a fight, because of their factions: 0 nothing, 1 fight against them,
    /// 2 fight for them as an ally, 3 fight for them as a friend.
    fn fight_reaction(&self, actor: ActorKey, other: ActorKey) -> u8;

    /// What members of a faction do about members of another one in a fight, with the same numbers.
    fn fight_reaction_of(&self, faction: Link<Faction>, other: Link<Faction>) -> u8;

    /// What a faction holds against the player.
    fn grudges(&self, faction: Link<Faction>) -> Grudges;
}

/// What a faction holds against the player.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grudges {
    /// Whether it threw the player out.
    pub is_expelled: bool,
    /// Whether the player attacked a member.
    pub has_attacked: bool,
    /// Whether the player murdered a member.
    pub has_murdered: bool,
    /// Whether the player is its enemy.
    pub is_enemy: bool,
}

/// The function with this number, if it is about these.
pub(super) fn function<W: Factions>(id: u16) -> Option<Function<W>> {
    Some(match id {
        42 => Function::<W>::whether_asked("SameFaction", |world, question| {
            both(world, question).is_some_and(|(actor, other)| share_faction(world, actor, other))
        })
        .with(one(Reference)),
        60 => Function::<W>::asked("GetFactionRankDifference", ranks_above).with(two(Form, Reference)),
        71 => Function::<W>::whether_asked("GetInFaction", is_in_faction).with(one(Form)),
        73 => Function::<W>::asked("GetFactionRank", rank).with(one(Form)),
        133 => Function::<W>::whether("SameFactionAsPC", |world, actor| share_faction(world, actor, world.player())),
        193 => grudge("GetPCExpelled", |world, question| held(world, question).is_expelled),
        195 => grudge("GetPCFactionMurder", |world, question| held(world, question).has_murdered),
        197 => grudge("GetPCEnemyofFaction", |world, question| held(world, question).is_enemy),
        199 => grudge("GetPCFactionAttack", |world, question| held(world, question).has_attacked),
        410 => Function::<W>::asked("GetFactionCombatReaction", reaction_of_faction)
            .with(two(Form, Form))
            .without_subject(),
        449 => Function::<W>::asked("GetFactionRelation", reaction).with(one(Reference)),
        _ => return None,
    })
}

/// A function about what a faction holds against the player.
const fn grudge<W: Factions>(name: &'static str, is_held: fn(&W, &Question<'_>) -> bool) -> Function<W> {
    Function::whether_asked(name, is_held).with(one(Form)).without_subject()
}

fn held(world: &impl Factions, question: &Question<'_>) -> Grudges {
    form(question, 0).map_or_else(Grudges::default, |faction| world.grudges(faction))
}

/// The rank of somebody in a faction, as far as their base knows, if they did not leave it.
///
/// As in the original, this does not leave out who never was in it.
fn rank_if_not_left(world: &impl Factions, actor: ActorKey, faction: Link<Faction>) -> Option<i8> {
    Some(world.rank_of_base(actor, faction).unwrap_or(NEVER_IN)).filter(|&rank| rank != LEFT)
}

/// Whether two people have a faction in common, as far as their bases know.
///
/// This is how the original asks it. So it is also true if the other one never was in any faction of the first, and only
/// wrong if they left all of them, or if the first one has none.
fn share_faction(world: &impl Factions, actor: ActorKey, other: ActorKey) -> bool {
    world.factions_of_base(actor).into_iter().any(|faction| rank_if_not_left(world, other, faction).is_some())
}

/// As in the original, a condition that names no faction is true for who has none that hears of crimes against them.
fn is_in_faction(world: &impl Factions, question: &Question<'_>) -> bool {
    subject(world, question).is_some_and(|actor| match form(question, 0) {
        Some(faction) => world.is_in(actor, faction),
        None => world.crime_faction(actor).is_none(),
    })
}

fn rank(world: &impl Factions, question: &Question<'_>) -> f32 {
    subject(world, question)
        .zip(form(question, 0))
        .map_or(LEFT, |(actor, faction)| world.rank(actor, faction).unwrap_or(NEVER_IN))
        .into()
}

/// How much higher the rank of somebody is than that of somebody else. It is 0 if one of them left the
/// faction. Who never was in it has the rank -2.
fn ranks_above(world: &impl Factions, question: &Question<'_>) -> f32 {
    let ranks = || {
        let faction = form(question, 0)?;
        let rank = rank_if_not_left(world, subject(world, question)?, faction)?;
        let other_rank = rank_if_not_left(world, actor(world, question, 1)?, faction)?;
        Some(f32::from(rank) - f32::from(other_rank))
    };
    ranks().unwrap_or(0.0)
}

fn reaction(world: &impl Factions, question: &Question<'_>) -> f32 {
    both(world, question).map_or(0.0, |(actor, other)| world.fight_reaction(actor, other).into())
}

fn reaction_of_faction(world: &impl Factions, question: &Question<'_>) -> f32 {
    form(question, 0)
        .zip(form(question, 1))
        .map_or(0.0, |(faction, other)| world.fight_reaction_of(faction, other).into())
}
