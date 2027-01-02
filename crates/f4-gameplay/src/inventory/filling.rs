//! Filling an inventory from the record, and again after some time.
//!
//! The first look at a container, or the first time that somebody is there, decides what is taken from leveled lists.
//! It stays until the place is [due](Refilling::is_due) again.

use f4_core::settings::settings;
use f4_forms::{
    Any, FormId, FormType, Forms, Link,
    draw::{Conditions, Taken},
    faction::Faction,
    instance::Buildable,
    item::{ContainedItem, Contents, Ownership as Owned},
    leveled::LeveledItem,
    list::Outfit,
    person::Person,
};
use f4_world::{
    item::Item,
    ownership::{Owner, Ownership, Who},
};

use super::{
    Held, Inventory,
    moving::{CAPS, Delivery, Event, Exchange, Holder, Removal},
    stack::{Particulars, Stack},
    worth::{Carried, lowest_bytes},
};

/// What a record says about what somebody or something has.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// The things.
    pub contents: &'a Contents,
    /// Who it is, if it is somebody. What comes from their templates has to be in it.
    pub person: Option<&'a Person>,
    /// The lists that the parts of a person add, as for robots.
    pub lists_of_parts: &'a [Link<LeveledItem>],
}

/// Whether chance decides about something in a container, so that it is filled as soon as its cell is there: leveled
/// lists, things with parts, and weapons with their ammunition. All others can wait until something changes in them.
pub fn is_filled_at_once(contents: &Contents, forms: &Forms) -> bool {
    contents.items.iter().filter_map(|entry| entry.item).any(|object| {
        forms.type_of(object.id) == Some(LeveledItem::TAG)
            || has_templates(object.id, forms)
            || ammunition_of(object.id, forms).is_some()
    })
}

/// Whether something is put together from parts.
fn has_templates(object: FormId, forms: &Forms) -> bool {
    Buildable::find(forms, object).is_some_and(|object| !object.templates.is_empty())
}

/// The list with the ammunition for a weapon.
fn ammunition_of(object: FormId, forms: &Forms) -> Option<FormId> {
    let list = forms.weapons.get(object)?.data.ammo_for_others?.id;
    forms.leveled_items.get(list).is_some().then_some(list)
}

