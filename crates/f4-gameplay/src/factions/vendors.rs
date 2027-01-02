//! Who sells things for which faction, when and where, and what they trade.

use std::{borrow::Cow, collections::HashMap};

use f4_formats::plugin::Tag;
use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    condition::Conditions,
    faction::{Faction, Vendor},
    item::{Key, MiscItem},
    location::{self, Location},
    package::{PackagePlace, PlaceChoice},
};

use crate::inventory::{filling::Refilling, worth::Carried};

/// Something that is bought or sold.
#[derive(Clone, Debug)]
pub struct Ware<'a> {
    /// What kind of form it is.
    pub tag: Tag,
    /// Its keywords. Nothing if its kind cannot have any.
    pub keywords: Option<Cow<'a, [Link<Any>]>>,
    /// The keyword that all things of its kind have. If there is one, no other keyword counts, as in the original.
    pub keyword_of_kind: Option<Link<Any>>,
    /// What it can be taken apart into. Only for a [`MiscItem`].
    pub components: Cow<'a, [Link<Any>]>,
}

impl Ware<'_> {
    /// Something by the number of its form, if it can be carried.
    pub fn find(object: FormId, forms: &Forms) -> Option<Self> {
        let carried = Carried::find(forms, object)?;
        // Only holotapes cannot have keywords.
        let can_have_keywords = !matches!(carried, Carried::Holotape(_));
        let labels = carried.labels(None, forms);
        let components = match carried {
            Carried::Misc(junk) => junk.data.components.iter().map(|(part, _)| Link::new(part.id)).collect(),
            _ => Vec::new(),
        };
        Some(Self {
            tag: forms.type_of(object)?,
            keywords: can_have_keywords.then(|| labels.iter().map(|label| Link::new(label.id)).collect()),
            keyword_of_kind: None,
            components: components.into(),
        })
    }
}

/// How somebody wants to trade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trade {
    /// The vendor sells, or takes whatever the other one has.
    Any,
    /// The vendor buys something that is not stolen.
    BuysOwned,
    /// The vendor buys something stolen.
    BuysStolen,
}

/// Whether the members of a faction sell at this hour. The hours themselves do not count, only what is between them.
/// [`sells_now`] also asks for the rest.
pub fn is_open(faction: &Faction, hour: f32) -> bool {
    let [start, end] = faction.vendor.hours.map(f32::from);
    faction.flags & Faction::VENDOR != 0 && hour > start && hour < end
}

/// Whether somebody of a faction sells now: if they are at work, and if its conditions hold and they are at its place.
///
/// The place comes with its own radius, which is not that of the [`Location`].
pub fn sells_now(
    faction: &Faction,
    hour: f32,
    holds: impl FnOnce(&Conditions) -> bool,
    is_at: impl FnOnce(&PackagePlace, u32) -> bool,
) -> bool {
    let vendor = &faction.vendor;
    is_open(faction, hour)
        && holds(&vendor.conditions)
        && vendor.location.as_ref().is_none_or(|location| is_at(&place(location), vendor.radius))
}

/// The place where a faction sells, as [`Finder::is_person_at`](f4_ai::packages::places::Finder::is_person_at) takes it.
fn place(location: &Location) -> PackagePlace {
    use location::Place;
    let at = match location.place {
        Place::Reference(reference) => PlaceChoice::Reference(reference),
        Place::Cell(cell) => PlaceChoice::Cell(cell),
        Place::Current => PlaceChoice::Here,
        Place::Editor => PlaceChoice::Start,
        Place::EditorCell => PlaceChoice::StartCell,
        Place::Linked(label) => PlaceChoice::Linked(label.map(|label| Link::new(label.id))),
        Place::Itself => PlaceChoice::Myself,
        // Nobody is ever at any of these, as far as factions go.
        _ => PlaceChoice::Nowhere,
    };
    PackagePlace { at, radius: location.radius, place_in_collection: location.collection_index }
}

/// For which faction somebody sells. Most people belong to several, and this changes with the hour and the place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Selling {
    faction: Option<Link<Faction>>,
    /// Seconds of play when all factions were asked last.
    asked: Option<f32>,
}

impl Selling {
    /// The faction that was found last.
    pub fn faction(&self) -> Option<Link<Faction>> {
        self.faction
    }

    /// Looks for the faction again and gives it: the first one of theirs for which they sell now.
    ///
    /// For some time after all were asked, nothing changes, also if the shop has closed.
    pub fn update<'f>(
        &mut self,
        now: f32,
        factions: &[Link<Faction>],
        forms: &'f Forms,
        sells_now: impl Fn(&'f Form<Faction>) -> bool,
    ) -> Option<&'f Form<Faction>> {
        /// Seconds of play.
        const PAUSE: f32 = 20.0;

