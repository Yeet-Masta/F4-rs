//! People and containers come into the world, and leave it.
//!
//! The order is that of the original, as the same dice decide about all of them: first everybody who came with a cell
//! becomes who they are, one after the other, and then everybody and every container gets their things.

use std::{mem, sync::Arc};

use f4_ai::{
    life::{Close, Life, LifeState, Near},
    perks::Perks,
    values::Values,
};
use f4_core::{formulas::difficulty::DifficultyFactors, random::Random};
use f4_forms::{
    draw::{ChallengeSettings, Conditions},
    inheritance::{self, Choice},
    instance::{Assembler, Assembly, Buildable, PartSettings, Wanted},
    legendary::{LegendaryRules, LegendarySettings},
    levels::LevelSettings,
    territory::Territories,
};
use f4_world::{ActorKey, ReferenceKey, cells::Change};

use super::{Appeared, Away, People, Present, ZoneLevel, changing::recorded_perks, things::Luck};
use crate::{Engine, saved::Globals};

/// The flag in the record of somebody who is dead from the start.
pub const IS_PLACED_DEAD: u32 = 1 << 9;

impl Engine {
    /// Lets people and containers follow what happened to cells: those that came are made, or are as they were when they
    /// left, and nothing is left of those that are gone.
    ///
    /// Whoever loads a save has to call [`load_person`](Self::load_person) and [`load_items`](Self::load_items) for those
    /// that came before this.
    pub fn let_people_follow(&mut self, changes: &[Change]) {
        self.choose_level_of_zone();
        for change in changes {
            match change {
                Change::Loaded { place, came, reset } => {
                    for &key in reset.iter().flat_map(|reset| &reset.references) {
                        if let Some(reference) = self.references.get(key) {
                            self.people.away.remove(&reference.id());
                        }
                    }
                    self.let_come(came);
                    // Who is always there has been in the world before, but only gets things now.
                    for key in self.cells.contents(*place).to_vec() {
                        if self.people.present.contains_key(key) && self.is_filled_at_once(key) {
                            self.fill(key);
                        }
                    }
                }
                // The keys find nothing any more, but the tables still know them.
                Change::Unloaded { gone, .. } => self.let_go(gone),
                Change::Attached(_) | Change::Detached(_) => {}
            }
        }
    }

    /// Lets everybody and everything of this list come into the world, in this order. Who is there already stays as
    /// they are. Who is always there and whose cell is not loaded gets their things once it is.
    pub fn let_come(&mut self, came: &[ReferenceKey]) {
        let forms = Arc::clone(&self.forms);
        let territories = Territories::new(&forms);
        let mut are_new = Vec::new();
        for &key in came {
            let Some(id) = self.references.get(key).map(|reference| reference.id()) else { continue };
            let who = self.references.actor(key);
            if self.people.present.contains_key(key) {
                continue;
            }
            self.people.present.insert(key, Present { id, who, parts: None });
            if let Some(away) = self.people.away.remove(&id) {
                self.put_back(key, who, away);
            } else if let Some(who) = who {
                self.make_person(who, &territories);
            }
            are_new.push(key);
        }
        for key in are_new {
            let is_far = self.cells.place(key).is_some_and(|place| !self.cells.nearby().is_loaded(place));
            if !is_far && self.is_filled_at_once(key) {
                self.fill(key);
            }
        }
    }

