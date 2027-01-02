//! Which references are not needed any more after a save was loaded.
//!
//! The game makes references while it runs, such as what was dropped or who was summoned, and a save has all of them.
//! Some were on their way out when the game was saved. Nothing would take them away after loading, so this is the time.

use bitflags::bitflags;

bitflags! {
    /// What counts about a reference that the game made. Those of plugins always stay.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct Made: u32 {
        /// It is marked as deleted.
        const DELETED = 1 << 0;
        /// It is an actor.
        const ACTOR = 1 << 1;
        /// It is disabled.
        const DISABLED = 1 << 2;
        /// It is there although its cell is not loaded.
        const PERSISTENT = 1 << 3;
        /// Something needs it, such as an alias of a quest, and made it persistent for that.
        const PROMOTED = 1 << 4;
        /// Somebody built it in a workshop.
        const WORKSHOP_ITEM = 1 << 5;
        /// It stands on another thing that was built, to which it has a link with `WorkshopStackedItemParent`.
        const STACKED = 1 << 6;
        /// It lies in a container, which still has it.
        const IN_CONTAINER = 1 << 7;
        /// It has scripts.
        const HAS_SCRIPTS = 1 << 8;
    }
}

/// What becomes of a reference that the game made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Fate {
    /// It stays as it is.
    Keep,
    /// It stays, but is only there while its cell is loaded.
    Release,
    /// It is deleted.
    Delete,
}

impl Made {
    /// What becomes of it.
    pub fn fate(self) -> Fate {
        if self.contains(Self::WORKSHOP_ITEM | Self::PERSISTENT) {
            return if self.contains(Self::STACKED) { Fate::Release } else { Fate::Keep };
        }
        let is_deleted = self.contains(Self::DELETED);
        let is_gone = is_deleted || self.contains(Self::ACTOR | Self::DISABLED);
        if !is_gone || self.intersects(Self::PROMOTED | Self::IN_CONTAINER) {
            return Fate::Keep;
        }
        // The scripts of an actor that is only disabled may enable it again.
        if !is_deleted && self.contains(Self::HAS_SCRIPTS) { Fate::Keep } else { Fate::Delete }
    }
}

#[cfg(test)]
mod tests {
    use super::{Fate, Made};

    #[test]
    fn who_is_gone_is_deleted_unless_something_needs_them() {
        let summoned = Made::ACTOR | Made::DISABLED;
        assert_eq!(Made::ACTOR.fate(), Fate::Keep);
        assert_eq!(summoned.fate(), Fate::Delete);
        assert_eq!((summoned | Made::HAS_SCRIPTS).fate(), Fate::Keep);
        assert_eq!((Made::DELETED | Made::HAS_SCRIPTS).fate(), Fate::Delete);
        assert_eq!((Made::DELETED | Made::PROMOTED).fate(), Fate::Keep);
        // A thing that is disabled stays.
        assert_eq!(Made::DISABLED.fate(), Fate::Keep);
    }

    #[test]
    fn what_was_built_stays() {
        let built = Made::WORKSHOP_ITEM | Made::PERSISTENT;
        assert_eq!((built | Made::DELETED).fate(), Fate::Keep);
        assert_eq!((built | Made::STACKED).fate(), Fate::Release);
    }
}
