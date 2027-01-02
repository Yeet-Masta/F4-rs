//! What somebody notices of others.

use f4_forms::FormId;

use crate::fields::fields;

fields! {
    /// What somebody knows of somebody else.
    pub struct Knowledge {
        /// Whom it is about.
        pub who: FormId,
        /// Who knows it.
        pub owner: FormId,
        /// Whom it is about, once more.
        pub target: FormId,
        /// The bits are not known yet.
        pub flags: u32,
        /// The moment from which on they look out for them.
        pub asked: f32,
        /// How well they notice them.
        pub awareness: Option<Awareness>,
    }

    /// How well somebody notices somebody else.
    pub struct Awareness {
        /// How well they see them.
        pub sight: i16,
        /// How well they hear them.
        pub sound: i16,
        /// Whether they are in sight.
        pub is_in_sight: bool,
        /// Whether nothing is in between.
        pub is_unobstructed: bool,
        /// Which part of the body is seen: 0 none, 1 the eyes, 2 the head, 3 the torso, 4 the feet.
        pub visible_part: u8,
        /// What they noticed: 0 the person, 1 to 3 something that they did.
        pub cause: u8,
        /// Where they were when nothing was in between.
        pub unobstructed_place: [f32; 3],
        /// Where the part of them is that was seen.
        pub visible_place: [f32; 3],
        /// Where they were noticed.
        pub noticed_place: [f32; 3],
        /// Where they are thought to be.
        pub suspected_place: [f32; 3],
        /// The moment when nothing was in between.
        pub unobstructed_at: f32,
        /// The moment when they were noticed.
        pub noticed_at: f32,
        /// The moment when somebody looked for them.
        pub looked_at: f32,
    }

    /// Something that somebody did, and that others can notice.
    pub struct Noise {
        /// How much it is noticed.
        pub level: i32,
        /// Where it was.
        pub place: [f32; 3],
        /// The moment of it.
        pub time: f32,
        /// Who did it.
        pub who: FormId,
    }
}
