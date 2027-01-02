//! Extra data of saves, and what the world has of it.

use f4_core::name::Name;
use f4_formats::reader::text;
use f4_forms::{
    FormId,
    instance::{Assembly, Attached},
    placed::{LinkedObject, PowerLink},
};
use f4_save::{
    Extra, LongList, ReferenceChanges, SavedPlugins, Text,
    base_actor::FactionRank,
    extra::{self, Override},
};

use super::Order;
use crate::{
    ReferenceKey, References,
    actor::CrimeFaction,
    cells::reset::is_created,
    item::{GivenName, Item, NameSource},
    links::Links,
    lock::Lock,
    ownership::{Owner, Ownership, Who},
};

impl Item {
    /// Takes over extra data of a save, and says whether that is something that an item has.
    ///
    /// `plugins` are those of the save: the leveled list that an item comes from is saved with its plain number. The
    /// original does not convert that, and so finds another list, or none, once the load order has changed.
    pub fn take_over(&mut self, saved: &Extra, plugins: &SavedPlugins) -> bool {
        match saved {
            // As in the original, more than 32,767 count as less than none.
            Extra::Count(count) => self.set_count(count.cast_signed()),
            Extra::Health(health) => self.set_health(*health),
            Extra::Ammo(rounds) => self.rounds = Some(*rounds),
            Extra::Charge(charge) => self.charge = Some(*charge),
            Extra::TimeLeft(seconds) => self.time_left = Some(*seconds),
            Extra::Poison(saved) => self.poison = saved.poison.link().map(|poison| (poison, saved.count)),
            Extra::Enchantment(saved) => {
                self.enchantment = saved.enchantment.link().map(|enchantment| (enchantment, saved.charge));
            }
            Extra::LeveledItem(list) => self.leveled_list = plugins.convert(FormId(*list)),
            Extra::Outfit(outfit) => self.outfit = some(*outfit),
            Extra::Favorite(key) => self.favorite_key = Some(*key),
            Extra::NotWearable(()) => self.is_not_to_wear = true,
            Extra::Name(name) => self.name = Some(GivenName::from(name)),
            // All others belong to references, to people, or to things that the world does not know.
            _ => return false,
        }
        true
    }

