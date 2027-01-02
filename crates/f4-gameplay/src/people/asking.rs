//! What one can ask about somebody.

use f4_ai::{
    life::{Immunity, Life, LifeState, Protection, Sources},
    perks::{Perks, Place},
    values::{Fall, Known, Owner, Records, Rules, State, Traits, Values},
};
use f4_core::{formulas::difficulty::Difficulty, random::Random};
use f4_forms::{
    Form, Forms, Link,
    actor_value::ActorValue,
    class::Class,
    levels::{self, LevelSettings},
    perk::Perk,
    person::{Person, PersonStats},
    race::{Race, RaceNumbers},
    territory::{Surroundings, Territories},
    zone::EncounterZone,
    zone_state::ZoneState,
};
use f4_world::{ActorKey, ReferenceKey, cells};

use super::PLAYER;
use crate::{
    Engine,
    factions::Member,
    inventory::worth::{Perceived, WeightRules},
};

/// Nobody knows who somebody is, as they are not in the world or their base is in no plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unknown;

/// Somebody, with all that their values depend on.
///
/// How they are is looked up once, as the rules ask for it many times.
#[derive(Debug)]
pub struct Somebody<'a> {
    forms: &'a Forms,
    records: Records<'a>,
    perks: Option<&'a Perks>,
    state: State,
}

impl<'a> Somebody<'a> {
    /// Somebody in the world.
    ///
    /// # Errors
    ///
    /// If nobody knows who they are.
    pub fn new(engine: &'a Engine, who: ActorKey) -> Result<Self, Unknown> {
        let person = &engine.person(who).ok_or(Unknown)?.data;
        let race = engine.race_of(person);
        let class = person.class.and_then(|class| engine.forms.get(class)).map(|class| &class.data);
        let records = Records { person, race, class };
        let perks = engine.people.perks.get(who);
        Ok(Self { forms: &engine.forms, records, perks, state: engine.state(who, person, race, class) })
    }

    /// The records that their values come from.
    pub fn records(&self) -> Records<'a> {
        self.records
    }
}

impl Owner for Somebody<'_> {
    fn state(&self) -> State {
        self.state
    }

    fn recorded(&self, value: Link<ActorValue>, traits: Traits) -> f32 {
        self.records.value(value, traits)
    }

    fn of_race(&self, value: Link<ActorValue>) -> f32 {
        let properties = self.records.race.map_or(&[][..], |race| &race.properties.0);
        properties.iter().find(|(link, _)| *link == value).map_or(0.0, |&(_, number)| number)
    }

    fn armor_rating(&self) -> f32 {
        // Nobody wears anything yet: that is for whoever dresses people.
        0.0
    }

    fn ask_perks(&self, place: Place, number: f32) -> f32 {
        let Some(perks) = self.perks else { return number };
        // Whoever can answer conditions works on the whole game, and is not asked while values are worked out. An
        // entry that has some does not count here.
        perks.ask(
            self.forms,
            place,
            number,
            |entry| entry.conditions.iter().all(|conditions| conditions.0.is_empty()),
            |_| 0.0,
            &mut Random::new(0),
        )
    }

    fn can_change(&self, _: Link<ActorValue>) -> bool {
        // Nobody loses limbs yet.
        true
    }
}

impl Engine {
    /// Who somebody is, with what they take from others.
    pub fn person(&self, who: ActorKey) -> Option<&Form<Person>> {
        self.people.person(who, &self.references)
    }

    /// The player, if they are in the world.
    pub fn player(&self) -> Option<ActorKey> {
        self.references.actor(self.references.key(PLAYER)?)
    }

    /// Whether somebody is the player.
    pub(super) fn is_player(&self, who: ActorKey) -> bool {
        self.references.get(who.into()).is_some_and(|reference| reference.id() == PLAYER)
    }

    fn race_of(&self, person: &Person) -> Option<&Race> {
        self.forms.get(person.race?).map(|race| &race.data)
    }

    /// The level of somebody, which can follow that of the player.
    pub fn level(&self, who: ActorKey) -> Option<u16> {
        self.person(who).map(|person| person.data.stats.level_beside(self.people.player_level()))
    }

    /// How much somebody lives. Who has no entry lives as usual.
    pub fn life(&self, who: ActorKey) -> LifeState {
        self.people.lives.get(who).map_or(LifeState::Alive, |life| life.state)
    }

    /// Whether most of the game takes somebody for dead.
    pub fn is_dead(&self, who: ActorKey) -> bool {
        self.life(who).is_dead()
    }

    /// Whether somebody is a child, as their race says.
    pub fn is_child(&self, who: ActorKey) -> Option<bool> {
        const IS_CHILD: u32 = 1 << 2;
        let person = &self.person(who)?.data;
        Some(self.race_of(person).is_some_and(|race| race.numbers.flags & IS_CHILD != 0))
    }