    /// Makes somebody from their record. What a save has said of them already stays.
    fn make_person(&mut self, who: ActorKey, territories: &Territories<'_>) {
        let parts = self.references.extra.assemblies.get(who.into()).cloned();
        if parts.is_some() {
            self.set_parts(who.into(), parts);
        } else if !self.people.appeared.contains_key(who) {
            // As in the original, the dice choose parts twice for those who become somebody else.
            self.assemble(who, &Conditions::default());
        }
        if !self.people.appeared.contains_key(who)
            && let Some(appeared) = self.choose_person(who, territories)
        {
            let conditions = appeared.chosen.conditions.clone();
            self.people.appeared.insert(who, Box::new(appeared));
            self.assemble(who, &conditions);
        }
        let is_player = self.is_player(who);
        let is_dead = self.references.get(who.into()).is_some_and(|thing| thing.flags & IS_PLACED_DEAD != 0);
        let is_from_save = self.people.lives.contains_key(who);
        if !is_from_save {
            let state = if is_dead { LifeState::Dead } else { LifeState::Alive };
            // The game always looks at the player most closely, though they are in none of its lists.
            let (near, close) = (is_player.then(Near::default), is_player.then(Close::default));
            self.people.lives.insert(who, Life { state, near, close, ..Life::default() });
        }
        if !is_player && !self.life(who).is_dead_for_good() {
            self.people.levels.begin(who);
        }
        if !self.people.values.contains_key(who) {
            self.people.values.insert(who, Values::default());
        }
        if !self.people.perks.contains_key(who)
            && let Some(person) = self.person(who)
        {
            let mut perks = Perks::new(recorded_perks(person));
            let mut results = Vec::new();
            for change in perks.apply_all_again() {
                results.extend(perks.apply(&self.forms, change));
            }
            self.people.perks.insert(who, perks);
            // A save has the spells that somebody got by then, and those of perks are only among them if they have been near.
            if !is_from_save {
                self.note_perk_results(who, results);
            }
        }
    }

    /// Chooses templates for somebody who has leveled lists for them. Nothing for all others.
    fn choose_person(&mut self, who: ActorKey, territories: &Territories<'_>) -> Option<Appeared> {
        let base = self.references.get(who.into())?.base?;
        let place = self.place_for_level(who.into(), territories);
        let actor = self.references.extra.actors.get(who);
        let is_dead = self.references.get(who.into())?.flags & IS_PLACED_DEAD != 0;

        let mut random = mem::replace(&mut self.people.random, Random::new(0));
        let mut encounters = self.people.encounters;
        let Self { forms, globals, calendar, people, .. } = &*self;
        let settings = &forms.settings;
        let now = |global| Globals::get(globals, global, calendar, forms);
        let luck = Luck { forms, globals: &now };
        let draw = luck.draw(people);
        let (factors, legendary) = (settings.group::<DifficultyFactors>(), settings.group::<LegendarySettings>());
        let choice = Choice {
            draw: &draw,
            place,
            level_settings: &settings.group::<LevelSettings>(),
            difficulty: actor.and_then(|actor| actor.level_choice),
            challenge_settings: &settings.group::<ChallengeSettings>(),
            legendary: (!is_dead).then_some(LegendaryRules {
                difficulty: people.difficulty,
                factors: &factors,
                settings: &legendary,
            }),
            fallback: Luck::default_object(forms, "FallBackLeveledActorBase"),
        };
        let all = inheritance::People::from_complete(forms, &people.bases);
        let appeared = people.bases.get(base.id).and_then(|person| {
            let chosen = all.choose(&person.data, &choice, &mut encounters, &mut random)?;
            Some(Appeared { person: all.appear(person, &chosen, people.player_level()), chosen })
        });
        self.people.random = random;
        self.people.encounters = encounters;
        appeared
    }

    /// Puts somebody together from parts, if their kind has some, such as robots. Without conditions, they get the usual
    /// ones.
    fn assemble(&mut self, who: ActorKey, conditions: &Conditions) {
        let mut random = mem::replace(&mut self.people.random, Random::new(0));
        let Self { forms, globals, calendar, people, .. } = &*self;
        let now = |global| Globals::get(globals, global, calendar, forms);
        let luck = Luck { forms, globals: &now };
        let draw = luck.draw(people);
        let assembler = Assembler { draw: &draw, settings: forms.settings.group::<PartSettings>() };
        let wanted = if *conditions == Conditions::default() { Wanted::Default } else { Wanted::Fitting };
        let person = self.person(who);
        let parts =
            person.and_then(|person| assembler.choose(Buildable::from(person), conditions, wanted, &mut random));
        self.people.random = random;
        self.set_parts(who.into(), parts);
    }

