//! What somebody thinks.
//!
//! The more closely the game looks at somebody, the more there is: see [`Depth`]. Moments are in seconds from the one of
//! saving, so those in the past are below 0. The lowest and the highest number there is stand for never.

pub mod close;
pub mod near;
pub mod notice;
pub mod package;
pub mod place;
pub mod procedure;
pub mod talk;
pub mod work;

use f4_forms::FormId;

pub use self::{close::Close, near::Near, package::CurrentPackage};
use super::Attention;
use crate::{
    Reader, Writer,
    fields::{Field, LongList, Result, fields},
};

fields! {
    /// When an actor thought last.
    pub struct LastThought {
        /// The hour of the day, or -1.
        pub hour: f32,
        /// The day. Where its numbers begin is not known yet.
        pub day: u32,
    }

    /// A time that runs out.
    pub struct Timer {
        /// The moment when it began.
        pub began: f32,
        /// How long it takes, in seconds.
        pub seconds: f32,
    }

    /// What everybody thinks. Times are in seconds.
    pub struct Basics {
        /// When they thought last.
        pub last: LastThought,
        /// Sizes and values that are not worked out each time.
        pub sizes: Option<Box<Sizes>>,
        /// What they do.
        pub package: CurrentPackage,
        /// The bits are not known yet.
        pub flags: u8,
        /// How long they have been down without dying, as others need them.
        pub down_seconds: f32,
        /// What they are using.
        pub used_item: FormId,
        /// How many things they still have to activate.
        pub activations: i32,
        /// When they died, in hours since the game began.
        pub death_time: f32,
        /// Damage that the game keeps an account of. What for is not known yet.
        pub tracked_damage: f32,
        /// Whether the time of their last thought was left as it was because of a path.
        pub skipped_time: bool,
        /// The place in [`target_list`](Self::target_list).
        pub target_place: i16,
        /// Until they may fight.
        pub combat_delay: Timer,
        /// A list of targets for what they do.
        pub target_list: FormId,
        /// Places that they know from the package. The original reads them in the opposite order.
        pub places: Vec<FormId>,
        /// Whether they do not care about fights.
        pub ignores_combat: bool,
        /// The topic that they speak about.
        pub spoken_topic: FormId,
        /// Whether they still have to be put where they belong.
        pub is_being_placed: bool,
    }

    /// How large somebody is and what their actor values are, as far as it is known.
    pub struct Sizes {
        /// What of it is known. The bits are those of the original.
        pub known: u32,
        /// Answers to questions about them, such as whether they are a person. The bits are those of the original.
        pub answers: u32,
        /// How far they reach around their middle, in game units.
        pub radius: f32,
        /// How wide they are.
        pub width: f32,
        /// How long they are.
        pub length: f32,
        /// How long they are in front of their middle.
        pub length_ahead: f32,
        /// How much damage they do in a second.
        pub damage_per_second: f32,
        /// How high their eyes are.
        pub eye_level: f32,
        /// Speeds, which nothing sets or reads: to walk, run, jog and walk fast.
        pub speeds: [f32; 4],
        /// Actor values as they are.
        pub values: LongList<KnownValue>,
        /// Actor values without what changes them for a while.
        pub permanent_values: LongList<KnownValue>,
    }

    /// An actor value that was worked out.
    pub struct KnownValue {
        /// The actor value.
        pub value: FormId,
        /// How high it is.
        pub amount: f32,
        /// Whether it has to be worked out again.
        pub is_outdated: bool,
    }

    /// Where a script lets somebody look, and whether they are kept from dying.
    pub struct Look {
        /// Whether a script keeps them from dying until it says so.
        pub is_kept_alive: bool,
        /// Whether they look at a place.
        pub is_on: bool,
        /// That place.
        pub at: [f32; 3],
    }
}

/// What somebody thinks.
#[derive(Clone, Debug, PartialEq)]
pub struct Mind {
    /// What everybody thinks.
    pub basics: Basics,
    /// What only those think whom the game looks at more closely.
    pub depth: Depth,
}

/// What there is beside [`Basics`], by how closely the game looks at somebody.
#[derive(Clone, Debug, PartialEq)]
pub enum Depth {
    /// [`Attention::Low`]: nothing.
    Low,
    /// [`Attention::MiddleLow`].
    MiddleLow {
        /// The hour of the day at which they chose a package last, or -1.
        package_hour: i32,
    },
    /// [`Attention::MiddleHigh`].
    MiddleHigh {
        /// The hour of the day at which they chose a package last, or -1.
        package_hour: i32,
        /// What they do with their body.
        near: Box<Near>,
        /// Where a script lets them look.
        look: Look,
    },
    /// [`Attention::High`].
    High {
        /// The hour of the day at which they chose a package last, or -1.
        package_hour: i32,
        /// What they do with their body.
        near: Box<Near>,
        /// What they notice, say and mean to do.
        close: Box<Close>,
        /// Where a script lets them look.
        look: Look,
    },
}

impl Mind {
    /// How closely the game looks at them.
    pub fn attention(&self) -> Attention {
        match self.depth {
            Depth::Low => Attention::Low,
            Depth::MiddleLow { .. } => Attention::MiddleLow,
            Depth::MiddleHigh { .. } => Attention::MiddleHigh,
            Depth::High { .. } => Attention::High,
        }
    }

    pub(super) fn read(attention: Attention, reader: &mut Reader<'_>) -> Result<Self> {
        let basics = Field::read(reader)?;
        let depth = match attention {
            Attention::Low => Depth::Low,
            Attention::MiddleLow => Depth::MiddleLow { package_hour: Field::read(reader)? },
            Attention::MiddleHigh => Depth::MiddleHigh {
                package_hour: Field::read(reader)?,
                near: Field::read(reader)?,
                look: Field::read(reader)?,
            },
            Attention::High => Depth::High {
                package_hour: Field::read(reader)?,
                near: Field::read(reader)?,
                close: Field::read(reader)?,
                look: Field::read(reader)?,
            },
        };
        Ok(Self { basics, depth })
    }

    pub(super) fn write(&self, writer: &mut Writer<'_>) {
        self.basics.write(writer);
        match &self.depth {
            Depth::Low => {}
            Depth::MiddleLow { package_hour } => package_hour.write(writer),
            Depth::MiddleHigh { package_hour, near, look } => {
                package_hour.write(writer);
                near.write(writer);
                look.write(writer);
            }
            Depth::High { package_hour, near, close, look } => {
                package_hour.write(writer);
                near.write(writer);
                close.write(writer);
                look.write(writer);
            }
        }
    }
}