/// The things of a record with their number, without those whose form does not exist.
fn entries<'a>(
    contents: &'a Contents,
    forms: &'a Forms,
) -> impl Iterator<Item = (Link<Any>, &'a ContainedItem)> + use<'a> {
    let entries = contents.items.iter().filter_map(|entry| Some((entry.item?, entry)));
    entries.filter(|(object, _)| forms.type_of(object.id).is_some())
}

impl Inventory {
    /// What is in it when somebody looks for the first time.
    ///
    /// As in the original, a container that is not [filled at once](is_filled_at_once) does not know whose things are.
    pub fn first_look(holder: &Holder, source: Source<'_>, exchange: &mut Exchange<'_>) -> Self {
        let mut inventory = Self::default();
        inventory.add_contents(source.contents, exchange);
        if source.person.is_some() || is_filled_at_once(source.contents, exchange.forms) {
            inventory.add_leveled(holder, source, exchange);
            inventory.give_to_owners(holder, source.contents, exchange);
        }
        inventory
    }

    /// Puts all in it that the record names itself. Leveled lists come [later](Self::add_leveled).
    ///
    /// Each entry is a kind of its own, even if there are more of that kind. Only things with parts join.
    pub fn add_contents(&mut self, contents: &Contents, exchange: &mut Exchange<'_>) {
        let forms = exchange.forms;
        for (object, entry) in entries(contents, forms) {
            if has_templates(object.id, forms) {
                for _ in 0..entry.count {
                    let assembly = exchange.supply.assemble(object.id, None);
                    self.add(object.id, Stack::new(1, Particulars { assembly, ..Particulars::default() }), forms);
                }
            } else if forms.type_of(object.id) != Some(LeveledItem::TAG) {
                let count = entry.count.cast_unsigned().max(1);
                self.append(object.id, Stack::new(count, Particulars::default()));
            }
        }
    }

    /// Adds what comes from leveled lists, where nothing from the same list is there yet, the clothes of somebody, and
    /// ammunition for weapons that the record names.
    pub fn add_leveled(&mut self, holder: &Holder, source: Source<'_>, exchange: &mut Exchange<'_>) {
        let heard_before = exchange.events.len();
        let forms = exchange.forms;
        if let Some(person) = source.person {
            for outfit in [person.outfit, person.sleep_outfit].into_iter().flatten() {
                if let Some(pieces) = forms.outfits.get(outfit.id) {
                    self.add_outfit(holder, outfit.id, &pieces.data, exchange);
                }
            }
            for list in source.lists_of_parts {
                self.add_missing(holder, list.id, exchange);
            }
        }
        for (object, entry) in entries(source.contents, forms) {
            if let Some(list) = ammunition_of(object.id, forms) {
                self.add_missing(holder, list, exchange);
            } else if forms.leveled_items.get(object.id).is_some() && !self.has_from_list(object.id) {
                // The original only keeps two bytes.
                let count = entry.count.unsigned_abs() as u16;
                let health = entry.ownership.map(|owned| owned.health).filter(|&health| health != 1.0);
                for mut delivery in exchange.draw(object.id, holder.level, count, Some(object.id)) {
                    if let Some(health) = health {
                        // That of the list does not count then.
                        delivery.particulars.item.set_health(1.0);
                        set_health(&mut delivery.particulars.item, health.clamp(0.0, 2.0), delivery.object, forms);
                    }
                    self.receive(holder, delivery, exchange);
                }
            }
        }
        // Scripts only hear of numbers for single things while an inventory is filled.
        let mut place = 0;
        exchange.events.retain(|event| {
            place += 1;
            place <= heard_before || !matches!(event, Event::Moved(_))
        });
    }

    /// Whether anything in it comes from a leveled list.
    fn has_from_list(&self, list: FormId) -> bool {
        let mut stacks = self.held().iter().flat_map(Held::stacks);
        stacks.any(|stack| stack.particulars.item.leveled_list == Some(list))
    }

    /// Adds the clothes of an outfit that are not there yet.
    pub(crate) fn add_outfit(&mut self, holder: &Holder, outfit: FormId, pieces: &Outfit, exchange: &mut Exchange<'_>) {
        for piece in pieces.items.iter().flatten() {
            let deliveries = match exchange.forms.type_of(piece.id) {
                Some(LeveledItem::TAG) => exchange.draw(piece.id, holder.level, 1, None),
                Some(_) => vec![Delivery::new(piece.id, 1)],
                None => Vec::new(),
            };
            for mut delivery in deliveries {
                let is_of_outfit = |stack: &Stack| stack.particulars.item.outfit == Some(outfit);
                if !self.get(delivery.object).is_some_and(|held| held.stacks().iter().any(is_of_outfit)) {
                    delivery.count = 1;
                    delivery.particulars.item.outfit = Some(outfit);
                    self.receive(holder, delivery, exchange);
                }
            }
        }
    }

    /// Takes something from a leveled list, and adds as much of it as somebody has less.
    fn add_missing(&mut self, holder: &Holder, list: FormId, exchange: &mut Exchange<'_>) {
        for mut delivery in exchange.draw(list, holder.level, 1, Some(list)) {
            let missing = delivery.count.saturating_sub(self.count(delivery.object));
            if missing > 0 {
                delivery.count = missing;
                self.receive(holder, delivery, exchange);
            }
        }
    }

    /// Takes the things out again of which the record says whose they are or how whole, and puts them back like that.
    fn give_to_owners(&mut self, holder: &Holder, contents: &Contents, exchange: &mut Exchange<'_>) {
        let forms = exchange.forms;
        for (object, entry) in entries(contents, forms) {
            let Some(owned) = entry.ownership.filter(|owned| !is_nobodys(owned)) else { continue };
            let Ok(count) = u32::try_from(entry.count) else { continue };
            if forms.type_of(object.id) != Some(LeveledItem::TAG) {
                self.discard(holder, Removal { object: object.id, count, stacks: &[] }, exchange);
                let mut delivery = Delivery::new(object.id, count);
                own(&mut delivery.particulars, &owned, object.id, forms);
                self.receive(holder, delivery, exchange);
            }
        }
    }

    /// Fills it again, as when a cell or a merchant is due.
    ///
    /// If `is_only_leveled`, or if a quest needs something in it, only what comes from leveled lists is new. Otherwise
    /// all goes but what belongs to quests. As in the original, things do not get their owners back then.
    /// `invested` are the caps that the player gave to a merchant.
    pub fn refill(
        &mut self,
        holder: &Holder,
        source: Source<'_>,
        is_only_leveled: bool,
        invested: u32,
        exchange: &mut Exchange<'_>,
    ) {
        let forms = exchange.forms;
        let is_only_leveled = is_only_leveled || self.has_needed_by_quests(forms);
        if is_only_leveled {
            self.remove_where(|stack| stack.particulars.item.leveled_list.is_some(), forms);
        } else {
            let is_of_quest = |stack: &Stack| {
                let Particulars { given_for, origin, aliases, .. } = &stack.particulars;
                given_for.is_some() || (origin.is_some() && !aliases.is_empty())
            };
            self.remove_where(|stack| !is_of_quest(stack), forms);
        }
        // What is left of a quest does not keep the rest away.
        if !is_only_leveled || self.is_empty() {
            self.add_contents(source.contents, exchange);
        }
        if source.person.is_some() {
            self.remove_outfits(holder, exchange);
        }
        if source.person.is_some() || is_filled_at_once(source.contents, forms) {
            self.add_leveled(holder, source, exchange);
            if is_only_leveled {
                self.give_to_owners(holder, source.contents, exchange);
            }
        }
        if invested > 0 {
            self.add(CAPS, Stack::new(invested, Particulars::default()), forms);
        }
    }

    /// Takes one away of each kind that has something of an outfit in it, whether that one is from the outfit or not.
    fn remove_outfits(&mut self, holder: &Holder, exchange: &mut Exchange<'_>) {
        let has_piece = |held: &&Held| held.stacks().iter().any(|stack| stack.particulars.item.outfit.is_some());
        let pieces: Vec<_> = self.held().iter().filter(has_piece).map(Held::object).collect();
        for object in pieces {
            self.discard(holder, Removal { object, count: 1, stacks: &[] }, exchange);
        }
    }
}

impl Exchange<'_> {
    /// Takes something from a leveled list. `source` is noted as the list that it is from.
    pub(super) fn draw(&mut self, list: FormId, level: u16, count: u16, source: Option<FormId>) -> Vec<Delivery> {
        let forms = self.forms;
        let taken = self.supply.draw(list, level, count);
        taken.iter().map(|taken| Delivery::from_list(taken, source, forms)).collect()
    }
}