        let find = |faction: Link<Faction>| forms.get(faction);
        let is_recent = self.asked.is_some_and(|asked| now - asked < PAUSE);
        if !is_recent && !self.faction.and_then(find).is_some_and(&sells_now) {
            self.asked = Some(now);
            self.faction = factions.iter().copied().find(|&faction| find(faction).is_some_and(&sells_now));
        }
        self.faction.and_then(find)
    }
}

/// On which days merchants got new things, by faction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restocking {
    /// Days since the game began. All members of a faction share it.
    days: HashMap<FormId, u32>,
}

impl Restocking {
    /// Whether the merchants of a faction get new things now. If so, this day is noted, and somebody has to
    /// [fill](crate::inventory::Inventory::refill) each of their containers again: one that
    /// [respawns](f4_world::cells::reset::respawns) with all that it had at first, and others only with what comes from
    /// leveled lists.
    pub fn is_due(&mut self, faction: FormId, today: u32, refilling: &Refilling) -> bool {
        let is_due = refilling.is_merchant_due(today, self.day(faction));
        if is_due {
            self.days.insert(faction, today);
        }
        is_due
    }

    /// The day on which the merchants of a faction got new things last, as saves keep it.
    pub fn day(&self, faction: FormId) -> Option<u32> {
        self.days.get(&faction).copied()
    }

    /// Takes over the day of a save.
    pub fn set_day(&mut self, faction: FormId, day: u32) {
        self.days.insert(faction, day);
    }
}

/// Whether the members of a faction trade anything.
pub fn offers_services(vendor: &Vendor) -> bool {
    vendor.list.is_some() || vendor.list_is_exceptions
}

/// Whether the members of a faction trade something. `takes_all` leaves out what the keywords say.
pub fn trades(vendor: &Vendor, ware: &Ware<'_>, trade: Trade, takes_all: bool, forms: &Forms) -> bool {
    if ware.tag == Key::TAG || !offers_services(vendor) {
        return false;
    }
    let list = vendor.list.and_then(|list| forms.get(list));
    let has = |form: &Link<Any>| list.is_some_and(|list| list.data.forms.contains(&Some(*form)));
    let is_meant = match &ware.keywords {
        Some(_) if takes_all => true,
        keywords => {
            let is_listed = keywords.as_ref().is_some_and(|keywords| match &ware.keyword_of_kind {
                Some(keyword) => has(keyword),
                None => keywords.iter().any(has),
            });
            let has_listed_part = ware.tag == MiscItem::TAG && ware.components.iter().any(has);
            // Without keywords, and without a part that is in the list, nobody trades it.
            (keywords.is_some() || has_listed_part) && (is_listed || has_listed_part) != vendor.list_is_exceptions
        }
    };
    is_meant
        && match trade {
            Trade::Any => true,
            Trade::BuysOwned => vendor.buys_owned,
            Trade::BuysStolen => vendor.buys_stolen,
        }
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        FormId,
        faction::{Faction, Vendor},
        location::{Location, Place},
        package::PlaceChoice,
    };

    use super::{Restocking, is_open, sells_now};
    use crate::inventory::filling::Refilling;

    fn faction(vendor: Vendor) -> Faction {
        Faction { flags: Faction::VENDOR, vendor, ..Faction::default() }
    }

    #[test]
    fn a_merchant_works_between_their_hours() {
        let faction = faction(Vendor { hours: [8, 20], ..Vendor::default() });
        assert_eq!([8.0, 8.1, 19.9, 20.0].map(|hour| is_open(&faction, hour)), [false, true, true, false]);
    }

    #[test]
    fn a_merchant_has_to_be_at_their_place() {
        let location = Location { place: Place::Itself, radius: 7, collection_index: 0 };
        let faction = faction(Vendor { radius: 300, location: Some(location), ..Vendor::default() });
        let is_there = |answer| {
            sells_now(
                &faction,
                12.0,
                |_| true,
                |place, radius| {
                    assert_eq!((place.at, radius), (PlaceChoice::Myself, 300));
                    answer
                },
            )
        };
        assert_eq!([true, false].map(is_there), [true, false]);
        assert!(!sells_now(&faction, 12.0, |_| false, |_, _| true));
    }

    #[test]
    fn merchants_of_a_faction_get_new_things_once_a_day() {
        let refilling = Refilling::default();
        let mut restocking = Restocking::default();
        let mut is_due = |faction, day| restocking.is_due(FormId(faction), day, &refilling);
        assert!(is_due(1, 3));
        assert!(!is_due(1, 3));
        assert!(is_due(2, 3));
        assert!(is_due(1, 4));
    }
}
