//! Several bodies that never move become one, as in a building that is put together from walls.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_physics::{
    Body, Bounds, Filter, Layers, Material, Motion, Pose, Shape, System, World,
    shape::{Mesh, Part, Triangle},
};
use glam::{Mat3, Quat};

/// Makes one body of several, which has all their triangles and solid pieces, or nothing if they have none.
///
/// It is in the middle of all of them and not turned. Each piece keeps its material and what it collides with, and
/// everything else is as in the first body.
pub fn joined(bodies: &[Body]) -> Option<Body> {
    let first = bodies.first()?;
    let mut pieces = Pieces::default();
    for body in bodies {
        let Pose { position, rotation } = body.pose;
        let place = Transform { rotation: Mat3::from_quat(rotation), translation: position, scale: 1.0 };
        pieces.add(&body.shape, &place, 0, body);
    }
    let Pieces { mut mesh, materials } = pieces;
    if mesh.triangles.is_empty() && mesh.solids.is_empty() {
        return None;
    }
    let middle = bounds(bodies).center();
    mesh.points.iter_mut().for_each(|point| *point -= middle);
    mesh.solids.iter_mut().for_each(|solid| solid.place.translation -= middle);
    Some(Body {
        shape: Arc::new(Shape::Mesh(mesh)),
        materials,
        pose: Pose { position: middle, rotation: Quat::IDENTITY },
        motion: Motion::Fixed,
        shape_mass: None,
        ..first.clone()
    })
}

/// The box around all bodies.
fn bounds(bodies: &[Body]) -> Bounds {
    let mut world = World::new(Layers { collides: [0; 64], triggers: 0 });
    let all = world.add(&System { bodies: bodies.to_vec(), joints: Vec::new() }, &Transform::IDENTITY);
    world.bodies(all).iter().filter_map(|&body| world.bounds(body)).fold(Bounds::EMPTY, Bounds::with)
}

/// A solid as it is within a mesh, which only has the corners of it. Rays then meet round edges.
fn without_sides(shape: &Arc<Shape>) -> Arc<Shape> {
    match &**shape {
        Shape::Convex { points, sides, radius } if !sides.is_empty() => {
            Arc::new(Shape::Convex { points: points.clone(), sides: Vec::new(), radius: *radius })
        }
        _ => Arc::clone(shape),
    }
}

/// What was found so far.
#[derive(Debug, Default)]
struct Pieces {
    mesh: Mesh,
    materials: Vec<Material>,
}

impl Pieces {
    /// Adds a shape of a body at a place. `material` is the place of its material in the body's list, if its pieces have
    /// none of their own.
    fn add(&mut self, shape: &Arc<Shape>, place: &Transform, material: u16, body: &Body) {
        match &**shape {
            Shape::Mesh(mesh) => {
                let first = self.mesh.points.len() as u32;
                self.mesh.points.extend(mesh.points.iter().map(|&point| place.point(point)));
                for Triangle { corners, material } in &mesh.triangles {
                    let material = self.material(*material, body);
                    self.mesh.triangles.push(Triangle { corners: corners.map(|corner| corner + first), material });
                }
                self.mesh.radius = self.mesh.radius.max(mesh.radius);
                self.add_parts(&mesh.solids, place, body);
            }
            Shape::Compound(parts) => self.add_parts(parts, place, body),
            Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Convex { .. } => {
                let material = self.material(material, body);
                self.mesh.solids.push(Part { shape: without_sides(shape), place: *place, material });
            }
            // Ground is never a part of anything.
            Shape::Heights(_) => {}
        }
    }

    fn add_parts(&mut self, parts: &[Part], place: &Transform, body: &Body) {
        for part in parts {
            self.add(&part.shape, &(*place * part.place), part.material, body);
        }
    }

    /// The place of a material of a body in the list for all, to which it is added if it is new.
    fn material(&mut self, index: u16, body: &Body) -> u16 {
        let material = body.materials.get(usize::from(index)).or(body.materials.first()).copied().unwrap_or_default();
        let filter: Filter = material.filter.unwrap_or(body.filter);
        let material = Material { filter: Some(filter), ..material };
        let known = self.materials.iter().position(|known| *known == material);
        known.unwrap_or_else(|| {
            self.materials.push(material);
            self.materials.len() - 1
        }) as u16
    }
}
