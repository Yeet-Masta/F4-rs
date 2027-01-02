//! Which of two things comes first in a list.

use std::cmp::Ordering;

use f4_forms::{Forms, instance::MadeWeapon};

use super::{Judge, Thing, figures::Figures, shown::Pages};

/// What the player sorts a list by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortBy {
    /// The name.
    #[default]
    Name,
    /// Damage, or for armor what it stops, the most first.
    Damage,
    /// How fast weapons shoot, the slowest first.
    Rate,
    /// How far weapons shoot, the shortest first.
    Range,
    /// How exactly weapons shoot, the worst first.
    Accuracy,
    /// The price, the highest first.
    Price,
    /// The weight, the heaviest first.
    Weight,
}

impl SortBy {
    /// In the order in which the button goes through them, and by which movies number them.
    const ALL: [Self; 7] =
        [Self::Name, Self::Damage, Self::Rate, Self::Range, Self::Accuracy, Self::Price, Self::Weight];

    /// What is on the button, as a key for translations.
    pub fn label(self) -> &'static str {
        match self {
            Self::Name => "$SORT",
            Self::Damage => "$SORT_DMG",
            Self::Rate => "$SORT_ROF",
            Self::Range => "$SORT_RNG",
            Self::Accuracy => "$SORT_ACC",
            Self::Price => "$SORT_VAL",
            Self::Weight => "$SORT_WT",
        }
    }

    /// The next one that says something about the things on these pages.
    #[must_use]
    pub fn next(self, pages: Pages) -> Self {
        let others = Self::ALL.into_iter().cycle().skip(self as usize + 1).take(Self::ALL.len());
        others.into_iter().find(|next| next.pages().intersects(pages)).unwrap_or(self)
    }

    /// The pages on which the button offers it. Range is on none.
    fn pages(self) -> Pages {
        match self {
            Self::Name | Self::Price | Self::Weight => Pages::from_bits_retain(!0),
            Self::Damage => Pages::WEAPONS | Pages::APPAREL,
            Self::Rate | Self::Accuracy => Pages::WEAPONS,
            Self::Range => Pages::empty(),
        }
    }

    /// Which of two things comes first.
    ///
    /// Where they are the same by this, the name decides, then the number of things, the form, the price, the weight and
    /// at last the health.
    pub fn compare(self, one: &Thing<'_>, other: &Thing<'_>, judge: &(impl Judge + ?Sized), forms: &Forms) -> Ordering {
        let order = match self {
            Self::Name => Ordering::Equal,
            Self::Damage => {
                // Only weapons do damage, and only armor stops some.
                let strength = |thing: &Thing<'_>| {
                    let [damage, resistance] = [Figures::damage, Figures::resistance].map(|of| of(thing, judge, forms));
                    damage.total() + resistance.total()
                };
                compare(strength(other), strength(one))
            }
            Self::Rate => compare_weapons(one, other, forms, |weapon| judge.rate(weapon)),
            Self::Range => compare_weapons(one, other, forms, |weapon| judge.range(weapon)),
            Self::Accuracy => compare_weapons(one, other, forms, |weapon| judge.accuracy(weapon)),
            Self::Price => other.price.cmp(&one.price),
            Self::Weight => compare(other.load, one.load),
        };
        order
            .then_with(|| compare_names(&one.name, &other.name))
            .then_with(|| other.count.cmp(&one.count))
            .then_with(|| one.object.id().cmp(&other.object.id()))
            .then_with(|| other.price.cmp(&one.price))
            .then_with(|| compare(other.load, one.load))
            .then_with(|| compare_health(one, other, forms))
    }
}

/// Numbers that are none compare the same as all others, as in the original.
fn compare(one: f32, other: f32) -> Ordering {
    one.partial_cmp(&other).unwrap_or(Ordering::Equal)
}

/// Compares weapons by a number, the lowest first. Other things come behind them.
fn compare_weapons(
    one: &Thing<'_>,
    other: &Thing<'_>,
    forms: &Forms,
    number: impl Fn(&MadeWeapon<'_>) -> f32,
) -> Ordering {
    match (one.weapon(forms), other.weapon(forms)) {
        (Some(one), Some(other)) => compare(number(&one), number(&other)),
        (one, other) => other.is_some().cmp(&one.is_some()),
    }
}

/// Compares names by the numbers of their letters, so that capital letters come first. Very long ones count only in part.
fn compare_names(one: &str, other: &str) -> Ordering {
    const LONGEST: usize = 260;
    let start = |name: &str| name.len().min(LONGEST);
    one.as_bytes()[..start(one)].cmp(&other.as_bytes()[..start(other)])
}

/// Compares how much health two pieces of armor with parts have when they are new, the most first. Nothing else has any
/// for a list.
fn compare_health(one: &Thing<'_>, other: &Thing<'_>, forms: &Forms) -> Ordering {
    let health = |thing: &Thing<'_>| thing.assembly.and_then(|_| thing.armor(forms)).map(|armor| armor.health);
    match (health(one), health(other)) {
        (Some(one), Some(other)) => other.cmp(&one),
        _ => Ordering::Equal,
    }
}
