//! Things that are in the way, fall or are pushed.

use std::sync::Arc;

use glam::{Quat, Vec3};

use crate::{
    METER,
    engine::rotation::inverse_product,
    shape::{Bounds, Material, Shape},
};

/// Where something is and how it is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// Where it is.
    pub position: Vec3,
    /// How it is turned.
    pub rotation: Quat,
}

/// How something moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Velocity {
    /// The way that its center of mass goes each second.
    pub linear: Vec3,
    /// The axis that it turns around, as long as the angle of each second.
    pub angular: Vec3,
}

/// Bodies that belong together, such as those of a mesh, and how they hold each other.
///
/// The files of meshes, ragdolls among them, are read into this once, and it can be added many times.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct System {
    /// The bodies.
    pub bodies: Vec<Body>,
    /// What holds them together.
    pub joints: Vec<Joint>,
}

/// A body of a [`System`].
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// Its form.
    pub shape: Arc<Shape>,
    /// The materials that parts and triangles of the shape name. The first one is for all others.
    pub materials: Vec<Material>,
    /// Where it is in the system.
    pub pose: Pose,
    /// What can move it.
    pub motion: Motion,
    /// How hard it is to move.
    pub mass: Mass,
    /// What its shape weighs if a cubic meter of it weighs 1 kg. This decides about the center and the inertia of bodies
    /// that are held together. Without it, it follows from the shape.
    pub shape_mass: Option<Mass>,
    /// Which part of its speed it loses each second by itself.
    pub damping: Damping,
    /// How fast it can be.
    pub top_speed: TopSpeed,
    /// What it collides with.
    pub filter: Filter,
    /// Whether it only notices what comes into it, and stops nothing. Whole layers can be like that, too.
    pub is_trigger: bool,
    /// Whether it tells how hard it was hit, for sounds and for damage.
    pub reports_hits: bool,
    /// Whether only the game moves it at first, although it has a mass, until something lets go of it.
    pub starts_held: bool,
}

/// What can move a body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Motion {
    /// Nothing. It is part of the building.
    #[default]
    Fixed,
    /// Only the game, such as a door with its animation. It pushes what is in its way.
    Keyframed,
    /// Gravity and everything that touches it.
    Dynamic,
}

/// How hard a body is to move and to turn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mass {
    /// Its mass.
    pub kilograms: f32,
    /// Its center, in the body.
    pub center: Vec3,
    /// How hard it is to turn around the [axes](Self::axes). Without it, all but the kilograms follows from the shape.
    pub inertia: Option<Vec3>,
    /// The axes that it is hardest and easiest to turn around.
    pub axes: Quat,
}

impl Mass {
    /// How axes are turned in a body if both rotations are those in the world.
    ///
    /// Engines may keep the result with few digits and cut the others off. A difference in the last digit of these two
    /// rotations then becomes a much larger one, so they should come as they are in the file.
    pub fn axes_in(body: Quat, axes: Quat) -> Quat {
        inverse_product(body, axes)
    }
}

/// Which part of its speed a body loses each second by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Damping {
    /// Of its way.
    pub linear: f32,
    /// Of its turning.
    pub angular: f32,
}

/// How fast a body can be, whatever pushes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TopSpeed {
    /// The longest way in a second.
    pub linear: f32,
    /// The largest angle in a second.
    pub angular: f32,
}

impl Default for TopSpeed {
    /// What most bodies have.
    fn default() -> Self {
        Self { linear: 104.4 * METER, angular: 31.57 }
    }
}

/// What a body collides with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Filter {
    /// The number of its [layer](crate::Layers).
    pub layer: u8,
    /// Which part of a body with limbs it is. Neighbors do not collide.
    pub part: u8,
    /// Bodies of the same group, such as somebody and their weapon, mostly do not collide. 0 is no group.
    pub group: u16,
    /// Whether it is one of several [parts](Self::part) that are linked.
    pub is_linked: bool,
    /// Whether it collides with nothing at all.
    pub is_off: bool,
}

