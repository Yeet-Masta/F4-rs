//! Perks that somebody has, and what they do.
//!
//! A perk has ranks, and each of its entries belongs to one. Going from one rank to another takes back the entries of
//! the old one and begins those of the new one: [`Perks::apply`]. The game does this a moment after the perk was
//! given, when nobody else works with the actor. So everything here that changes a rank gives a [`RankChange`], which
//! the caller applies when it is time.
//!
//! Most entries wait until the game asks perks about a number, at one of 158 [`Place`]s: [`Perks::ask`].

use std::{
    cmp::{Ordering, Reverse},
    collections::BTreeMap,
};

use f4_core::random::Random;
use f4_formats::Result;
use f4_forms::{
    Any, Forms, Link,
    actor_value::ActorValue,
    magic::Spell,
    perk::{Operand, Perk, PerkChange, PerkEffect, PerkEntry, PerkOperation},
};
use f4_save::{Reader, Writer};

use crate::saved::{read_count, write_count};

/// Where in the game perks are asked about something: the [`place`](PerkChange::place) of their entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place(pub u8);

impl Place {
    /// Health that comes back in each second.
    pub const RECOVERED_HEALTH: Self = Self(6);
    /// What radiation is multiplied by to get health that it gives back. 0 if it gives none.
    pub const HEALTH_FROM_RADS: Self = Self(101);
    /// Radiation, where it is worked out how much health it leaves.
    pub const RADS_FOR_HEALTH: Self = Self(106);
    /// Factor for the action points that reloading costs in V.A.T.S.
    pub const RELOAD_COST_IN_VATS: Self = Self(117);
    /// Fatigue, where it is worked out how many action points it leaves.
    pub const FATIGUE_FOR_ACTION_POINTS: Self = Self(156);
    /// What fatigue is multiplied by to get action points that it gives back. 0 if it gives none.
    pub const ACTION_POINTS_FROM_FATIGUE: Self = Self(157);
    /// How many places there are. Entries for others do nothing.
    const COUNT: u8 = 158;
}

/// A perk goes from one rank to another. 0 is no rank.
#[derive(Clone, Copy, Debug, PartialEq)]
#[must_use = "nothing happens until it is applied"]
pub struct RankChange {
    /// The perk.
    pub perk: Link<Perk>,
    /// The rank before.
    pub from: u8,
    /// The rank from now on.
    pub to: u8,
}

/// What entries of a perk do at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PerkResult {
    /// A quest starts, if it does not run yet, and reaches a stage.
    Quest(Link<Any>, u16),
    /// The actor gets an ability.
    Gains(Link<Spell>),
    /// The actor loses an ability.
    Loses(Link<Spell>),
}

/// An entry of a perk, by its place in [`Perk::entries`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct EntryOf {
    perk: Link<Perk>,
    index: usize,
}

/// The perks of one actor.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Perks {
    /// Those in the record of the person, with their ranks.
    recorded: Vec<(Link<Perk>, u8)>,
    /// All others, with their ranks.
    ranks: Vec<(Link<Perk>, u8)>,
    /// Those that were given for good.
    permanent: Vec<Link<Perk>>,
    /// Those that are there as long as something gives them, and how many things do.
    temporary: Vec<(Link<Perk>, u32)>,
    /// The entries that wait to be asked, in their order.
    entries: BTreeMap<Place, Vec<EntryOf>>,
}

impl Perks {
    /// The perks of somebody whose record has these.
    pub fn new(recorded: impl IntoIterator<Item = (Link<Perk>, u8)>) -> Self {
        Self { recorded: recorded.into_iter().collect(), ..Self::default() }
    }

    /// The rank of a perk, or 0. What was given later counts more than the record.
    pub fn rank(&self, perk: Link<Perk>) -> u8 {
        self.ranks.iter().chain(&self.recorded).find(|(link, _)| *link == perk).map_or(0, |&(_, rank)| rank)
    }

    /// Gives a perk for good: at a rank, or at the next one.
    ///
    /// Who gets a perk again at the rank that it has, has its entries twice, as in the original. Scripts ask first
    /// whether somebody has it.
    pub fn add(&mut self, forms: &Forms, perk: Link<Perk>, rank: Option<u8>) -> Option<RankChange> {
        let change = self.raise(forms, perk, rank);
        if !self.permanent.contains(&perk) {
            self.permanent.push(perk);
        }
        change
    }