impl Delivery {
    /// What was taken from a leveled list.
    fn from_list(taken: &Taken<'_>, source: Option<FormId>, forms: &Forms) -> Self {
        let mut particulars = Particulars::default();
        particulars.item.leveled_list = source;
        if !is_nobodys(&taken.ownership) {
            own(&mut particulars, &taken.ownership, taken.form, forms);
        }
        if let Some(title) = taken.title {
            particulars.item.rename(title);
        }
        let conditions: Conditions = taken.conditions.clone();
        let count = u32::try_from(taken.count).unwrap_or(0);
        Self { particulars, conditions: Some(conditions), ..Self::new(taken.form, count) }
    }
}

/// Whether things belong to nobody and are whole.
fn is_nobodys(owned: &Owned) -> bool {
    owned.owner.is_none() && owned.health == 1.0
}

/// Notes whose things are, and how whole, as a record says it.
fn own(particulars: &mut Particulars, owned: &Owned, object: FormId, forms: &Forms) {
    const ANY_RANK: i32 = -1;
    if let Some(owner) = owned.owner {
        let who = Who::Base(owner);
        let rank = Some(owned.condition.cast_signed()).filter(|&rank| rank != ANY_RANK);
        let (rank, global) = match forms.type_of(owner.id) {
            Some(Faction::TAG) => (rank, None),
            Some(Person::TAG) => (None, owned.global().filter(|&global| forms.get(global).is_some())),
            _ => (None, None),
        };
        particulars.ownership = Ownership { owner: Some(Owner { who, is_no_crime: false }), rank, global };
    }
    set_health(&mut particulars.item, owned.health, object, forms);
}

/// Notes how whole something is, if such things have health and it is not as good as new.
fn set_health(item: &mut Item, health: f32, object: FormId, forms: &Forms) {
    /// What is so close to new counts as new.
    const TOLERANCE: f32 = 0.0001;
    let has_health = Carried::find(forms, object).is_some_and(|carried| carried.full_health() != 0);
    let difference = if health > 1.0 { health - 1.0 } else { 1.0 - health };
    if has_health && (difference >= TOLERANCE || difference.is_nan()) {
        item.set_health(health);
    }
}

settings! {
    /// When places and merchants are filled again.
    pub struct Refilling {
        /// For how many hours the player has to be away.
        hours: i32 = Game("iHoursToRespawnCell", 72),
        /// For how many hours, if they fought all enemies there.
        hours_if_cleared: i32 = Game("iHoursToRespawnCellCleared", 144),
        /// How many days have to pass until a merchant has new things.
        days_for_merchants: i32 = Game("iDaysToRespawnVendor", 1),
    }
}

