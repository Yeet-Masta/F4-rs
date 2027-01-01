//! What the player owes to factions, and what they stole.

use std::collections::HashMap;

use f4_forms::{Link, faction::Faction};

/// What the player owes to a faction, in caps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounty {
    /// For crimes in which somebody was hurt.
    pub violent: u32,
    /// For all others.
    pub other: u32,
    /// All that was ever owed for violent crimes. Each time the bounty changes, all of it is added again, as in the
    /// original, and not only what is new.
    pub violent_ever: u32,
    /// The same for all others.
    pub other_ever: u32,
}

impl Bounty {
    /// All that is owed now. More than an `i32` holds counts as nothing, as in the original.
    pub fn total(&self) -> u32 {
        let owed = |caps: u32| if i32::try_from(caps).is_ok() { caps } else { 0 };
        owed(self.violent) + owed(self.other)
    }

    /// All that was ever owed.
    pub fn ever(&self) -> u32 {
        self.violent_ever.wrapping_add(self.other_ever)
    }

    fn part(&mut self, is_violent: bool) -> (&mut u32, &mut u32) {
        if is_violent {
            (&mut self.violent, &mut self.violent_ever)
        } else {
            (&mut self.other, &mut self.other_ever)
        }
    }

    fn sum(&self) -> u32 {
        self.violent.wrapping_add(self.other)
    }
}

/// What the player stole from a faction, in caps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stolen {
    /// What nobody noticed.
    pub unnoticed: u32,
    /// What was noticed.
    pub noticed: u32,
}

/// The bounty of a faction changed. Scripts and quests are told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BountyChange {
    /// Whose bounty it is.
    pub faction: Link<Faction>,
    /// What the player owed.
    pub before: u32,
    /// What they owe now.
    pub after: u32,
}

/// What the player owes to all factions, and stole from them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bounties {
    bounties: HashMap<Link<Faction>, Bounty>,
    stolen: HashMap<Link<Faction>, Stolen>,
}

impl Bounties {
    /// What the player owes to a faction.
    pub fn bounty(&self, faction: Link<Faction>) -> Bounty {
        self.bounties.get(&faction).copied().unwrap_or_default()
    }

    /// What the player stole from a faction.
    pub fn stolen(&self, faction: Link<Faction>) -> Stolen {
        self.stolen.get(&faction).copied().unwrap_or_default()
    }

    /// What the player stole from a faction, to change it.
    pub fn stolen_mut(&mut self, faction: Link<Faction>) -> &mut Stolen {
        self.stolen.entry(faction).or_default()
    }

    /// Makes the player owe so much.
    pub fn set(&mut self, faction: Link<Faction>, is_violent: bool, caps: u32) -> BountyChange {
        self.change(faction, |bounty| {
            let (owed, ever) = bounty.part(is_violent);
            *owed = caps;
            *ever = ever.wrapping_add(caps);
        })
    }

    /// Makes the player owe so much more or less, but not less than nothing.
    pub fn add(&mut self, faction: Link<Faction>, is_violent: bool, caps: i32) -> BountyChange {
        let owed = *self.bounty(faction).part(is_violent).0;
        self.set(faction, is_violent, add(owed, caps))
    }

    /// Adds to what the player owes, and to what they ever owed: mostly less than 0, for a crime that is forgotten.
    pub fn take_back(&mut self, faction: Link<Faction>, is_violent: bool, caps: i32) -> BountyChange {
        self.change(faction, |bounty| {
            let (owed, ever) = bounty.part(is_violent);
            *owed = add(*owed, caps);
            *ever = add(*ever, caps);
        })
    }

    /// Lets the player owe nothing any more. What they ever owed stays.
    pub fn clear(&mut self, faction: Link<Faction>) -> BountyChange {
        self.change(faction, |bounty| (bounty.violent, bounty.other) = (0, 0))
    }

    fn change(&mut self, faction: Link<Faction>, change: impl FnOnce(&mut Bounty)) -> BountyChange {
        let bounty = self.bounties.entry(faction).or_default();
        let before = bounty.sum();
        change(bounty);
        BountyChange { faction, before, after: bounty.sum() }
    }
}

/// The sum, which is not less than 0. The original counts in `i32`.
fn add(caps: u32, more: i32) -> u32 {
    (caps as i32).wrapping_add(more).max(0) as u32
}

#[cfg(test)]
mod tests {
    use f4_forms::{FormId, Link};

    use super::{Bounties, Bounty};

    #[test]
    fn what_was_ever_owed_counts_old_bounties_again() {
        let faction = Link::new(FormId(0x800));
        let mut bounties = Bounties::default();
        bounties.add(faction, true, 40);
        let change = bounties.add(faction, true, 40);
        assert_eq!((change.before, change.after), (40, 80));
        // 40, and then 80.
        assert_eq!(bounties.bounty(faction), Bounty { violent: 80, violent_ever: 120, ..Bounty::default() });
        bounties.take_back(faction, true, -100);
        assert_eq!(bounties.bounty(faction), Bounty { violent_ever: 20, ..Bounty::default() });
    }
}
