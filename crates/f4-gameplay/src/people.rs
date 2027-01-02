//! What the running game keeps of each person: how they are, and what they are made from.
//!
//! [`People`] has a table for each part, by the key of the person in [`References`](f4_world::References). So a job
//! that only works with values does not keep another one from reading who is in which faction. Nobody has a part that
//! there is nothing to say about: whoever has no entry is as their record says.
//!
//! | Part | Table |
//! |---|---|
//! | What their templates made of them | [`People::appeared`] |
//! | Health and all other values | [`People::values`] |
//! | Perks, and spells that they learned | [`People::perks`], [`People::spells`] |
//! | Whether they live | [`People::lives`] |
//! | How closely the game looks at them | [`People::levels`] |
//! | Factions and relationships of everybody | [`People::factions`], [`People::relationships`] |
//!
//! What they carry is in [`Inventories`], as containers have things too.
//!
//! People [come](arrival) into the world with their cell and leave it with that. What is different about them then
//! waits under their number until they are back. The player is a person like others, whose level is that of their base.

pub mod arrival;
mod asking;
mod changing;
mod saved;
#[cfg(test)]
mod tests;
mod things;

pub use self::{
    asking::{Somebody, Unknown},
    saved::SavedPerson,
    things::Inventories,
};

use std::collections::HashMap;

use f4_ai::{
    levels::Levels,
    life::{Deed, Life},
    perks::{PerkResult, Perks},
    values::{Consequence, Tuning, Values},
};
use f4_core::{formulas::difficulty::Difficulty, random::Random};
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    added::AddedEntries,
    inheritance::{self, Chosen, CompletePeople, Encounters},
    instance::Assembly,
    person::Person,
    zone::EncounterZone,
};
use f4_world::{ActorKey, Reference, ReferenceKey, References, cells::CellRecords};
use slotmap::SecondaryMap;

use crate::{
    Engine,
    factions::{Factions, relationships::Relationships},
    progress::News,
};

/// The player's own reference.
pub const PLAYER: FormId = FormId(0x14);
/// The person that the player is.
pub const PERSON_OF_PLAYER: FormId = FormId(7);

/// Somebody whose templates were chosen from leveled lists.
#[derive(Clone, Debug)]
pub struct Appeared {
    /// Who it became. The number is that of the record.
    pub person: Form<Person>,
    /// The templates.
    pub chosen: Chosen,
}

/// What the running game keeps of people.
#[derive(Debug)]
pub struct People {
    /// All people with what they take from race, class and templates. What a script changes here counts for everybody
    /// who is made from that person.
    pub bases: CompletePeople,
    /// Those who became somebody by chance.
    pub appeared: SecondaryMap<ActorKey, Box<Appeared>>,
    /// Their actor values.
    pub values: SecondaryMap<ActorKey, Values>,
    /// Their perks.
    pub perks: SecondaryMap<ActorKey, Perks>,
    /// Spells that their records do not have, in the order in which they learned them.
    pub spells: SecondaryMap<ActorKey, Vec<Link<Any>>>,
    /// Who lives, and who does not.
    pub lives: SecondaryMap<ActorKey, Life>,
    /// How closely the game looks at each of them.
    pub levels: Levels,
    /// The factions of people of whom there is only one.
    pub factions: Factions,
    /// What people are to each other.
    pub relationships: Relationships,
    /// What goes on from one who appears to the next.
    pub encounters: Encounters,
    /// What scripts added to leveled lists.
    pub added: AddedEntries,
    /// How hard the game is, which decides who is legendary.
    pub difficulty: Difficulty,
    /// The dice.
    pub random: Random,
    /// What follows from changed values and is for others to do, in the order in which it happened.
    pub consequences: Vec<(ActorKey, Consequence)>,
    /// What others have to do because somebody dies, falls down or comes back to life.
    pub deeds: Vec<(ActorKey, Deed)>,
    /// What new and lost perks do at once: quests that begin, and abilities.
    pub perk_results: Vec<(ActorKey, PerkResult)>,
    /// What became of the player's progress, for menus, sounds and quests.
    pub news: Vec<News>,
    /// Points for perks that the player has not used yet.
    pub perk_points: u8,
    /// The settings for values.
    tuning: Tuning,
    /// The level that an area got when the player came there, and when that was.
    zones: HashMap<Link<EncounterZone>, ZoneLevel>,
    /// Everybody and every container that came into the world.
    present: SecondaryMap<ReferenceKey, Present>,
    /// What is different about those whose cell is not there.
    away: HashMap<FormId, Away>,
}

