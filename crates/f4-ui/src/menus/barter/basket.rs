//! What the player wants to buy and sell, and has not agreed to yet.

use std::cmp::Ordering;

use f4_forms::FormId;

use super::Deed;
use crate::{
    items::{
        Thing,
        list::{Entry, place_for},
    },
    menus::container::Side,
};

/// Things of one kind that somebody has and the other one would get.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// Who has them until the player agrees.
    pub owner: Side,
    /// Their form.
    pub object: FormId,
    /// How many of each stack, by its place among those of the form. None is 0.
    pub stacks: Vec<(u16, u32)>,
    /// What the player pays for all of them, or gets if that is negative.
    caps: i32,
}

impl Chosen {
    /// How many there are of a stack.
    pub fn of_stack(&self, stack: u16) -> u32 {
        self.stacks.iter().find(|(other, _)| *other == stack).map_or(0, |(_, count)| *count)
    }

    fn set(&mut self, stack: u16, count: u32) {
        self.stacks.retain(|(other, _)| *other != stack);
        if count > 0 {
            self.stacks.push((stack, count));
        }
    }
}

/// Whether things go into the basket or out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// The player wants them to change hands.
    In,
    /// They stay with their owner after all.
    Out,
}

/// All that would change hands.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Basket {
    chosen: Vec<Chosen>,
    /// What the player would sell and buy, as entries of the lists of who would get it. They are in the order of
    /// [`Side`], by who has them now.
    entries: [Vec<Entry>; 2],
}

impl Basket {
    /// Whether nothing would change hands.
    pub fn is_empty(&self) -> bool {
        self.chosen.is_empty()
    }

    /// The things, in the order in which the player chose them.
    pub fn chosen(&self) -> &[Chosen] {
        &self.chosen
    }

    /// The entries of what somebody has and the other one would get.
    pub fn entries(&self, owner: Side) -> &[Entry] {
        &self.entries[owner as usize]
    }

    /// How many caps the player would pay. It is negative if they would get some.
    pub fn owed(&self) -> i32 {
        self.chosen.iter().fold(0, |sum, chosen| sum.wrapping_add(chosen.caps))
    }

    /// Whether a merchant with so many caps can pay all that the player would get.
    pub fn can_be_paid(&self, caps: u32) -> bool {
        i64::from(caps) >= -i64::from(self.owed())
    }

    fn find(&self, owner: Side, object: FormId) -> Option<&Chosen> {
        self.chosen.iter().find(|chosen| chosen.owner == owner && chosen.object == object)
    }

    /// Whether something of a kind would change hands.
    pub fn has(&self, owner: Side, object: FormId) -> bool {
        self.find(owner, object).is_some()
    }

    /// How many things of an entry would change hands.
    pub fn count(&self, owner: Side, entry: &Entry) -> u32 {
        self.find(owner, entry.object)
            .map_or(0, |chosen| entry.stacks.iter().map(|stack| chosen.of_stack(*stack)).sum())
    }

