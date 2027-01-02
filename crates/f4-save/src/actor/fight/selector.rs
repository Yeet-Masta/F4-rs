//! What chooses whom somebody fights.

use f4_forms::FormId;

use crate::{
    actor::mind::Timer,
    fields::{class, fields, kinds},
};

kinds! {
    /// Chooses whom somebody fights.
    pub enum Selector: u32 {
        /// The best target of the group.
        Best(BestTarget) = class("CombatTargetSelectorStandard"),
        /// The same, but one of them counts for much more.
        Preferred(PreferredTarget) = class("CombatTargetSelectorPreferred"),
        /// Always the same one.
        Fixed(SelectorBasics) = class("CombatTargetSelectorFixed"),
        /// Anyone.
        Random(RandomTarget) = class("CombatTargetSelectorRandom"),
    }
}

fields! {
    /// What all selectors have.
    pub struct SelectorBasics {
        /// Whom it chose last.
        pub target: FormId,
        /// How much it matters. Of several, the one with the highest number counts.
        pub rank: u32,
        /// Whether it is asked. The bits are those of the original.
        pub flags: u32,
    }

    /// The best target of the group.
    pub struct BestTarget {
        /// What all selectors have.
        pub basics: SelectorBasics,
        /// Until it thinks again.
        pub timer: Timer,
    }

    /// The best target of the group, where one of them counts for much more.
    pub struct PreferredTarget {
        /// What it has as the usual one.
        pub best: BestTarget,
        /// The one that does.
        pub preferred: FormId,
    }

    /// Anyone.
    pub struct RandomTarget {
        /// What all selectors have.
        pub basics: SelectorBasics,
        /// How likely it takes somebody else, from 0 to 1.
        pub chance: f32,
        /// How long it waits between two times.
        pub interval: f32,
    }
}
