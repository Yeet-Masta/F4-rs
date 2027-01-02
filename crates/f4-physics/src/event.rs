//! What happens during a step.

use glam::Vec3;

use crate::{BodyKey, CharacterKey, character::Stance};

/// Something that happened in a [step](crate::Physics::step).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Two bodies began to push each other, of which one [reports](crate::Body::reports_hits) it.
    Hit(Impact),
    /// A body came into a layer that only notices what touches it, such as a trigger.
    Entered {
        /// The body of the trigger.
        trigger: BodyKey,
        /// What came in.
        body: BodyKey,
    },
    /// A body went out of a trigger, or is gone.
    Left {
        /// The body of the trigger.
        trigger: BodyKey,
        /// What went out.
        body: BodyKey,
    },
    /// A joint broke.
    Broke {
        /// The first body that it held.
        body: BodyKey,
    },
    /// A character came against a body.
    Bumped {
        /// The character.
        character: CharacterKey,
        /// The body.
        body: BodyKey,
        /// Where.
        point: Vec3,
    },
    /// A character came against another one.
    Met {
        /// Who came.
        character: CharacterKey,
        /// Against whom.
        other: CharacterKey,
    },
    /// A character began to move in another way, such as to fall or to swim.
    Changed {
        /// The character.
        character: CharacterKey,
        /// How they moved before.
        from: Stance,
        /// How they move now.
        to: Stance,
    },
}

/// Two bodies that hit each other. The game makes sounds, dust and damage from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Impact {
    /// The bodies.
    pub bodies: [BodyKey; 2],
    /// Where.
    pub point: Vec3,
    /// The direction from the second body to the first.
    pub normal: Vec3,
    /// How hard, as kilograms times speed in units of the game.
    pub impulse: f32,
    /// The numbers of both surfaces' [materials](crate::shape::Material::surface).
    pub surfaces: [u32; 2],
}
