//! Changes to somebody, and what follows from them.

use std::{mem, sync::Arc};

use f4_ai::{
    life::{self, ActorLife, Animation, Deed, Kill, LifeState, Others, Return, Scene, Subject},
    perks::{PerkResult, Perks},
    values::{ActorValues, Consequence, Delays, Known, Layer, Rules},
};
use f4_core::{formulas::experience, random::Random};
use f4_forms::{
    Any, Form, FormId, Link,
    actor_value::{ActorValue, ActorValueKind},
    magic::Spell,
    perk::Perk,
    person::Person,
};
use f4_save::actor::Attention;
use f4_world::{ActorKey, ReferenceKey};

use super::{PERSON_OF_PLAYER, Somebody, Unknown};
use crate::{
    Engine,
    progress::{ExperienceChange, News, Progress},
};

/// What others do about a death is written down. Nobody has a body yet that could show an animation.
struct Witness<'a> {
    random: &'a mut Random,
    deeds: Vec<Deed>,
}

impl Others for Witness<'_> {
    fn act(&mut self, deed: Deed) {
        self.deeds.push(deed);
    }

    fn animate(&mut self, _: Animation) -> Option<f32> {
        None
    }

    fn person(&self, _: ActorKey) -> life::Person {
        // Companions, commanders and enemies have no state yet.
        life::Person::default()
    }

    fn random_below(&mut self, count: u32) -> u32 {
        self.random.below(count)
    }
}

impl Engine {
    /// Does something to the values of somebody. What follows from it happens too, or waits in
    /// [`People::consequences`](super::People::consequences) for others.
    ///
    /// # Errors
    ///
    /// If nobody knows who they are. Then nothing changes.
    pub fn change_values(
        &mut self,
        who: ActorKey,
        change: impl FnOnce(&mut ActorValues<'_, Somebody<'_>>),
    ) -> Result<(), Unknown> {
        let mut values = self.people.values.get_mut(who).map(mem::take).unwrap_or_default();
        let mut consequences = Vec::new();
        let known = Somebody::new(self, who).map(|somebody| {
            let rules = Rules::new(&self.forms, self.people.tuning);
            change(&mut rules.values(&mut values, &somebody, &mut consequences));
        });
        if known.is_ok() || self.people.values.contains_key(who) {
            self.people.values.insert(who, values);
        }
        for consequence in consequences {
            self.follow_consequence(who, consequence);
        }
        known
    }

    /// Adds to what changed a value. See [`ActorValues::change`].
    ///
    /// # Errors
    ///
    /// If nobody knows who they are.
    pub fn change_value(
        &mut self,
        who: ActorKey,
        layer: Layer,
        value: Link<ActorValue>,
        by: f32,
        cause: Option<ActorKey>,
    ) -> Result<(), Unknown> {
        self.change_values(who, |values| values.change(layer, value, by, cause))
    }

    /// Does what follows from a changed value, as far as it is about people. Others find it in the list.
    fn follow_consequence(&mut self, who: ActorKey, consequence: Consequence) {
        match consequence {
            Consequence::LostHealth { by, .. } => self.die_without_health(who, by),
            Consequence::BleedingOut { before, change } => {
                self.change_life(who, |life, _| life.recover(before, change));
            }
            Consequence::FallsDown => self.change_life(who, |life, _| life.fall_down()),
            Consequence::StaysDown(seconds) => {
                if let Some(life) = self.people.lives.get_mut(who) {
                    life.down_seconds = seconds;
                }
            }
            Consequence::BleedoutRate(rate) => {
                if let Some(near) = self.people.lives.get_mut(who).and_then(|life| life.near.as_mut()) {
                    near.bleedout_rate = rate;
                }
            }
            Consequence::PlayerExperience { before, change } => self.follow_experience(before, change),
            _ => {}
        }
        self.people.consequences.push((who, consequence));
    }

    /// Lets somebody die if they have no health any more. Who cannot die falls down instead.
    pub fn die_without_health(&mut self, who: ActorKey, killer: Option<ActorKey>) {
        let health = self.value(who, Known::Health.link());
        if !self.is_dead(who) && health.is_some_and(|health| health <= 0.0) {
            self.kill(who, killer);
        }
    }

    /// Kills somebody, if that is possible for the killer.
    pub fn kill(&mut self, who: ActorKey, killer: Option<ActorKey>) {
        let kill = Kill { attacker: killer, damage: 0.0, is_told: true, is_limp: false };
        self.change_life(who, |life, scene| life.kill(&kill, scene));
    }

