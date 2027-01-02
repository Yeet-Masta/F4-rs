//! Areas that somebody stays in while they fight.

use f4_forms::FormId;

use super::shape::Shape;
use crate::{
    actor::mind::Timer,
    fields::{class, fields, kinds},
};

kinds! {
    /// An area that somebody stays in while they fight.
    pub enum Area: u32 {
        /// Always the same.
        Fixed(AreaBasics) = class("CombatAreaShape"),
        /// Around something that can move.
        Around(AreaAround) = class("CombatAreaReference"),
        /// The usual one.
        Usual(UsualArea) = class("CombatAreaStandard"),
        /// Around what they have to hold.
        Hold(HoldArea) = class("CombatAreaHoldPosition"),
    }
}

kinds! {
    /// Keeps a place for somebody, so that nobody else goes there.
    pub enum PlaceKeeper: u32 {
        /// Whose place it is.
        Of(FormId) = class("CombatPositionTracker"),
    }
}

fields! {
    /// What all areas have.
    pub struct AreaBasics {
        /// The package that it comes from.
        pub package: FormId,
        /// How much it matters. Of several, the one with the highest number counts.
        pub rank: u32,
        /// Whether it can count at all.
        pub is_enabled: bool,
        /// Whether it counts at the moment.
        pub is_active: bool,
        /// Until it thinks again.
        pub timer: Timer,
        /// Where it is.
        pub bounds: Bounds,
    }

    /// Where an area is.
    pub struct Bounds {
        /// Its shape.
        pub shape: Shape,
        /// The cell or the world that it is in.
        pub space: FormId,
    }

    /// What an area goes along with.
    pub struct Follow {
        /// What it is.
        pub reference: FormId,
        /// Until the area looks where that is.
        pub timer: Timer,
    }

    /// Around something that can move.
    pub struct AreaAround {
        /// What all areas have.
        pub basics: AreaBasics,
        /// What it is around.
        pub follow: Follow,
    }

    /// The usual area.
    pub struct UsualArea {
        /// What all areas have.
        pub basics: AreaBasics,
        /// How large it was at first, in game units.
        pub base_radius: f32,
    }

    /// Around what somebody has to hold.
    pub struct HoldArea {
        /// What it has as others around something.
        pub around: AreaAround,
        /// The areas in it.
        pub areas: Vec<HeldArea>,
        /// The moment since when they have been patient.
        pub patient_since: f32,
        /// How long they are patient.
        pub patience: f32,
        /// Which of the areas counts, or -1.
        pub active: i32,
    }

    /// An area that somebody holds.
    pub struct HeldArea {
        /// How much they stay in it, by the numbers of the original: 0 always, 1 rather, 2 until the fight begins.
        pub purpose: u32,
        /// Where it is.
        pub bounds: Bounds,
        /// What it belongs to.
        pub reference: FormId,
    }
}
