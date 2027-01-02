//! What factions remember about the player and about crimes against them.

use std::collections::HashMap;

use f4_core::settings::settings;
use f4_forms::{Forms, Link, faction::Faction};

use super::Now;

settings! {
    /// How long factions are angry.
    pub struct Patience {
        /// Hours after which the player is no enemy of a faction any more.
        hours_as_enemy: i32 = Game("iCrimeEnemyCoolDownTimer", 24),
        /// Seconds for which guards fight after the player refused to come with them.
        resisting: f32 = Game("fResistArrestTimer", 300.0),
    }
}

/// What a faction remembers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grudge {
    /// Since when the player is its enemy, in hours from the start of the game.
    pub enemy_since: Option<f32>,
    /// When the player last refused to come with its guards, in seconds as the AI counts them.
    pub resisted_at: Option<f32>,
    /// How many crimes without much harm there were against its members.
    pub minor_crimes: i32,
    /// How many bad ones there were.
    pub major_crimes: i32,
}

/// What all factions remember.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grudges {
    factions: HashMap<Link<Faction>, Grudge>,
}

impl Grudges {
    /// What a faction remembers.
    pub fn of(&self, faction: Link<Faction>) -> Grudge {
        self.factions.get(&faction).copied().unwrap_or_default()
    }

    /// What a faction remembers, to change it.
    pub fn of_mut(&mut self, faction: Link<Faction>) -> &mut Grudge {
        self.factions.entry(faction).or_default()
    }

    /// Whether the player is an enemy of a faction.
    pub fn is_enemy(&self, faction: Link<Faction>, now: Now, patience: &Patience) -> bool {
        self.of(faction).enemy_since.is_some_and(|since| !is_over(since, now, patience))
    }

    /// The factions whose anger is over, but that were not told yet.
    pub fn calmed(&self, now: Now, patience: &Patience) -> Vec<Link<Faction>> {
        let calmed = |grudge: &Grudge| grudge.enemy_since.is_some_and(|since| is_over(since, now, patience));
        let mut factions: Vec<_> =
            self.factions.iter().filter(|(_, grudge)| calmed(grudge)).map(|(&faction, _)| faction).collect();
        factions.sort();
        factions
    }

    /// Counts crimes against the members of a faction, if it wants to know about crimes at all.
    pub fn count(&mut self, faction: Link<Faction>, forms: &Forms, is_major: bool, crimes: i32) {
        let counts = forms.get(faction).is_some_and(|faction| faction.data.flags & Faction::TRACKS_CRIME != 0);
        if counts {
            let grudge = self.of_mut(faction);
            let count = if is_major { &mut grudge.major_crimes } else { &mut grudge.minor_crimes };
            *count = count.wrapping_add(crimes);
        }
    }

    /// Whether the player refuses to come with the guards of a faction. They go on with it as long as they
    /// fight against any guard. If it is over, it does not begin again with the next fight.
    pub fn is_resisted(&mut self, faction: Link<Faction>, fights_guard: bool, now: Now, patience: &Patience) -> bool {
        let Some(resisted_at) = self.of(faction).resisted_at else { return false };
        let is_recent = now.seconds - resisted_at < patience.resisting;
        let resists = fights_guard || is_recent && self.is_enemy(faction, now, patience);
        if !resists {
            self.of_mut(faction).resisted_at = None;
        }
        resists
    }
}

fn is_over(since: f32, now: Now, patience: &Patience) -> bool {
    patience.hours_as_enemy as f32 + since < now.hours()
}