    /// Brings somebody back to life. But for the player, they have what they had at first.
    pub fn resurrect(&mut self, who: ActorKey) {
        let flags = self.references.get(who.into()).map(|reference| (reference.flags, reference.is_disabled()));
        let Some((flags, is_disabled)) = flags else { return };
        let is_unique = self.person(who).is_some_and(crate::factions::is_unique);
        let back = Return {
            is_placed_dead: flags & super::arrival::IS_PLACED_DEAD != 0,
            is_placed_unconscious: false,
            is_disabled,
            is_cell_loaded: self.is_cell_loaded(who.into()),
            has_lost_look: false,
            matters_in_location: false,
            is_boss: false,
            is_unique,
        };
        self.change_life(who, |life, _| life.resurrect(true, &back));
    }

    /// Lets somebody get up who fell down because nobody can kill them.
    pub fn end_bleedout(&mut self, who: ActorKey) {
        self.change_life(who, |life, _| life.get_up());
    }

    /// Notes whether somebody who fell down stays there until somebody helps them.
    pub fn set_needs_help(&mut self, who: ActorKey, needs_help: bool) {
        self.change_life(who, |actor, _| actor.life.needs_help = needs_help);
    }

    /// Lets somebody pass out, or come to.
    pub fn set_unconscious(&mut self, who: ActorKey, is_so: bool) {
        self.change_life(who, |life, _| life.set_unconscious(is_so));
    }

    /// Ties somebody up, or lets them go.
    pub fn set_restrained(&mut self, who: ActorKey, is_so: bool) {
        self.change_life(who, |life, _| life.set_restrained(is_so));
    }

    /// Whether the cell of something is loaded.
    pub fn is_cell_loaded(&self, of: ReferenceKey) -> bool {
        self.cells.place(of).is_some_and(|place| self.cells.nearby().is_loaded(place))
    }

    /// Changes how somebody lives. What is about values and things is done, and the rest waits in
    /// [`People::deeds`](super::People::deeds) for others.
    fn change_life(&mut self, who: ActorKey, change: impl FnOnce(&mut ActorLife<'_, Witness<'_>>, &Scene)) {
        let Some(player) = self.player() else { return };
        let Some(bleedout_health) = self.bleedout_health(who) else { return };
        let health = Known::Health.link();
        let [now, full] = [self.value(who, health), self.permanent_value(who, health)].map(Option::unwrap_or_default);
        let subject = Subject {
            attention: if who == player { Some(Attention::High) } else { self.people.levels.attention(who) },
            is_child: self.is_child(who).unwrap_or_default(),
            bleedout_health,
            ..Subject::new(who, player)
        };
        let sources = self.protection(who).unwrap_or_default();
        let by_record = |is_so| life::Sources { by_record: is_so, ..life::Sources::default() };
        let scene = Scene {
            essential: by_record(sources.is_essential),
            protected: by_record(sources.is_protected),
            health: now,
            full_health: full,
            hour: self.calendar.days_passed * 24.0,
            ..Scene::default()
        };
        let rules = self.life_rules();
        let mut life = self.life_or_new(who);
        let mut witness = Witness { random: &mut self.people.random, deeds: Vec::new() };
        change(&mut ActorLife { rules: &rules, who: &subject, life: &mut life, others: &mut witness }, &scene);
        let deeds = witness.deeds;
        self.people.lives.insert(who, life);
        for deed in deeds {
            self.do_about_life(who, deed);
        }
    }

    fn life_rules(&self) -> life::Rules {
        let settings = &self.forms.settings;
        life::Rules { mortality: settings.group(), patience: settings.group(), rewards: settings.group() }
    }

    fn do_about_life(&mut self, who: ActorKey, deed: Deed) {
        let done = match deed {
            Deed::ChangeHealth { by, cause } => self.change_value(who, Layer::Damage, Known::Health.link(), by, cause),
            Deed::Recover => self.recover_all(who),
            Deed::RestoreHealth => self.change_values(who, |values| {
                let health = Known::Health.link();
                values.restore(health, -values.change_of(Layer::Damage, health));
            }),
            Deed::ForgetValues => self.change_values(who, |values| values.forget_bases()),
            Deed::ResetInventory => {
                self.refill_items(who.into(), false);
                Ok(())
            }
            Deed::AddDeathItems => {
                if let Some(list) = self.person(who).and_then(|person| person.data.death_items) {
                    self.give_items(who.into(), list.id, 1);
                }
                Ok(())
            }
            other => {
                self.people.deeds.push((who, other));
                Ok(())
            }
        };
        // Who died or came back was known a moment ago.
        debug_assert!(done.is_ok(), "somebody vanished while they died");
    }

