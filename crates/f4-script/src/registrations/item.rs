//! Items that come, go and are used, and which scripts want to know of them.

use std::collections::HashMap;

use f4_core::name::Name;
use f4_forms::FormId;

use super::{
    FORM, Listener, REFERENCE,
    nature::{FilterKind, Nature, lets_through},
    object,
};
use crate::{Carried, Event, Handle, Related, Value};

/// Filters for `OnItemAdded` and `OnItemRemoved`. A script without any is not told of items.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Items(HashMap<Listener, Vec<Option<FormId>>>);

impl Items {
    /// Tells a script of more items: of this one, of those with a keyword or component, or of those in a list. Nothing
    /// stands for all items. This is `AddInventoryEventFilter`.
    pub fn add(&mut self, listener: Listener, filter: Option<FormId>) {
        let filters = self.0.entry(listener).or_default();
        if !filters.contains(&filter) {
            filters.push(filter);
        }
    }

    /// Takes a filter away. This is `RemoveInventoryEventFilter`.
    pub fn remove(&mut self, listener: Listener, filter: Option<FormId>) {
        if let Some(filters) = self.0.get_mut(&listener) {
            filters.retain(|&other| other != filter);
            if filters.is_empty() {
                self.0.remove(&listener);
            }
        }
    }

    /// Takes all filters of a script away. This is `RemoveAllInventoryEventFilters`.
    pub fn remove_all(&mut self, listener: Listener) {
        self.0.remove(&listener);
    }

    /// Whether a script wants to know of an item, by its base or the reference that it was. It can be handed to
    /// [`Machine::send_to_some`](crate::Machine::send_to_some) for the events that are [filtered](ItemEvent::is_filtered).
    pub fn wants(
        &self,
        class: Name,
        handle: Option<Handle>,
        base: Option<FormId>,
        reference: Option<FormId>,
        nature: &impl Nature,
    ) -> bool {
        let filters = handle.and_then(|handle| self.0.get(&Listener { handle, class }));
        if base.is_none() && reference.is_none() {
            return false;
        }
        filters.is_some_and(|filters| filters.iter().any(|&filter| lets_item_through(nature, filter, base, reference)))
    }

    pub(super) fn rename(&mut self, from: Handle, to: Handle) {
        let moved: Vec<_> = self.0.extract_if(|listener, _| listener.handle == from).collect();
        self.0.extend(moved.into_iter().map(|(listener, filters)| (Listener { handle: to, ..listener }, filters)));
    }
}

fn lets_item_through(
    nature: &impl Nature,
    filter: Option<FormId>,
    base: Option<FormId>,
    reference: Option<FormId>,
) -> bool {
    let Some(filter) = filter else { return true };
    let Some(base) = base else { return nature.kind(filter).is_none() };
    lets_through(nature, filter, |filter, kind| {
        base == filter
            || reference == Some(filter)
            || match kind {
                FilterKind::Keyword => {
                    reference.is_some_and(|reference| nature.has_keyword(reference, filter))
                        || nature.has_keyword(base, filter)
                }
                FilterKind::Component => nature.contains(base, filter),
                FilterKind::List | FilterKind::Faction | FilterKind::Other => false,
            }
    })
}

/// Something that happens to an item.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ItemHappening<'a> {
    /// It gets into a container, out of one, or from one to another.
    Moved {
        /// The form of the item.
        base: Option<FormId>,
        /// How many.
        count: i32,
        /// The reference that it is in the world, or was.
        reference: Option<FormId>,
        /// The number that the item has where it is, if it has one.
        number: Option<u16>,
        /// Where it was.
        from: Option<FormId>,
        /// Where it is now.
        to: Option<FormId>,
    },
    /// Somebody puts it on or takes it into the hand, or the opposite.
    Equipped {
        /// Who.
        actor: FormId,
        /// The form of the item.
        base: Option<FormId>,
        /// The reference that it was before somebody took it.
        reference: Option<FormId>,
        /// The number that the item has there, if it has one.
        number: Option<u16>,
        /// Whether it is worn now.
        is_equipped: bool,
    },
    /// Somebody plays a holotape.
    HolotapePlayed {
        /// The reference of the holotape.
        reference: Option<FormId>,
        /// The holotape in an inventory, if it has a number there.
        item: Option<Carried>,
        /// Where it is played: a terminal or the player.
        player: Option<FormId>,
    },
    /// A program on a holotape says something to scripts.
    HolotapeSpoke {
        /// Where it is played: a terminal or the player. The scripts on that are told first.
        player: FormId,
        /// The reference of the holotape.
        reference: Option<FormId>,
        /// The holotape in an inventory, if it has a number there.
        item: Option<Carried>,
        /// What it says.
        text: &'a str,
        /// A number that it says.
        number: f32,
    },
}

