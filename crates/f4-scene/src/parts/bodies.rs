//! Which bodies of a thing with parts move as one.

use f4_formats::nif::{Block, Nif};
use f4_physics::Motion;
use f4_world::body::{Blueprint, Node, Tie};

/// Bodies of parts that are joined to another body of the same thing, so that all of them move as one.
///
/// The numbers are those of [`Blueprint::nodes`]. [`f4_world::body::hold::attach`] joins them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    /// The object whose body the others are joined to.
    pub to: usize,
    /// The objects with the others, each after the one that it hangs on.
    pub parts: Vec<usize>,
}

/// What has to be joined when a thing with parts comes into the world, from the [blueprint](crate::collision::blueprint)
/// of its whole mesh.
///
/// Nothing is, if no part has a body of its own.
pub fn joined_bodies(mesh: &Nif, blueprint: &Blueprint) -> Vec<Joined> {
    let nodes = &blueprint.nodes;
    if !has_part_with_body(mesh, blueprint) {
        return Vec::new();
    }
    let tied: Vec<usize> = (0..nodes.len()).filter(|&node| nodes[node].tie.is_some()).collect();
    let Some((&first, others)) = tied.split_first() else { return Vec::new() };
    let is_free = |node: &usize| nodes[*node].tie.is_some_and(|tie| !hangs(blueprint, tie));
    // Each with the body above it, or with the first one.
    let pairs: Vec<(usize, usize)> = others
        .iter()
        .copied()
        .filter(is_free)
        .map(|node| (above(nodes, node).find(|&above| nodes[above].tie.is_some()).unwrap_or(first), node))
        .collect();
    let moves = |node: usize| {
        let body = nodes[node].tie.and_then(|tie| blueprint.systems.get(tie.system)?.bodies.get(tie.body));
        body.is_some_and(|body| body.motion != Motion::Fixed)
    };
    let mut joined: Vec<Joined> = Vec::new();
    for &(mut to, _) in &pairs {
        while let Some(&(above, _)) = pairs.iter().find(|&&(_, node)| node == to) {
            to = above;
        }
        if moves(to) && joined.iter().all(|group| group.to != to) {
            joined.push(Joined { to, parts: below(&pairs, to, moves) });
        }
    }
    joined
}

/// Everything that is joined to a body, directly or by way of others. What never moves joins nothing.
fn below(pairs: &[(usize, usize)], to: usize, moves: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut found = vec![to];
    // What hangs on another comes after it in the order of the blueprint, so one look at each is enough.
    for &(above, node) in pairs {
        if found.contains(&above) && moves(node) {
            found.push(node);
        }
    }
    found.split_off(1)
}

/// What an object hangs on, from the nearest one up.
fn above(nodes: &[Node], node: usize) -> impl Iterator<Item = usize> {
    std::iter::successors(nodes[node].parent, |&above| nodes[above].parent)
}

/// Whether a part, or something on it, has a body.
fn has_part_with_body(mesh: &Nif, blueprint: &Blueprint) -> bool {
    let nodes = &blueprint.nodes;
    let is_part = |node: usize| {
        let placed = mesh.blocks.get(nodes[node].block).and_then(Block::placed);
        let extra = placed.into_iter().flat_map(|placed| &placed.object.extra_data);
        { extra }.any(|&link| matches!(mesh.get(link), Some(Block::BSConnectPointChildren(_))))
    };
    (0..nodes.len()).any(|node| nodes[node].tie.is_some() && (is_part(node) || above(nodes, node).any(is_part)))
}

/// Whether a joint of its own mesh holds a body to another one.
fn hangs(blueprint: &Blueprint, tie: Tie) -> bool {
    blueprint.systems[tie.system].joints.iter().any(|joint| joint.bodies.0 == tie.body)
}
