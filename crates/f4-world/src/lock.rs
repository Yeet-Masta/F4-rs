//! Locks.

use f4_core::settings::settings;
use f4_forms::{Link, item::Key, placed};
use f4_save::ObjectChanges;

use crate::{ReferenceKey, References};

/// A lock of a door or a container.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lock {
    /// How hard it is to pick, up to 100, or a number from 251 on for what cannot be picked. See [`Difficulty`].
    pub level: u8,
    /// Its key.
    pub key: Option<Link<Key>>,
    /// Bits such as [`IS_LOCKED`](Self::IS_LOCKED). What the others mean is not known.
    pub flags: u8,
    /// How often somebody tried to force it and failed.
    pub failed_tries: u32,
}

/// What menus call how hard a lock is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Difficulty {
    /// Novices can pick it.
    Easy,
    /// It needs the first rank of the perk.
    Average,
    /// It needs the second rank.
    Hard,
    /// It needs the third rank.
    VeryHard,
    /// It needs its key.
    NeedsKey,
    /// Nothing opens it.
    Inaccessible,
    /// It needs a terminal.
    NeedsTerminal,
    /// A door that is barred from the other side.
    Barred,
    /// A door that is chained from the other side.
    Chained,
}

settings! {
    /// Up to which level a lock has which [`Difficulty`].
    pub struct LockLevels {
        /// For [`Difficulty::Easy`].
        easy: i32 = Game("iLockLevelMaxEasy", 25),
        /// For [`Difficulty::Average`].
        average: i32 = Game("iLockLevelMaxAverage", 50),
        /// For [`Difficulty::Hard`].
        hard: i32 = Game("iLockLevelMaxHard", 75),
        /// For [`Difficulty::VeryHard`].
        very_hard: i32 = Game("iLockLevelMaxVeryHard", 100),
        /// For [`Difficulty::Barred`].
        barred: i32 = Game("iLockLevelMaxBarred", 251),
        /// For [`Difficulty::Chained`].
        chained: i32 = Game("iLockLevelMaxChained", 252),
        /// For [`Difficulty::NeedsTerminal`].
        terminal: i32 = Game("iLockLevelMaxTerminal", 253),
        /// For [`Difficulty::Inaccessible`]. What is above needs its key.
        inaccessible: i32 = Game("iLockLevelMaxInaccessible", 254),
        /// The level of a lock that needs its key and does not get harder.
        needs_key: i32 = Game("iLockLevelMaxImpossible", 255),
        /// How much harder a lock gets with each level of its place, without what is behind the point.
        growth_per_level: f32 = Game("fLeveledLockMult", 1.5),
    }
}

impl LockLevels {
    /// What menus call a level.
    pub fn difficulty(&self, level: i32) -> Difficulty {
        let limits = [
            (self.easy, Difficulty::Easy),
            (self.average, Difficulty::Average),
            (self.hard, Difficulty::Hard),
            (self.very_hard, Difficulty::VeryHard),
            (self.barred, Difficulty::Barred),
            (self.chained, Difficulty::Chained),
            (self.terminal, Difficulty::NeedsTerminal),
            (self.inaccessible, Difficulty::Inaccessible),
        ];
        limits.into_iter().find(|&(limit, _)| level <= limit).map_or(Difficulty::NeedsKey, |(_, difficulty)| difficulty)
    }
}

impl Difficulty {
    /// Whether neither a key nor a terminal nor picking it opens the lock from this side.
    pub fn is_closed_for_good(self) -> bool {
        match self {
            Self::Inaccessible | Self::Barred | Self::Chained => true,
            Self::Easy | Self::Average | Self::Hard | Self::VeryHard | Self::NeedsKey | Self::NeedsTerminal => false,
        }
    }
}

impl Lock {
    /// It is locked now. All locks are at first.
    pub const IS_LOCKED: u8 = 1;
    /// It gets harder with the level of its place.
    pub const IS_LEVELED: u8 = 1 << 2;

    /// Whether it is locked now.
    pub fn is_locked(&self) -> bool {
        self.flags & Self::IS_LOCKED != 0
    }

