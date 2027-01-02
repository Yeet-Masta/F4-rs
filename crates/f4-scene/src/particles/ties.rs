//! Where emitters, forces and colliders are, which are tied to objects of a mesh that can move.

use f4_core::maths::Transform;
use f4_formats::nif::{Block, Link, Nif, particles::PlanarCollider};
use f4_render::View;
use glam::{Mat3, Vec3};

use super::{
    Cloud,
    change::{Axis, Change},
    collide::Shape,
    emit::Source,
};
use crate::facing::Facing;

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
    /// [`Change::place`](crate::moving::Change::place). Nothing turns to the camera.
    pub fn new(mesh: &Nif, place: &Transform) -> Self {
        Self::with_turns(mesh, place, |_, place| place)
    }

    /// As [`Self::new`], but what turns to the camera does, with everything in it. Many flames and blasts need that.
    pub fn seen_from(camera: &View, mesh: &Nif, place: &Transform) -> Self {
        Self::with_turns(mesh, place, |block, place| match block {
            Block::NiBillboardNode(node) => match Facing::new(node.mode) {
                Some(facing) => Transform { rotation: facing.turn(&place, camera), ..place },
                None => place,
            },
            _ => place,
        })
    }

    fn with_turns(mesh: &Nif, place: &Transform, turn: impl Fn(&Block, Transform) -> Transform) -> Self {
        let mut world = vec![None; mesh.blocks.len()];
        let mut left: Vec<_> = mesh.roots.iter().map(|&root| (root, *place)).collect();
        while let Some((link, parent)) = left.pop() {
            let (Some(number), Some(block)) = (link.0, mesh.get(link)) else { continue };
            let Some(placed) = block.placed() else { continue };
            let place = turn(block, parent * placed.transform);
            // Nodes in each other must not stop the program.
            if world[number].replace(place).is_none() {
                left.extend(block.node().iter().flat_map(|node| &node.children).map(|&child| (child, place)));
            }
        }
        let own_turn = |block: &Block| block.placed().map_or(Mat3::IDENTITY, |placed| placed.transform.rotation);
        Self { world, turns: mesh.blocks.iter().map(own_turn).collect() }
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

#[cfg(test)]
mod tests {
    use f4_core::{maths::Frustum, name::Name};
    use f4_formats::nif::object::{BillboardNode, Node, Object, Placed};

    use super::*;

    fn node(translation: Vec3, children: &[usize]) -> Node {
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) };
        let transform = Transform { translation, ..Transform::IDENTITY };
        let placed = Placed { object, flags: 0, transform, collision: Link(None) };
        Node { placed, children: children.iter().map(|&child| Link(Some(child))).collect() }
    }

    #[test]
    fn what_is_in_something_that_turns_goes_along() {
        /// Against where the camera looks, with the camera's upper side.
        const WITH_CAMERA: u16 = 2;
        let blocks = vec![
            Block::NiBillboardNode(Box::new(BillboardNode { node: node(Vec3::X * 100.0, &[1]), mode: WITH_CAMERA })),
            Block::NiNode(Box::new(node(Vec3::Z * 10.0, &[]))),
        ];
        let mesh = Nif { blocks, roots: vec![Link(Some(0))] };
        // It looks along x, so that what turns to it looks back.
        let frustum =
            Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 100.0, orthographic: false };
        let camera = View::new(&Transform::IDENTITY, &frustum);
        let child = |places: Places| places.get(1).map(|place| place.translation);
        assert_eq!(child(Places::new(&mesh, &Transform::IDENTITY)), Some(Vec3::new(100.0, 0.0, 10.0)));
        assert_eq!(child(Places::seen_from(&camera, &mesh, &Transform::IDENTITY)), Some(Vec3::new(90.0, 0.0, 0.0)));
    }
}
