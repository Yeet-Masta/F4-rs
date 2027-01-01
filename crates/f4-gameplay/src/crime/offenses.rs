//! What the game remembers about single people because of crimes and bribes.

use f4_world::ActorKey;
use slotmap::SecondaryMap;

use super::{CrimeKey, Date, persuasion::Favor};

/// What the game remembers about somebody.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offense {
    /// The player did something to them, for which they fight.
    pub is_angry_at_player: bool,
    /// They are where they may not be. Only the player can be.
    pub is_trespassing: bool,
    /// The player bribed or intimidated them.
    pub favor: Option<Favor>,
    /// A crime that they have to react to.
    pub reacts_to: Option<CrimeKey>,
    /// They look for somebody who killed or attacked.
    pub is_searching: bool,
    /// Crimes of the player against them, or that they own something of. The last one comes first.
    pub suffered: Vec<CrimeKey>,
    /// They stole something before, so that owners do not only warn them any more. The first theft on another day
    /// of the month ends it.
    pub is_thief: bool,
    /// The day on which they stole something.
    pub stole_on: Option<Date>,
    /// How many guards are about to arrest them.
    pub guards_arresting: u32,
    /// They go with a guard.
    pub is_arrested: bool,
    /// Nobody is to be alarmed because of them any more.
    pub is_forgiven: bool,
    /// They noticed a hand in their pocket, but do not mind.
    pub noticed_pickpocket: bool,
}

impl Offense {
    /// Remembers a crime against them.
    pub fn suffer(&mut self, crime: CrimeKey) {
        if !self.suffered.contains(&crime) {
            self.suffered.insert(0, crime);
        }
    }
}

/// What the game remembers about all people.
#[derive(Clone, Debug, Default)]
pub struct Offenses {
    people: SecondaryMap<ActorKey, Offense>,
}

impl Offenses {
    /// What it remembers about somebody, if anything.
    pub fn get(&self, who: ActorKey) -> Option<&Offense> {
        self.people.get(who)
    }

    /// Changes what it remembers about somebody. Nothing happens if they are not in the world any more.
    pub fn change(&mut self, who: ActorKey, change: impl FnOnce(&mut Offense)) {
        if let Some(entry) = self.people.entry(who) {
            change(entry.or_default());
        }
    }

    /// Everybody of whom it remembers something.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Offense> {
        self.people.values_mut()
    }

    /// Whether the player did something to them, for which they fight.
    pub fn is_angry_at_player(&self, who: ActorKey) -> bool {
        self.get(who).is_some_and(|offense| offense.is_angry_at_player)
    }

    /// Forgets somebody who is not in the world any more.
    pub fn remove(&mut self, who: ActorKey) {
        self.people.remove(who);
    }
}
