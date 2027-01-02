//! What a save says of people goes into the running game, and comes out of it again.
//!
//! Who thinks is only known in part: the save has what they think in front of how they are, and nobody can read that
//! yet. Of them, this knows who they are and what they carry. All else is as their record says, and the next save has
//! the same bytes about them again.

use f4_ai::{
    life::{Life, LifeState},
    perks::Perks,
    values::{StoredValues, Values},
};
use f4_forms::{
    Any, Form, FormId, Link,
    inheritance::{self, Chosen, PersonPart},
    person::{Person, PersonStats},
};
use f4_save::{
    LongList, SavedPlugins, Text,
    actor::{Circumstances, Condition, OnlyActor},
    base_actor::{ChangedBaseActor, Configuration, FactionRank},
    extra::LeveledActor,
    inventory,
};
use f4_world::{ActorKey, ReferenceKey, saved::SavedReferences};

use super::{Appeared, Away, People, Present, changing::recorded_perks, things::Carrier};
use crate::{Engine, saved::SavedInventory};

/// What a save says of somebody, beside what they share with things.
#[derive(Clone, Copy, Debug, Default)]
pub struct SavedPerson<'a> {
    /// How they are.
    pub only: Option<&'a OnlyActor>,
    /// Who was chosen for them from leveled lists.
    pub leveled: Option<&'a LeveledActor>,
}

impl Engine {
    /// Changes the records of people to how a save has them. This has to happen before those who are made from them come.
    /// The level of the player is among it.
    pub fn load_bases(&mut self, changed: &[(FormId, ChangedBaseActor)]) {
        for (id, changed) in changed {
            self.change_base(Link::new(*id), |person| apply(person, changed));
        }
        self.set_player_level(self.people.player_level());
    }

    /// Takes over what a save says of somebody who has just been put into the world, and has not
    /// [come](Self::let_come) yet.
    pub fn load_person(&mut self, who: ActorKey, saved: SavedPerson<'_>) {
        if let Some(leveled) = saved.leveled {
            self.load_appeared(who, leveled);
        }
        let (condition, circumstances) = match saved.only {
            Some(OnlyActor::Idle { condition, circumstances, .. }) => (condition, Some(circumstances)),
            Some(OnlyActor::Moving { condition, .. } | OnlyActor::Fighting { condition, .. }) => (condition, None),
            Some(OnlyActor::Thinking { .. }) | None => return,
        };
        let apart = [&condition.health, &condition.action_points, &condition.stamina, &condition.radiation];
        let apart = apart.map(|&modifiers| modifiers.into());
        let values = Values {
            stored: StoredValues::from_saved(&condition.values, &self.forms),
            apart,
            is_damaged: apart.map(|changes: f4_ai::values::Changes| changes.damage != 0.0),
            delays: None,
        };
        self.people.values.insert(who, values);
        let spells: Vec<_> = condition.added_spells.0.iter().map(|&spell| Link::new(spell)).collect();
        if !spells.is_empty() {
            self.people.spells.insert(who, spells);
        }
        let killer = self.references.key(condition.killer).and_then(|killer| self.references.actor(killer));
        let state = LifeState::from_number(condition.state.life).unwrap_or_default();
        self.people.lives.insert(who, Life { state, killer, ..Life::default() });
        if let Some(perks) = circumstances.and_then(|circumstances| circumstances.perks.as_ref()) {
            let recorded = self.people.person_by_record(who, &self.references).map(recorded_perks).unwrap_or_default();
            let mut perks = Perks::from_saved(perks, &self.forms, recorded);
            for change in perks.apply_all_again() {
                // The save has the abilities that came of this among the spells.
                _ = perks.apply(&self.forms, change);
            }
            self.people.perks.insert(who, perks);
        }
    }

    /// Takes over what a save says that somebody or something carries, before they [come](Self::let_come).
    pub fn load_items(&mut self, whose: ReferenceKey, saved: LongList<inventory::Item>, plugins: &SavedPlugins) {
        let (inventory, saved) = SavedInventory::load(saved, plugins);
        self.inventories.put(whose, Carrier { inventory, saved });
    }

    /// What somebody or something carries, for a save.
    pub fn saved_items(&self, whose: ReferenceKey) -> Option<LongList<inventory::Item>> {
        let Carrier { inventory, saved } = self.inventories.carrier(whose)?;
        Some(saved.saved(inventory, self.references.get(whose)?.id()))
    }

    /// Notes how everybody is and what everything carries, for the next save: those in the world, and those whose cell is
    /// not there. What `saved` does not know of somebody is as it was.
    pub fn keep_people(&self, saved: &mut SavedReferences) {
        let People { present, away, values, perks, spells, lives, .. } = &self.people;
        for (key, Present { id, who, .. }) in present {
            if let Some(items) = self.saved_items(key) {
                saved.keep_inventory(*id, items);
            }
            if let Some(who) = *who {
                let state = State {
                    values: values.get(who),
                    perks: perks.get(who),
                    spells: spells.get(who),
                    life: lives.get(who),
                };
                self.keep_person(*id, state, saved);
            }
        }
        for (&id, Away { values, perks, spells, life, things, .. }) in away {
            if let Some(Carrier { inventory, saved: rest }) = things {
                saved.keep_inventory(id, rest.saved(inventory, id));
            }
            let state =
                State { values: values.as_ref(), perks: perks.as_ref(), spells: spells.as_ref(), life: life.as_ref() };
            self.keep_person(id, state, saved);
        }
    }