    /// Gives somebody all their health and limbs back.
    fn recover_all(&mut self, who: ActorKey) -> Result<(), Unknown> {
        let forms = Arc::clone(&self.forms);
        let is_player = self.is_player(who);
        self.change_values(who, |values| {
            let conditions = forms.actor_values.iter().filter(|value| value.data.kind == ActorValueKind::Condition);
            let conditions = conditions.map(|value| Link::new(value.id));
            let damage = |value| values.change_of(Layer::Damage, value);
            let (health, rads) = (Known::Health.link(), Known::Rads.link());
            for (value, amount) in life::full_recovery(damage, health, rads, conditions, is_player) {
                values.restore(value, amount);
            }
        })
    }

    /// The player got or lost experience, which can give them levels.
    fn follow_experience(&mut self, before: f32, added: f32) {
        let levels: experience::Levels = self.forms.settings.group();
        let change = ExperienceChange { before, added, now: before + added, waits_for_message: false };
        let mut progress = Progress { level: self.people.player_level(), perk_points: self.people.perk_points };
        let first = self.people.news.len();
        progress.experience_changed(change, &levels, &mut self.people.news);
        self.people.perk_points = progress.perk_points;
        if self.people.news[first..].contains(&News::LevelsDone) {
            self.set_player_level(progress.level);
            self.fill_player_up();
        }
    }

    /// Gives the player the levels for which they have the experience.
    ///
    /// # Errors
    ///
    /// If there is no player.
    pub fn update_player_level(&mut self) -> Result<(), Unknown> {
        let experience = self.value(self.player().ok_or(Unknown)?, Known::Experience.link()).ok_or(Unknown)?;
        self.follow_experience(experience, 0.0);
        Ok(())
    }

    /// Gives the player the experience for a level, if it is higher than theirs.
    ///
    /// # Errors
    ///
    /// If there is no player.
    pub fn raise_player_to(&mut self, level: u32) -> Result<(), Unknown> {
        let player = self.player().ok_or(Unknown)?;
        let value = Known::Experience.link();
        let experience = self.value(player, value).ok_or(Unknown)?;
        let progress = Progress { level: self.people.player_level(), perk_points: self.people.perk_points };
        let missing = progress.experience_for(level, experience, &self.forms.settings.group());
        for amount in [missing.repair, missing.award].into_iter().flatten() {
            self.change_value(player, Layer::Permanent, value, amount, None)?;
        }
        Ok(())
    }

    /// What one uses up is full again after a new level.
    fn fill_player_up(&mut self) {
        let Some(player) = self.player() else { return };
        // The player is known, as they have just got experience.
        _ = self.change_values(player, |values| {
            for value in [Known::Health, Known::ActionPoints, Known::Stamina].map(Known::link) {
                values.restore(value, -values.change_of(Layer::Damage, value));
            }
        });
    }

    /// Gives the player a level, whatever their experience. Everybody whose level follows theirs gets another one.
    pub fn set_player_level(&mut self, level: u16) {
        let Some(player) = self.people.bases.get_mut(PERSON_OF_PLAYER) else { return };
        player.data.stats.level = level;
        self.people.bases.follow_player(level, &self.forms);
        for appeared in self.people.appeared.values_mut() {
            self.people.bases.take_vitals(&mut appeared.person, level, &self.forms);
        }
        let player = self.player();
        let health = Known::Health.link();
        for who in self.people.values.keys().collect::<Vec<_>>() {
            if Some(who) == player {
                if let Some(values) = self.people.values.get_mut(who) {
                    values.stored.forget_base(health);
                }
            } else {
                // Who is in the table is known.
                _ = self.change_values(who, |values| values.forget_skills());
            }
        }
    }

    /// Changes the record of a person for everybody who is made from them, but not for who became somebody else by
    /// chance. Gives whether there is such a person.
    pub fn change_base(&mut self, person: Link<Person>, change: impl Fn(&mut Form<Person>)) -> bool {
        let player_level = self.people.player_level();
        let Some(base) = self.people.bases.get_mut(person.id) else { return false };
        change(base);
        let mut changed = base.clone();
        self.people.bases.take_vitals(&mut changed, player_level, &self.forms);
        if let Some(base) = self.people.bases.get_mut(person.id) {
            *base = changed;
        }
        for appeared in self.people.appeared.values_mut().filter(|appeared| appeared.person.id == person.id) {
            change(&mut appeared.person);
            self.people.bases.take_vitals(&mut appeared.person, player_level, &self.forms);
        }
        true
    }

