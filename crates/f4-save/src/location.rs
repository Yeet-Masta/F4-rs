//! What changed about locations, and about areas with enemies.

use bitflags::bitflags;
use f4_forms::FormId;

use crate::{
    fields::fields,
    form::changed,
    reference::{FormFlags, flags},
};

bitflags! {
    /// What can change about a location.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct LocationChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// References of a kind that matters to quests, which the game made there.
        const SPECIAL_REFERENCES = 1 << 28;
        /// Other references that the game made there.
        const REFERENCES = 1 << 29;
        /// Values of its keywords.
        const KEYWORDS = 1 << 30;
        /// Whether its enemies are gone.
        const CLEARED = 1 << 31;

        const _ = !0;
    }

    /// What can change about an area with enemies.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct EncounterZoneChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// Its own flags.
        const FLAGS = 1 << 1;
        /// When the player was there, and its level.
        const VISITS = 1 << 31;

        const _ = !0;
    }

    /// What is known of a reference that matters to quests, also while it is not loaded. Other bits are kept.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct SpecialReferenceFlags: u32 {
        /// It is dead.
        const DEAD = 1;
        /// It is disabled.
        const DISABLED = 1 << 1;
        /// It is destroyed.
        const DESTROYED = 1 << 2;

        const _ = !0;
    }
}
flags!(SpecialReferenceFlags);

changed! {
    /// What a save says about a location. Each part is there if its bit is, see [`LocationChanges`].
    pub struct ChangedLocation if LocationChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
        /// Whether its enemies are gone.
        pub cleared: Cleared => CLEARED,
        /// Values of its keywords.
        pub keywords: Vec<KeywordValue> => KEYWORDS,
        /// References that the game made there, and that were not loaded since.
        pub references: Vec<FormId> => REFERENCES,
        /// The same for those of a kind that matters to quests.
        pub special_references: Vec<SpecialReference> => SPECIAL_REFERENCES,
    }
}

changed! {
    /// What a save says about an area with enemies. Each part is there if its bit is, see [`EncounterZoneChanges`].
    pub struct ChangedEncounterZone if EncounterZoneChanges {
        /// The flags of the form.
        pub form_flags: FormFlags => FORM_FLAGS,
        /// Whether it never goes back to how it was, as tools for mods call it. Its other flags are not saved.
        pub never_resets: bool => FLAGS,
        /// When the player was there.
        pub visits: Visits => VISITS,
    }
}

fields! {
    /// Whether the enemies of a location are gone.
    pub struct Cleared {
        /// Whether they are gone now.
        pub is_cleared: bool,
        /// Whether they ever were.
        pub was_ever_cleared: bool,
    }

    /// The value of a keyword of a location.
    pub struct KeywordValue {
        /// The keyword.
        pub keyword: FormId,
        /// The value.
        pub value: f32,
    }

    /// A reference of a kind that matters to quests.
    pub struct SpecialReference {
        /// What kind it is, such as the boss.
        pub kind: FormId,
        /// The reference.
        pub reference: FormId,
    }

    /// When the player was in an area with enemies, in hours since the game began.
    pub struct Visits {
        /// When it was unloaded.
        pub left: u32,
        /// When it was loaded.
        pub entered: u32,
        /// When it went back to how it was.
        pub reset: u32,
        /// How hard its enemies are.
        pub level: u16,
        /// What was in memory there. It means nothing, and only makes saves come out the same.
        pub unused: [u8; 2],
    }

    /// What all locations share ([`Part::Locations`](crate::Part::Locations)).
    pub struct SharedLocations {
        /// What is known of references that matter to quests.
        pub special_references: Vec<SpecialReferenceState>,
        /// Links between locations.
        pub links: Vec<LocationLinks>,
    }

    /// How a reference is that matters to quests.
    pub struct SpecialReferenceState {
        /// The reference.
        pub reference: FormId,
        /// What is known of it.
        pub flags: SpecialReferenceFlags,
        /// When it was seen last, in hours since the game began.
        pub seen_time: u32,
    }

    /// The links between locations that mean the same.
    pub struct LocationLinks {
        /// What they mean.
        pub keyword: FormId,
        /// Two locations each. The game puts the one with the higher number first.
        pub pairs: Vec<[FormId; 2]>,
    }
}
