//! Places on a weapon that others need.

use f4_core::{maths::Transform, name::Name};
use f4_formats::nif::Nif;

use super::{
    connect::{PlaceName, place_of},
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