    /// The parts of somebody are known to the world, and kept here for when they leave it.
    fn set_parts(&mut self, whose: ReferenceKey, parts: Option<Assembly>) {
        if let Some(present) = self.people.present.get_mut(whose) {
            present.parts.clone_from(&parts);
        }
        if let Some(parts) = parts {
            self.references.extra.assemblies.insert(whose, parts);
        }
    }

    /// Gives the area where the player is a level, if it has none since its last reset.
    fn choose_level_of_zone(&mut self) {
        let Some(link) = self.cells.zones.here() else { return };
        let Some(zone) = self.forms.get(link) else { return };
        let mut state = self.zone_state(link);
        if state.level == 0 {
            state.choose_level(&zone.data, self.people.player_level(), &self.forms.settings.group());
            let reset = self.cells.zones.times(link).map_or(0, |times| times.reset);
            self.people.zones.insert(link, ZoneLevel { level: state.level, reset });
        }
    }

    /// Lets all of this list leave the world with their cell. What is different about them waits for when they are
    /// back.
    pub(super) fn let_go(&mut self, gone: &[ReferenceKey]) {
        for &key in gone {
            let Some(present) = self.people.present.remove(key) else { continue };
            let id = present.id;
            let away = self.take_all_of(key, present);
            if away.says_something() {
                self.people.away.insert(id, away);
            }
        }
    }

    /// Takes everything out of the tables that they have about somebody or something.
    fn take_all_of(&mut self, key: ReferenceKey, present: Present) -> Away {
        let People { appeared, values, perks, spells, lives, levels, .. } = &mut self.people;
        let things = self.inventories.take(key);
        let Some(who) = present.who else { return Away { things, ..Away::default() } };
        levels.end(who);
        Away {
            appeared: appeared.remove(who),
            parts: present.parts,
            values: values.remove(who),
            perks: perks.remove(who),
            spells: spells.remove(who),
            life: lives.remove(who),
            things,
        }
    }

    /// Somebody or something is as it was when it left.
    fn put_back(&mut self, key: ReferenceKey, who: Option<ActorKey>, away: Away) {
        let Away { appeared, parts, values, perks, spells, life, things } = away;
        if let Some(things) = things {
            self.inventories.put(key, things);
        }
        let Some(who) = who else { return };
        self.set_parts(key, parts);
        let is_dead = life.as_ref().is_some_and(|life| life.state.is_dead_for_good());
        let people = &mut self.people;
        appeared.map(|appeared| people.appeared.insert(who, appeared));
        values.map(|values| people.values.insert(who, values));
        perks.map(|perks| people.perks.insert(who, perks));
        spells.map(|spells| people.spells.insert(who, spells));
        life.map(|life| people.lives.insert(who, life));
        if !is_dead {
            people.levels.begin(who);
        }
    }

    /// Somebody or something is gone for good, and everything that was kept of it.
    pub fn forget_person(&mut self, key: ReferenceKey) {
        if let Some(present) = self.people.present.remove(key) {
            self.take_all_of(key, present);
        }
    }
}

impl Away {
    /// Whether anything is not as the record says, or was decided by chance.
    fn says_something(&self) -> bool {
        let Self { appeared, parts, values, perks, spells, life, things } = self;
        let has_learned = perks.as_ref().is_some_and(|perks| {
            let saved = perks.saved();
            !saved.ranks.is_empty() || !saved.permanent.is_empty() || !saved.temporary.is_empty()
        });
        let has_changed = values.as_ref().is_some_and(|values| *values != Values::default());
        let has_fallen = life.as_ref().is_some_and(|life| *life != Life::default());
        appeared.is_some()
            || parts.is_some()
            || things.is_some()
            || spells.as_ref().is_some_and(|spells| !spells.is_empty())
            || has_learned
            || has_changed
            || has_fallen
    }
}
