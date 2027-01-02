//! Wires between the things of a settlement: where they hang, what they lead to, and how they follow what is moved.
//!
//! A wire is a thing of its own. It has a [`PowerLink`] to each of its ends, and each end has one to the wire. `kind` in
//! both is the [`Side`] of the thing where the wire is.

use f4_core::maths::transform::Transform;
use f4_forms::{Any, FormId, Link, placed::PowerLink};
use glam::Vec3;

use super::{
    placement::WireLimits,
    snapping::{Point, Side},
};

/// How far from a point for wires the end of one can be and still belong to it, in meters of the world of physics.
pub const REACH: f32 = 0.1;

/// The links of everything in a settlement that wires can be fixed to, and of the wires.
pub trait Links {
    /// What a thing is linked to. Nothing if it is not in the world.
    fn of(&self, id: FormId) -> Option<&[PowerLink]>;

    /// The same, to change it.
    fn of_mut(&mut self, id: FormId) -> Option<&mut Vec<PowerLink>>;
}

/// One end of a wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    /// The thing that it is fixed to.
    pub thing: FormId,
    /// The side of that thing, as in [`PowerLink::kind`].
    pub side: u32,
}

/// How a wire hangs between two points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hung {
    /// Where the middle of it is.
    pub place: Vec3,
    /// How far the second end is from the middle.
    pub half_extents: Vec3,
    /// How much longer it is than the way between its ends.
    pub slack: f32,
}

impl Hung {
    /// How a wire hangs between these two points.
    pub fn between(from: Vec3, to: Vec3, limits: &WireLimits) -> Self {
        let way = to - from;
        Self { place: (from + to) * 0.5, half_extents: way * 0.5, slack: limits.slack(way.length_squared()) }
    }
}

/// Where a wire is fixed to one side of a thing. Without a point for that side, it is where the thing itself is.
///
/// The points of an actor move with its bones, so they have to come in relation to where it is now.
pub fn fixing_point(points: &[Point<'_>], thing: &Transform, side: Side) -> Vec3 {
    let point = points.iter().find(|point| point.wire_side() == Some(side));
    point.map_or(thing.translation, |point| thing.point(point.place))
}

/// Everything in the world that a thing is linked to.
fn linked(id: FormId, links: &impl Links) -> impl Iterator<Item = End> {
    let all = links.of(id).unwrap_or_default().iter();
    let ends = all.filter_map(|link| Some(End { thing: link.object?.id, side: link.kind }));
    ends.filter(|end| links.of(end.thing).is_some())
}

/// What a wire leads to: its first two links to things in the world.
pub fn ends(wire: FormId, links: &impl Links) -> [Option<End>; 2] {
    let mut ends = linked(wire, links);
    [ends.next(), ends.next()]
}

/// What is at the other end of a wire from `id`.
pub fn other_end(wire: FormId, id: FormId, links: &impl Links) -> Option<End> {
    linked(wire, links).find(|end| end.thing != id)
}

/// A wire that has to be hung anew, as one of its ends was moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Following {
    /// The wire.
    pub wire: FormId,
    /// Where it is fixed to the thing that was moved.
    pub moved: End,
    /// Where it is fixed to something else.
    pub other: End,
}

/// The wires that follow something that is moved.
pub fn following(moved: FormId, links: &impl Links) -> Vec<Following> {
    let follow = |End { thing: wire, side }| {
        let other = other_end(wire, moved, links)?;
        Some(Following { wire, moved: End { thing: moved, side }, other })
    };
    linked(moved, links).filter_map(follow).collect()
}

/// Whether a wire leads from one thing to another one. `side` is where the first has it. Any will do for
/// [`Side::Any`].
pub fn are_wired(from: FormId, to: FormId, side: Side, is_wire: impl Fn(FormId) -> bool, links: &impl Links) -> bool {
    let mut wires = linked(from, links).filter(|link| is_wire(link.thing));
    let found = wires.find(|wire| other_end(wire.thing, from, links).is_some_and(|end| end.thing == to));
    // Of several wires between the two, only the first one counts, as in the original.
    found.is_some_and(|wire| side == Side::Any || wire.side == side as u32)
}

/// Fixes a wire to both of its ends.
pub fn connect(wire: FormId, ends: [End; 2], links: &mut impl Links) {
    for end in ends {
        add(end.thing, wire, end.side, links);
        add(wire, end.thing, end.side, links);
    }
}

/// Takes a wire off everything that it is fixed to.
pub fn disconnect(wire: FormId, links: &mut impl Links) {
    let Some(of_wire) = links.of_mut(wire) else { return };
    for end in std::mem::take(of_wire).into_iter().filter_map(|link| link.object) {
        if let Some(of_end) = links.of_mut(end.id) {
            of_end.retain(|link| link.object != Some(Link::new(wire)));
        }
    }
}

fn add(to: FormId, object: FormId, kind: u32, links: &mut impl Links) {
    if let Some(links) = links.of_mut(to) {
        links.push(PowerLink { object: Some(Link::<Any>::new(object)), kind });
    }
}

fn is_linked(from: FormId, to: FormId, links: &impl Links) -> bool {
    links.of(from).unwrap_or_default().iter().any(|link| link.object == Some(Link::new(to)))
}

/// Links something from a plugin to the wires that touch it, of which its record does not know. `touching` are those
/// within [`REACH`] of its points for wires.
///
/// Gives what has to be [connected](super::power::Network::connect) with it, and by which wire. This is done once for
/// each thing, right before the player moves, stores or scraps it.
pub fn adopt_wires(thing: FormId, touching: &[FormId], links: &mut impl Links) -> Vec<(FormId, FormId)> {
    let mut wires = Vec::new();
    for &wire in touching {
        if !is_linked(thing, wire, links) && !wires.contains(&wire) {
            wires.push(wire);
        }
    }
    let mut connections = Vec::new();
    for wire in wires {
        let [first, second] = ends(wire, links).map(|end| end.map(|end| end.thing));
        if [first, second].contains(&Some(thing)) {
            add(thing, wire, Side::Any as u32, links);
        }
        let other = second.filter(|&end| end != thing).or(first.filter(|&end| end != thing));
        connections.extend(other.map(|other| (other, wire)));
    }
    connections
}

/// Links a wire from a plugin to what its two ends touch, if its record does not know of that.
///
/// `known` are the ends that it has already, and `touching` has what is within [`REACH`] of each end and takes wires.
/// Gives both ends as they are then.
pub fn find_ends(
    wire: FormId,
    known: [Option<FormId>; 2],
    touching: [&[FormId]; 2],
    links: &mut impl Links,
) -> [Option<FormId>; 2] {
    let mut found = touching.map(|things| {
        let thing = things.iter().copied().find(|&thing| !is_linked(wire, thing, links))?;
        add(wire, thing, Side::Any as u32, links);
        if !is_linked(thing, wire, links) {
            add(thing, wire, Side::Any as u32, links);
        }
        Some(thing)
    });
    let [first, second] = known;
    let mut next = || found.iter_mut().find_map(Option::take);
    let first = first.or_else(&mut next);
    [first, second.or_else(next)]
}
