//! Who has which things.

use std::{mem, sync::Arc};

use f4_core::settings::Settings;
use f4_forms::{
    FormId, FormType, Forms, Link,
    draw::{Draw, DrawSettings, Levels},
    global::Global,
    instance::{Assembler, PartSettings},
    item::{Contents, Key},
    levels::LevelSettings,
    person::Person,
    territory::Territories,
};
use f4_world::{ReferenceKey, ownership::Around};
use slotmap::SecondaryMap;

use crate::{
    Engine,
    inventory::{
        Held, Inventory,
        filling::{Source, is_filled_at_once},
        moving::{Delivery, Dice, Event, Exchange, Holder, HolderKind, Reason, Removal},
    },
    people::{PLAYER, People},
    saved::{Globals, SavedInventory},
};

/// What everybody and every container has.
///
/// Who is not in here has what their record says, and nobody has looked yet: [`Engine::inventory`] does.
#[derive(Debug, Default)]
pub struct Inventories {
    carriers: SecondaryMap<ReferenceKey, Carrier>,
    /// What others have to hear of, such as scripts, in the order in which it happened.
    pub events: Vec<Event>,
}

/// The things of one person or container, with what a save said about them that nobody knows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Carrier {
    pub inventory: Inventory,
    pub saved: SavedInventory,
}

impl Inventories {
    /// What somebody has, if somebody has looked already.
    pub fn get(&self, whose: ReferenceKey) -> Option<&Inventory> {
        self.carriers.get(whose).map(|carrier| &carrier.inventory)
    }

    pub(super) fn put(&mut self, whose: ReferenceKey, carrier: Carrier) {
        self.carriers.insert(whose, carrier);
    }

    pub(super) fn carrier(&self, whose: ReferenceKey) -> Option<&Carrier> {
        self.carriers.get(whose)
    }

    pub(super) fn take(&mut self, whose: ReferenceKey) -> Option<Carrier> {
        self.carriers.remove(whose)
    }
}

/// What leveled lists depend on for everybody.
pub(super) struct Luck<'a> {
    pub forms: &'a Forms,
    pub globals: &'a dyn Fn(Link<Global>) -> Option<f32>,
}

impl Luck<'_> {
    /// The form that a default object stands for.
    pub fn default_object(forms: &Forms, name: &str) -> Option<FormId> {
        Some(forms.default_objects.get(forms.named(f4_core::name::Name::new(name))?)?.data.form?.id)
    }

    /// The dice and lists, for somebody or something that gets things.
    pub fn draw<'b>(&'b self, people: &'b People) -> Draw<'b> {
        Draw {
            forms: self.forms,
            added: &people.added,
            globals: self.globals,
            settings: group::<DrawSettings>(self.forms),
            special_keyword: Self::default_object(self.forms, "EpicLootEpicKeyword").map(Link::new),
            player_level: people.player_level(),
            is_limited_to_player: true,
            levels: Levels::OfList,
        }
    }
}

fn group<T: Settings>(forms: &Forms) -> T {
    forms.settings.group()
}

impl Engine {
    /// What the record of somebody or of a container says that is in there.
    fn recorded_contents(&self, whose: ReferenceKey) -> Option<(&Contents, Option<&Person>)> {
        if let Some(who) = self.references.actor(whose) {
            let person = &self.people.person(who, &self.references)?.data;
            return Some((&person.contents, Some(person)));
        }
        let base = self.references.get(whose)?.base?;
        self.forms.containers.get(base.id).map(|container| (&container.data.contents, None))
    }

    /// Whether something can have things in it at all.
    pub fn can_hold_items(&self, whose: ReferenceKey) -> bool {
        self.recorded_contents(whose).is_some()
    }

    /// Who somebody is when things come to them or leave them.
    ///
    /// `level_of_container` counts for what is nobody.
    fn holder(&self, whose: ReferenceKey, level_of_container: u16) -> Option<Holder> {
        let reference = self.references.get(whose)?;
        let who = self.references.actor(whose);
        let kind = match who {
            Some(who) if self.is_dead(who) => HolderKind::Dead,
            Some(_) => HolderKind::Living,
            None => HolderKind::Container,
        };
        let level = match who {
            Some(who) => self.level(who)?,
            None => level_of_container,
        };
        Some(Holder {
            id: reference.id(),
            base: reference.base?.id,
            kind,
            owner: self.references.owner(whose, Around::default(), &self.forms),
            level,
        })
    }