/// The level that an area with enemies keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ZoneLevel {
    level: u16,
    /// The hour of the last reset. After another one, the level is chosen anew.
    reset: u32,
}

/// Who a key stands for, which nobody can ask any more once they left the world.
#[derive(Clone, Debug)]
struct Present {
    id: FormId,
    who: Option<ActorKey>,
    /// The parts that they are put together from.
    parts: Option<Assembly>,
}

/// What is different about somebody, or about a container, that is not in the world.
#[derive(Clone, Debug, Default)]
struct Away {
    appeared: Option<Box<Appeared>>,
    parts: Option<Assembly>,
    values: Option<Values>,
    perks: Option<Perks>,
    spells: Option<Vec<Link<Any>>>,
    life: Option<Life>,
    things: Option<things::Carrier>,
}

impl Default for People {
    /// Nobody.
    fn default() -> Self {
        Self {
            bases: CompletePeople::default(),
            appeared: SecondaryMap::new(),
            values: SecondaryMap::new(),
            perks: SecondaryMap::new(),
            spells: SecondaryMap::new(),
            lives: SecondaryMap::new(),
            levels: Levels::default(),
            factions: Factions::default(),
            relationships: Relationships::default(),
            encounters: Encounters::default(),
            added: AddedEntries::default(),
            difficulty: Difficulty::default(),
            random: Random::new(1),
            consequences: Vec::new(),
            deeds: Vec::new(),
            perk_results: Vec::new(),
            news: Vec::new(),
            perk_points: 0,
            tuning: Tuning::default(),
            zones: HashMap::new(),
            present: SecondaryMap::new(),
            away: HashMap::new(),
        }
    }
}

impl People {
    /// The people of a new game, of whom nobody is in the world yet. `seed` is for the dice.
    pub fn new(forms: &Forms, seed: u32) -> Self {
        /// The level of a new player.
        const FIRST_LEVEL: u16 = 1;
        let settings = &forms.settings;
        let bases = inheritance::People::new(forms, FIRST_LEVEL, settings.group()).into_complete();
        Self {
            bases,
            relationships: Relationships::from_records(forms),
            random: Random::new(seed),
            tuning: Tuning {
                derived: settings.group(),
                radiation: settings.group(),
                fatigue: settings.group(),
                bleedout: settings.group(),
                recovery: settings.group(),
                limits: settings.group(),
                costs: settings.group(),
            },
            ..Self::default()
        }
    }

    /// The level of the player.
    pub fn player_level(&self) -> u16 {
        self.bases.get(PERSON_OF_PLAYER).map_or(1, |person| person.data.stats.level.max(1))
    }

    /// Who somebody is, with what they take from others. Nothing for somebody who has not [come](Engine::let_come), as
    /// it is not decided yet.
    pub fn person(&self, who: ActorKey, references: &References) -> Option<&Form<Person>> {
        self.present.contains_key(who.into()).then(|| self.person_by_record(who, references))?
    }

    fn person_by_record(&self, who: ActorKey, references: &References) -> Option<&Form<Person>> {
        match self.appeared.get(who) {
            Some(appeared) => Some(&appeared.person),
            None => self.bases.get(references.get(who.into())?.base?.id),
        }
    }

    /// Whether anything is kept of somebody or something, in the world or for when it comes back.
    #[cfg(test)]
    fn knows(&self, key: ReferenceKey, id: FormId, references: &References) -> bool {
        let Self { appeared, values, perks, spells, lives, levels, present, away, .. } = self;
        let is_in_table = references.actor(key).is_some_and(|who| {
            appeared.contains_key(who)
                || values.contains_key(who)
                || perks.contains_key(who)
                || spells.contains_key(who)
                || lives.contains_key(who)
                || levels.mind(who).is_some()
        });
        is_in_table || present.contains_key(key) || away.contains_key(&id)
    }
}

impl Engine {
    /// Begins with people: all that the plugins say about them, and the player in the world. `seed` is for the dice.
    ///
    /// Who is in the world already has to [come](Self::let_come) after this.
    pub fn begin_with_people(&mut self, seed: u32) {
        self.people = People::new(&self.forms, seed);
        self.inventories = Inventories::default();
        let mut player = Reference::actor(PLAYER);
        player.base = Some(Link::new(PERSON_OF_PLAYER));
        player.flags |= CellRecords::IS_ALWAYS_THERE;
        // If somebody has put them there before, they stay as they are.
        _ = self.references.add(player);
        if let Some(player) = self.references.key(PLAYER) {
            self.let_come(&[player]);
        }
    }
}