    /// Gives the first rank of a perk, until [`remove_temporary`](Self::remove_temporary) was called as often.
    pub fn add_temporary(&mut self, forms: &Forms, perk: Link<Perk>) -> Option<RankChange> {
        if let Some((_, count)) = self.temporary.iter_mut().find(|(link, _)| *link == perk) {
            *count += 1;
            return None;
        }
        self.temporary.push((perk, 1));
        if self.permanent.contains(&perk) { None } else { self.raise(forms, perk, Some(1)) }
    }

    /// Takes a perk that was given for good, unless something still gives it for a time. Gives what its entries do
    /// when they end.
    #[must_use = "the actor has to get and lose these abilities, and the quests have to start"]
    pub fn remove(&mut self, forms: &Forms, perk: Link<Perk>) -> Vec<PerkResult> {
        let is_temporary = self.temporary.iter().any(|(link, _)| *link == perk);
        let results = if is_temporary { Vec::new() } else { self.take(forms, perk) };
        if let Some(place) = self.permanent.iter().position(|link| *link == perk) {
            self.permanent.swap_remove(place);
        }
        results
    }

    /// Takes a perk that something gave for a time, if nothing else gives it.
    #[must_use = "the actor has to get and lose these abilities, and the quests have to start"]
    pub fn remove_temporary(&mut self, forms: &Forms, perk: Link<Perk>) -> Vec<PerkResult> {
        let Some(place) = self.temporary.iter().position(|(link, _)| *link == perk) else { return Vec::new() };
        let count = &mut self.temporary[place].1;
        *count = count.saturating_sub(1);
        if *count > 0 {
            return Vec::new();
        }
        self.temporary.swap_remove(place);
        if self.permanent.contains(&perk) { Vec::new() } else { self.take(forms, perk) }
    }

    /// Ends the entries of the old rank and begins those of the new one. Afterwards, values have to be told:
    /// [`ActorValues::forget_for_perks`](crate::values::ActorValues::forget_for_perks).
    #[must_use = "the actor has to get and lose these abilities, and the quests have to start"]
    pub fn apply(&mut self, forms: &Forms, change: RankChange) -> Vec<PerkResult> {
        let mut results = Vec::new();
        for (index, entry) in entries_of(forms, change.perk) {
            let rank = rank_of(entry);
            if rank == u32::from(change.from) {
                results.extend(self.end(EntryOf { perk: change.perk, index }, entry));
            } else if rank == u32::from(change.to) {
                results.extend(self.begin(forms, EntryOf { perk: change.perk, index }, entry));
            }
        }
        results
    }

    /// Forgets all entries and gives what has to be applied so that they are there again, as when somebody comes near
    /// or was loaded.
    pub fn apply_all_again(&mut self) -> Vec<RankChange> {
        self.entries.clear();
        let all = self.recorded.iter().chain(&self.ranks);
        all.map(|&(perk, rank)| RankChange { perk, from: 0, to: rank }).collect()
    }