    /// Whether everything passes through somebody.
    pub fn is_ghost(&self, who: ActorKey) -> Option<bool> {
        let by_record = self.person(who)?.data.stats.flags & PersonStats::IS_GHOST != 0;
        Some(by_record || self.references.extra.actors.get(who).is_some_and(|actor| actor.is_ghost))
    }

    /// Whether nothing harms somebody.
    pub fn is_invulnerable(&self, who: ActorKey) -> Option<bool> {
        let by_record = self.person(who)?.data.stats.flags & PersonStats::IS_INVULNERABLE != 0;
        Some(Immunity { by_record, is_ghost: self.is_ghost(who)?, is_child: self.is_child(who)? }.holds())
    }

    /// The condition of the torso of somebody whose whole body falls to pieces when they are blown up.
    pub fn condition_of_bursting_torso(&self, who: ActorKey) -> Option<Link<ActorValue>> {
        /// The torso, among the kinds of parts.
        const TORSO: u8 = 0;
        /// It can explode, and it is one on whose condition that depends.
        const BURSTS: u8 = 1 << 3 | 1 << 6;
        let race = self.race_of(&self.person(who)?.data)?;
        let parts = &self.forms.get(race.body_part_data?)?.data.parts;
        let torso = parts.iter().map(|part| &part.numbers).find(|part| part.kind == TORSO)?;
        torso.actor_value.filter(|_| torso.flags & BURSTS == BURSTS)
    }

    /// Who can kill somebody. Names in quests, which also protect people, do not count yet.
    pub fn protection(&self, who: ActorKey) -> Option<Protection> {
        // The record that a leveled person was made from, and not what became of them.
        let base = self.references.get(who.into())?.base?;
        let flags = self.people.bases.get(base.id)?.data.stats.flags;
        let actor = self.references.extra.actors.get(who);
        let sources = |by_script, flag| Sources { by_script, by_record: flags & flag != 0, by_quest: false };
        let essential = sources(actor.and_then(|actor| actor.is_essential), PersonStats::IS_ESSENTIAL);
        let protected = sources(actor.and_then(|actor| actor.is_protected), PersonStats::IS_PROTECTED);
        Some(Protection::new(self.life(who), essential, protected))
    }

