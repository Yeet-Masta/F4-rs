//! What a rank of a perk does.

use f4_forms::{
    Any, Link,
    magic::Spell,
    perk::{Perk, PerkChange, PerkEffect, PerkEntry},
};

/// Something that happens to somebody whose rank of a perk changes.
///
/// Whoever shows numbers that perks change has to work them out again after each of these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Consequence<'a> {
    /// A quest starts, if it did not yet, and gets this stage.
    SetStage(Link<Any>, u16),
    /// They get an ability.
    AddAbility(Link<Spell>),
    /// They lose an ability.
    RemoveAbility(Link<Spell>),
    /// From now on, this changes something where the game asks perks about it.
    Begin(&'a PerkChange),
    /// This does not change anything any more.
    End(&'a PerkChange),
}

/// What happens when somebody's rank of a perk changes, in order. `old_rank` is 0 for those who did not have it.
///
/// A rank only has what belongs to it alone: what the old one did ends.
pub fn consequences(perk: &Perk, old_rank: u8, new_rank: u8) -> impl Iterator<Item = Consequence<'_>> {
    perk.entries.iter().filter_map(move |entry| {
        if is_of_rank(entry, old_rank) {
            lost(entry)
        } else if is_of_rank(entry, new_rank) {
            gained(entry)
        } else {
            None
        }
    })
}

/// What happens when somebody loses a perk. It ends what any rank does.
pub fn consequences_of_losing(perk: &Perk) -> impl Iterator<Item = Consequence<'_>> {
    perk.entries.iter().filter_map(lost)
}

/// What has to happen again for a perk of somebody who comes into the game with it, as from a save. Abilities and quests
/// are saved on their own.
pub fn consequences_of_loading(perk: &Perk, rank: u8) -> impl Iterator<Item = Consequence<'_>> {
    consequences(perk, 0, rank).filter(|consequence| matches!(consequence, Consequence::Begin(_)))
}

/// Entries count ranks from 0.
fn is_of_rank(entry: &PerkEntry, rank: u8) -> bool {
    u32::from(entry.rank) + 1 == u32::from(rank)
}

fn gained(entry: &PerkEntry) -> Option<Consequence<'_>> {
    match &entry.effect {
        PerkEffect::Quest(quest, stage) => quest.map(|quest| Consequence::SetStage(quest, *stage)),
        PerkEffect::Ability(ability) => ability.map(Consequence::AddAbility),
        PerkEffect::Change(change) => Some(Consequence::Begin(change)),
    }
}

fn lost(entry: &PerkEntry) -> Option<Consequence<'_>> {
    match &entry.effect {
        // Quests go on.
        PerkEffect::Quest(..) => None,
        PerkEffect::Ability(ability) => ability.map(Consequence::RemoveAbility),
        PerkEffect::Change(change) => Some(Consequence::End(change)),
    }
}
