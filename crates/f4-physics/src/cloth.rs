//! Hair and clothes that hang on somebody and fall.
//!
//! A [`Fabric`] is what the file of a mesh has, and a [`Cloth`] is one that somebody wears. A step of it goes through
//! the [operators](Operator) of the fabric one after the other: some vertices follow the bones of the body, they take the
//! particles along that are sewn to it, the others fall, and triangles of the cloth move bones of their own. These give
//! the cloth its look, as meshes hang on them like on all other bones.
//!
//! [`Cloth::step`] has the order of the operators. What each of them does comes from outside, as `skin` and `solver` are
//! still empty. Lengths are in the units of the game.

pub mod fabric;
mod skin;
mod solver;

use std::sync::Arc;

use glam::{Affine3A, Mat3A, Vec3};

pub use self::fabric::{Buffer, Fabric, Operator, Rule};
use crate::{
    body::{Pose, Velocity},
    shape::Bounds,
};

/// A piece of cloth that somebody wears.
///
/// Its bones are those of the skeleton that belongs to the fabric. They are matrices here: a bone has no size, so they
/// turn and move, and that is all.
#[derive(Clone, Debug)]
pub struct Cloth {
    fabric: Arc<Fabric>,
    /// Where the particles are and which way the cloth faces there.
    pub particles: Vertices,
    /// Where the particles were a step before, from which their speed comes.
    pub previous: Vec<Vec3>,
    /// What it cannot go through, in the order of the fabric.
    pub colliders: Vec<MovingCollider>,
    /// Where the bone was that [carries](fabric::Carrier) it, when that was last passed on.
    pub carried_from: Affine3A,
    /// For each rule of the fabric. Only [volumes](Rule::Volume) use it.
    pub frames: Vec<VolumeFrame>,
    /// How many times slower than usual time passes, or 1.
    pub slowdown: f32,
    /// How long each [part](Operator::Simulate) of a step was when it fell last, in seconds.
    part: Option<f32>,
    scratch: Vec<Vertices>,
    mode: Mode,
}

/// Points of a surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vertices {
    /// Where they are.
    pub positions: Vec<Vec3>,
    /// Which way the surface faces at each.
    pub normals: Vec<Vec3>,
}

/// A [collider](fabric::Collider) at its place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MovingCollider {
    /// Its place.
    pub place: Affine3A,
    /// How it moves.
    pub velocity: Velocity,
}

/// Where a [volume](Rule::Volume) is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VolumeFrame {
    /// Its place.
    pub place: Affine3A,
    /// How it was turned when that was last looked for, which is where the next search begins.
    pub turn: Mat3A,
}

/// What a cloth does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// It falls, and hangs on what it is sewn to.
    Falling,
    /// It stays where the bones have it, which costs less time.
    Following,
}

impl Vertices {
    /// This many vertices, all at 0.
    fn new(count: usize) -> Self {
        Self { positions: vec![Vec3::ZERO; count], normals: vec![Vec3::ZERO; count] }
    }
}

impl Cloth {
    /// Puts a cloth on somebody who stands at a place. It falls.
    pub fn new(fabric: Arc<Fabric>, place: &Pose) -> Self {
        let place = matrix(place);
        let positions: Vec<_> = fabric.rest.iter().map(|&rest| place.transform_point3(rest)).collect();
        let colliders = fabric.colliders.iter().map(|collider| MovingCollider::still(place * collider.rest));
        Self {
            previous: positions.clone(),
            particles: Vertices { normals: vec![Vec3::ZERO; positions.len()], positions },
            colliders: colliders.collect(),
            carried_from: Affine3A::IDENTITY,
            frames: vec![VolumeFrame { place: Affine3A::IDENTITY, turn: Mat3A::IDENTITY }; fabric.rules.len()],
            slowdown: 1.0,
            part: None,
            scratch: fabric.scratch.iter().map(|&count| Vertices::new(count)).collect(),
            mode: Mode::Falling,
            fabric,
        }
    }

    /// What it is made of.
    pub fn fabric(&self) -> &Arc<Fabric> {
        &self.fabric
    }

