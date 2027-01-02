//! The seven attributes: S.P.E.C.I.A.L.

use f4_core::settings::settings;
use f4_forms::{FormId, Link, actor_value::ActorValue};

/// One of the seven attributes that players choose at the start, in the order of their letters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[expect(missing_docs, reason = "the names say it all")]
pub enum Attribute {
    Strength,
    Perception,
    Endurance,
    Charisma,
    Intelligence,
    Agility,
    Luck,
}

settings! {
    /// What players start with.
    pub struct StartingPoints {
        /// Points that the player spreads over the attributes. The menu counts them.
        points: u32 = Game("uSPECIALPoints", 35),
    }
}

impl Attribute {
    /// All of them.
    pub const ALL: [Self; 7] = [
        Self::Strength,
        Self::Perception,
        Self::Endurance,
        Self::Charisma,
        Self::Intelligence,
        Self::Agility,
        Self::Luck,
    ];
    /// The highest that training brings them to.
    pub const MOST: u32 = 10;
    /// The number of the first one's form. The others follow.
    const FIRST: u32 = 0x2c2;

    /// The actor value that it is.
    pub fn value(self) -> Link<ActorValue> {
        Link::new(FormId(Self::FIRST + self as u32))
    }

    /// The attribute that an actor value is, if it is one.
    pub fn of(value: Link<ActorValue>) -> Option<Self> {
        Self::ALL.into_iter().find(|attribute| attribute.value() == value)
    }
}
