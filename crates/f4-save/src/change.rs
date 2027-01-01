//! What is different about a form than its record says.

use bitflags::{Flags, bitflags};
use f4_formats::Result;

use crate::{Reader, Writer};

/// Something that began as a record, and that the game changes afterwards.
///
/// Forms themselves are never written to. What changes about one lives in a value of its own, which implements
/// this, such as a reference, a quest that runs, or the prices of a base object.
pub trait Changed {
    /// What the record is read into.
    type Record;

    /// Has a bit for each thing that can change, as in files. Which bit means what depends on the type of form.
    type Changes: Flags<Bits = u32>;

    /// What is different now. Only this is saved.
    fn changes(&self) -> Self::Changes;

    /// Writes what its [changes](Self::changes) name.
    fn save(&self, writer: &mut Writer<'_>);

    /// Takes over what a save says about `changes`. Everything else is as the record says.
    ///
    /// # Errors
    ///
    /// If the data is broken.
    fn load(&mut self, changes: Self::Changes, reader: &mut Reader<'_>) -> Result<()>;

    /// Goes back to what the record says.
    fn revert(&mut self, record: &Self::Record);
}

bitflags! {
    /// What can change about every reference. Bits that are not here mean something else for
    /// [objects](ObjectChanges) than for [actors](ActorChanges), and are kept.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ReferenceChanges: u32 {
        /// The flags of the form, such as whether it is there at all.
        const FORM_FLAGS = 1;
        /// The game put it somewhere else.
        const MOVED = 1 << 1;
        /// Physics moved it.
        const MOVED_BY_PHYSICS = 1 << 2;
        /// It is in another cell.
        const CELL = 1 << 3;
        /// Its size.
        const SCALE = 1 << 4;
        /// What it carries.
        const INVENTORY = 1 << 5;
        /// Whose it is.
        const OWNER = 1 << 6;
        /// What it is a reference of.
        const BASE = 1 << 7;
        /// What it is linked to.
        const LINKS = 1 << 8;
        /// What a workshop knows about it.
        const WORKSHOP = 1 << 9;
        /// It stays loaded for as long as something needs it.
        const PROMOTED = 1 << 25;
        /// What it activates together with itself.
        const ACTIVATED_CHILDREN = 1 << 26;
        /// What was taken from leveled lists for it.
        const LEVELED_INVENTORY = 1 << 27;
        /// Its animation.
        const ANIMATION = 1 << 28;
        /// The area with enemies that it belongs to.
        const ENCOUNTER_ZONE = 1 << 29;
        /// What only references have that the game made.
        const CREATED = 1 << 30;
        /// What no record can say about it.
        const GAME_ONLY = 1 << 31;

        const _ = !0;
    }

    /// What can change about a reference that is no actor, next to [`ReferenceChanges`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ObjectChanges: u32 {
        /// What makes the item special, such as its health.
        const ITEM = 1 << 10;
        /// How much ammunition is in it.
        const AMMO = 1 << 11;
        /// Its lock.
        const LOCK = 1 << 12;
        /// It was put somewhere else although it should not move.
        const FORCED_MOVE = 1 << 13;
        /// Where its door leads.
        const TELEPORT = 1 << 17;
        /// Nothing is left in it.
        const EMPTY = 1 << 21;
        /// Whether it is open from the start.
        const DEFAULT_OPEN = 1 << 22;
        /// Whether it is open.
        const OPEN = 1 << 23;

        const _ = !0;
    }

    /// What can change about an actor, next to [`ReferenceChanges`].
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct ActorChanges: u32 {
        /// Whether they live.
        const LIFE = 1 << 10;
        /// What they are doing.
        const PACKAGE = 1 << 11;
        /// Where they have what they sell.
        const MERCHANT_CONTAINER = 1 << 12;
        /// The limbs that they lost.
        const LOST_LIMBS = 1 << 17;
        /// Who was chosen from a leveled list.
        const LEVELED_ACTOR = 1 << 18;
        /// How they think of others.
        const DISPOSITION = 1 << 19;
        /// Changes of actor values for a time.
        const TEMPORARY_VALUES = 1 << 20;
        /// Actor values that were used up, such as health.
        const DAMAGE = 1 << 21;
        /// Actor values that something holds at a number.
        const OVERRIDDEN_VALUES = 1 << 22;
        /// Changes of actor values for good.
        const PERMANENT_VALUES = 1 << 23;

        const _ = !0;
    }

    /// What can change about the base of an actor, such as a person.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct BaseActorChanges: u32 {
        /// The flags of the form.
        const FORM_FLAGS = 1;
        /// Levels and the like.
        const CONFIGURATION = 1 << 1;
        /// Values that their actors begin with. Nothing is saved for it.
        const ATTRIBUTES = 1 << 2;
        /// How they behave.
        const BEHAVIOR = 1 << 3;
        /// Spells and the like.
        const SPELLS = 1 << 4;
        /// What they are called.
        const NAME = 1 << 5;
        /// Factions, and the ranks in them.
        const FACTIONS = 1 << 6;
        /// Values that their actors begin with.
        const SKILLS = 1 << 9;
        /// Their class.
        const CLASS = 1 << 10;
        /// What their faces look like.
        const FACE = 1 << 11;
        /// What they wear.
        const OUTFIT = 1 << 12;
        /// What they wear in bed.
        const SLEEP_OUTFIT = 1 << 13;
        /// The shape of the body.
        const BODY = 1 << 14;
        /// Whether they are female.
        const SEX = 1 << 24;
        /// Their race.
        const RACE = 1 << 25;

        const _ = !0;
    }
}