    /// What it does.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Lets it do something else. Some can only fall.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = if self.fabric.following.is_some() { mode } else { Mode::Falling };
    }

    /// Whether all of its particles are somewhere. Rules that work against each other can tear it to pieces.
    pub fn is_finite(&self) -> bool {
        let Vertices { positions, normals } = &self.particles;
        [positions, &self.previous, normals].into_iter().flatten().all(|vector| vector.is_finite())
    }

    /// The box around it.
    pub fn bounds(&self) -> Bounds {
        Bounds::around(self.particles.positions.iter().copied())
    }

    /// Where operators find vertices.
    pub fn vertices(&self, buffer: Buffer) -> &Vertices {
        match buffer {
            Buffer::Particles => &self.particles,
            Buffer::Scratch(number) => &self.scratch[number],
        }
    }

    /// The same, to change them.
    pub fn vertices_mut(&mut self, buffer: Buffer) -> &mut Vertices {
        match buffer {
            Buffer::Particles => &mut self.particles,
            Buffer::Scratch(number) => &mut self.scratch[number],
        }
    }

    /// Takes it along to another place, as if it had always been there: it keeps its form and its speed.
    ///
    /// `way` leads from where somebody was to where they are, in the space of the world.
    pub fn teleport(&mut self, way: &Pose) {
        let way = matrix(way);
        for position in self.particles.positions.iter_mut().chain(&mut self.previous) {
            *position = way.transform_point3(*position);
        }
        self.carried_from = way * self.carried_from;
        for frame in &mut self.frames {
            frame.place = way * frame.place;
        }
        for MovingCollider { place, velocity } in &mut self.colliders {
            *place = way * *place;
            velocity.linear = way.transform_vector3(velocity.linear);
            velocity.angular = way.transform_vector3(velocity.angular);
        }
    }

    /// Puts what it cannot go through where the bones are, without any speed.
    pub fn place_colliders(&mut self, bones: &[Affine3A]) {
        for (moving, collider) in self.colliders.iter_mut().zip(&self.fabric.colliders) {
            if let Some((bone, offset)) = collider.bone {
                *moving = MovingCollider::still(bones[bone] * offset);
            }
        }
    }

    /// Forgets how the bone moved before that carries it.
    pub fn start_to_carry(&mut self, bones: &[Affine3A]) {
        if let Some(carrier) = self.fabric.carrier {
            self.carried_from = bones[carrier.bone];
        }
    }

    /// Lets it stand still for a step in which it follows the bones, so that the next one shows how fast these are.
    pub fn stop(&mut self, bones: &[Affine3A]) {
        self.previous.clone_from(&self.particles.positions);
        self.start_to_carry(bones);
    }

    /// Lets it fall with the speed that it had while it followed the bones, but for what comes from its
    /// [carrier](fabric::Carrier).
    pub fn let_go(&mut self, bones: &[Affine3A]) {
        if let Some(carrier) = self.fabric.carrier {
            let way = bones[carrier.bone] * self.carried_from.inverse();
            for position in &mut self.previous {
                *position = way.transform_point3(*position);
            }
        }
        self.set_mode(Mode::Falling);
    }

    /// Goes through the operators of a step in their order. `seconds` is how long the step is. `run` gets each operator,
    /// with the cloth and the bones that it may change.
    pub fn step(
        &mut self,
        bones: &mut [Affine3A],
        seconds: f32,
        mut run: impl FnMut(&Operator, &mut Self, &mut [Affine3A]),
    ) {
        let fabric = Arc::clone(&self.fabric);
        let order = match (self.mode, &fabric.following) {
            (Mode::Following, Some(following)) => following,
            _ => &fabric.falling,
        };
        let operators = || order.iter().map(|&number| &fabric.operators[number]);
        for operator in operators() {
            if let Operator::Simulate { parts, .. } = operator {
                self.change_part(seconds / (self.slowdown * *parts as f32), bones);
            }
        }
        for operator in operators() {
            run(operator, self, bones);
        }
    }

    /// Says how long the parts of this step are. Particles keep their speed, which is the way that they went in a part.
    fn change_part(&mut self, part: f32, bones: &[Affine3A]) {
        match self.part.replace(part) {
            None => self.start_to_carry(bones),
            Some(last) if last != part => {
                for (previous, position) in self.previous.iter_mut().zip(&self.particles.positions) {
                    *previous = previous.lerp(*position, 1.0 - part / last);
                }
            }
            Some(_) => {}
        }
    }
}

impl MovingCollider {
    fn still(place: Affine3A) -> Self {
        Self { place, velocity: Velocity::default() }
    }
}

/// A pose as a matrix.
pub fn matrix(pose: &Pose) -> Affine3A {
    Affine3A::from_rotation_translation(pose.rotation, pose.position)
}