/// What globals multiply the hours by, as the difficulty wants it. Without them, the hours stay.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HourFactors {
    /// For most places (the default object `HoursToRespawnCellMult`).
    pub usual: Option<f32>,
    /// For places whose enemies are all dead (`HoursToRespawnCellClearedMult`).
    pub if_cleared: Option<f32>,
}

impl Refilling {
    /// Whether a place is filled again that the player left some time ago.
    ///
    /// Both are in hours since the game began. Nothing stands for a place where the player never was.
    pub fn is_due(&self, now: u32, left_at: Option<u32>, is_cleared: bool, factors: HourFactors) -> bool {
        let Some(left_at) = left_at else { return true };
        let (hours, factor) =
            if is_cleared { (self.hours_if_cleared, factors.if_cleared) } else { (self.hours, factors.usual) };
        let hours = hours.cast_unsigned();
        let hours = factor.map_or(hours, |factor| lowest_bytes(hours as f32 * factor));
        now > left_at && now - left_at > hours
    }

    /// Whether a merchant gets new things on a day, as it was done on another one or never.
    pub fn is_merchant_due(&self, today: u32, last: Option<u32>) -> bool {
        last.is_none_or(|last| today.wrapping_sub(last) >= self.days_for_merchants.cast_unsigned())
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::{
        Link,
        item::{ContainedItem, Contents, Ownership},
    };

    use super::{HourFactors, Refilling, Source};
    use crate::inventory::{
        Inventory, Particulars, Stack,
        made_up::{ARMOR, Always, CHEST, JUNK, LIST, LOOT, alias, forms},
        moving::Exchange,
    };

    fn contents(entries: &[(f4_forms::FormId, i32, Option<f32>)]) -> Contents {
        let mut contents = Contents::default();
        contents.items.extend(entries.iter().map(|&(item, count, health)| ContainedItem {
            item: Some(Link::new(item)),
            count,
            ownership: health.map(|health| Ownership { owner: None, condition: 0, health }),
        }));
        contents
    }

    /// The original gives the health only to the one thing that has the same place among those from the list as the list
    /// has in the container, and writes behind the end of them if there is none.
    #[test]
    fn all_from_a_list_are_as_whole_as_the_container_says() {
        let forms = forms();
        let contents = contents(&[(LIST, 1, Some(0.5))]);
        let source = Source { contents: &contents, person: None, lists_of_parts: &[] };
        let supply = &mut Always { drawn: vec![(ARMOR, 1, 1.0), (ARMOR, 2, 1.0), (JUNK, 1, 1.0)] };
        let inventory =
            Inventory::first_look(&CHEST, source, &mut Exchange { forms: &forms, supply, events: &mut Vec::new() });
        let armor = inventory.get(ARMOR).unwrap().stacks();
        assert_eq!(armor.len(), 1);
        assert_eq!((armor[0].count, armor[0].particulars.item.health()), (3, Some(0.5)));
        // Junk has no health.
        assert_eq!(inventory.get(JUNK).unwrap().stacks()[0].particulars.item.health(), None);
    }

    #[test]
    fn what_a_quest_needs_keeps_all_but_leveled_things() {
        let forms = forms();
        let contents = contents(&[(JUNK, 4, None), (LIST, 1, None)]);
        let source = Source { contents: &contents, person: None, lists_of_parts: &[] };
        let supply = &mut Always { drawn: vec![(ARMOR, 1, 1.0)] };
        let exchange = &mut Exchange { forms: &forms, supply, events: &mut Vec::new() };
        for (number, left) in [(1, 9), (2, 4)] {
            let mut inventory = Inventory::first_look(&CHEST, source, exchange);
            inventory.add(JUNK, Stack::new(5, Particulars::default()), &forms);
            let needed = Particulars { aliases: vec![alias(number)], ..Particulars::default() };
            inventory.add(LOOT, Stack::new(1, needed), &forms);
            inventory.refill(&CHEST, source, false, 7, exchange);
            assert_eq!(inventory.count(JUNK), left);
            assert_eq!(inventory.count(ARMOR), 1);
            assert_eq!(inventory.count(super::CAPS), 7);
        }
    }

    #[test]
    fn places_and_merchants_wait_for_days() {
        let refilling = Refilling::default();
        let is_due =
            |away: u32, is_cleared| refilling.is_due(1000, Some(1000 - away), is_cleared, HourFactors::default());
        assert_eq!([72, 73].map(|away| is_due(away, false)), [false, true]);
        assert_eq!([144, 145].map(|away| is_due(away, true)), [false, true]);
        assert!(refilling.is_due(0, None, false, HourFactors::default()));
        assert_eq!([Some(3), Some(2), None].map(|last| refilling.is_merchant_due(3, last)), [false, true, true]);
    }
}
