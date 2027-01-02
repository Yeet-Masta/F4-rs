//! Which things are in front in the small list.

use std::cmp::{Ordering, Reverse};

use f4_core::name::Name;
use f4_forms::{
    Form, FormId, Forms, Link,
    equipment::{Ammo, WeaponKind},
    item::MiscItem,
    magic::Ingestible,
};

use crate::items::{
    Judge, KnownForms, Object, Thing,
    figures::armor_rating,
    list::{List, Rules, is_listed},
};

/// The most lines that the movie has.
pub(super) const MOST_LINES: usize = 5;

/// Things that come early in the list.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sought {
    /// The stimpak and the super stimpak.
    pub stimpaks: [Option<Link<Ingestible>>; 2],
    /// What opens locks.
    pub lockpick: Option<Link<MiscItem>>,
}

impl Sought {
    /// Looks them up. What a plugin does not say, or says with a form of another type, is missing.
    pub fn find(forms: &Forms) -> Self {
        /// The bobby pin, which the game knows by its number.
        const LOCKPICK: FormId = FormId(0xa);

        let stimpak = |name| {
            let object = forms.default_objects.get(forms.named(Name::new(name))?)?.data.form?;
            forms.get(Link::<Ingestible>::new(object.id)).map(|form| Link::new(form.id))
        };
        Self {
            stimpaks: ["StimpackObject_DO", "SuperStimpackObject_DO"].map(stimpak),
            lockpick: forms.misc_items.get(LOCKPICK).map(|form| Link::new(form.id)),
        }
    }
}

/// How much better something is than what the player uses.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gain {
    /// By damage, or by what armor stops.
    pub strength: f32,
    /// By price, in caps.
    pub price: i32,
}

/// What the player uses, as far as other things are compared with it.
///
/// The weapon in their hands does not count. The original has a place for its damage and its price, but never fills it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Equipped {
    /// Whether the player holds a bow, for which the ammunition counts too.
    pub holds_bow: bool,
    /// The damage and the price of the ammunition.
    pub ammo: Gain,
    /// What is worn.
    pub armor: Vec<Piece>,
}

/// A piece of armor that the player wears.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Piece {
    /// The form.
    pub armor: FormId,
    /// On which parts of the body it is, a bit for each, as in `Armor::body_parts`.
    pub body_parts: u32,
    /// How much it stops in whole points, and its price.
    pub gain: Gain,
}

impl Piece {
    /// A thing as a piece of armor, if it is one.
    pub fn of(thing: &Thing<'_>, judge: &(impl Judge + ?Sized), forms: &Forms) -> Option<Self> {
        let armor = thing.armor(forms)?;
        // Halves go up, also below 0.
        let rating = armor_rating(thing, &armor, judge);
        let whole = rating as i32;
        let strength = whole.saturating_add(i32::from(rating - whole as f32 >= 0.5)) as f32;
        Some(Self {
            armor: armor.form.id,
            body_parts: armor.form.data.body_parts,
            gain: Gain { strength, price: thing.price },
        })
    }
}

/// What decides about the order.
pub struct Shelf<'a, J: ?Sized> {
    /// The player.
    pub judge: &'a J,
    /// All forms.
    pub forms: &'a Forms,
    /// The labels that decide.
    pub known: &'a KnownForms,
    /// What comes early.
    pub sought: &'a Sought,
    /// What the player uses.
    pub equipped: &'a Equipped,
    /// How much damage ammunition does by itself.
    pub ammo_damage: &'a dyn Fn(&Form<Ammo>) -> f32,
    /// Whether the player is in jail.
    pub is_in_jail: bool,
    /// Whether two stacks of one kind look the same.
    pub looks_same: &'a dyn Fn(&Thing<'_>, &Thing<'_>) -> bool,
}

