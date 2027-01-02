//! Particle systems: smoke, fire, sparks and so on.
//!
//! An emitter makes particles, and modifiers change them until they are gone.

use f4_core::{maths::Sphere, name::Name};
use glam::{Vec3, Vec4};

use super::{
    Link,
    animation::InterpolatedController,
    block::{Input, Read, parts},
    shape::Geometry,
};
use crate::Result;

parts! {
    /// A particle system.
    pub struct ParticleSystem {
        /// The place and look of the particles.
        pub geometry: Geometry,
        /// The distances at which it starts to fade and is gone: two far away, two close.
        pub fade: [u16; 4],
        /// A [`ParticleData`].
        pub data: Link,
        /// Whether particles stay where they are when the system moves.
        pub world_space: bool,
        /// What happens to the particles, in order.
        pub modifiers: Vec<Link>,
    }

    /// What a [`ParticleData`] can have for each particle.
    ///
    /// The particles themselves are not in the file.
    pub struct ParticleParts {
        /// The most particles at once.
        pub capacity: u16,
        /// Two settings for changes on the processor, and whether there are positions.
        pub storage: [bool; 3],
        /// Unused.
        pub texture_sets: u16,
        /// Unused.
        pub material: u32,
        /// Whether there are normals.
        pub normals: bool,
        /// The sphere around the particles.
        pub bound: Sphere,
        /// Whether there are colors.
        pub colors: bool,
        /// How the numbers change over time.
        pub consistency: u16,
        /// Further numbers.
        pub additional_data: Link,
        /// Whether there are radii.
        pub radii: bool,
        /// How many particles there are at the start.
        pub active: u16,
        /// Whether there are sizes.
        pub sizes: bool,
        /// Whether there are rotations.
        pub rotations: bool,
        /// Whether there are angles.
        pub angles: bool,
        /// Whether there are axes for the angles.
        pub axes: bool,
        /// Whether there are frames of the texture.
        pub frames: bool,
    }

    /// Changes a number of a modifier, or turns it on and off.
    pub struct ModifierController {
        /// The controller itself.
        pub controller: InterpolatedController,
        /// Name of the modifier.
        pub modifier: Name,
    }

    /// Changes how many particles an emitter makes.
    pub struct EmitterController {
        /// The controller itself.
        pub controller: ModifierController,
        /// Turns the emitter on and off.
        pub visibility: Link,
    }

    /// An [`EmitterController`] for one of several systems that share their particles.
    pub struct MultiEmitterController {
        /// The controller itself.
        pub controller: EmitterController,
        /// How many systems can work at once.
        pub max_emitters: u16,
        /// The [`MasterParticleSystem`](super::object::MasterParticleSystem).
        pub master: Link,
    }

    /// What all modifiers have.
    pub struct Modifier {
        /// What it is called.
        pub name: Name,
        /// When it has its turn. The game runs the lowest first.
        pub order: u32,
        /// The particle system.
        pub target: Link,
        /// Whether it does anything.
        pub active: bool,
    }

    /// What all emitters have.
    pub struct Emitter {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// How fast particles start, and how much that varies.
        pub speed: [f32; 2],
        /// Angle from the axis at which they start, and how much that varies.
        pub declination: [f32; 2],
        /// Angle about the axis at which they start, and how much that varies.
        pub planar_angle: [f32; 2],
        /// Their color.
        pub color: Vec4,
        /// How large they are, and how much that varies.
        pub radius: [f32; 2],
        /// How long they last, and how much that varies.
        pub life_span: [f32; 2],
    }

    /// Makes particles in a box.
    pub struct BoxEmitter {
        /// What all emitters have.
        pub emitter: Emitter,
        /// The object that it is on.
        pub node: Link,
        /// Width, height and depth.
        pub size: Vec3,
    }

    /// Makes particles in a sphere.
    pub struct SphereEmitter {
        /// What all emitters have.
        pub emitter: Emitter,
        /// The object that it is on.
        pub node: Link,
        /// Size of the sphere.
        pub sphere_radius: f32,
    }

    /// Makes particles in a cylinder.
    pub struct CylinderEmitter {
        /// What all emitters have.
        pub emitter: Emitter,
        /// The object that it is on.
        pub node: Link,
        /// Radius of the cylinder.
        pub cylinder_radius: f32,
        /// Height of the cylinder.
        pub height: f32,
    }

    /// Makes particles on a shape.
    pub struct MeshEmitter {
        /// What all emitters have.
        pub emitter: Emitter,
        /// The shapes.
        pub shapes: Vec<Link>,
        /// Whether they start along the normals (0), anywhere (1) or along the axis (2).
        pub velocity: u32,
        /// Whether they start at vertices, on edges or on faces.
        pub origin: u32,
        /// The axis.
        pub axis: Vec3,
    }

    /// Removes old particles.
    pub struct AgeModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// Whether a particle makes others when it goes.
        pub spawn: bool,
        /// The [`SpawnModifier`] for these.
        pub spawner: Link,
    }

    /// Makes particles out of others.
    pub struct SpawnModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// How often the new particles can make others again.
        pub generations: u16,
        /// Which part of the particles makes others.
        pub part: f32,
        /// The fewest new particles.
        pub min: u16,
        /// The most new particles.
        pub max: u16,
        /// How much the speed varies.
        pub speed_variation: f32,
        /// How much the direction varies.
        pub direction_variation: f32,
        /// How long they last, and how much that varies.
        pub life_span: [f32; 2],
    }

    /// Computes the sphere around the particles.
    pub struct BoundUpdateModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// It only looks at one of so many particles at a time.
        pub skip: u16,
    }

    /// Slows particles down.
    pub struct DragModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// The object that slows them down.
        pub object: Link,
        /// The direction in which it does.
        pub axis: Vec3,
        /// Which part of the speed they lose.
        pub percentage: f32,
        /// Up to which distance it works fully.
        pub range: f32,
        /// Over which distance it gets weaker after that.
        pub falloff: f32,
    }

    /// Pulls particles.
    pub struct GravityModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// The object that pulls.
        pub object: Link,
        /// The direction of the pull.
        pub axis: Vec3,
        /// How it gets weaker with the distance.
        pub decay: f32,
        /// How strong it is.
        pub strength: f32,
        /// Whether it pulls along the axis or towards the object.
        pub kind: u32,
        /// How much it varies.
        pub turbulence: f32,
        /// How fast it varies.
        pub turbulence_scale: f32,
        /// Whether the axis is that of the world.
        pub world_aligned: bool,
    }

    /// Turns particles.
    pub struct RotationModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// How fast they turn, and how much that varies.
        pub speed: [f32; 2],
        /// Their angle at the start, and how much that varies.
        pub angle: [f32; 2],
        /// Whether they can turn either way.
        pub random_direction: bool,
        /// Whether each has its own axis.
        pub random_axis: bool,
        /// The axis.
        pub axis: Vec3,
    }

    /// Blows particles away.
    pub struct BombModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// The object in the middle.
        pub object: Link,
        /// The direction of the blow.
        pub axis: Vec3,
        /// How it gets weaker with the distance.
        pub decay: f32,
        /// How much speed it gives.
        pub speed: f32,
        /// Whether it gets weaker not at all, evenly or faster and faster.
        pub decay_kind: u32,
        /// Whether it is a sphere, cylinder or plane.
        pub symmetry: u32,
    }

    /// Lets particles collide.
    pub struct CollisionModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// The first [`Collider`].
        pub collider: Link,
    }

    /// Something that particles collide with.
    pub struct Collider {
        /// Which part of the speed they keep.
        pub bounce: f32,
        /// Whether they make others.
        pub spawn: bool,
        /// Whether they are gone afterwards.
        pub remove: bool,
        /// The [`SpawnModifier`] for others.
        pub spawner: Link,
        /// The [`CollisionModifier`].
        pub parent: Link,
        /// The next collider.
        pub next: Link,
        /// The object that it is on.
        pub object: Link,
    }

    /// A rectangle that particles collide with.
    pub struct PlanarCollider {
        /// What all colliders have.
        pub collider: Collider,
        /// Its width.
        pub width: f32,
        /// Its height.
        pub height: f32,
        /// Direction of its width.
        pub x_axis: Vec3,
        /// Direction of its height.
        pub y_axis: Vec3,
    }

    /// A sphere that particles collide with.
    pub struct SphericalCollider {
        /// What all colliders have.
        pub collider: Collider,
        /// Its size.
        pub radius: f32,
    }

    /// Makes fewer and smaller particles in the distance.
    pub struct DistanceModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// Where that starts.
        pub begin: f32,
        /// Where that ends.
        pub end: f32,
        /// Factor for the number at the end.
        pub emit_scale: f32,
        /// Factor for the size at the end.
        pub size_scale: f32,
    }

    /// Lets particles go through three colors. Times are parts of their life.
    pub struct ColorModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// When they are fully visible.
        pub fade_in: f32,
        /// When they start to fade out.
        pub fade_out: f32,
        /// When the first color ends.
        pub first_end: f32,
        /// When the second color starts.
        pub second_start: f32,
        /// When the second color ends.
        pub second_end: f32,
        /// When the third color starts.
        pub third_start: f32,
        /// The colors.
        pub colors: [Vec4; 3],
    }

    /// Changes the size of particles.
    pub struct ScaleModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// Sizes, evenly over the life of a particle.
        pub scales: Vec<f32>,
    }

    /// Goes through the frames of a texture.
    pub struct FrameModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// The first frame, and how much that varies.
        pub start: [f32; 2],
        /// The last frame.
        pub end: f32,
        /// The first frame of a repetition, and how much that varies.
        pub loop_start: [f32; 2],
        /// How many frames there are, and how much that varies.
        pub count: [f32; 2],
    }

    /// Gives particles the speed of an object.
    pub struct InheritVelocityModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// The object.
        pub object: Link,
        /// How likely it is for each particle.
        pub chance: f32,
        /// Factor for the speed.
        pub scale: f32,
        /// How much that varies.
        pub variation: f32,
    }

    /// Moves particles that leave a box to its other side.
    pub struct RecycleModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// Middle of the box.
        pub offset: Vec3,
        /// Size of the box.
        pub size: Vec3,
        /// The object that the box is on.
        pub object: Link,
    }

    /// Lets the wind, or the speed of the parent, move particles.
    pub struct StrengthModifier {
        /// What all modifiers have.
        pub modifier: Modifier,
        /// How strong it is.
        pub strength: f32,
    }
}

/// How a particle system stores its particles.
#[derive(Clone, Debug)]
pub struct ParticleData {
    /// What there is for each particle.
    pub parts: ParticleParts,
    /// The parts of the texture for the frames: left, width, top and height.
    pub frames: Vec<Vec4>,
    /// Width as a part of the height.
    pub aspect: f32,
    /// How the shape depends on the speed.
    pub aspect_flags: u16,
    /// Width as a part of the height at the second speed.
    pub fast_aspect: f32,
    /// The two speeds.
    pub speeds: [f32; 2],
    /// Whether each particle turns at its own speed.
    pub rotation_speeds: bool,
}

impl Read for ParticleData {
    fn read(input: &mut Input) -> Result<Self> {
        let _group: u32 = input.read()?;
        Ok(Self {
            parts: input.read()?,
            frames: input.read()?,
            aspect: input.read()?,
            aspect_flags: input.read()?,
            fast_aspect: input.read()?,
            speeds: input.read()?,
            rotation_speeds: input.read()?,
        })
    }
}
