//! What the helpers of somebody who moves tell each other, and what one has to do at points of a path.

use f4_forms::FormId;

use super::path::{Door, Path, PathRequest, Spot};
use crate::fields::{LongList, Shared, Text, class, fields, kinds};

fields! {
    /// A way to bend the movement of an animation, so that it ends where it has to.
    pub struct Correction {
        /// What is bent: 0 nothing, 1 to end in a place, 2 to go further by something, 3 as 1 without turning.
        pub kind: u32,
        /// For 1 and 3: the goal as a place, a rotation and a velocity; how far the animation moves and turns, its
        /// velocity at the start and at the end; how fast one turns at the goal, at the start and at the end.
        /// For 2: how far to go and to turn, and the rest has no meaning.
        pub vectors: [[f32; 3]; 10],
        /// When the change of the place begins and ends, in seconds of the animation.
        pub move_window: [f32; 2],
        /// How long the animation is.
        pub duration: f32,
        /// When the change of the direction begins and ends.
        pub turn_window: [f32; 2],
    }

    /// To play an idle.
    pub struct PlayIdle {
        /// The idle.
        pub idle: FormId,
        /// How its movement is bent.
        pub correction: Correction,
        /// The number of whom it tells when it is over, or 0. It is one that is not in saves otherwise.
        pub listener: u32,
        /// The file of its animation, if it is loaded only for it.
        pub file: Text,
    }

    /// To be put somewhere.
    pub struct Warp {
        /// Where.
        pub spot: Spot,
        /// How one is turned there, in radians.
        pub rotation: [f32; 3],
    }

    /// To be put somewhere, after other messages.
    pub struct QueuedWarp {
        /// Where.
        pub spot: Spot,
        /// How one is turned there, in radians.
        pub rotation: [f32; 3],
        /// After how many messages.
        pub after: u32,
    }

    /// To go in one direction only.
    pub struct FreezeDirection {
        /// What is kept, by the numbers of the original.
        pub kind: u32,
        /// The direction, as an angle in radians.
        pub direction: f32,
    }

    /// That there is a new path.
    pub struct NewPath {
        /// What was asked for.
        pub request: Shared<PathRequest>,
        /// The path.
        pub path: Shared<Path>,
    }

    /// To jump.
    pub struct Jump {
        /// How high, in game units.
        pub height: f32,
        /// Whether one jumps no further than the path goes.
        pub is_limited: bool,
    }
}

/// The number of two classes, which the original means to be the checksum of their names. It takes the length instead.
const fn length_of(name: &str) -> u32 {
    name.len() as u32
}

kinds! {
    /// A message. The original can write all of them, but not read [`NewRequest`](Self::NewRequest),
    /// [`ApproachingDoor`](Self::ApproachingDoor) and [`PathCleared`](Self::PathCleared) again.
    pub enum Message: u32 {
        /// None.
        None = 0,
        /// To go in one direction only.
        FreezeDirection(FreezeDirection) = class("MovementMessageFreezeDirection"),
        /// That there is a new path.
        NewPath(NewPath) = class("MovementMessageNewPath"),
        /// That the same path is asked for in another way.
        NewRequest(NewPath) = class("MovementMessageUpdateRequestImmediate"),
        /// That a door is near.
        ApproachingDoor(Option<Door>) = class("MovementMessageApproachingDoor"),
        /// To use a door.
        ActivateDoor(Option<Door>) = class("MovementMessageActivateDoor"),
        /// To be put somewhere.
        Warp(Warp) = class("MovementMessageWarpToLocation"),
        /// To be put in one of several places.
        WarpToOne(LongList<Warp>) = class("MovementMessageWarpToMultiple"),
        /// That something is in the way.
        Blocked = class("MovementMessageBlocked"),
        /// To play an idle.
        PlayIdle(Box<PlayIdle>) = class("MovementMessagePlayIdle"),
        /// To change whether one stays on a path that is not worked out again.
        SetStaticPath(bool) = class("MovementMessageSetStaticPath"),
        /// To jump.
        Jump(Jump) = length_of("MovementMessageJump"),
        /// That a path ended.
        PathComplete(Shared<PathRequest>) = class("MovementMessagePathComplete"),
        /// That there is no path.
        PathFailed(Shared<PathRequest>) = class("MovementMessagePathFailed"),
        /// That a path was taken away.
        PathCleared(Shared<PathRequest>) = class("MovementMessagePathCleared"),
        /// That somebody is in the way.
        ActorCollision = length_of("MovementMessageActorCollision"),
        /// That somebody who fights was put somewhere else on their way.
        FightWarp = class("CombatPathMovementMessageEvent") ^ class("CombatPathTeleportEvent"),
    }
}