/// Something that holds two bodies together.
///
/// Where it turns, the first body has the frame that angles are measured in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Joint {
    /// The places of both in [`System::bodies`]. Without the second one, the first is held to the world.
    pub bodies: (usize, Option<usize>),
    /// Where the joint is in each of them. Both come together where nothing is bent.
    pub frames: [Pose; 2],
    /// How far the second can slide along each axis of its frame.
    pub slide: [Limit; 3],
    /// How far it can turn around each axis of its frame.
    pub turn: [Limit; 3],
    /// How far axes of the two frames can lean away from each other, as in a shoulder.
    pub lean: [Option<Lean>; 2],
    /// How far apart the places of the joint are kept, as by a spring, instead of together.
    pub length: Option<(f32, f32)>,
    /// How hard limits of angles push back, from 0 to 1 for at once.
    pub stiffness: f32,
    /// How hard it rubs against being turned, as the highest torque, or against sliding, as the highest force. 0 for
    /// not at all.
    pub friction: f32,
    /// What can move it by itself. It does nothing before somebody [drives](crate::Physics::drive) it, unless there is a
    /// [pull](Self::pull).
    pub motor: Option<Motor>,
    /// Where its motor pulls from the beginning, until somebody drives the joint or switches all motors off: how the
    /// first body should be turned, seen from the second one.
    pub pull: Option<Quat>,
    /// How much it can hold in a single step before it breaks: an impulse, in kilograms times units a second. A force that
    /// lasts for a step of 1/60 second counts for a sixtieth of it. Most cannot break.
    pub strength: Option<f32>,
}

/// How far an axis of one frame of a [`Joint`] can lean away from an axis of the other one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lean {
    /// The axes of the first and the second frame, from 0 to 2.
    pub axes: [u8; 2],
    /// The smallest and the largest angle between them, in radians.
    pub angles: (f32, f32),
}

/// How hard a [`Joint`] can move itself to where it should be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Motor {
    /// The lowest and the highest torque, or force for a joint that slides.
    pub torque: (f32, f32),
    /// Which part of the way that is left it goes in a step.
    pub stiffness: f32,
    /// Which part of the speed that is wrong it takes away in a step.
    pub damping: f32,
    /// How fast it goes for each unit of the way that is left.
    pub speed_by_distance: f32,
    /// How fast it always goes at least.
    pub least_speed: f32,
}

/// How far a [`Joint`] lets go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Limit {
    /// Not at all.
    #[default]
    Locked,
    /// From one value to another, in units or radians.
    Between(f32, f32),
    /// As far as anything wants.
    Free,
}

/// Where a body is and what it does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyState {
    /// Where it is.
    pub pose: Pose,
    /// How it moves.
    pub velocity: Velocity,
    /// What can move it.
    pub motion: Motion,
    /// Its mass.
    pub kilograms: f32,
    /// Its center of mass in the world.
    pub center: Vec3,
    /// What it collides with.
    pub filter: Filter,
    /// The box around it.
    pub bounds: Bounds,
    /// Whether it moves, or could start to at any time. What came to rest does not.
    pub is_awake: bool,
}

/// What can be changed about a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Puts it somewhere else at once.
    Pose(Pose),
    /// Gives it another speed.
    Velocity(Velocity),
    /// Gives it the speed that brings it somewhere after some seconds, so that it pushes what is in its way.
    MoveTo {
        /// Where it should be.
        pose: Pose,
        /// When.
        seconds: f32,
    },
    /// Hits it, which changes its speed the less the heavier it is.
    Push {
        /// How hard, as kilograms times speed.
        impulse: Vec3,
        /// Where in the world. Without it, the center is hit, and nothing turns.
        at: Option<Vec3>,
    },
    /// Hits it so that it only turns.
    Turn(Vec3),
    /// Lets something else move it.
    Motion(Motion),
    /// Gives it another mass.
    Mass(f32),
    /// Lets it collide with other things.
    Filter(Filter),
    /// Gives it another form, such as the same one in another size.
    Scale(f32),
    /// Lets it move again after it came to rest.
    Wake,
    /// Lets it rest until something touches it.
    Sleep,
}
