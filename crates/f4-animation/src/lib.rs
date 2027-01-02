//! How things move: skeletons and the animations that move their bones. Behavior graphs, which choose the animation,
//! and the animation of faces come later.
//!
//! [`Contents::read`] takes the skeletons and animations out of a Havok file. [`Animation::pose`] gives a [`Pose`] at any
//! time, [`Pose::apply`] puts one over another, and [`Pose::transforms`] gives what a scene needs for each bone.
//! [`Motion`] is the way that an animation moves the whole actor.
//!
//! [`library`] finds the animations for somebody with a certain race and weapon, and [`speeds`] knows how fast one has to
//! play them, so that feet do not slide.
//!
//! [`idles`] chooses what somebody does with their body, and [`objects`] is about things that move.
//!
//! Nothing here knows about forms or the world. Lengths are in the game's units and times in seconds.

#![forbid(unsafe_code)]
#![warn(clippy::expect_used, clippy::panic, clippy::unwrap_used)]

pub mod animation;
pub mod feet;
pub mod graph;
pub mod idles;
pub mod library;
pub mod mapping;
pub mod mirror;
pub mod motion;
pub mod objects;
pub mod pose;
pub mod ragdoll;
pub mod reach;
pub mod skeleton;
pub mod speeds;

mod members;

use f4_formats::{Result, hkx::Packfile};

pub use self::{
    animation::{Animation, Layer},
    mapping::{Distances, Mapping},
    mirror::{Mirror, Mirrored},
    motion::{Cut, Motion},
    pose::{Placement, Pose},
    ragdoll::Ragdoll,
    reach::MovingPose,
    skeleton::{Bone, Skeleton, Slot},
};
use crate::members::Members;

/// The skeletons and animations in a file.
#[derive(Clone, Debug, Default)]
pub struct Contents {
    /// The skeletons. That of an actor can have a second, simpler one for its ragdoll.
    pub skeletons: Vec<Skeleton>,
    /// The animations. The game's own files have one at most.
    pub animations: Vec<Animation>,
}

impl Contents {
    /// Reads everything that this crate knows about in a file. Behavior graphs, for example, are left out.
    ///
    /// # Errors
    ///
    /// If an animation has a kind of compression that the game's files do not use, or if something does not fit together.
    pub fn read(file: &Packfile) -> Result<Self> {
        let mut contents = Self::default();
        for container in file.objects().filter(|object| object.is_a("hkaAnimationContainer")) {
            let container = Members(container);
            for skeleton in container.objects("skeletons")? {
                contents.skeletons.push(Skeleton::read(skeleton)?);
            }
            for binding in container.objects("bindings")? {
                contents.animations.push(Animation::read(binding)?);
            }
        }
        Ok(contents)
    }
}

/// Animations and what is known about them are used on several threads.
const _: () = {
    const fn is_shared<T: Send + Sync>() {}
    is_shared::<Contents>();
    is_shared::<idles::IdleTrees<u32, u32>>();
    is_shared::<library::Clips>();
    is_shared::<library::Events>();
    is_shared::<library::Idles>();
    is_shared::<library::Partners>();
    is_shared::<library::Races<u32, u32>>();
    is_shared::<speeds::Speeds>();
    is_shared::<speeds::stances::Stances>();
};
