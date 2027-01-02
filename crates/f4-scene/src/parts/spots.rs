//! Places on a weapon that others need.

use std::mem;

use f4_core::{maths::Transform, name::Name};
use f4_formats::nif::{
    Block, Link, Nif,
    object::{Node, Object, Placed},
};

use super::{
    connect::{PlaceName, numbered, place_of},
    tree::Tree,
};
use crate::mesh::{extra, places};

/// The node from which projectiles fly, on a weapon with all its parts. Its flash is there too.
///
/// Whoever hits, and does not shoot, starts from the weapon itself.
pub fn muzzle(mesh: &Nif) -> Option<usize> {
    const NAMES: [&str; 2] = ["ProjectileNode", "##ProjectileNode"];
    let root = mesh.roots.first()?.0?;
    NAMES.iter().find_map(|name| extra::find(mesh, root, Name::new(name)))
}

/// Where empty casings leave a weapon, seen from the weapon. They fly along the third axis.
pub fn casing_exit(mesh: &Nif) -> Option<Transform> {
    const EXIT: &str = "P-Casing";
    let (tree, root) = Tree::new(mesh.clone())?;
    let point = extra::below(mesh, root).into_iter().find_map(|object| {
        let point = tree.points(object)?.points.iter().find(|point| point.name.0.eq_ignore_ascii_case(EXIT))?;
        Some((tree.node_of(&point.parent, object, None, None), point))
    });
    let (node, point) = point?;
    let node = places(mesh, &Transform::IDENTITY)[node]?;
    let exit = node * place_of(point);
    Some(Transform { translation: node.rotation * point.translation + node.translation, ..exit })
}

/// Where a hand holds a weapon, seen from the weapon. `hand` is the name of the place for it on the grip.
///
/// The place is on the first thing below the front grip, or else below the grip.
pub fn grip(mesh: &Nif, hand: &str) -> Option<Transform> {
    const GRIPS: [&str; 2] = ["P-Foregrip", "P-Grip"];
    let (tree, root) = Tree::new(mesh.clone())?;
    GRIPS.iter().find_map(|grip| {
        let grip = tree.find(root, Name::new(grip))?;
        let held = tree.node(grip)?.children.first()?.0?;
        let point = tree.point(held, PlaceName::new(hand))?;
        Some(places(mesh, &Transform::IDENTITY)[held]? * place_of(point))
    })
}

/// The node where a mesh has room for something, such as `P-AttachLight` for the light of a lamp. If the mesh only names
/// the place, it gets a new node there. Nothing if the root has no such place.
///
/// `number` is that of the place, if there are several of the same kind.
pub fn node_at(mesh: &mut Nif, place: &str, number: Option<u8>) -> Option<usize> {
    let number = number.map(|number| number.to_string());
    let (mut tree, root) = Tree::new(mem::replace(mesh, Nif { blocks: Vec::new(), roots: Vec::new() }))?;
    let node = tree.node_at(root, place, number.as_deref());
    *mesh = tree.mesh;
    node
}

impl Tree {
    fn node_at(&mut self, root: usize, place: &str, number: Option<&str>) -> Option<usize> {
        let PlaceName { kind, number: own } = PlaceName::new(place);
        let point = self.point(root, PlaceName { kind, number: number.unwrap_or(own) })?.clone();
        let name = &*point.name.0;
        let known = Name::new(&numbered(name, number).unwrap_or_else(|| name.to_owned()));
        if let Some(node) = self.find(root, known).filter(|&found| self.node(found).is_some()) {
            return Some(node);
        }
        let object = Object { name: Name::new(name), extra_data: Vec::new(), controller: Link(None) };
        let place = place_of(&point);
        let transform = Transform { scale: place.scale.abs(), ..place };
        let placed = Placed { object, flags: 0, transform, collision: Link(None) };
        let node = self.add(Block::NiNode(Box::new(Node { placed, children: Vec::new() })));
        let parent = self.node_of(&point.parent, root, number, None);
        self.attach(parent, node);
        Some(node)
    }
}