    /// Does something to what somebody has, with the dice and with everything that the rules want to know.
    fn with_things<T>(
        &mut self,
        whose: ReferenceKey,
        change: impl FnOnce(&mut Inventory, &Holder, Source<'_>, &mut Exchange<'_>) -> T,
    ) -> Option<T> {
        // Somebody has a level of their own.
        let is_actor = self.references.actor(whose).is_some();
        let level = if is_actor { 0 } else { self.level_of_place(whose) };
        self.with_things_at(whose, level, change)
    }

    /// The same for a container whose place has another level than usual.
    fn with_things_at<T>(
        &mut self,
        whose: ReferenceKey,
        level: u16,
        change: impl FnOnce(&mut Inventory, &Holder, Source<'_>, &mut Exchange<'_>) -> T,
    ) -> Option<T> {
        let holder = self.holder(whose, level).filter(|_| self.can_hold_items(whose))?;
        // They are out of their places as long as somebody works with them, so that all else can be looked at.
        let mut random = mem::replace(&mut self.people.random, f4_core::random::Random::new(0));
        let mut events = mem::take(&mut self.inventories.events);
        let mut carrier = self.inventories.take(whose).unwrap_or_default();

        let Self { forms, globals, calendar, people, .. } = &*self;
        let now = |global| Globals::get(globals, global, calendar, forms);
        let luck = Luck { forms, globals: &now };
        let draw = luck.draw(people);
        let assembler = Assembler { draw: &draw, settings: group::<PartSettings>(forms) };
        let supply = &mut Dice { assembler, random: &mut random };
        let exchange = &mut Exchange { forms, supply, events: &mut events };
        let result = self.recorded_contents(whose).map(|(contents, person)| {
            // What the parts of a robot add is not known here: their lists are in no type yet.
            let source = Source { contents, person, lists_of_parts: &[] };
            change(&mut carrier.inventory, &holder, source, exchange)
        });

        self.people.random = random;
        self.inventories.events = events;
        self.inventories.put(whose, carrier);
        result
    }

    /// Looks for the first time what somebody or something has, which lets chance decide about it. Nothing happens if
    /// somebody has looked before.
    pub(super) fn fill(&mut self, whose: ReferenceKey) {
        if self.inventories.get(whose).is_none() {
            let level = self.next_level_of_container(whose);
            self.with_things_at(whose, level, |inventory, holder, source, exchange| {
                *inventory = Inventory::first_look(holder, source, exchange);
            });
        }
    }

    /// The level of a container that is filled now. It differs a little from one to the next, as that of people who
    /// appear does.
    fn next_level_of_container(&mut self, whose: ReferenceKey) -> u16 {
        let is_filled_at_once = self.references.actor(whose).is_none() && self.is_filled_at_once(whose);
        if !is_filled_at_once {
            return self.level_of_place(whose);
        }
        let (forms, settings) = (Arc::clone(&self.forms), self.forms.settings.group::<LevelSettings>());
        let place = self.place_for_level(whose, &Territories::new(&forms));
        let player_level = self.people.player_level();
        self.people.encounters.variation.next_level(place, player_level, &settings)
    }

    /// Whether chance decides what is in something, so that it has to be filled as soon as it comes.
    pub(super) fn is_filled_at_once(&self, whose: ReferenceKey) -> bool {
        let is_actor = self.references.actor(whose).is_some();
        self.recorded_contents(whose).is_some_and(|(contents, _)| is_actor || is_filled_at_once(contents, &self.forms))
    }

    /// What somebody or something has. Nothing for what cannot have things.
    pub fn inventory(&mut self, whose: ReferenceKey) -> Option<&Inventory> {
        self.fill(whose);
        self.inventories.get(whose)
    }

