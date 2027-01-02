//! Which factions let the player use their things, because friends of the player are in them.

use std::collections::HashMap;

use f4_forms::{Forms, Link, faction::Faction};

use super::relationships::{Favors, Level};

/// How many friends of the player own things together with a faction.
///
/// Only factions that can own things count, and only people who like the player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnerFriends {
    /// For each faction, how many there are of each level, from [`Level::Lover`] to [`Level::Friend`].
    counts: HashMap<Link<Faction>, [u16; 4]>,
}

impl OwnerFriends {
    /// One more member of a faction is a friend, or one less.
    pub fn change(&mut self, faction: Link<Faction>, level: Level, is_new: bool, forms: &Forms) {
        if !can_own(faction, forms) {
            return;
        }
        let counts = self.counts.entry(faction).or_default();
        // The original has no limit for the levels below, and changes other numbers then.
        let Some(count) = counts.get_mut(level as usize) else { return };
        *count = if is_new { count.wrapping_add(1) } else { count.saturating_sub(1) };
    }

    /// What the player may take from a faction, in caps. It is for the worst friend among its members, not the best.
    pub fn favor(&self, faction: Link<Faction>, favors: &Favors, forms: &Forms) -> i32 {
        let counts = self.counts.get(&faction).filter(|_| can_own(faction, forms));
        let levels = counts.into_iter().flat_map(|counts| counts.iter().zip(Level::ALL));
        let worst = levels.rev().find(|&(&count, _)| count > 0);
        worst.map_or(0, |(_, level)| favors.value(level))
    }
}

fn can_own(faction: Link<Faction>, forms: &Forms) -> bool {
    const CAN_OWN: u32 = 1 << 15;
    forms.get(faction).is_some_and(|faction| faction.data.flags & CAN_OWN != 0)
}
