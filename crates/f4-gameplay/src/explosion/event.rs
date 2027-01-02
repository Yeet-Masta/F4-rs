//! What explosions do.

use f4_forms::{Any, Link};
use f4_physics::BodyKey;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Mark, Push, Sending};

/// What an explosion did, for whoever shows, plays, moves and hurts.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// It leaves an object behind. If the record is a list, one of its objects is chosen.
    Placed {
        /// The record of the object.
        object: Link<Any>,
        /// After how many seconds it fades. Otherwise it stays as long as others that the game made.
        fades_after: Option<f32>,
        /// Whether it stays for good.
        is_permanent: bool,
    },
    /// It is so near that one sees nothing else. The effect for that is one of the default objects.
    FilledImage,
    /// Its model is there, as large as this.
    Appeared {
        /// The factor for its size.
        scale: f32,
        /// Whether one does not see it, as it fills the whole picture.
        is_hidden: bool,
    },
    /// Its light goes on.
    Lit(Link<Any>),
    /// Its light has this part of its full strength now.
    Dimmed(f32),
    /// Others may notice it. Whoever caused it is to blame.
    Noticed,
    /// The camera shakes with this strength.
    Shook(f32),
    /// Water splashes.
    Splashed {
        /// Where the surface is.
        place: Vec3,
        /// How large the splash is.
        scale: f32,
        /// How it is turned around its axis.
        angle: f32,
    },
    /// Splinters fly around it, see [`debris`](crate::debris).
    ThrewDebris {
        /// How much it lifts them.
        lift: f32,
    },
    /// Water reflects it.
    Reflected,
    /// It leaves a mark.
    Marked(Mark),
    /// The whole picture changes, as the player is near enough.
    ChangedImage {
        /// How.
        modifier: Link<Any>,
        /// How much, from 0 to 1.
        strength: f32,
    },
    /// Scripts and the thing itself hear that it was hit.
    Hit(ReferenceKey),
    /// The enchantment works on somebody.
    Enchanted {
        /// Who.
        who: ReferenceKey,
        /// The enchantment.
        magic: Link<Any>,
    },
    /// Somebody falls down, away from it.
    KnockedDown(ReferenceKey),
    /// An object is damaged.
    Damaged {
        /// Which.
        what: ReferenceKey,
        /// How much.
        damage: f32,
    },
    /// A body of an object that breaks piece by piece is damaged.
    DamagedPiece {
        /// The object.
        what: ReferenceKey,
        /// The body.
        body: BodyKey,
        /// How much.
        damage: f32,
    },
    /// It pushes something.
    Pushed(Push),
    /// A chain sends something to the next person.
    Sent(Sending),
    /// It is over.
    Ended,
}
