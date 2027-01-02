//! How the body of somebody moves, as physics has it.

use crate::{
    Reader, Writer,
    fields::{Field, Result, fields},
};

/// How the body of somebody moves. Angles are in radians.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// What it does, by the numbers of the original: 0 is standing on the ground.
    pub state: u8,
    /// What it is to do next, by the same numbers.
    pub wanted_state: u8,
    /// The bits are those of the original. [`Self::HAS_PLACE`] follows from [`place`](Self::place).
    pub flags: u32,
    /// Where it is, if it was put somewhere.
    pub place: Option<[f32; 3]>,
    /// How it moves.
    pub motion: BodyMotion,
}

fields! {
    /// How fast a body is, and how it falls and leans.
    pub struct BodyMotion {
        /// The velocity that it is to have, in meters per second. The fourth number has no meaning.
        pub wanted_velocity: [f32; 4],
        /// A velocity that is added to it. The fourth number has no meaning.
        pub added_velocity: [f32; 4],
        /// The velocity from walking, in game units per second.
        pub walking_velocity: [f32; 3],
        /// The velocity that it has, in game units per second.
        pub velocity: [f32; 3],
        /// How high it jumps.
        pub jump_height: f32,
        /// How high it was when it began to fall.
        pub fall_height: f32,
        /// How long it has been falling, in seconds.
        pub fall_seconds: f32,
        /// How far it leans forward.
        pub pitch: f32,
        /// How much of that counts.
        pub pitch_share: f32,
        /// How far it leans to the side.
        pub roll: f32,
        /// Whether it pushes others away.
        pub pushes_others: bool,
    }
}

impl Body {
    /// The flag that says that the place follows.
    pub const HAS_PLACE: u32 = 0x800;
}

impl Field for Body {
    fn read(reader: &mut Reader<'_>) -> Result<Self> {
        let (state, wanted_state) = (Field::read(reader)?, Field::read(reader)?);
        let flags: u32 = Field::read(reader)?;
        let place = if flags & Self::HAS_PLACE != 0 { Some(Field::read(reader)?) } else { None };
        Ok(Self { state, wanted_state, flags: flags & !Self::HAS_PLACE, place, motion: Field::read(reader)? })
    }

    fn write(&self, writer: &mut Writer<'_>) {
        self.state.write(writer);
        self.wanted_state.write(writer);
        let has_place = if self.place.is_some() { Self::HAS_PLACE } else { 0 };
        (self.flags | has_place).write(writer);
        if let Some(place) = &self.place {
            place.write(writer);
        }
        self.motion.write(writer);
    }
}