/// An event about an item.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemEvent {
    /// What is told, and to whom.
    pub event: Event,
    /// Whether only those scripts are told that [want to know of the item](Items::wants).
    pub is_filtered: bool,
}

impl ItemHappening<'_> {
    /// The events that tell scripts of it, in their order. `related` gives those who are told of all that happens to a
    /// thing: first the aliases that it fills, and then the effects of magic on it.
    pub fn events(self, related: impl Fn(Handle) -> Vec<Related>) -> Vec<ItemEvent> {
        let to_form = |form: FormId, name: &str, arguments| {
            let target = Handle::Form(form);
            Event { also: related(target), ..Event::new(target, Name::new(name), arguments) }
        };
        // The item itself is told as what it is in the inventory, and those who are related as of the reference.
        let to_item = |item: Option<Carried>, reference: Option<FormId>, name: &str, arguments: Vec<Value>| match item {
            Some(item) => {
                let also = reference.map_or_else(Vec::new, |reference| related(Handle::Form(reference)));
                Some(Event { also, ..Event::new(item.handle(), Name::new(name), arguments) })
            }
            None => reference.map(|reference| to_form(reference, name, arguments)),
        };
        let thing = |form: Option<FormId>, class| object(form.map(Handle::Form), class);
        let always = |event| ItemEvent { event, is_filtered: false };

        match self {
            Self::Moved { base, count, reference, number, from, to } => {
                let item = number.zip(to.or(from)).map(|(item, owner)| Carried { owner, item });
                let places = vec![thing(to, REFERENCE), thing(from, REFERENCE)];
                let moved = to_item(item, reference, "OnContainerChanged", places).map(always);
                let changed = |container: Option<FormId>, other, name| {
                    let arguments = vec![
                        thing(base, FORM),
                        Value::Integer(count),
                        thing(reference, REFERENCE),
                        thing(other, REFERENCE),
                    ];
                    let event = to_form(container?, name, arguments);
                    Some(ItemEvent { event, is_filtered: true })
                };
                let (removed, added) = (changed(from, to, "OnItemRemoved"), changed(to, from, "OnItemAdded"));
                [moved, removed, added].into_iter().flatten().collect()
            }
            Self::Equipped { actor, base, reference, number, is_equipped } => {
                let [by_actor, by_item] =
                    if is_equipped { ["OnItemEquipped", "OnEquipped"] } else { ["OnItemUnequipped", "OnUnequipped"] };
                let told = to_form(actor, by_actor, vec![thing(base, FORM), thing(reference, REFERENCE)]);
                let item = number.map(|item| Carried { owner: actor, item });
                let item = to_item(item, reference, by_item, vec![thing(Some(actor), "Actor")]);
                std::iter::once(told).chain(item).map(always).collect()
            }
            Self::HolotapePlayed { reference, item, player } => {
                let event = to_item(item, reference, "OnHolotapePlay", vec![thing(player, REFERENCE)]);
                event.map(always).into_iter().collect()
            }
            Self::HolotapeSpoke { player, reference, item, text, number } => {
                const EVENT: &str = "OnHolotapeChatter";

                let arguments = vec![Value::Text(text.into()), Value::Number(number)];
                let told = to_form(player, EVENT, arguments.clone());
                std::iter::once(told).chain(to_item(item, reference, EVENT, arguments)).map(always).collect()
            }
        }
    }
}