    /// Gives somebody a perk for good, at a rank or at the next one.
    pub fn add_perk(&mut self, who: ActorKey, perk: Link<Perk>, rank: Option<u8>) {
        let forms = Arc::clone(&self.forms);
        self.change_perks(who, |perks| {
            perks.add(&forms, perk, rank).map_or_else(Vec::new, |change| perks.apply(&forms, change))
        });
    }

    /// Takes a perk from somebody that they got for good.
    pub fn remove_perk(&mut self, who: ActorKey, perk: Link<Perk>) {
        let forms = Arc::clone(&self.forms);
        self.change_perks(who, |perks| perks.remove(&forms, perk));
    }

    fn change_perks(&mut self, who: ActorKey, change: impl FnOnce(&mut Perks) -> Vec<PerkResult>) {
        let recorded = self.person(who).map(recorded_perks);
        let Some((entry, recorded)) = self.people.perks.entry(who).zip(recorded) else { return };
        let results = change(entry.or_insert_with(|| Perks::new(recorded)));
        self.note_perk_results(who, results);
        // They are in the world.
        _ = self.change_values(who, |values| values.forget_for_perks());
    }

    /// Gives and takes the abilities of perks. Others hear of them, and of quests that begin.
    pub(super) fn note_perk_results(&mut self, who: ActorKey, results: Vec<PerkResult>) {
        for result in results {
            match result {
                PerkResult::Gains(ability) => _ = self.add_spell(who, Link::new(ability.id)),
                PerkResult::Loses(ability) => _ = self.remove_spell(who, Link::new(ability.id)),
                PerkResult::Quest(..) => {}
            }
            self.people.perk_results.push((who, result));
        }
    }

    /// Teaches somebody a spell. Gives whether they did not know it yet.
    pub fn add_spell(&mut self, who: ActorKey, spell: Link<Any>) -> bool {
        if self.knows_spell(who, spell) {
            return false;
        }
        let Some(entry) = self.people.spells.entry(who) else { return false };
        entry.or_default().push(spell);
        true
    }

    /// Lets somebody forget a spell that they learned. What their record gives them stays. Gives whether they did.
    pub fn remove_spell(&mut self, who: ActorKey, spell: Link<Any>) -> bool {
        let Some(learned) = self.people.spells.get_mut(who) else { return false };
        let Some(place) = learned.iter().position(|other| *other == spell) else { return false };
        learned.remove(place);
        true
    }

    /// The spells of somebody: first what they learned, then what person and race have.
    pub fn spells(&self, who: ActorKey) -> Vec<Link<Any>> {
        let learned = self.people.spells.get(who).into_iter().flatten().copied();
        let person = self.person(who).map(|person| &person.data);
        let race = person.and_then(|person| self.forms.get(person.race?)).map(|race| &race.data.spells);
        let recorded = person.map(|person| &person.spells).into_iter().chain(race).flatten().copied().flatten();
        learned.chain(recorded.filter(|spell| self.forms.get(Link::<Spell>::new(spell.id)).is_some())).collect()
    }

    /// Whether somebody has a spell.
    pub fn knows_spell(&self, who: ActorKey, spell: Link<Any>) -> bool {
        self.spells(who).contains(&spell)
    }

    /// Lets time go on for people: what they used up comes back to the player, and to all whose cell is loaded.
    pub fn let_people_recover(&mut self, seconds: f32) {
        let player = self.player();
        let all = self.people.values.keys();
        let near: Vec<_> = all.filter(|&who| Some(who) == player || self.is_cell_loaded(who.into())).collect();
        for who in near.into_iter().filter(|&who| !self.is_dead(who)).collect::<Vec<_>>() {
            if let Some(values) = self.people.values.get_mut(who) {
                values.delays.get_or_insert_with(Delays::default);
            }
            // Who has values is known.
            _ = self.change_values(who, |values| values.recover(seconds));
            if self.life(who) == LifeState::EssentialDown {
                self.change_life(who, |life, _| life.wait_to_get_up(seconds));
            }
        }
    }

    /// Forgets what happened in the last frame. Whoever wants to hear of it has to look before this.
    pub fn forget_news_of_people(&mut self) {
        let super::People { consequences, news, deeds, perk_results, .. } = &mut self.people;
        consequences.clear();
        news.clear();
        deeds.clear();
        perk_results.clear();
        self.inventories.events.clear();
    }

    /// The number of the form that somebody is made from.
    pub fn base_of(&self, who: ActorKey) -> Option<FormId> {
        Some(self.references.get(who.into())?.base?.id)
    }
}

/// The perks that the record of a person gives.
pub(super) fn recorded_perks(person: &Form<Person>) -> Vec<(Link<Perk>, u8)> {
    person.data.perks.iter().filter_map(|&(perk, rank)| Some((perk?, rank))).collect()
}