    /// How hard it is at a place of this level, or for a player of this level where places have none.
    pub fn level_at(&self, level: u16, levels: &LockLevels) -> i32 {
        const MOST: i32 = 99;
        let own = i32::from(self.level);
        // Levels of locks are bytes, and only the lowest one of the setting counts for them.
        if self.level == levels.needs_key as u8 || self.flags & Self::IS_LEVELED == 0 {
            return own;
        }
        let growth = levels.growth_per_level as i32;
        own.wrapping_add(growth.wrapping_mul(level.into())).min(MOST)
    }

    /// Whether forcing it broke it, so that nobody can pick it any more.
    ///
    /// With a perk that `forgives` a broken lock, one can try a second time.
    pub fn is_broken(&self, forgives: bool) -> bool {
        self.failed_tries >= if forgives { 2 } else { 1 }
    }
}

impl From<placed::Lock> for Lock {
    fn from(record: placed::Lock) -> Self {
        let placed::Lock { level, key, flags } = record;
        Self { level, key, flags, failed_tries: 0 }
    }
}

impl References {
    /// Which reference has the lock of something: itself, or else the door that it leads to.
    pub fn lock_holder(&self, key: ReferenceKey) -> Option<ReferenceKey> {
        let has_lock = |&key: &ReferenceKey| self.extra.locks.contains_key(key);
        Some(key).filter(has_lock).or_else(|| self.other_door(key).filter(has_lock))
    }

    /// The lock of something, which can be that of the door that it leads to.
    pub fn lock(&self, key: ReferenceKey) -> Option<&Lock> {
        self.extra.locks.get(self.lock_holder(key)?)
    }

    /// Locks or unlocks something that has a lock.
    ///
    /// Gives the reference whose lock that is, for whoever wants to hear of it.
    pub fn set_locked(&mut self, key: ReferenceKey, is_locked: bool) -> Option<ReferenceKey> {
        let holder = self.lock_holder(key)?;
        let lock = self.extra.locks.get_mut(holder)?;
        if is_locked {
            lock.flags |= Lock::IS_LOCKED;
        } else {
            lock.flags &= !Lock::IS_LOCKED;
        }
        self.get_mut(holder)?.note_change(ObjectChanges::LOCK);
        Some(holder)
    }

    /// Takes away the lock of something, and that of the door that it leads to.
    pub fn remove_lock(&mut self, key: ReferenceKey) {
        let has_own = self.extra.locks.contains_key(key);
        // The original says so of the other door even if it had no lock.
        for key in [has_own.then_some(key), self.other_door(key)].into_iter().flatten() {
            self.extra.locks.remove(key);
            if let Some(reference) = self.get_mut(key) {
                reference.note_change(ObjectChanges::LOCK);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Difficulty, Lock, LockLevels};

    #[test]
    fn levels_have_the_names_that_modders_know() {
        let difficulty = |level| LockLevels::default().difficulty(level);
        assert_eq!([0, 25, 26, 50].map(difficulty), {
            use Difficulty::{Average, Easy};
            [Easy, Easy, Average, Average]
        });
        assert_eq!([100, 101, 251, 252].map(difficulty), {
            use Difficulty::{Barred, Chained, VeryHard};
            [VeryHard, Barred, Barred, Chained]
        });
        assert_eq!([253, 254, 255].map(difficulty), {
            use Difficulty::{Inaccessible, NeedsKey, NeedsTerminal};
            [NeedsTerminal, Inaccessible, NeedsKey]
        });
    }

    #[test]
    fn leveled_locks_get_harder_up_to_a_limit() {
        let levels = LockLevels::default();
        let lock = Lock { level: 25, flags: Lock::IS_LOCKED | Lock::IS_LEVELED, ..Lock::default() };
        // Half a level is lost each time.
        assert_eq!([0, 10, 74, 75, 200].map(|level| lock.level_at(level, &levels)), [25, 35, 99, 99, 99]);
        let needs_key = Lock { level: 255, ..lock };
        assert_eq!(needs_key.level_at(10, &levels), 255);
    }
}