    /// What somebody has, and how many of each. If nobody has looked yet, it is what the record says.
    pub fn items(&self, whose: ReferenceKey) -> Vec<(FormId, u32)> {
        if let Some(inventory) = self.inventories.get(whose) {
            return inventory.held().iter().map(|held| (held.object(), held.count())).collect();
        }
        let Some((contents, _)) = self.recorded_contents(whose) else { return Vec::new() };
        let entries = contents.items.iter().filter_map(|entry| Some((entry.item?.id, entry.count)));
        entries.map(|(object, count)| (object, count.cast_unsigned().max(1))).collect()
    }

    /// How many of something somebody has. Nothing for what cannot have things.
    pub fn count_items(&self, whose: ReferenceKey, object: FormId) -> Option<u32> {
        self.can_hold_items(whose).then(|| {
            let counts = self.items(whose).into_iter().filter(|(other, _)| *other == object);
            counts.map(|(_, count)| count).fold(0, u32::saturating_add)
        })
    }

    /// Gives somebody things. Of a leveled list they get some by chance, so many times. Gives whether they can have any.
    pub fn give_items(&mut self, to: ReferenceKey, object: FormId, count: u32) -> bool {
        self.fill(to);
        let is_list = self.forms.leveled_items.get(object).is_some();
        let given = self.with_things(to, |inventory, holder, _, exchange| {
            if is_list {
                // Each time the dice decide anew. The number has 16 bits in the original.
                for _ in 0..count as u16 {
                    inventory.receive_drawn(holder, object, exchange);
                }
            } else {
                inventory.receive(holder, Delivery::new(object, count), exchange);
            }
        });
        given.is_some()
    }

    /// Takes things from somebody, as far as they have any. Gives whether they can have any.
    pub fn remove_items(&mut self, from: ReferenceKey, object: FormId, count: u32) -> bool {
        self.fill(from);
        let removal = Removal { object, count, stacks: &[] };
        self.with_things(from, |inventory, holder, _, exchange| inventory.discard(holder, removal, exchange)).is_some()
    }

    /// Lets somebody or something have again what the record says. With `is_only_leveled`, only what comes from
    /// leveled lists is new.
    pub fn refill_items(&mut self, whose: ReferenceKey, is_only_leveled: bool) -> bool {
        self.fill(whose);
        let level = self.next_level_of_container(whose);
        let refilled = self.with_things_at(whose, level, |inventory, holder, source, exchange| {
            inventory.refill(holder, source, is_only_leveled, 0, exchange);
        });
        refilled.is_some()
    }

    /// Takes everything from somebody, and gives it to somebody else if there is one. Gives whether both can have things.
    ///
    /// The player keeps keys and what quests need. If the things keep their owners, whoever had them is their owner from
    /// now on, as if somebody had stolen them. Nobody hears of things that go nowhere, as in the original.
    pub fn move_all_items(&mut self, from: ReferenceKey, to: Option<ReferenceKey>, keeps_owners: bool) -> bool {
        self.fill(from);
        let Some(holder) = self.holder(from, 0) else { return false };
        let Some(carrier) = self.inventories.carriers.get_mut(from) else { return false };
        let Some(to) = to else {
            carrier.inventory.clear();
            return true;
        };
        if to == from {
            return true;
        }
        let mut inventory = mem::take(&mut carrier.inventory);
        let is_player = holder.id == PLAYER;
        let stays = |held: &Held| {
            let is_needed = held.stacks().iter().any(|stack| stack.particulars.is_needed_by_quest(&self.forms));
            is_player && (is_needed || self.forms.type_of(held.object()) == Some(Key::TAG))
        };
        let moving = inventory.held().iter().filter(|held| !stays(held));
        let all: Vec<_> = moving.map(|held| (held.object(), held.count())).collect();
        self.fill(to);
        let reason = if keeps_owners { Reason::Stealing } else { Reason::Ordinary };
        let moved = self.with_things(to, |other, other_holder, _, exchange| {
            for (object, count) in all {
                let removal = Removal { object, count, stacks: &[] };
                inventory.hand_over(&holder, removal, reason, (other_holder, other), exchange);
            }
        });
        if let Some(carrier) = self.inventories.carriers.get_mut(from) {
            carrier.inventory = inventory;
        }
        moved.is_some()
    }
}
