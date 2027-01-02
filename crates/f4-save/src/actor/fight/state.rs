//! How a fight goes for somebody.

use f4_forms::FormId;

use crate::{actor::mind::Timer, fields::fields};

fields! {
    /// How a fight goes for somebody, in the order of the file. Times are in seconds.
    pub struct FightState {
        /// Whether somebody of their group notices the target.
        pub is_detected: bool,
        /// Whether the group has lost the target.
        pub is_lost: bool,
        /// Whether the group knows where the target is.
        pub is_known: bool,
        /// Whether the group only suspects that there is somebody.
        pub is_suspected: bool,
        /// Whether somebody went to look for the target.
        pub is_investigated: bool,
        /// Whether somebody has really seen the target.
        pub is_confirmed: bool,
        /// Whether they see the target themselves.
        pub is_in_sight: bool,
        /// Whether nothing is between them and the target.
        pub is_unobstructed: bool,
        /// Whether something is.
        pub is_obstructed: bool,
        /// Which part of the target they see, by the numbers of the original: 0 none, 1 eyes, 2 head, 3 torso, 4 feet.
        pub visible_part: u32,
        /// Where they saw the target last.
        pub seen_place: [f32; 3],
        /// Where the part is that they see.
        pub visible_place: [f32; 3],
        /// How well they see the target.
        pub visibility: f32,
        /// How bad all dangers near them are together.
        pub danger_score: f32,
        /// How confident they were at first, by the numbers of the original.
        pub first_confidence: u8,
        /// How confident they are.
        pub confidence: u8,
        /// How much bolder than others they are.
        pub confidence_modifier: f32,
        /// How strong their group is beside that of the target.
        pub odds: f32,
        /// Whether they flee.
        pub is_fleeing: bool,
        /// The damage of attacks that followed each other quickly.
        pub recent_damage: f32,
        /// The moments of what happened last.
        pub moments: FightMoments,
        /// Targets that they could not reach.
        pub unreachable_targets: Vec<UnreachableTarget>,
        /// Places that they could not reach.
        pub unreachable_places: Vec<UnreachablePlace>,
        /// What the dangers near them come from.
        pub dangers: Vec<FormId>,
        /// Whether the fight is only being prepared.
        pub is_initializing: bool,
        /// Until they think again about how confident they are.
        pub confidence_timer: Timer,
        /// The moment when they looked for dangers last.
        pub dangers_checked_at: f32,
        /// How long after that they look again.
        pub danger_interval: f32,
    }

    /// The moments of what happened last in a fight.
    pub struct FightMoments {
        /// They saw the target.
        pub seen: f32,
        /// Their group noticed the target.
        pub detected: f32,
        /// Something came between them and the target.
        pub obstructed: f32,
        /// They attacked.
        pub attacked: f32,
        /// Somebody attacked them.
        pub was_attacked: f32,
        /// That hurt them.
        pub was_hurt: f32,
        /// They could not do anything.
        pub was_helpless: f32,
        /// They set out on a way.
        pub path_started: f32,
    }

    /// A target that somebody could not reach.
    pub struct UnreachableTarget {
        /// Who it is.
        pub target: FormId,
        /// Where they were.
        pub place: FightPlace,
        /// How far away the way ended, in game units.
        pub distance: f32,
        /// The moment since when.
        pub since: f32,
    }

    /// A place that somebody could not reach.
    pub struct UnreachablePlace {
        /// The place.
        pub place: FightPlace,
        /// The moment when they tried.
        pub at: f32,
    }

    /// A place, and the cell or the world that it is in.
    pub struct FightPlace {
        /// The place.
        pub position: [f32; 3],
        /// What it is in.
        pub space: FormId,
    }
}
