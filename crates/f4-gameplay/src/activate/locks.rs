//! Locks: who gets past them, and with what.

use f4_core::settings::settings;
use f4_forms::{Link, item::Key};
use f4_world::{
    ActorKey, ReferenceKey,
    events::Event,
    lock::{Difficulty, Lock, LockLevels},
};

use super::{Activation, Notice, Request, Surroundings};

settings! {
    /// How hard terminals are to hack.
    pub struct TerminalLevels {
        /// How many steps harder a terminal gets with each level of its place, if its lock gets harder with that.
        growth_per_level: f32 = Game("fHackLevelMult", 0.25),
    }
}

impl TerminalLevels {
    /// How hard a terminal is at a place of this level.
    ///
    /// One that gets harder is never harder than "very hard". So it can also be easier than its lock says: one that
    /// needs its key can be hacked then.
    pub fn difficulty(&self, lock: &Lock, level: u16, levels: &LockLevels) -> Difficulty {
        const STEPS: [Difficulty; 9] = [
            Difficulty::Easy,
            Difficulty::Average,
            Difficulty::Hard,
            Difficulty::VeryHard,
            Difficulty::NeedsKey,
            Difficulty::Inaccessible,
            Difficulty::NeedsTerminal,
            Difficulty::Barred,
            Difficulty::Chained,
        ];
        const HARDEST: usize = 3;

        let difficulty = levels.difficulty(lock.level_at(level, levels));
        if lock.flags & Lock::IS_LEVELED == 0 {
            return difficulty;
        }
        let step = STEPS.iter().position(|&step| step == difficulty).unwrap_or(0);
        // It never gets easier, whatever the setting says.
        let harder = (self.growth_per_level * f32::from(level)) as usize;
        STEPS[step.saturating_add(harder).min(HARDEST)]
    }
}

impl<S: Surroundings> Activation<'_, S> {
    /// How hard the lock of something is, if it has one. Without a `place`, it is at that of the player.
    pub(super) fn difficulty(&self, lock: &Lock, place: Option<ReferenceKey>) -> Difficulty {
        self.lock_levels.difficulty(lock.level_at(self.surroundings.level(place), &self.lock_levels))
    }

    pub(super) fn locked(&self, thing: ReferenceKey) -> Option<Lock> {
        self.references.lock(thing).copied().filter(Lock::is_locked)
    }

    /// Opens the lock of something, and lets scripts know.
    pub(super) fn unlock(&mut self, thing: ReferenceKey) {
        if let Some(holder) = self.references.set_locked(thing, false)
            && let Some(holder) = self.references.get(holder)
        {
            self.requests.push(Request::Tell(Event::LockChanged { thing: holder.id() }));
        }
    }

    /// Lets the player unlock something with its key, and use it then.
    pub(super) fn open_with_key(&mut self, thing: ReferenceKey, player: ActorKey, key: Link<Key>, link: u32) {
        self.unlock(thing);
        self.show(Notice::OpenedWithKey(key));
        self.activate_in_chain(thing, &super::Use::by(player.into()), link + 1);
    }

    /// Lets the player begin to pick a lock, or says why they cannot.
    pub(super) fn try_lock(&mut self, thing: ReferenceKey, lock: &Lock) {
        let player = self.player.key;
        let difficulty = self.difficulty(lock, None);
        let notice = match (difficulty, lock.key) {
            (Difficulty::NeedsKey, Some(key)) => Notice::NeedsThisKey(key),
            (Difficulty::NeedsKey, None) => Notice::OpensElsewhere,
            (Difficulty::NeedsTerminal, _) => Notice::NeedsTerminal,
            _ if difficulty.is_closed_for_good() => Notice::CannotBeOpened,
            _ if !self.has_lockpick(player) => Notice::HasNoLockpick,
            _ if !self.surroundings.can_pick(difficulty) => Notice::LockIsTooHard,
            _ => return self.requests.push(Request::PickLock { thing }),
        };
        self.show(notice);
    }

    pub(super) fn has_lockpick(&self, who: ActorKey) -> bool {
        self.labels.lockpick.is_some_and(|pick| self.surroundings.has_item(who, Link::new(pick.id)))
    }

    pub(super) fn show(&mut self, notice: Notice) {
        self.requests.push(Request::Show(notice));
    }
}
