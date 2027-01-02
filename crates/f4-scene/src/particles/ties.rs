//! Where emitters, forces and colliders are, which are tied to objects of a mesh that can move.

use f4_core::maths::Transform;
use f4_formats::nif::{Link, Nif, particles::PlanarCollider};
use glam::{Mat3, Vec3};

use super::{
    Cloud,
    change::{Axis, Change},
    collide::Shape,
    emit::Source,
};
use crate::mesh::places;

/// Where all objects of a mesh are.
#[derive(Clone, Debug)]
pub struct Places {
    /// The place of each block in the world, if it has one.
    world: Vec<Option<Transform>>,
    /// How each is turned in the object that it is in.
    turns: Vec<Mat3>,
}

impl Places {
    /// For a mesh that is at a place in the world. What moves in it is where the mesh has it: see
    /// [`Change::place`](crate::moving::Change::place).
    pub fn new(mesh: &Nif, place: &Transform) -> Self {
        let turn = |block: &f4_formats::nif::Block| block.placed().map_or(Mat3::IDENTITY, |it| it.transform.rotation);
        Self { world: places(mesh, place), turns: mesh.blocks.iter().map(turn).collect() }
    }

    /// Puts a block somewhere else in the world, such as a bone that an animation moves. What is in it stays.
    pub fn set(&mut self, block: usize, place: Transform) {
        if let Some(world) = self.world.get_mut(block) {
            *world = Some(place);
        }
    }

    /// Where a block is in the world.
    pub fn get(&self, block: usize) -> Option<Transform> {
        *self.world.get(block)?
    }
}

/// What the space of some particles is among the places of a mesh.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    /// Where everything is.
    pub places: &'a Places,
    /// From the world to the space of the particles.
    pub to_particles: Transform,
}

impl<'a> Frame<'a> {
    /// The frame of a system, and where its space is. Particles that stay where they are when the system moves are in the
    /// space of the world, but as large as the system.
    pub fn of(system: usize, world_space: bool, places: &'a Places) -> Option<(Self, Transform)> {
        let mut space = places.get(system)?;
        if world_space {
            space = Transform { scale: space.scale, ..Transform::IDENTITY };
        }
        Some((Self { places, to_particles: space.inverse() }, space))
    }

    /// Where an object is in the space of the particles.
    pub fn place(&self, object: Link) -> Option<Transform> {
        Some(self.to_particles * self.places.get(object.0?)?)
    }
}

/// What a change goes by.
#[derive(Clone, Debug)]
pub enum Tie {
    /// A direction of an object.
    Axis {
        /// The object.
        object: Link,
        /// The direction in its space.
        direction: Vec3,
        /// Whether the direction is only turned with the object itself, and not with what it is in.
        world_aligned: bool,
    },
    /// The objects that particles bounce off, in their order.
    Colliders(Vec<(Link, Form)>),
    /// An object whose speed counts. Nothing if it is not in the mesh.
    Speed(Link),
    /// A box of an object, with the lowest corner in the space of the object.
    Box {
        /// The object.
        object: Link,
        /// The corner.
        corner: Vec3,
    },
}

/// The form of something that particles bounce off, in the space of its object.
#[derive(Clone, Debug)]
pub enum Form {
    /// A rectangle.
    Rectangle(PlanarCollider),
    /// A sphere of this size.
    Sphere(f32),
}

impl Tie {
    /// The direction and where it is in the space of the particles, if it is one and its object is there.
    pub fn axis(&self, frame: &Frame<'_>) -> Option<Axis> {
        let &Self::Axis { object, direction, world_aligned } = self else { return None };
        let place = frame.place(object)?;
        let rotation = if world_aligned { *frame.places.turns.get(object.0?)? } else { place.rotation };
        Some(Axis { origin: place.translation, direction: (rotation * direction).normalize_or_zero() })
    }

    /// Where the corner of a box is in the world, as the original takes the places of particles for those in the world.
    pub fn corner(&self, frame: &Frame<'_>) -> Option<Transform> {
        let &Self::Box { object, corner } = self else { return None };
        let place = frame.places.get(object.0?)?;
        Some(Transform { translation: place.translation + place.rotation * corner, ..place })
    }

    /// Puts a change where its object is now.
    fn renew(&self, change: &mut Change, frame: &Frame<'_>) {
        match change {
            Change::Gravity { axis, .. } | Change::Drag { axis, .. } | Change::Bomb { axis, .. } => {
                *axis = self.axis(frame).unwrap_or(*axis);
            }
            Change::Collide(colliders) => {
                if let Self::Colliders(forms) = self {
                    for (collider, (object, form)) in colliders.iter_mut().zip(forms) {
                        collider.shape = form.shape(*object, frame);
                    }
                }
            }
            Change::Recycle { corner, .. } => *corner = self.corner(frame).unwrap_or(*corner),
            Change::Inherit(speed) => speed.place = self.speed_place(frame).unwrap_or(speed.place),
            Change::Carry(speed) => speed.place = self.speed_place(frame).unwrap_or(speed.place),
            Change::Rest
            | Change::Age
            | Change::Move
            | Change::Color(_)
            | Change::Scale(_)
            | Change::Frames(_)
            | Change::Turn { .. }
            | Change::Wind(_)
            | Change::Distance { .. } => {}
        }
    }

    /// Where the object is whose speed counts, in the world.
    pub fn speed_place(&self, frame: &Frame<'_>) -> Option<Vec3> {
        let Self::Speed(object) = self else { return None };
        Some(frame.places.get(object.0?)?.translation)
    }
}

impl Form {
    /// Its shape in the space of the particles.
    pub fn shape(&self, object: Link, frame: &Frame<'_>) -> Shape {
        let place = frame.place(object).unwrap_or_default();
        match self {
            Self::Sphere(radius) => Shape::Sphere { center: place.translation, radius: radius * place.scale },
            Self::Rectangle(plane) => {
                let side = |axis: Vec3, length: f32| {
                    let half = length * place.scale * 0.5;
                    (place.rotation * axis, half * half)
                };
                let normal = place.rotation * plane.x_axis.cross(plane.y_axis);
                Shape::Rectangle {
                    center: place.translation,
                    normal: normal.normalize_or_zero(),
                    sides: [side(plane.x_axis, plane.width), side(plane.y_axis, plane.height)],
                }
            }
        }
    }
}

impl Cloud {
    /// Takes the places that everything has now.
    pub fn renew(&mut self, places: &Places) {
        let Some((frame, space)) = Frame::of(self.block, self.world_space, places) else { return };
        self.place = space;
        for origin in &mut self.origins {
            if let Some(place) = frame.place(origin.object) {
                origin.place = place;
            }
            match &mut origin.source {
                Source::Surface(surface) => {
                    for ((place, _), object) in surface.shapes.iter_mut().zip(&origin.shapes) {
                        *place = frame.place(*object).unwrap_or(*place);
                    }
                }
                Source::Body(surface) => surface.to_particles = frame.to_particles,
                Source::Box(_) | Source::Sphere { .. } | Source::Cylinder { .. } => {}
            }
        }
        for step in &mut self.steps {
            if let Some(tie) = &step.tie {
                tie.renew(&mut step.change, &frame);
            }
        }
    }
}
