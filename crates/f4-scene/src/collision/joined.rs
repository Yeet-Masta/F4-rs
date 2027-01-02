//! Several bodies that never move become one, as in a building that is put together from walls.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_physics::{
    Body, Bounds, Filter, Layers, Material, Motion, Pose, Shape, System, World,
    shape::{Mesh, Part, Seams, Triangle},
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

/// A solid as it is within a mesh, which only has its corners and its radius. Rays then meet round edges, and capsules lose
/// the thin block inside.
fn within_mesh(shape: &Arc<Shape>) -> Arc<Shape> {
    match &**shape {
        Shape::Convex { points, sides, radius, .. } if !sides.is_empty() => {
            Arc::new(Shape::Convex { points: points.clone(), sides: Vec::new(), corners: Vec::new(), radius: *radius })
        }
        &Shape::Capsule { ends, radius } => {
            Arc::new(Shape::Capsule { ends, radius: radius * Shape::ROUND_PART_OF_CAPSULE })
        }
        Shape::Sphere { .. } | Shape::Convex { .. } | Shape::Mesh(_) | Shape::Heights(_) | Shape::Compound(_) => {
            Arc::clone(shape)
        }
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
                self.add_seams(mesh);
                self.mesh.radius = self.mesh.radius.max(mesh.radius);
                for solid in &mesh.solids {
                    let material = self.material(solid.material, body);
                    self.mesh.solids.push(Part { place: *place * solid.place, material, ..solid.clone() });
                }
            }
            Shape::Compound(parts) => {
                for part in parts {
                    self.add(&part.shape, &(*place * part.place), part.material, body);
                }
            }
            Shape::Sphere { .. } | Shape::Capsule { .. } | Shape::Convex { .. } => {
                let material = self.material(material, body);
                self.mesh.solids.push(Part { shape: within_mesh(shape), place: *place, material });
            }
            // Ground is never a part of anything.
            Shape::Heights(_) => {}
        }
    }

    /// Adds how the triangles of a mesh lie beside each other, which the original finds out anew for the whole.
    fn add_seams(&mut self, mesh: &Mesh) {
        let own = mesh.seams.clone().unwrap_or_else(|| Seams::of(mesh));
        let all = self.mesh.seams.get_or_insert_default();
        for (all, mut own) in [(&mut all.joined, own.joined), (&mut all.interior, own.interior)] {
            own.resize(mesh.triangles.len(), false);
            all.append(&mut own);
        }
    }

    /// The place of a material of a body in the list for all, to which it is added if it is new.
    fn material(&mut self, index: u16, body: &Body) -> u16 {
        let material = body.materials.get(usize::from(index)).or(body.materials.first()).copied().unwrap_or_default();
        let filter: Filter = material.filter.unwrap_or(body.filter);
        let material = Material { filter: Some(filter), ..material };
        let place = self.materials.iter().position(|known| *known == material).unwrap_or_else(|| {
            self.materials.push(material);
            self.materials.len() - 1
        });
        // Whatever has no place in the list has the first one.
        u16::try_from(place).unwrap_or(u16::MAX)
    }
}

#[cfg(test)]
mod tests {
    use f4_physics::{
        METER, Ray, Sought,
        body::{Damping, Mass, TopSpeed},
    };
    use glam::Vec3;

    use super::*;

    /// A block with sides of two meters, somewhere.
    fn block(position: Vec3, surface: u32, layer: u8) -> Body {
        Body {
            shape: Arc::new(Shape::block(Vec3::splat(METER))),
            materials: vec![Material { surface, ..Material::default() }],
            pose: Pose { position, ..Pose::default() },
            motion: Motion::Fixed,
            mass: Mass::default(),
            shape_mass: None,
            damping: Damping::default(),
            top_speed: TopSpeed::default(),
            filter: Filter { layer, ..Filter::default() },
            is_trigger: false,
            reports_hits: false,
            starts_held: false,
        }
    }

    #[test]
    fn pieces_stay_where_they_were_with_their_materials() {
        let all = [block(Vec3::ZERO, 11, 1), block(Vec3::X * 10.0 * METER, 22, 2), block(Vec3::ZERO, 11, 1)];
        let whole = joined(&all).expect("there are solids");
        // From -1 m to 11 m.
        assert!(whole.pose.position.abs_diff_eq(Vec3::X * 5.0 * METER, 1e-3), "{:?}", whole.pose);
        assert_eq!(whole.materials.len(), 2);
        assert_eq!(whole.materials[1].filter, Some(all[1].filter));

        let mut world = World::new(Layers { collides: [u64::MAX; 64], triggers: 0 });
        world.add(&System { bodies: vec![whole], joints: Vec::new() }, &Transform::IDENTITY);
        let down = |x: f32| {
            let [from, to] = [9.0, -9.0].map(|z| Vec3::new(x, 0.0, z) * METER);
            world.ray(&Ray { from, to, sought: Sought::default() })
        };
        let surface = |x: f32| down(x).map(|hit| hit.surface);
        assert_eq!([0.5, 5.0, 10.5].map(surface), [Some(11), None, Some(22)]);
        let top = down(10.5).expect("the second one is there").point.z;
        assert!((top - METER).abs() < 0.1, "{top}");
    }

    #[test]
    fn capsules_lose_the_block_inside_once() {
        let radius = |body: &Body| {
            let Shape::Mesh(mesh) = &*body.shape else { panic!("{body:?} is no mesh") };
            let Shape::Capsule { radius, .. } = *mesh.solids[0].shape else { panic!("{mesh:?} has no capsule") };
            radius
        };
        let shape = Shape::Capsule { ends: [Vec3::ZERO, Vec3::X * 300.0], radius: 100.0 };
        let once = joined(&[Body { shape: Arc::new(shape), ..block(Vec3::ZERO, 0, 0) }]).expect("there is a capsule");
        let twice = joined(std::slice::from_ref(&once)).expect("there is a capsule");
        assert_eq!([radius(&once), radius(&twice)], [99.0; 2]);
    }

    #[test]
    fn triangles_keep_how_they_lie_beside_each_other() {
        let corner = |x: f32, y: f32| Vec3::new(x, y, 0.0) * METER;
        let square = |seams| {
            let points = vec![corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)];
            let triangles = [[0, 1, 2], [0, 2, 3]].map(|corners| Triangle { corners, material: 0 }).to_vec();
            let shape = Shape::Mesh(Mesh { points, triangles, seams, ..Mesh::default() });
            Body { shape: Arc::new(shape), ..block(Vec3::ZERO, 0, 0) }
        };
        let known = Seams { joined: vec![false; 2], interior: vec![false, true] };
        // Nothing is said about the first one, whose triangles are on one plane.
        let whole = joined(&[square(None), block(Vec3::ZERO, 0, 0), square(Some(known))]).expect("there are triangles");
        let Shape::Mesh(Mesh { seams, .. }) = &*whole.shape else { panic!("{whole:?} is no mesh") };
        let wanted = Seams { joined: vec![true, false, false, false], interior: vec![false, false, false, true] };
        assert_eq!(seams.as_ref(), Some(&wanted));
    }

    #[test]
    fn nothing_is_made_of_nothing() {
        assert_eq!(joined(&[]), None);
        let ground = Body { shape: Arc::new(Shape::Heights(Default::default())), ..block(Vec3::ZERO, 0, 0) };
        assert_eq!(joined(&[ground]), None);
    }
}
