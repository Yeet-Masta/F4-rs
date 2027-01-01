//! People and creatures that walk through the world of physics.

use std::sync::Arc;

use glam::Vec3;

use crate::{
    BodyKey,
    body::{Filter, Pose},
    shape::Shape,
};

/// What somebody is like who walks.
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    /// Their form for walls and floors, which is simpler than their body.
    pub shape: Arc<Shape>,
    /// How tall they are.
    pub height: f32,
    /// The highest step that they go up without a jump.
    pub step_height: f32,
    /// The steepest ground that they can stand on, in radians.
    pub max_slope: f32,
    /// How much of them is above water when they swim.
    pub float_height: f32,
    /// How hard they push what is in their way.
    pub mass: f32,
    /// What they collide with.
    pub filter: Filter,
}

/// How a character stands or moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Stance {
    /// On the ground.
    #[default]
    Ground,
    /// On the way up from a jump.
    Jump,
    /// In the air, and falling.
    Air,
    /// On a ladder.
    Climb,
    /// Flying.
    Fly,
    /// In the water.
    Swim,
    /// Above the ground without flying, as a robot with a jet.
    Hover,
}

/// How a character wants to move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steering {
    /// The way that they want to go each second, from their mind or their animation.
    pub velocity: Vec3,
    /// How they want to move.
    pub stance: Stance,
    /// What pushes them on top of that, such as an explosion.
    pub push: Vec3,
    /// How high they want to jump, in units. It counts once.
    pub jump: Option<f32>,
    /// Where the water above them ends, if they are in some.
    pub water: Option<f32>,
    /// Whether walls and gravity are ignored, as while an animation puts them somewhere.
    pub is_free: bool,
}

/// Where a character is and what it stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharacterState {
    /// Where their feet are.
    pub pose: Pose,
    /// How they really move, after what was in the way.
    pub velocity: Vec3,
    /// How they move.
    pub stance: Stance,
    /// What they stand on.
    pub support: Option<Support>,
    /// How far they have fallen so far.
    pub fall: f32,
}

/// What a character stands on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Support {
    /// The body.
    pub body: BodyKey,
    /// The direction away from the ground.
    pub normal: Vec3,
    /// The number of the surface's [material](crate::shape::Material::surface), for the sound of steps.
    pub surface: u32,
}
