//! People and creatures that walk through the world of physics.

mod figure;

use glam::Vec3;

pub use self::figure::{Extent, Figure, Form, Legs};

use crate::{
    BodyKey,
    body::{Filter, Pose},
};

/// What somebody is like who walks.
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    /// Their form for walls and floors, which is simpler than their body.
    pub figure: Figure,
    /// What they are for others.
    pub kind: Kind,
    /// How they step aside for others.
    pub temper: Temper,
    /// What they can do.
    pub skills: Skills,
    /// Along which axes they lean with the ground.
    pub leaning: Leaning,
    /// Whether they never walk, as a turret.
    pub is_rooted: bool,
    /// What they collide with. Somebody with a real body gets a group in the world if this has none.
    pub filter: Filter,
}

/// What somebody is for others, and how they are moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A shape that looks where it can go and is then put there. The player is one, whoever VATS looks at, and those whose
    /// race says so.
    Shape,
    /// A real body that the solver moves, as everybody else has with `bUseCharacterRB`.
    #[default]
    Body,
}

/// How somebody treats others, and lets others treat them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Temper {
    /// Whether they and others who walk go through each other.
    pub ignores_people: bool,
    /// Whether nobody can push them.
    pub is_immovable: bool,
    /// Whoever stands still gives way to others with a lower number. In the game, 3 is everybody, 2 is the player, 1 is
    /// who has a flag for it, and 0 is whose race has one.
    pub priority: u32,
    /// The cosine of the steepest slope that they can stand on.
    pub steepest: f32,
    /// The mass from which on something loose is like a wall, in kilograms: `fMoveLimitMass`.
    pub heaviest: f32,
}

impl Default for Temper {
    /// An ordinary person. The game's steepest slope for feet has 47 degrees.
    fn default() -> Self {
        Self {
            ignores_people: false,
            is_immovable: false,
            priority: 0,
            steepest: 47.0_f32.to_radians().cos(),
            heaviest: 95.0,
        }
    }
}

/// What somebody can do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Skills {
    /// How well they can steer in the air. 0 is not at all.
    pub acrobatics: f32,
    /// How strong gravity is for them.
    pub gravity: f32,
    /// Whether gravity does nothing while they stand.
    pub ignores_gravity_on_ground: bool,
    /// Whether they stop to hover when they come to the ground.
    pub lands: bool,
    /// Whether they swim on the surface and never sink.
    pub swims_at_surface: bool,
}

impl Default for Skills {
    /// An ordinary person.
    fn default() -> Self {
        Self { acrobatics: 0.0, gravity: 1.0, ignores_gravity_on_ground: false, lands: false, swims_at_surface: false }
    }
}

/// Along which axes somebody leans with the ground, as their race says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Leaning {
    /// Forward and backward.
    pub pitches: bool,
    /// To the sides.
    pub rolls: bool,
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

/// What leads somebody instead of their own wish.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Following {
    /// Nothing.
    #[default]
    Nothing,
    /// Their bones, which an animation moves. They go up and down with them too.
    Bones,
    /// Their ragdoll.
    Ragdoll,
}

/// How a character wants to move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steering {
    /// The way that they want to go each second, from their mind or their animation. Who swims or hovers goes up and down with
    /// it, and nobody else unless [bones](Following::Bones) lead them.
    pub velocity: Vec3,
    /// Where they look, in radians from north to the east.
    pub heading: f32,
    /// How far they look down, in radians. Who swims or hovers goes there.
    pub pitch: f32,
    /// The stance that they want. It counts once, and the one that they have decides whether it can be: who falls does
    /// not stand before they are down.
    pub stance: Option<Stance>,
    /// What pushes them on top of that, such as an explosion. It counts once, and only if it is stronger than what
    /// pushes them already.
    pub push: Option<Nudge>,
    /// How high they want to jump, in units. It counts once.
    pub jump: Option<f32>,
    /// What leads them.
    pub follows: Following,
    /// The water that they are in.
    pub water: Option<Water>,
    /// Whether walls and gravity are ignored, as while an animation puts them somewhere.
    pub is_free: bool,
    /// How far they get in this step to leaning as the ground does, from 0 to 1. The game takes the time since the last frame
    /// times `fQuadrupedPitchMult`.
    pub lean: f32,
}

/// Something that pushes somebody for some time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nudge {
    /// How far it pushes, in units.
    pub way: Vec3,
    /// How long that takes, in seconds.
    pub seconds: f32,
}

/// The water that somebody is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    /// How high its surface is.
    pub height: f32,
    /// Which part of them is above it, from 0 to 1. Who has half and more swims on the surface, and all others dive. Who
    /// hovers stays this many units above it.
    pub float_height: f32,
    /// Whether their shoulders are under it.
    pub covers_shoulders: bool,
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
    /// Whether they can push themselves off.
    pub can_jump: bool,
    /// How far they lean forward and to the right, in radians.
    pub lean: [f32; 2],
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
