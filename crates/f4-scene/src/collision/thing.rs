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
    use f4_core::name::Name;
    use f4_formats::nif::object::{HavokSystem, IntegerData, Node, Object, Placed};

    use super::*;

    #[test]
    fn meshes_without_the_flag_have_no_bodies() {
        let object = Object { name: Name::new(""), extra_data: Vec::new(), controller: Link::default() };
        let collision = Link(Some(1));
        let placed = Placed { object, flags: 0, transform: Transform::IDENTITY, collision };
        let collision = Collision { target: Link::default(), flags: 0, system: Link(Some(2)), body: 0 };
        let flags = |value| Block::BSXFlags(Box::new(IntegerData { name: Name::new(""), value }));
        // No system can be read from nothing, so it is an error to look at it.
        let mut mesh = Nif {
            blocks: vec![
                Block::NiNode(Box::new(Node { placed, children: Vec::new() })),
                Block::BhkNPCollisionObject(Box::new(collision)),
                Block::BhkPhysicsSystem(Box::new(HavokSystem { data: Vec::new() })),
                flags(1),
            ],
            roots: vec![Link(Some(0))],
        };
        assert_eq!(of_mesh(&mesh).unwrap(), System::default());
        mesh.blocks[3] = flags(2);
        assert!(of_mesh(&mesh).is_err());
    }
}