    fn keep_person(&self, id: FormId, state: State<'_>, saved: &mut SavedReferences) {
        let Some(mut now) = saved.person(id).cloned() else { return };
        match &mut now {
            OnlyActor::Idle { condition, circumstances, .. } => {
                self.save_condition(state, condition);
                save_perks(state, circumstances);
            }
            OnlyActor::Moving { condition, .. } | OnlyActor::Fighting { condition, .. } => {
                self.save_condition(state, condition);
            }
            OnlyActor::Thinking { .. } => return,
        }
        saved.keep_person(id, now);
    }

    fn save_condition(&self, state: State<'_>, condition: &mut Condition) {
        if let Some(values) = state.values {
            let [health, action_points, stamina, radiation] = values.apart.map(Into::into);
            condition.health = health;
            condition.action_points = action_points;
            condition.stamina = stamina;
            condition.radiation = radiation;
            condition.values = values.stored.saved();
        }
        let spells = state.spells.into_iter().flatten();
        condition.added_spells = LongList(spells.map(|spell| spell.id).collect());
        if let Some(life) = state.life {
            condition.state.life = life.state.number();
            // A killer who is not in the world is still the one that the save had.
            if let Some(killer) = life.killer.and_then(|killer| self.references.get(killer.into())) {
                condition.killer = killer.id();
            }
        }
    }

    /// Makes somebody again who was chosen from leveled lists.
    fn load_appeared(&mut self, who: ActorKey, leveled: &LeveledActor) {
        let level = self.people.player_level();
        let Some(person) = self.people.bases.get(leveled.original) else { return };
        let mut chosen = Chosen::default();
        for (place, template) in chosen.people.iter_mut().zip(leveled.templates) {
            *place = (template != FormId(0)).then_some(template);
        }
        const _: () = assert!(PersonPart::COUNT == 13, "a save has a template for each part");
        let all = inheritance::People::from_complete(&self.forms, &self.people.bases);
        let mut person = all.appear(person, &chosen, level);
        apply(&mut person, &leveled.changed);
        self.people.bases.take_vitals(&mut person, level, &self.forms);
        self.people.appeared.insert(who, Box::new(Appeared { person, chosen }));
    }
}

/// What the tables have of somebody.
#[derive(Clone, Copy)]
struct State<'a> {
    values: Option<&'a Values>,
    perks: Option<&'a Perks>,
    spells: Option<&'a Vec<Link<Any>>>,
    life: Option<&'a Life>,
}

fn save_perks(state: State<'_>, circumstances: &mut Circumstances) {
    let Some(perks) = state.perks.map(Perks::saved) else { return };
    let has_some = !(perks.ranks.is_empty() && perks.permanent.is_empty() && perks.temporary.is_empty());
    // Who ever had perks keeps the empty lists.
    if has_some || circumstances.perks.is_some() {
        circumstances.perks = Some(perks);
    }
}

/// Changes a person to how a save has them. Faces and bodies are for whoever draws them.
fn apply(person: &mut Form<Person>, changed: &ChangedBaseActor) {
    let person = &mut person.data;
    if let Some(configuration) = &changed.configuration {
        let &Configuration {
            flags, experience_offset, level, level_range, disposition, from_template, bleedout, ..
        } = configuration;
        let [least_level, highest_level] = level_range;
        person.stats = PersonStats {
            flags,
            experience: experience_offset,
            level,
            least_level,
            highest_level,
            disposition,
            from_templates: from_template,
            bleedout,
            ..person.stats
        };
    }
    if let Some(factions) = &changed.factions {
        let ranks = factions.iter().map(|&FactionRank { faction, rank }| (Link::new(faction), rank));
        person.factions = ranks.collect();
    }
    if let Some(spells) = &changed.spells {
        person.spells = spells.spells.iter().map(|spell| spell.link()).collect();
    }
    if let Some(behavior) = &changed.behavior {
        let own = &mut person.behavior;
        own.aggression = behavior.aggression;
        own.confidence = behavior.confidence;
        own.energy = behavior.energy;
        own.morality = behavior.morality;
        own.assistance = behavior.assistance;
    }
    if let Some(Text(name)) = &changed.name {
        person.title = Some(String::from_utf8_lossy(name).into_owned());
    }
    if let Some(is_female) = changed.is_female {
        let flags = person.stats.flags & !PersonStats::IS_FEMALE;
        person.stats.flags = flags | if is_female { PersonStats::IS_FEMALE } else { 0 };
    }
    if let Some(class) = changed.class {
        person.class = class.link();
    }
    if let Some([race, _]) = changed.races {
        person.race = race.link();
    }
    if let Some(outfit) = changed.outfit {
        person.outfit = outfit.link();
    }
    if let Some(outfit) = changed.sleep_outfit {
        person.sleep_outfit = outfit.link();
    }
}
