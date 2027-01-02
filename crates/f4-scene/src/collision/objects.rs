//! Which objects of a mesh have bodies.

use std::{collections::HashMap, sync::Arc};

use f4_formats::{
    Error, Result,
    nif::{Block, Link, Nif, object::Collision},
};
use f4_world::body::{Blueprint, Node, Tie, TieFlags};

/// Reads the objects of a mesh that have a place, and the bodies that they are tied to.
///
/// Only what hangs on the first root counts, as that is all that the game shows of a mesh.
///
/// # Errors
///
/// If a body does not exist, its data is broken, or an object hangs on itself.
pub fn blueprint(mesh: &Nif) -> Result<Blueprint> {
    let mut blueprint = Blueprint::default();
    let mut systems = HashMap::new();
    let mut is_seen = vec![false; mesh.blocks.len()];
    let mut left: Vec<(Link, Option<usize>)> = mesh.roots.first().map(|&root| (root, None)).into_iter().collect();
    while let Some((link, parent)) = left.pop() {
        let Some((block, found)) = link.0.and_then(|index| Some((index, mesh.blocks.get(index)?))) else { continue };
        let Some(placed) = found.placed() else { continue };
        if std::mem::replace(&mut is_seen[block], true) {
            return Err(invalid(block, "an object hangs on two others, or on itself"));
        }
        let tie = match mesh.get(placed.collision) {
            Some(Block::BhkNPCollisionObject(collision)) => tie(mesh, collision, &mut blueprint, &mut systems)?,
            _ => None,
        };
        let index = blueprint.nodes.len();
        blueprint.nodes.push(Node { name: placed.object.name, block, parent, place: placed.transform, tie });
        let children = found.node().map_or(&[][..], |node| &node.children);
        // The last one is taken first, so that they come in their order.
        left.extend(children.iter().rev().map(|&child| (child, Some(index))));
    }
    Ok(blueprint)
}

/// The body that an object is tied to, whose system is read if it is a new one.
fn tie(
    mesh: &Nif,
    collision: &Collision,
    blueprint: &mut Blueprint,
    known: &mut HashMap<usize, usize>,
) -> Result<Option<Tie>> {
    let Some(block) = collision.system.0 else { return Ok(None) };
    let Some(Block::BhkPhysicsSystem(data) | Block::BhkRagdollSystem(data)) = mesh.get(collision.system) else {
        return Err(invalid(block, "these are no bodies"));
    };
    let system = match known.get(&block) {
        Some(&system) => system,
        None => {
            blueprint.systems.push(Arc::new(super::system(&data.data)?));
            known.insert(block, blueprint.systems.len() - 1);
            blueprint.systems.len() - 1
        }
    };
    let body = collision.body as usize;
    if body >= blueprint.systems[system].bodies.len() {
        return Err(invalid(block, "there is no such body"));
    }
    Ok(Some(Tie { system, body, flags: TieFlags::from_bits_retain(collision.flags) }))
}

fn invalid(block: usize, problem: &str) -> Error {
    Error::Invalid { position: block, problem: format!("block {block}: {problem}") }
}

#[cfg(test)]
mod tests {
    use f4_core::{maths::Transform, name::Name};
    use f4_formats::nif::object;

    use super::*;

    fn node(name: &str, children: &[usize], collision: Option<usize>) -> Block {
        let object = object::Object { name: Name::new(name), extra_data: Vec::new(), controller: Link(None) };
        Block::NiNode(Box::new(object::Node {
            placed: object::Placed { object, flags: 0, transform: Transform::IDENTITY, collision: Link(collision) },
            children: children.iter().map(|&child| Link(Some(child))).collect(),
        }))
    }

    fn mesh(blocks: Vec<Block>) -> Nif {
        Nif { blocks, roots: vec![Link(Some(0))] }
    }

    #[test]
    fn objects_come_directly_before_what_is_below_them() {
        let blocks = [("Root", &[1, 3][..]), ("Arm", &[2]), ("Hand", &[]), ("Hat", &[]), ("Nowhere", &[])];
        let blocks = blocks.map(|(name, children)| node(name, children, None)).to_vec();
        let found = blueprint(&mesh(blocks)).unwrap();
        let found: Vec<_> = found.nodes.iter().map(|node| (node.name.to_string(), node.parent)).collect();
        let expected = [("Root", None), ("Arm", Some(0)), ("Hand", Some(1)), ("Hat", Some(0))];
        assert_eq!(found, expected.map(|(name, parent)| (name.to_owned(), parent)));
    }

    #[test]
    fn broken_meshes_are_refused() {
        assert!(blueprint(&mesh(vec![node("Root", &[1], None), node("Snake", &[0], None)])).is_err());
        let tie = Block::BhkNPCollisionObject(Box::new(Collision {
            target: Link(Some(0)),
            flags: 0x80,
            system: Link(Some(0)),
            body: 0,
        }));
        assert!(blueprint(&mesh(vec![node("Root", &[], Some(1)), tie])).is_err(), "a node has no bodies");
    }
}