    /// Puts up to `amount` things of an entry in or takes them out, and says whether [`Self::entries`] changed.
    ///
    /// `things` are all that the owner has, with the prices at which they change hands. `looks_same` and `compare` are as
    /// for the list of the owner.
    pub fn change<'a>(
        &mut self,
        way: Way,
        (owner, entry): (Side, &Entry),
        amount: u32,
        things: &[Thing<'a>],
        looks_same: impl Fn(&Thing<'a>, &Thing<'a>) -> bool,
        compare: impl Fn(&Thing<'a>, &Thing<'a>) -> Ordering,
    ) -> bool {
        let object = entry.object;
        let is_same = |chosen: &Chosen| chosen.owner == owner && chosen.object == object;
        let place = self.chosen.iter().position(is_same);
        let mut chosen = match place {
            Some(place) => self.chosen[place].clone(),
            None => Chosen { owner, object, stacks: Vec::new(), caps: 0 },
        };
        let entries = &mut self.entries[owner as usize];
        let (mut rest, mut is_changed) = (amount, false);
        for thing in entry.things(things) {
            if rest == 0 {
                break;
            }
            let before = chosen.of_stack(thing.stack);
            let moved = match way {
                Way::In => thing.count.saturating_sub(before).min(rest),
                Way::Out => before.min(rest),
            };
            rest -= moved;
            let now = match way {
                Way::In => before + moved,
                Way::Out => before - moved,
            };
            chosen.set(thing.stack, now);
            // Who buys pays when something goes in, and who sells pays when it goes out again.
            let caps = thing.price.wrapping_mul(moved.cast_signed());
            chosen.caps = match (owner, way) {
                (Side::Container, Way::In) | (Side::Player, Way::Out) => chosen.caps.wrapping_add(caps),
                (Side::Container, Way::Out) | (Side::Player, Way::In) => chosen.caps.wrapping_sub(caps),
            };
            is_changed |=
                if now > 0 { add(entries, thing, things, &looks_same, &compare) } else { remove(entries, thing) };
        }
        match place {
            _ if chosen.stacks.is_empty() => self.chosen.retain(|chosen| !is_same(chosen)),
            Some(place) => self.chosen[place] = chosen,
            None => self.chosen.push(chosen),
        }
        is_changed
    }

    /// Takes all things of somebody out, and says whether there were any.
    pub fn give_up(&mut self, owner: Side) -> bool {
        self.chosen.retain(|chosen| chosen.owner != owner);
        !std::mem::take(&mut self.entries[owner as usize]).is_empty()
    }

    /// What happens when the player agrees, where `offered` is all that the merchant has.
    ///
    /// A merchant who does not have enough caps gives all that they have.
    pub fn deeds(self, offered: &[Thing<'_>]) -> Vec<Deed> {
        let owed = self.owed();
        let change_hands = |Chosen { owner, object, stacks, .. }| match owner {
            Side::Player => Deed::Sell { object, stacks },
            Side::Container => Deed::Buy { object, stacks },
        };
        let mut deeds: Vec<_> = self.chosen.into_iter().map(change_hands).collect();
        if owed > 0 {
            deeds.push(Deed::Pay(owed.unsigned_abs()));
        } else {
            let mut rest = owed.unsigned_abs();
            for purse in offered.iter().filter(|thing| thing.object.is_money()) {
                let caps = purse.count.min(rest);
                if caps > 0 {
                    deeds.push(Deed::Receive { stack: purse.stack, caps });
                }
                rest -= caps;
            }
        }
        deeds
    }
}

/// Adds a stack to the entries, and says that they changed.
fn add<'a>(
    entries: &mut Vec<Entry>,
    thing: &Thing<'a>,
    things: &[Thing<'a>],
    looks_same: impl Fn(&Thing<'a>, &Thing<'a>) -> bool,
    compare: impl Fn(&Thing<'a>, &Thing<'a>) -> Ordering,
) -> bool {
    let object = thing.object.id();
    let mut is_found = false;
    for entry in entries.iter_mut().filter(|entry| entry.object == object) {
        if entry.first(things).is_some_and(|first| looks_same(first, thing)) {
            is_found = true;
            if let Err(place) = entry.stacks.binary_search(&thing.stack) {
                entry.stacks.insert(place, thing.stack);
            }
        }
    }
    if !is_found {
        let place = place_for(entries, |old| old.first(things).map_or(Ordering::Greater, |old| compare(thing, old)));
        entries.insert(place, Entry { object, stacks: vec![thing.stack] });
    }
    true
}

/// Takes a stack out of the entries, and says whether it was there.
fn remove(entries: &mut Vec<Entry>, thing: &Thing<'_>) -> bool {
    let mut is_found = false;
    for entry in entries.iter_mut().filter(|entry| entry.object == thing.object.id()) {
        let before = entry.stacks.len();
        entry.stacks.retain(|stack| *stack != thing.stack);
        is_found |= entry.stacks.len() < before;
    }
    entries.retain(|entry| !entry.stacks.is_empty());
    is_found
}