    /// Somebody, as far as factions go.
    pub fn member(&self, who: ActorKey) -> Option<Member<'_>> {
        let person = self.person(who)?;
        Some(self.people.factions.member(person, self.references.extra.actors.get(who)))
    }

    /// The rank that somebody has in a perk, or 0.
    pub fn perk_rank(&self, who: ActorKey, perk: Link<Perk>) -> u8 {
        self.people.perks.get(who).map_or(0, |perks| perks.rank(perk))
    }

    /// What all that somebody has weighs. What perks make of it does not count yet.
    pub fn carried_weight(&self, whose: ReferenceKey) -> f32 {
        let rules =
            WeightRules { is_survival: self.people.difficulty == Difficulty::TrueSurvival, light_aid: [None; 2] };
        let as_it_is = |_: &_, _: &_, weight| Perceived::Each(weight);
        self.inventories.get(whose).map_or(0.0, |inventory| inventory.weight(&rules, as_it_is, &self.forms))
    }

    /// How somebody is, as far as it matters for values.
    fn state(&self, who: ActorKey, person: &Person, race: Option<&Race>, class: Option<&Class>) -> State {
        let numbers = race.map(|race| &race.numbers);
        let has = |flag| numbers.is_some_and(|numbers| numbers.flags & flag != 0);
        let life = self.people.lives.get(who);
        let is_player = self.is_player(who);
        let has_own_bleedout = person.stats.flags & PersonStats::HAS_OWN_BLEEDOUT != 0;
        State {
            is_player,
            level: person.stats.level_beside(self.people.player_level()),
            is_essential: self.protection(who).is_some_and(|protection| protection.is_essential),
            fall: match self.life(who) {
                LifeState::EssentialDown => Fall::Essential,
                LifeState::BleedingOut => Fall::BleedingOut,
                _ => Fall::Stands,
            },
            needs_help: life.is_some_and(|life| life.needs_help),
            is_down_for_now: life.is_some_and(|life| life.down_seconds > 0.0),
            is_immobile: has(RaceNumbers::IS_IMMOBILE),
            recovers_in_combat: has(RaceNumbers::RECOVERS_IN_COMBAT),
            bleedout_rate: life.and_then(|life| life.near).map_or(0.0, |near| near.bleedout_rate),
            bleedout_health: has_own_bleedout.then_some(person.stats.bleedout),
            bleedout_part: class.map_or(0.0, |class| class.bleedout),
            injured_part: numbers.map_or(0.0, |numbers| numbers.injured_health),
            // Only for the player something follows from that.
            carried: if is_player { self.carried_weight(who.into()) } else { 0.0 },
            aggression: person.behavior.aggression,
            // Fights, companions, sprinting and the cheats have no state yet.
            ..State::default()
        }
    }

    /// What one of the values of somebody is, by any of the questions of [`ActorValues`](f4_ai::values::ActorValues).
    ///
    /// The first question for a base fixes it only if somebody asks with the right to change something. Here it is
    /// worked out again each time.
    fn ask_values<T>(
        &self,
        who: ActorKey,
        ask: impl FnOnce(&mut f4_ai::values::ActorValues<'_, Somebody<'_>>) -> T,
    ) -> Option<T> {
        let somebody = Somebody::new(self, who).ok()?;
        let mut values = self.people.values.get(who).cloned().unwrap_or_default();
        let rules = Rules::new(&self.forms, self.people.tuning);
        Some(ask(&mut rules.values(&mut values, &somebody, &mut Vec::new())))
    }

    /// An actor value of somebody as it is now.
    pub fn value(&self, who: ActorKey, value: Link<ActorValue>) -> Option<f32> {
        self.ask_values(who, |values| values.now(value))
    }

    /// An actor value without effects and damage.
    pub fn permanent_value(&self, who: ActorKey, value: Link<ActorValue>) -> Option<f32> {
        self.ask_values(who, |values| values.permanent(value))
    }

    /// An actor value without anything that changed it.
    pub fn base_value(&self, who: ActorKey, value: Link<ActorValue>) -> Option<f32> {
        self.ask_values(who, |values| values.base(value))
    }

    /// The part of an actor value that is left after damage.
    pub fn part_left(&self, who: ActorKey, value: Link<ActorValue>) -> Option<f32> {
        self.ask_values(who, |values| values.part_left(value))
    }

    /// An actor value of the base of somebody, whatever became of them.
    pub fn value_of_base(&self, who: ActorKey, value: Link<ActorValue>) -> Option<f32> {
        let somebody = Somebody::new(self, who).ok()?;
        let rules = Rules::new(&self.forms, self.people.tuning);
        let (mut values, mut nothing) = (Values::default(), Vec::new());
        Some(rules.values(&mut values, &somebody, &mut nothing).permanent(value))
    }

    /// The health at which somebody falls down.
    pub(super) fn bleedout_health(&self, who: ActorKey) -> Option<f32> {
        let health = self.permanent_value(who, Known::Health.link())?;
        let somebody = Somebody::new(self, who).ok()?;
        let State { bleedout_health, bleedout_part, .. } = somebody.state;
        Some(self.people.tuning.bleedout.health(health, bleedout_health, bleedout_part))
    }

    /// Where something is, as far as its level depends on it.
    pub(super) fn surroundings(&self, of: ReferenceKey) -> Surroundings {
        let Some(reference) = self.references.get(of) else { return Surroundings::default() };
        let role = self.references.extra.roles.get(of);
        let world = match self.cells.place(of) {
            Some(cells::Place::Square(world, _)) => Some(world),
            Some(cells::Place::Room(_)) | None => None,
        };
        Surroundings {
            zone: role.and_then(|role| role.encounter_zone),
            location: role.and_then(|role| role.location),
            cell: reference.cell,
            world,
            position: reference.position.truncate().into(),
        }
    }

    /// What has happened in an area with enemies, as far as its level depends on it.
    pub(super) fn zone_state(&self, zone: Link<EncounterZone>) -> ZoneState {
        let reset = self.cells.zones.times(zone).map_or(0, |times| times.reset);
        let known = self.people.zones.get(&zone).filter(|known| known.reset == reset);
        ZoneState { level: known.map_or(0, |known| known.level), ..ZoneState::default() }
    }

    /// What the level of something in the world follows from.
    pub(super) fn place_for_level<'a>(&self, of: ReferenceKey, territories: &Territories<'a>) -> levels::Place<'a> {
        territories.place(self.surroundings(of), |zone| self.zone_state(zone))
    }

    /// The level of the place where something is.
    pub fn level_of_place(&self, of: ReferenceKey) -> u16 {
        let settings: LevelSettings = self.forms.settings.group();
        self.place_for_level(of, &Territories::new(&self.forms)).level(self.people.player_level(), &settings)
    }

    /// What is kept about the life of somebody, or how it is for everybody at first.
    pub(super) fn life_or_new(&self, who: ActorKey) -> Life {
        self.people.lives.get(who).cloned().unwrap_or_default()
    }
}