    /// The entries that are asked at a place, in the order in which they are.
    pub fn at<'f>(&self, forms: &'f Forms, place: Place) -> impl Iterator<Item = &'f PerkChange> {
        let entries = self.entries.get(&place).map_or(&[][..], Vec::as_slice);
        entries.iter().filter_map(move |entry| match &forms.get(entry.perk)?.data.entries.get(entry.index)?.effect {
            PerkEffect::Change(change) => Some(change),
            PerkEffect::Quest(..) | PerkEffect::Ability(_) => None,
        })
    }

    /// What perks make of a number. `holds` says whether the conditions of an entry are met, and `now` what a value of
    /// the actor is.
    pub fn ask(
        &self,
        forms: &Forms,
        place: Place,
        number: f32,
        mut holds: impl FnMut(&PerkChange) -> bool,
        mut now: impl FnMut(Link<ActorValue>) -> f32,
        random: &mut Random,
    ) -> f32 {
        self.at(forms, place).fold(number, |number, entry| {
            if holds(entry) { change_number(entry, number, &mut now, random) } else { number }
        })
    }

    /// Writes ranks, then what was given for good, then what was given for a time. What the record gives is not saved.
    pub fn save(&self, writer: &mut Writer<'_>) {
        write_count(writer, self.ranks.len());
        for (perk, rank) in &self.ranks {
            writer.form(perk.id);
            writer.bytes([*rank]);
        }
        write_count(writer, self.permanent.len());
        for perk in &self.permanent {
            writer.form(perk.id);
        }
        write_count(writer, self.temporary.len());
        for (perk, count) in &self.temporary {
            writer.form(perk.id);
            writer.bytes(count.to_le_bytes());
        }
    }

    /// Reads what [`save`](Self::save) wrote, for somebody whose record has the perks `recorded`. Perks that are in no
    /// plugin anymore are left out. Then [`apply_all_again`](Self::apply_all_again) is needed.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    pub fn load(
        reader: &mut Reader<'_>,
        forms: &Forms,
        recorded: impl IntoIterator<Item = (Link<Perk>, u8)>,
    ) -> Result<Self> {
        let mut perks = Self::new(recorded);
        let is_there = |perk: Link<Perk>| forms.get(perk).is_some();
        for _ in 0..read_count(reader)? {
            perks.ranks.push((Link::new(reader.form()?), reader.read()?));
        }
        for _ in 0..read_count(reader)? {
            perks.permanent.push(Link::new(reader.form()?));
        }
        for _ in 0..read_count(reader)? {
            perks.temporary.push((Link::new(reader.form()?), reader.read()?));
        }
        perks.ranks.retain(|(perk, _)| is_there(*perk));
        perks.permanent.retain(|perk| is_there(*perk));
        perks.temporary.retain(|(perk, _)| is_there(*perk));
        Ok(perks)
    }

    /// Gives a rank of a perk, or the next one, if the perk has that many.
    fn raise(&mut self, forms: &Forms, perk: Link<Perk>, rank: Option<u8>) -> Option<RankChange> {
        let highest = forms.get(perk)?.data.ranks;
        let to = rank.unwrap_or_else(|| self.rank(perk).wrapping_add(1));
        if to > highest {
            return None;
        }
        let other_rank = self.ranks.iter_mut().find(|(link, rank)| *link == perk && *rank != to);
        let from = match other_rank {
            Some((_, rank)) => std::mem::replace(rank, to),
            None => {
                self.ranks.push((perk, to));
                0
            }
        };
        Some(RankChange { perk, from, to })
    }

    /// Ends all entries of a perk, whatever its rank, if it is not from the record alone.
    fn take(&mut self, forms: &Forms, perk: Link<Perk>) -> Vec<PerkResult> {
        let Some(place) = self.ranks.iter().position(|(link, _)| *link == perk) else { return Vec::new() };
        let entries = entries_of(forms, perk);
        let results = entries.filter_map(|(index, entry)| self.end(EntryOf { perk, index }, entry)).collect();
        self.ranks.remove(place);
        results
    }

    fn begin(&mut self, forms: &Forms, this: EntryOf, entry: &PerkEntry) -> Option<PerkResult> {
        match &entry.effect {
            PerkEffect::Quest(quest, stage) => quest.map(|quest| PerkResult::Quest(quest, *stage)),
            PerkEffect::Ability(ability) => ability.map(PerkResult::Gains),
            PerkEffect::Change(change) => {
                if change.place < Place::COUNT {
                    let entries = self.entries.entry(Place(change.place)).or_default();
                    let place =
                        place_among(entries, |other| entry_of(forms, other).map(asked_by).cmp(&Some(asked_by(entry))));
                    entries.insert(place, this);
                }
                None
            }
        }
    }

    fn end(&mut self, this: EntryOf, entry: &PerkEntry) -> Option<PerkResult> {
        match &entry.effect {
            // A quest does not go back.
            PerkEffect::Quest(..) => None,
            PerkEffect::Ability(ability) => ability.map(PerkResult::Loses),
            PerkEffect::Change(change) => {
                let entries = self.entries.get_mut(&Place(change.place))?;
                let place = entries.iter().position(|other| *other == this)?;
                entries.remove(place);
                None
            }
        }
    }
}

fn entries_of(forms: &Forms, perk: Link<Perk>) -> impl Iterator<Item = (usize, &PerkEntry)> {
    forms.get(perk).into_iter().flat_map(|form| form.data.entries.iter().enumerate())
}

/// What the entries of a place are sorted by.
fn asked_by(entry: &PerkEntry) -> (Reverse<u8>, u8) {
    (Reverse(entry.priority), entry.rank)
}

