//! What a list shows of an entry, besides its card.

use bitflags::bitflags;
use f4_forms::{FormId, Forms, combat::EquipSlot};

use super::{
    Judge, KnownForms, Object, Thing, Worn,
    card::{create, is_thrown, overlaps, worn_like},
    figures::Figures,
    list::Entry,
};
use crate::movie::{Movie, Object as MovieObject, Value};

/// What a list shows of an entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    /// The name.
    pub name: String,
    /// How many things there are.
    pub count: u32,
    /// Where it is worn.
    pub wearing: Wearing,
    /// On which pages of the list it is.
    pub pages: Pages,
    /// Whether it is a favorite of the player.
    pub is_favorite: bool,
    /// Whether it has a legendary part.
    pub is_legendary: bool,
    /// Whether the player looks for it, or for something that it is made of.
    pub is_tagged: bool,
    /// Whether it is better than what the player wears.
    pub is_better: bool,
}

/// How somebody wears or holds a thing, with the numbers that movies have for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wearing {
    /// Not at all.
    #[default]
    No,
    /// It is worn.
    Worn,
    /// It is held in the left hand.
    LeftHand,
    /// It is held in the right hand.
    RightHand,
    /// It is held with both hands.
    BothHands,
    /// It was taken off only for now.
    WillWearAgain,
}

impl Wearing {
    /// How a stack is worn.
    pub fn of(thing: &Thing<'_>, forms: &Forms) -> Self {
        if thing.is_worn_again {
            return Self::WillWearAgain;
        }
        if !thing.is_worn() {
            return Self::No;
        }
        let Some(weapon) = thing.weapon(forms) else { return Self::Worn };
        if thing.worn.bits().count_ones() > 1 {
            Self::BothHands
        } else if !thing.worn.contains(Worn::FIRST) {
            Self::LeftHand
        } else {
            match weapon.slot.and_then(|slot| forms.get(slot)) {
                Some(slot) if takes_both_hands(&slot.data) => Self::BothHands,
                Some(_) => Self::RightHand,
                None => Self::No,
            }
        }
    }

    /// Whether it is in use right now.
    pub fn is_in_use(self) -> bool {
        match self {
            Self::No | Self::WillWearAgain => false,
            Self::Worn | Self::LeftHand | Self::RightHand | Self::BothHands => true,
        }
    }
}

fn takes_both_hands(slot: &EquipSlot) -> bool {
    slot.uses_all_parents && slot.parents.len() > 1
}

bitflags! {
    /// The pages of a list, with the bits that movies have for them.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Pages: u32 {
        /// Favorites.
        const FAVORITES = 1;
        /// Weapons.
        const WEAPONS = 1 << 1;
        /// Clothes and armor.
        const APPAREL = 1 << 2;
        /// Food, drinks and drugs.
        const AID = 1 << 3;
        /// Books, which are also [`Self::MISC`].
        const BOOKS = 1 << 7;
        /// All that has no other page.
        const MISC = 1 << 9;
        /// Things that are made of components.
        const JUNK = 1 << 10;
        /// Loose parts of weapons and armor.
        const MODS = 1 << 11;
        /// Ammunition.
        const AMMO = 1 << 12;
        /// Notes and tapes, which are also [`Self::MISC`].
        const NOTES = 1 << 13;
    }
}

impl Pages {
    /// The pages on which a list shows a stack.
    pub fn of(thing: &Thing<'_>) -> Self {
        /// The flag of the record of a loose part.
        const IS_LOOSE_PART: u32 = 1 << 7;

        let pages = match thing.object {
            Object::Weapon(_) => Self::WEAPONS,
            Object::Armor(_) => Self::APPAREL,
            Object::Ammo(_) => Self::AMMO,
            Object::Ingestible(_) | Object::Ingredient(_) => Self::AID,
            Object::Holotape(_) => Self::MISC | Self::NOTES,
            Object::Book(_) => Self::MISC | Self::BOOKS,
            Object::Misc(form) if form.flags & IS_LOOSE_PART != 0 => Self::MODS,
            // One should not take what a quest needs apart.
            Object::Misc(form) if !thing.is_needed_by_quest && !form.data.components.is_empty() => Self::JUNK,
            Object::Misc(_) | Object::Key(_) | Object::Light(_) => Self::MISC,
        };
        if thing.is_favorite() { pages | Self::FAVORITES } else { pages }
    }
}

