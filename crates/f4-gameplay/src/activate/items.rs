//! What can be taken: items that lie there, lamps that one can carry, books, and what grows on plants.

use f4_formats::plugin::Tag;
use f4_forms::{Any, Link, item::Book, light::Light, sound::Sound};
use f4_save::ObjectChanges;
use f4_world::{Reference, ReferenceKey};

use super::{Activation, Request, Surroundings, Task};

/// The kinds of things that people can have with them.
pub(super) const CAN_BE_TAKEN: [Tag; 10] = [
    Tag(*b"ALCH"),
    Tag(*b"AMMO"),
    Tag(*b"ARMO"),
    Tag(*b"BOOK"),
    Tag(*b"INGR"),
    Tag(*b"KEYM"),
    Tag(*b"LIGH"),
    Tag(*b"MISC"),
    Tag(*b"NOTE"),
    Tag(*b"WEAP"),
];

/// The flag of a lamp that one can carry.
const CAN_BE_CARRIED: u32 = 1 << 1;
/// The flag of a plant from which somebody has taken everything.
const IS_HARVESTED: u32 = 1 << 13;

/// The number of a few things, when perks make a number with a fraction of it.
fn whole(count: f32) -> u16 {
    const TOO_LARGE: f32 = 2_147_483_648.0;
    let whole = if count.abs() < TOO_LARGE { count as i32 } else { i32::MIN };
    let has_half = count - whole as f32 >= 0.5;
    // The original keeps the lower half of the number.
    (whole + i32::from(has_half)) as u16
}

impl<S: Surroundings> Activation<'_, S> {
    pub(super) fn take(&mut self, task: &Task) -> bool {
        let &Task { thing, actor: Some(who), count, .. } = task else { return false };
        self.requests.push(Request::Take { who, thing, count });
        true
    }

    pub(super) fn use_light(&mut self, light: &Light, task: &Task) -> bool {
        self.requests.push(Request::Swing { thing: task.thing, by: task.by });
        light.flags & CAN_BE_CARRIED != 0 && self.take(task)
    }

    pub(super) fn use_book(&mut self, book: &Book, task: &Task) -> bool {
        let thing = task.thing;
        let has_label = self.labels.is_featured.is_some_and(|label| self.surroundings.has_keyword(thing, label));
        let is_featured = has_label && self.surroundings.will_be_featured(thing);
        if task.is_player && !is_featured && book.flags & Book::TEACHES_SPELL == 0 {
            self.requests.push(Request::Read { book: thing });
            return true;
        }
        if book.flags & Book::CANNOT_BE_TAKEN != 0 {
            return false;
        }
        self.take(task);
        true
    }

    pub(super) fn take_note(&mut self, task: &Task) -> bool {
        if task.is_player {
            self.requests.push(Request::TakeNote { note: task.thing });
        }
        task.is_player
    }

    /// Takes what grows on a plant.
    pub(super) fn harvest(&mut self, product: Option<Link<Any>>, own: Option<Link<Sound>>, task: &Task) -> bool {
        let &Task { thing, actor: Some(who), is_player, .. } = task else { return false };
        let Some(product) = product.filter(|_| !self.is_harvested(thing)) else { return false };
        let for_player = is_player || self.player.commanded == Some(who);
        if is_player {
            self.requests.push(Request::LookAgain);
        }
        if for_player {
            self.requests.push(Request::Harvested { who, plant: thing, product });
        }
        let count = whole(self.surroundings.harvest_count(who, product));
        let is_list = self.forms.leveled_items.get(product.id).is_some();
        // Of what is drawn from a list, companions steal nothing.
        let can_steal = if is_list { is_player } else { for_player };
        let is_theft =
            can_steal && !self.surroundings.may_use(self.player.key, thing, false) && !self.is_allowed(thing);
        self.requests.push(Request::Give { who, item: product, count, stolen_from: is_theft.then_some(thing) });
        if is_player {
            self.requests.push(Request::HarvestSound { own, product });
        }
        if let Some(plant) = self.references.get_mut(thing) {
            plant.flags |= IS_HARVESTED;
            plant.note_change(ObjectChanges::EMPTY);
        }
        self.requests.push(Request::Redraw { thing });
        true
    }

    /// Whether somebody has taken everything from a plant.
    pub(super) fn is_harvested(&self, plant: ReferenceKey) -> bool {
        self.references.get(plant).map(|plant: &Reference| plant.flags).is_some_and(|flags| flags & IS_HARVESTED != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::whole;

    #[test]
    fn half_a_fruit_counts_as_one() {
        assert_eq!([1.0, 1.49, 1.5, 2.0, 2.5].map(whole), [1, 1, 2, 2, 3]);
    }

    /// No perk gives so many, but a mod can.
    #[test]
    fn absurd_numbers_are_as_on_the_original() {
        assert_eq!([65_536.0, 3e9, -3e9, f32::NAN].map(whole), [0, 1, 0, 0]);
    }
}
