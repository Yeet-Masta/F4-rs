//! The bodies of a mesh, each where the mesh has it.

use std::collections::{HashMap, hash_map::Entry};

use f4_core::maths::Transform;
use f4_formats::{
    Result,
    nif::{Block, Link, Nif, object::Collision},
};
use f4_physics::{Body, Joint, Pose, System};
use glam::Quat;

use super::system;

/// The bodies of a mesh with their joints, in the space of the mesh. There are none if the mesh says that it has none.
///
/// What a mesh is made of names the bodies that it collides with. Those that nothing names are left out.
///
/// # Errors
///
/// If the data of the physics engine in the mesh is broken.
pub fn of_mesh(mesh: &Nif) -> Result<System> {
    /// Bit of `BSXFlags`.
    const COLLIDES: u32 = 2;
    let collides = mesh.blocks.iter().any(|block| match block {
        Block::BSXFlags(flags) => flags.value & COLLIDES != 0,
        _ => false,
    });
    let mut found = Found::default();
    if collides {
        for &root in &mesh.roots {
            found.visit(mesh, root, &Transform::IDENTITY)?;
        }
    }
    Ok(found.join())
}

/// What was found in a mesh.
#[derive(Default)]
struct Found {
    /// The systems of the mesh by the places of their blocks.
    systems: HashMap<usize, System>,
    bodies: Vec<Body>,
    /// Where which body of which system is among these.
    places: HashMap<(usize, usize), usize>,
}

impl Found {
    /// Adds the bodies of something, and then those of what is below it.
    fn visit(&mut self, mesh: &Nif, link: Link, above: &Transform) -> Result<()> {
        let Some(block) = mesh.get(link) else { return Ok(()) };
        let Some(placed) = block.placed() else { return Ok(()) };
        let place = *above * placed.transform;
        if let Some(Block::BhkNPCollisionObject(collision)) = mesh.get(placed.collision) {
            self.add(mesh, collision, &place)?;
        }
        block.node().iter().flat_map(|node| &node.children).try_for_each(|&child| self.visit(mesh, child, &place))
    }

    fn add(&mut self, mesh: &Nif, collision: &Collision, place: &Transform) -> Result<()> {
        let Some(number) = collision.system.0 else { return Ok(()) };
        let data = match mesh.get(collision.system) {
            Some(Block::BhkPhysicsSystem(found) | Block::BhkRagdollSystem(found)) => &found.data,
            _ => return Ok(()),
        };
        let system = match self.systems.entry(number) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(system(data)?),
        };
        let index = collision.body as usize;
        let Some(body) = system.bodies.get(index).cloned() else { return Ok(()) };
        // The place that the file has for a body does not count: it is where the thing is that names it. Shapes already have
        // the size that the thing has in the mesh.
        let pose = Pose { position: place.translation, rotation: Quat::from_mat3(&place.rotation) };
        self.places.insert((number, index), self.bodies.len());
        self.bodies.push(Body { pose, ..body });
        Ok(())
    }

    /// All of it as one system, with the joints between bodies that are there.
    fn join(self) -> System {
        let Self { mut systems, bodies, places } = self;
        let mut joints = Vec::new();
        let mut numbers: Vec<_> = systems.keys().copied().collect();
        numbers.sort_unstable();
        for (number, system) in numbers.into_iter().filter_map(|number| Some((number, systems.remove(&number)?))) {
            let place = |body: usize| places.get(&(number, body)).copied();
            joints.extend(system.joints.into_iter().filter_map(|joint| {
                let (first, second) = joint.bodies;
                let second = match second {
                    Some(second) => Some(place(second)?),
                    None => None,
                };
                Some(Joint { bodies: (place(first)?, second), ..joint })
            }));
        }
        System { bodies, joints }
    }
}

#[cfg(test)]
mod tests {
    use std::{f32::consts::FRAC_PI_2, sync::Arc};

    use f4_core::name::Name;
    use f4_formats::nif::object::{HavokSystem, IntegerData, Node, Object, Placed};
    use f4_physics::{
        Filter, Motion, Shape,
        body::{Damping, Mass, TopSpeed},
    };
    use glam::{Mat3, Vec3};

    use super::*;

    fn node(transform: Transform, collision: Link, children: Vec<Link>) -> Block {
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link::default() };
        Block::NiNode(Box::new(Node { placed: Placed { object, flags: 0, transform, collision }, children }))
    }

    /// Names the first body of a system.
    fn collision(system: usize) -> Block {
        let system = Link(Some(system));
        Block::BhkNPCollisionObject(Box::new(Collision { target: Link::default(), flags: 0, system, body: 0 }))
    }

    /// A system that cannot be read.
    fn broken() -> Block {
        Block::BhkPhysicsSystem(Box::new(HavokSystem { data: Vec::new() }))
    }

    #[test]
    fn meshes_without_the_flag_have_no_bodies() {
        let flags = |value| Block::BSXFlags(Box::new(IntegerData { name: Name::new(""), value }));
        // No system can be read from nothing, so it is an error to look at it.
        let mut mesh = Nif {
            blocks: vec![node(Transform::IDENTITY, Link(Some(1)), Vec::new()), collision(2), broken(), flags(1)],
            roots: vec![Link(Some(0))],
        };
        assert_eq!(of_mesh(&mesh).unwrap(), System::default());
        mesh.blocks[3] = flags(2);
        assert!(of_mesh(&mesh).is_err());
    }

    #[test]
    fn bodies_are_where_all_nodes_above_them_put_them() {
        // The outer one turns what is east to the north.
        let rotation = Mat3::from_rotation_z(FRAC_PI_2);
        let outer = Transform { rotation, translation: Vec3::new(100.0, 0.0, 0.0), scale: 2.0 };
        let inner = Transform { translation: Vec3::new(10.0, 0.0, 5.0), ..Transform::IDENTITY };
        let mesh = Nif {
            blocks: vec![
                node(outer, Link::default(), vec![Link(Some(1))]),
                node(inner, Link(Some(2)), Vec::new()),
                collision(3),
                broken(),
            ],
            roots: vec![Link(Some(0))],
        };
        let body = Body {
            shape: Arc::new(Shape::Sphere { center: Vec3::ZERO, radius: 1.0 }),
            materials: Vec::new(),
            // Where the file has it, which does not count.
            pose: Pose { position: Vec3::splat(7000.0), rotation: Quat::from_rotation_x(1.0) },
            motion: Motion::Fixed,
            mass: Mass::default(),
            shape_mass: None,
            damping: Damping::default(),
            top_speed: TopSpeed::default(),
            filter: Filter::default(),
            is_trigger: false,
            reports_hits: false,
            starts_held: false,
        };
        let system = System { bodies: vec![body], joints: Vec::new() };
        let mut found = Found { systems: HashMap::from([(3, system)]), ..Found::default() };
        found.visit(&mesh, mesh.roots[0], &Transform::IDENTITY).unwrap();

        let [body] = &found.join().bodies[..] else { panic!("there is one body") };
        assert!(body.pose.position.abs_diff_eq(Vec3::new(100.0, 20.0, 10.0), 1e-4), "{:?}", body.pose);
        assert!((body.pose.rotation * Vec3::X).abs_diff_eq(Vec3::Y, 1e-5), "{:?}", body.pose);
    }
}
