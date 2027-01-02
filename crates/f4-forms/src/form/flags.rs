//! The flags of forms in the running game.

use bitflags::bitflags;

bitflags! {
    /// What is true of a form in the running game.
    ///
    /// Most of these only mean something for what is in the world. Some bits have several meanings, of which the type
    /// of the form says which one it is. [`Form::flags`](crate::Form::flags) has the same bits as the record had them.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct FormFlags: u32 {
        /// Its plugin is one that others build on.
        const IS_FROM_MASTER = 1;
        /// Something about its record was changed by an editor.
        const IS_ALTERED = 1 << 1;
        /// It looked for the forms that it links to.
        const IS_LINKED = 1 << 3;
        /// It was taken out of the game.
        const IS_DELETED = 1 << 5;
        /// Somebody has said what they say once; an object is in water that was placed; a player knows an effect of
        /// magic.
        const HAS_SPOKEN = 1 << 6;
        /// A trap or the like does not go off any more.
        const IS_OFF = 1 << 7;
        /// Maps of the place around the player do not show it.
        const IS_HIDDEN_ON_MAP = 1 << 9;
        /// It is always there, and not only while its cell is.
        const IS_PERSISTENT = 1 << 10;
        /// It is not there.
        const IS_DISABLED = 1 << 11;
        /// A plant was harvested, or a container has nothing in it.
        const IS_EMPTY = 1 << 13;
        /// It has no place among all forms and is never saved.
        const IS_TEMPORARY = 1 << 14;
        /// Physics killed somebody.
        const DIED_BY_PHYSICS = 1 << 16;
        /// Somebody needs to be thought about more or less often than now.
        const CHANGES_PROCESS = 1 << 17;
        /// It does not mind hits of friends.
        const IGNORES_FRIENDLY_HITS = 1 << 20;
        /// It keeps its number, although nothing needs it at the moment.
        const KEEPS_NUMBER = 1 << 22;
        /// It was destroyed.
        const IS_DESTROYED = 1 << 23;
        /// It can be destroyed.
        const IS_DESTRUCTIBLE = 1 << 24;
        /// People have to walk around it.
        const IS_OBSTACLE = 1 << 25;
        /// It can be chosen in V.A.T.S. although it usually could not.
        const IS_VATS_TARGET = 1 << 26;
        /// A weapon or a model of armor has textures in full size when the player looks through their own eyes. The bit
        /// is that of its record.
        const IS_DETAILED_IN_FIRST_PERSON = 1 << 30;

        const _ = !0;
    }
}

impl FormFlags {
    /// The flags that a save has to know of when they change.
    pub const SAVED: Self = Self::IS_DELETED
        .union(Self::HAS_SPOKEN)
        .union(Self::IS_DISABLED)
        .union(Self::DIED_BY_PHYSICS)
        .union(Self::IS_DESTROYED)
        .union(Self::IS_VATS_TARGET);

    /// What a form without a model takes from a save.
    const LOADED: Self = Self::IS_DELETED.union(Self::HAS_SPOKEN).union(Self::IS_DISABLED).union(Self::DIED_BY_PHYSICS);

    /// What something in the world with a model takes from a save.
    const LOADED_WITH_MODEL: Self = Self::LOADED
        .union(Self::IS_EMPTY)
        .union(Self::IGNORES_FRIENDLY_HITS)
        .union(Self::KEEPS_NUMBER)
        .union(Self::IS_DESTROYED);

    /// Sets or clears flags, and says whether a save has to know of it. `has_model` says whether one sees the form: if
    /// so, [`KEEPS_NUMBER`](Self::KEEPS_NUMBER) is saved as well.
    pub fn switch(&mut self, flags: Self, is_on: bool, has_model: bool) -> bool {
        let before = *self;
        self.set(flags, is_on);
        let saved = if has_model { Self::SAVED | Self::KEEPS_NUMBER } else { Self::SAVED };
        (before ^ *self).intersects(saved)
    }

    /// Takes the flags that a save has for a form, and leaves those that it cannot know of.
    ///
    /// Something with a model that kept its number still does, whatever the save says.
    pub fn load(&mut self, saved: Self, has_model: bool) {
        let taken = if has_model { Self::LOADED_WITH_MODEL } else { Self::LOADED };
        let kept = if has_model { *self & Self::KEEPS_NUMBER } else { Self::empty() };
        *self = (*self - taken) | (saved & taken) | kept;
    }
}

/// The flags that only the running game has, and of which a save has the lowest six.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GameFlags(pub u16);

impl GameFlags {
    const SAVED: u16 = 0x3f;

    /// Sets or clears flags. In the original, a save hears of it even if nothing changed.
    pub fn switch(&mut self, flags: Self, is_on: bool) {
        self.0 = if is_on { self.0 | flags.0 } else { self.0 & !flags.0 };
    }

    /// Takes the flags that a save has, and leaves the others.
    pub fn load(&mut self, saved: Self) {
        self.0 = (self.0 & !Self::SAVED) | (saved.0 & Self::SAVED);
    }
}

#[cfg(test)]
mod tests {
    use super::{FormFlags, GameFlags};

    #[test]
    fn only_changes_are_saved() {
        let mut flags = FormFlags::IS_DISABLED;
        assert!(!flags.switch(FormFlags::IS_DISABLED, true, true));
        assert!(!flags.switch(FormFlags::IS_OBSTACLE, true, true));
        assert!(flags.switch(FormFlags::IS_DISABLED, false, false));
        assert!(!flags.switch(FormFlags::KEEPS_NUMBER, true, false));
        assert!(flags.switch(FormFlags::KEEPS_NUMBER, false, true));
        assert_eq!(flags, FormFlags::IS_OBSTACLE);
    }

    #[test]
    fn saves_know_only_some_flags() {
        let mut flags = FormFlags::IS_PERSISTENT | FormFlags::IS_DISABLED;
        flags.load(FormFlags::IS_DELETED | FormFlags::IS_DESTROYED, false);
        assert_eq!(flags, FormFlags::IS_PERSISTENT | FormFlags::IS_DELETED);
        flags.load(FormFlags::IS_DESTROYED, true);
        assert_eq!(flags, FormFlags::IS_PERSISTENT | FormFlags::IS_DESTROYED);

        let mut flags = GameFlags(0x0141);
        flags.load(GameFlags(0xff82));
        assert_eq!(flags, GameFlags(0x0142));
    }
}