    /// What a save has about it. [`is_to_wear`](Self::is_to_wear) is never saved.
    pub fn saved(&self) -> Vec<Extra> {
        let enchantment = |(enchantment, charge)| extra::Enchantment { enchantment, charge };
        [
            Some(self.count()).filter(|&count| count != 1).map(|count| Extra::Count(count.cast_unsigned())),
            self.health().map(Extra::Health),
            self.rounds.map(Extra::Ammo),
            self.charge.map(Extra::Charge),
            self.time_left.map(Extra::TimeLeft),
            self.poison.map(|(poison, count)| Extra::Poison(extra::Poison { poison: poison.id, count })),
            self.enchantment.map(|(form, charge)| Extra::Enchantment(enchantment((form.id, charge)))),
            self.leveled_list.map(|list| Extra::LeveledItem(list.0)),
            self.outfit.map(Extra::Outfit),
            self.favorite_key.map(Extra::Favorite),
            self.is_not_to_wear.then_some(Extra::NotWearable(())),
            self.name.as_ref().map(|name| Extra::Name(name.into())),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Is as its base says again, as far as this extra data goes.
    fn forget(&mut self, gone: &Extra) {
        match gone {
            Extra::Count(_) => self.set_count(1),
            Extra::Health(_) => self.set_health(1.0),
            Extra::Ammo(_) => self.rounds = None,
            Extra::Charge(_) => self.charge = None,
            Extra::TimeLeft(_) => self.time_left = None,
            Extra::Poison(_) => self.poison = None,
            Extra::Enchantment(_) => self.enchantment = None,
            Extra::LeveledItem(_) => self.leveled_list = None,
            Extra::Outfit(_) => self.outfit = None,
            Extra::Favorite(_) => self.favorite_key = None,
            Extra::NotWearable(()) => self.is_not_to_wear = false,
            Extra::Name(_) => self.name = None,
            _ => {}
        }
    }
}

/// How often a quest ran for a name that belongs to none.
const NO_INSTANCE: i32 = -1;

impl From<&extra::ChangedName> for GivenName {
    fn from(saved: &extra::ChangedName) -> Self {
        let extra::ChangedName { source, flags, replacements } = saved;
        let (source, quest) = match source {
            extra::NameSource::Given(name) => {
                let name = text(&name.0).into_owned();
                let is_written = flags & extra::ChangedName::IS_WRITTEN != 0;
                (if is_written { NameSource::Written(name) } else { NameSource::OfParts(name) }, None)
            }
            extra::NameSource::Quest { message, quest, instance } => (
                message.link().map_or(NameSource::Base, NameSource::Message),
                quest.link().map(|quest| (quest, instance.cast_unsigned())),
            ),
        };
        let token = |saved: &extra::Replacement| Some((Name::new(&text(&saved.word.0)), saved.form.link()?));
        Self { source, quest, tokens: replacements.iter().filter_map(token).collect() }
    }
}

impl From<&GivenName> for extra::ChangedName {
    /// What the other bits of a name mean is not known: [`Order::arrange`](super::Order::arrange) adds them.
    fn from(name: &GivenName) -> Self {
        let quest = || name.quest.map_or((FormId(0), NO_INSTANCE), |(quest, run)| (quest.id, run.cast_signed()));
        let of_quest = |message| {
            let (quest, instance) = quest();
            extra::NameSource::Quest { message, quest, instance }
        };
        let source = match &name.source {
            NameSource::Base => of_quest(FormId(0)),
            NameSource::Message(message) => of_quest(message.id),
            // The original has no place for a text next to a quest.
            NameSource::Written(_) | NameSource::OfParts(_) if name.quest.is_some() => of_quest(FormId(0)),
            NameSource::Written(name) | NameSource::OfParts(name) => extra::NameSource::Given(as_text(name)),
        };
        let is_written = matches!(name.source, NameSource::Written(_)) && name.quest.is_none();
        let token = |(word, form): &(Name, f4_forms::Link<f4_forms::Any>)| extra::Replacement {
            word: as_text(word),
            form: form.id,
        };
        let flags = if is_written { Self::IS_WRITTEN } else { 0 };
        Self { source, flags, replacements: name.tokens.iter().map(token).collect() }
    }
}

/// What a template of parts has that is none.
const NO_TEMPLATE: u16 = u16::MAX;

/// The parts that a save has for something. A part whose plugin is gone is gone too.
pub fn assembly(saved: &extra::Mods) -> Assembly {
    let part = |saved: &extra::Mod| {
        let &extra::Mod { ref form, place, rank, is_disabled } = saved;
        Some(Attached { part: form.link()?, index: place, rank, is_disabled })
    };
    Assembly {
        template: Some(saved.combination).filter(|&template| template != NO_TEMPLATE),
        parts: saved.mods.0.iter().filter_map(part).collect(),
    }
}

/// Parts as a save has them.
pub fn saved_mods(assembly: &Assembly) -> Extra {
    let part = |attached: &Attached| {
        let Attached { part, index, rank, is_disabled } = *attached;
        extra::Mod { form: part.id, place: index, rank, is_disabled }
    };
    Extra::Mods(extra::Mods {
        combination: assembly.template.unwrap_or(NO_TEMPLATE),
        mods: LongList(assembly.parts.iter().map(part).collect()),
    })
}

/// Text as the game's files have it.
pub(super) fn as_text(text: &str) -> Text {
    Text(text.as_bytes().into())
}

/// A form, or nothing for 0.
fn some(form: FormId) -> Option<FormId> {
    Some(form).filter(|&form| form != FormId(0))
}

impl Ownership {
    /// Takes over extra data of a save, and says whether that is about an owner.
    pub fn take_over(&mut self, saved: &Extra) -> bool {
        match saved {
            Extra::Owner(saved) => {
                let who = some(saved.reference).map(Who::Actor).or(saved.owner.link().map(Who::Base));
                self.owner = who.map(|who| Owner { who, is_no_crime: saved.is_free_to_take });
            }
            Extra::OwnerGlobal(global) => self.global = global.link(),
            Extra::OwnerRank(rank) => self.rank = Some(*rank),
            _ => return false,
        }
        true
    }

    /// What a save has about it.
    pub fn saved(&self) -> Vec<Extra> {
        let owner = |owner: Owner| {
            let (base, reference) = match owner.who {
                Who::Base(base) => (base.id, FormId(0)),
                Who::Actor(actor) => (FormId(0), actor),
            };
            Extra::Owner(extra::Owner { owner: base, reference, is_free_to_take: owner.is_no_crime })
        };
        let global = self.global.map(|global| Extra::OwnerGlobal(global.id));
        [self.owner.map(owner), global, self.rank.map(Extra::OwnerRank)].into_iter().flatten().collect()
    }

    fn forget(&mut self, gone: &Extra) {
        match gone {
            Extra::Owner(_) => self.owner = None,
            Extra::OwnerGlobal(_) => self.global = None,
            Extra::OwnerRank(_) => self.rank = None,
            _ => {}
        }
    }
}

/// Whether extra data is saved for a reference with these changes.
pub(super) fn is_saved_for(extra: &Extra, id: FormId, changes: ReferenceChanges) -> bool {
    let needed = ReferenceChanges::from_bits_retain(extra.changes());
    changes.intersects(needed) && (is_created(id) || !needed.contains(ReferenceChanges::CREATED))
}

impl References {
    /// Takes over the whole list of extra data that a save has for a reference with these changes, and gives its order.
    ///
    /// As in the original, what could be in that list and is not there is gone, also if the record has it.
    pub(super) fn take_over(
        &mut self,
        key: ReferenceKey,
        saved: &[Extra],
        changes: ReferenceChanges,
        plugins: &SavedPlugins,
    ) -> Order {
        let Some(id) = self.get(key).map(crate::Reference::id) else { return Order::default() };
        for old in self.extra_data(key) {
            let is_there = saved.iter().any(|extra| extra.number() == old.number());
            if !is_there && is_saved_for(&old, id, changes) {
                self.forget(key, &old);
            }
        }
        Order::new(saved, |extra| self.take_over_one(key, id, extra, plugins))
    }

    fn take_over_one(&mut self, key: ReferenceKey, id: FormId, saved: &Extra, plugins: &SavedPlugins) -> bool {
        match saved {
            Extra::Lock(saved) => {
                let extra::Lock { level, flags, key: opener, tries } = *saved;
                let lock = Lock { level, flags, key: opener.link(), failed_tries: tries };
                self.extra.locks.insert(key, lock);
            }
            Extra::Teleport(saved) => {
                let Some(door) = self.extra.doors.entry(key) else { return false };
                // The cell on the way is only in the record.
                let door = door.or_default();
                door.other = saved.door.link();
                door.position = saved.position.into();
                door.angle = saved.angles.into();
                door.flags = saved.flags;
            }
            Extra::MapMarker(flags) => {
                // The name and the picture are in the record, so there is no marker without one.
                let Some(marker) = self.extra.map_markers.get_mut(key) else { return false };
                marker.flags = *flags;
            }
            Extra::Links(saved) => {
                let linked = saved
                    .iter()
                    .map(|link| LinkedObject { keyword: link.keyword.link(), object: link.reference.link() });
                let linked: Vec<_> = linked.collect();
                self.extra.links.remove(key, id);
                self.extra.links.add_all(key, id, &linked);
            }
            Extra::PowerLinks(saved) => {
                let link = |link: &extra::PowerLink| PowerLink { object: link.reference.link(), kind: link.number };
                self.extra.power_links.insert(key, saved.iter().map(link).collect());
            }
            Extra::Radius(radius) => {
                self.extra.radii.insert(key, *radius);
            }
            Extra::Mods(saved) => {
                self.extra.assemblies.insert(key, assembly(saved));
            }
            Extra::ModRank(rank) => {
                self.extra.part_ranks.insert(key, *rank);
            }
            Extra::EncounterZone(_) | Extra::Location(_) | Extra::LocationType(_) => {
                let Some(role) = self.extra.roles.entry(key) else { return false };
                let role = role.or_default();
                match saved {
                    Extra::EncounterZone(zone) => role.encounter_zone = zone.link(),
                    Extra::Location(location) => role.location = location.link(),
                    Extra::LocationType(kind) => role.kinds = kind.link().into_iter().collect(),
                    _ => return false,
                }
            }
            Extra::Owner(_) | Extra::OwnerGlobal(_) | Extra::OwnerRank(_) => {
                let Some(ownership) = self.extra.ownerships.entry(key) else { return false };
                return ownership.or_default().take_over(saved);
            }
            _ => return self.take_over_of_actor(key, saved) || self.take_over_of_item(key, saved, plugins),
        }
        true
    }

    fn take_over_of_item(&mut self, key: ReferenceKey, saved: &Extra, plugins: &SavedPlugins) -> bool {
        let mut item = self.extra.items.get(key).cloned().unwrap_or_default();
        let is_known = item.take_over(saved, plugins);
        if item == Item::default() {
            self.extra.items.remove(key);
        } else if is_known {
            self.extra.items.insert(key, item);
        }
        is_known
    }

    fn take_over_of_actor(&mut self, key: ReferenceKey, saved: &Extra) -> bool {
        let Some(key) = self.actor(key) else { return false };
        let mut actor = self.extra.actors.get(key).cloned().unwrap_or_default();
        match saved {
            Extra::LevelModifier(choice) => actor.level_choice = Some(*choice),
            Extra::Ghost(is_ghost) => actor.is_ghost = *is_ghost,
            Extra::Essential(saved) => {
                (actor.is_essential, actor.is_protected) = (saved.is_essential.0, saved.is_protected.0);
            }
            Extra::Factions(saved) => {
                let rank = |rank: &FactionRank| Some((rank.faction.link()?, rank.rank));
                actor.faction_ranks = saved.ranks.iter().filter_map(rank).collect();
                actor.crime_faction = match saved.crime_faction.link() {
                    _ if saved.has_no_crime_faction => CrimeFaction::Nobody,
                    Some(faction) => CrimeFaction::Other(faction),
                    None => CrimeFaction::AsBase,
                };
            }
            Extra::Voice(voice) => actor.voice = voice.link(),
            _ => return false,
        }
        self.extra.actors.insert(key, actor);
        true
    }

    /// All extra data that the world has about a reference, as saves have it.
    pub(super) fn extra_data(&self, key: ReferenceKey) -> Vec<Extra> {
        let extra = &self.extra;
        let mut all = Vec::new();
        all.extend(extra.ownerships.get(key).into_iter().flat_map(Ownership::saved));
        all.extend(extra.items.get(key).into_iter().flat_map(Item::saved));
        all.extend(extra.locks.get(key).map(|lock| {
            let Lock { level, key, flags, failed_tries } = *lock;
            Extra::Lock(extra::Lock { level, flags, key: key.map_or(FormId(0), |key| key.id), tries: failed_tries })
        }));
        all.extend(extra.doors.get(key).map(|door| {
            Extra::Teleport(extra::Teleport {
                position: door.position.into(),
                angles: door.angle.into(),
                flags: door.flags,
                door: door.other.map_or(FormId(0), |door| door.id),
            })
        }));
        all.extend(extra.map_markers.get(key).map(|marker| Extra::MapMarker(marker.flags)));
        all.extend(saved_links(&extra.links, key));
        all.extend(extra.power_links.get(key).map(|links| {
            let link = |link: &PowerLink| extra::PowerLink {
                reference: link.object.map_or(FormId(0), |object| object.id),
                number: link.kind,
            };
            Extra::PowerLinks(links.iter().map(link).collect())
        }));
        all.extend(extra.radii.get(key).map(|&radius| Extra::Radius(radius)));
        all.extend(extra.assemblies.get(key).map(saved_mods));
        all.extend(extra.part_ranks.get(key).map(|&rank| Extra::ModRank(rank)));
        if let Some(role) = extra.roles.get(key) {
            all.extend(role.encounter_zone.map(|zone| Extra::EncounterZone(zone.id)));
            all.extend(role.location.map(|location| Extra::Location(location.id)));
            // The original only saves the first one.
            all.extend(role.kinds.first().map(|kind| Extra::LocationType(kind.id)));
        }
        all.extend(self.extra_data_of_actor(key));
        all
    }

    fn extra_data_of_actor(&self, key: ReferenceKey) -> Vec<Extra> {
        let Some(actor) = self.actor(key).and_then(|key| self.extra.actors.get(key)) else { return Vec::new() };
        let essential =
            extra::Essential { is_essential: Override(actor.is_essential), is_protected: Override(actor.is_protected) };
        let (crime_faction, has_no_crime_faction) = match actor.crime_faction {
            CrimeFaction::AsBase => (FormId(0), false),
            CrimeFaction::Nobody => (FormId(0), true),
            CrimeFaction::Other(faction) => (faction.id, false),
        };
        let ranks = actor.faction_ranks.iter().map(|&(faction, rank)| FactionRank { faction: faction.id, rank });
        let has_factions = !actor.faction_ranks.is_empty() || actor.crime_faction != CrimeFaction::AsBase;
        let factions = || extra::ChangedFactions { ranks: ranks.collect(), crime_faction, has_no_crime_faction };
        [
            actor.level_choice.map(Extra::LevelModifier),
            actor.is_ghost.then_some(Extra::Ghost(true)),
            (actor.is_essential.is_some() || actor.is_protected.is_some()).then_some(Extra::Essential(essential)),
            has_factions.then(factions).map(Extra::Factions),
            actor.voice.map(|voice| Extra::Voice(voice.id)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// Takes extra data away from a reference.
    fn forget(&mut self, key: ReferenceKey, gone: &Extra) {
        let id = self.get(key).map(crate::Reference::id).unwrap_or_default();
        let actor = self.actor(key);
        let extra = &mut self.extra;
        if let Some(ownership) = extra.ownerships.get_mut(key) {
            ownership.forget(gone);
        }
        if let Some(item) = extra.items.get_mut(key) {
            item.forget(gone);
        }
        match gone {
            Extra::Lock(_) => {
                extra.locks.remove(key);
            }
            Extra::Teleport(_) => {
                extra.doors.remove(key);
            }
            Extra::Links(_) => extra.links.remove(key, id),
            Extra::PowerLinks(_) => {
                extra.power_links.remove(key);
            }
            Extra::Radius(_) => {
                extra.radii.remove(key);
            }
            Extra::Mods(_) => {
                extra.assemblies.remove(key);
            }
            Extra::ModRank(_) => {
                extra.part_ranks.remove(key);
            }
            // What the map shows goes back to its record, and not away.
            _ => {}
        }
        if let Some(role) = extra.roles.get_mut(key) {
            match gone {
                Extra::EncounterZone(_) => role.encounter_zone = None,
                Extra::Location(_) => role.location = None,
                Extra::LocationType(_) => role.kinds.clear(),
                _ => {}
            }
        }
        if let Some(actor) = actor.and_then(|key| extra.actors.get_mut(key)) {
            match gone {
                Extra::LevelModifier(_) => actor.level_choice = None,
                Extra::Ghost(_) => actor.is_ghost = false,
                Extra::Essential(_) => (actor.is_essential, actor.is_protected) = (None, None),
                Extra::Factions(_) => {
                    actor.faction_ranks.clear();
                    actor.crime_faction = CrimeFaction::AsBase;
                }
                Extra::Voice(_) => actor.voice = None,
                _ => {}
            }
        }
    }
}

fn saved_links(links: &Links, key: ReferenceKey) -> Option<Extra> {
    let link = |link: &LinkedObject| extra::LinkedReference {
        keyword: link.keyword.map_or(FormId(0), |keyword| keyword.id),
        reference: link.object.map_or(FormId(0), |object| object.id),
    };
    let links: Vec<_> = links.of(key).iter().map(link).collect();
    (!links.is_empty()).then_some(Extra::Links(links))
}