/// What decides about what is [`Shown`].
pub struct Viewer<'a, J: ?Sized> {
    /// The player.
    pub judge: &'a J,
    /// All forms.
    pub forms: &'a Forms,
    /// Those that decide about lists.
    pub known: &'a KnownForms,
    /// What the player has.
    pub own: &'a [Thing<'a>],
    /// `sInventoryPlayerMoneySingularList`, the name of a single cap.
    pub one_cap: &'a str,
    /// Whether the player looks for a thing, or for something that it is made of.
    pub is_tagged: &'a dyn Fn(FormId) -> bool,
}

impl<'a, J: Judge + ?Sized> Viewer<'a, J> {
    /// What a list shows of an entry, where `things` are all in that list. Nothing if it is not there any more.
    pub fn show(&self, entry: &Entry, things: &[Thing<'a>]) -> Option<Shown> {
        let first = entry.first(things)?;
        let count = entry.count(things);
        let name = if first.object.is_money() && count == 1 { self.one_cap } else { &first.name };
        Some(Shown {
            name: name.to_owned(),
            count,
            wearing: Wearing::of(first, self.forms),
            pages: Pages::of(first),
            is_favorite: first.is_favorite(),
            is_legendary: first.legendary_part(self.forms).is_some(),
            is_tagged: (self.is_tagged)(entry.object),
            is_better: !self.is_for_others(first) && self.is_better(first),
        })
    }

    fn is_for_others(&self, thing: &Thing<'_>) -> bool {
        thing.has_label(self.known.not_for_player, self.forms)
    }

    /// Whether a weapon does more damage in the same time than the one that the player holds, or armor stops more than
    /// what is worn in its place.
    pub fn is_better(&self, thing: &Thing<'a>) -> bool {
        let (judge, forms) = (self.judge, self.forms);
        let mut worn = worn_like(thing.object, self.own);
        let more = match thing.object {
            Object::Weapon(_) => {
                let is_thrown = is_thrown(thing.object);
                let other = worn.filter(|other| is_thrown == self::is_thrown(other.object)).last();
                let per_second = |thing: &Thing<'a>| {
                    let rate = thing.weapon(forms).map_or(1.0, |weapon| judge.rate(&weapon));
                    (Figures::damage(thing, judge, forms), rate)
                };
                let (new, new_rate) = per_second(thing);
                let (old, old_rate) = other.map_or((Figures::default(), 1.0), per_second);
                new.iter()
                    .zip(old.iter())
                    .fold(0.0, |sum, ((_, new), (_, old))| sum + (new_rate * new - old * old_rate))
            }
            Object::Armor(_) => {
                let is_power_armor = self.known.power_armor.is_some_and(|label| thing.object.labels().contains(&label));
                if is_power_armor != judge.is_in_power_armor() {
                    return false;
                }
                let mut old = Figures::default();
                worn.by_ref()
                    .filter(|other| overlaps(thing.object, other.object))
                    .for_each(|other| old.add_resistance(other, judge, forms));
                let new = Figures::resistance(thing, judge, forms);
                new.iter().zip(old.iter()).fold(0.0, |sum, ((_, new), (_, old))| sum + (new - old))
            }
            _ => return false,
        };
        more > 0.0
    }
}

impl Shown {
    /// Gives it to the entry of a movie's list.
    pub fn show(&self, movie: &mut dyn Movie, entry: &MovieObject) {
        let members = [
            ("text", Value::Text(self.name.as_str().into())),
            ("count", Value::Unsigned(self.count)),
            ("equipState", Value::Unsigned(self.wearing as u32)),
            ("filterFlag", Value::Integer(self.pages.bits() as i32)),
            ("favorite", Value::Bool(self.is_favorite)),
            ("isLegendary", Value::Bool(self.is_legendary)),
            ("taggedForSearch", Value::Bool(self.is_tagged)),
            ("isBetterThanEquippedItem", Value::Bool(self.is_better)),
        ];
        for (name, value) in members {
            movie.set_member(entry, name, value);
        }
    }

    /// Makes a new entry for a movie's list with it.
    pub fn create(&self, movie: &mut dyn Movie) -> Value {
        let created = create(movie, []);
        if let Value::Object(entry) = &created {
            self.show(movie, entry);
        }
        created
    }
}