/// Where a new entry goes, if `compare` says how those that are there stand to it.
///
/// Among equal ones it goes before the first that halving the list comes upon, which need not be the first of them. As
/// some entries add and others multiply, this order can be seen in the numbers.
fn place_among(entries: &[EntryOf], compare: impl Fn(EntryOf) -> Ordering) -> usize {
    let (mut from, mut to) = (0, entries.len());
    while from < to {
        let middle = from + (to - from - 1) / 2;
        match compare(entries[middle]) {
            Ordering::Less => from = middle + 1,
            Ordering::Equal => return middle,
            Ordering::Greater => to = middle,
        }
    }
    from
}

fn entry_of(forms: &Forms, entry: EntryOf) -> Option<&PerkEntry> {
    forms.get(entry.perk)?.data.entries.get(entry.index)
}

/// The rank that an entry belongs to, counted from 1. Records count from 0.
fn rank_of(entry: &PerkEntry) -> u32 {
    u32::from(entry.rank) + 1
}

/// What an entry makes of a number. Entries that do something else, such as adding items, leave it as it is, and so do
/// those whose operand does not fit what they do.
pub fn change_number(
    entry: &PerkChange,
    number: f32,
    mut now: impl FnMut(Link<ActorValue>) -> f32,
    random: &mut Random,
) -> f32 {
    use PerkOperation as Do;

    match (entry.operation, &entry.operand) {
        (Some(Do::Set), Some(Operand::Number(new))) => *new,
        (Some(Do::Add), Some(Operand::Number(bonus))) => number + bonus,
        (Some(Do::Multiply), Some(Operand::Number(factor))) => factor * number,
        (Some(Do::AddRange), Some(Operand::Range(from, to))) => random.between(*from, *to) + number,
        (Some(Do::AddActorValueTimes), Some(Operand::ActorValue(Some(value), factor))) => now(*value) * factor + number,
        (Some(Do::SetToActorValueTimes), Some(Operand::ActorValue(Some(value), factor))) => now(*value) * factor,
        (Some(Do::MultiplyByActorValueTimes), Some(Operand::ActorValue(Some(value), factor))) => {
            now(*value) * factor * number
        }
        (Some(Do::MultiplyByOnePlusActorValueTimes), Some(Operand::ActorValue(Some(value), factor))) => {
            (now(*value) * factor + 1.0) * number
        }
        (Some(Do::MakePositive), None) => number.abs(),
        (Some(Do::MakeNegative), None) => -number.abs(),
        _ => number,
    }
}

#[cfg(test)]
mod tests {
    use f4_core::random::Random;
    use f4_forms::{
        FormId, Link,
        perk::{Operand, PerkChange, PerkOperation},
    };

    use super::{EntryOf, change_number, place_among};

    #[test]
    fn a_new_entry_goes_before_the_equal_one_that_is_found_first() {
        // The entries stand for the numbers in `all`, in which a 5 is to be placed.
        let place = |all: &[u8]| {
            let entries: Vec<_> = (0..all.len()).map(|index| EntryOf { perk: Link::new(FormId(1)), index }).collect();
            place_among(&entries, |entry| all[entry.index].cmp(&5))
        };
        assert_eq!([place(&[]), place(&[1, 2]), place(&[6, 7]), place(&[1, 2, 6])], [0, 2, 0, 2]);
        assert_eq!([place(&[5]), place(&[5, 5]), place(&[5, 5, 5]), place(&[5, 5, 5, 5, 5])], [0, 0, 1, 2]);
        assert_eq!(place(&[1, 5, 5, 5]), 1);
    }

    #[test]
    fn entries_change_numbers() {
        let change = |operation, operand| {
            let entry = PerkChange { place: 0, operation: Some(operation), conditions: Vec::new(), operand, id: 0 };
            change_number(&entry, -8.0, |_| 3.0, &mut Random::new(1))
        };
        let value = || Some(Operand::ActorValue(Some(Link::new(FormId(0x2c2))), 0.5));
        assert_eq!(change(PerkOperation::Set, Some(Operand::Number(2.0))), 2.0);
        assert_eq!(change(PerkOperation::Add, Some(Operand::Number(2.0))), -6.0);
        assert_eq!(change(PerkOperation::AddActorValueTimes, value()), -6.5);
        assert_eq!(change(PerkOperation::MultiplyByOnePlusActorValueTimes, value()), -20.0);
        assert_eq!(change(PerkOperation::MakePositive, None), 8.0);
        // Nothing to multiply by, so it does nothing.
        assert_eq!(change(PerkOperation::Multiply, None), -8.0);
    }
}