impl<J: Judge + ?Sized> Shelf<'_, J> {
    /// Makes the list of these things anew.
    ///
    /// If there are fewer kinds of things than `sorts_below`, the best ones are in front. Otherwise only the names count.
    pub fn fill(&self, list: &mut List, things: &[Thing<'_>], sorts_below: u32) {
        let kinds = things.chunk_by(|one, next| one.object.id() == next.object.id()).count();
        let is_by_value = kinds < sorts_below as usize;
        let rules = Rules {
            // Menus have a place of their own for caps. This list does not.
            is_shown: &|thing| thing.object.is_money() || is_listed(thing, self.is_in_jail, self.known, self.forms),
            looks_same: &|one, other| (self.looks_same)(one, other),
            compare: &|one, other| self.compare(one, other, is_by_value),
        };
        list.fill(things, &rules);
    }

    /// Which of two things comes first.
    pub fn compare(&self, one: &Thing<'_>, other: &Thing<'_>, is_by_value: bool) -> Ordering {
        let by_value = if is_by_value { self.compare_values(one, other) } else { Ordering::Equal };
        by_value
            .then_with(|| one.name.as_bytes().cmp(other.name.as_bytes()))
            .then_with(|| one.object.id().cmp(&other.object.id()))
    }

    fn compare_values(&self, one: &Thing<'_>, other: &Thing<'_>) -> Ordering {
        // `false` comes before `true`.
        self.is_not(one).cmp(&self.is_not(other)).then_with(|| {
            let [one_gain, other_gain] = [one, other].map(|thing| self.gain(thing));
            let by_strength = match one_gain.strength.partial_cmp(&other_gain.strength) {
                // What is no number comes last.
                None => Ordering::Greater,
                Some(order) => order.reverse(),
            };
            by_strength
                .then_with(|| other_gain.price.cmp(&one_gain.price))
                .then_with(|| Reverse(one.price).cmp(&Reverse(other.price)))
        })
    }

    /// What a thing is not, of all that comes early in the list. The first difference between two things decides.
    fn is_not(&self, thing: &Thing<'_>) -> [bool; 12] {
        let (object, id) = (thing.object, thing.object.id());
        let is_grenade = matches!(object, Object::Weapon(form) if form.data.stats.kind == Some(WeaponKind::Grenade));
        [
            !object.is_underwear(),
            thing.is_needed_by_quest,
            thing.has_label(self.known.featured, self.forms),
            matches!(object, Object::Key(_)),
            matches!(object, Object::Holotape(_)),
            matches!(object, Object::Book(_)),
            object.is_money(),
            matches!(object, Object::Ammo(_)),
            is_grenade,
            self.sought.stimpaks.iter().flatten().any(|stimpak| stimpak.id == id),
            self.sought.lockpick.is_some_and(|lockpick| lockpick.id == id),
            matches!(object, Object::Ingestible(_)),
        ]
        .map(|is| !is)
    }

    /// How much better a thing is than what the player uses.
    pub fn gain(&self, thing: &Thing<'_>) -> Gain {
        /// A little more than nothing, so that what has no strength comes before armor and weapons that are no better.
        const NONE: Gain = Gain { strength: f32::MIN_POSITIVE, price: 0 };

        let ammo = self.equipped.ammo;
        match thing.object {
            Object::Ammo(form) => {
                let strength = (self.ammo_damage)(form) - ammo.strength;
                Gain { strength, price: thing.price.wrapping_sub(ammo.price) }
            }
            Object::Weapon(form) => {
                let damage =
                    thing.weapon(self.forms).map_or(0.0, |weapon| self.judge.damage(&weapon, thing.item.health()));
                let is_bow = form.data.stats.kind == Some(WeaponKind::Bow);
                let strength = match (self.equipped.holds_bow, is_bow) {
                    (true, false) => damage - ammo.strength,
                    (false, true) => damage + ammo.strength,
                    (true, true) | (false, false) => damage,
                };
                Gain { strength, price: thing.price }
            }
            Object::Armor(_) if thing.is_worn() => Gain { strength: 0.0, price: thing.price },
            Object::Armor(_) => Piece::of(thing, self.judge, self.forms).map_or(NONE, |piece| self.instead(&piece)),
            Object::Book(_)
            | Object::Holotape(_)
            | Object::Ingestible(_)
            | Object::Ingredient(_)
            | Object::Key(_)
            | Object::Light(_)
            | Object::Misc(_) => NONE,
        }
    }

    /// How much better a piece of armor is than all that the player has to take off for it.
    fn instead(&self, piece: &Piece) -> Gain {
        let worn = self.equipped.armor.iter().filter(|worn| worn.body_parts & piece.body_parts != 0);
        worn.fold(piece.gain, |gain, worn| Gain {
            strength: gain.strength - worn.gain.strength,
            price: gain.price.wrapping_sub(worn.gain.price),
        })
    }
}

/// The fusion core with the most left, as the button for a frame of power armor takes it.
///
/// `full` is how much is in a new one: `fNewBatteryCapacity`. What was never used is full, and the first full one is as
/// good as any.
pub fn best_core<'a, 'b>(things: &'b [Thing<'a>], known: &KnownForms, full: f32) -> Option<&'b Thing<'a>> {
    let mut best = None;
    let mut most = 0.0;
    for core in known.batteries(things) {
        let left = core.item.health().filter(|left| *left >= 0.0).unwrap_or(full);
        if left > most {
            (best, most) = (Some(core), left);
        }
        if most >= full {
            break;
        }
    }
    best
}
