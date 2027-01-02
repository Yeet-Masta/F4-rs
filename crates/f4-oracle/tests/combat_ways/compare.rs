//! Holds ways of both programs against each other, to the last bit.

use std::collections::HashMap;

use f4_ai::combat::ways::{Step, Way};
use f4_navigation::{Footing, Outcome, PathPoint};
use glam::Vec3;

use crate::{
    fighter::{GamePoint, GameSteps, GameWay},
    ground::Ground,
    world::Maps,
};

fn bits(vector: impl Into<[f32; 3]>) -> [u32; 3] {
    vector.into().map(f32::to_bits)
}

/// Holds all steps of a search against each other.
fn compare_steps(ground: &Ground, ours: &[Step], theirs: &GameSteps) -> Result<(), String> {
    /// The flags of a place.
    const IS_DONE: u8 = 1;
    const IS_PREFERRED: u8 = 4;
    /// Places that a purpose adds to a triangle have this, too. Nobody asks for it.
    const IS_END: u8 = 2;
    let numbers: HashMap<usize, usize> =
        theirs.iter().enumerate().map(|(number, &(address, _))| (address, number)).collect();
    for (number, (ours, (_, theirs))) in ours.iter().zip(theirs).enumerate() {
        let spot = &ours.spot;
        let at = spot.place.at;
        let flags = if spot.is_done { IS_DONE } else { 0 } | if spot.is_preferred { IS_PREFERRED } else { 0 };
        let edge =
            ours.edge.map_or((None, u16::MAX), |edge| (Some(edge.triangle().mesh()), edge.triangle().triangle()));
        // The edge of a start says nothing.
        let is_start = theirs.before == 0;
        let their_edge = (ground.key(theirs.entry_mesh), theirs.entry_triangle);
        let is_same_edge = is_start
            || edge == their_edge && ours.edge.is_none_or(|edge| edge.edge() as i32 == theirs.entry_edge)
            || ours.edge.is_none() && (theirs.entry_triangle == u16::MAX || theirs.entry_mesh == 0);
        let is_same = ground.key(theirs.mesh) == Some(at.mesh())
            && theirs.triangle == at.triangle()
            && bits(spot.place.position) == bits(theirs.position)
            && ours.cost.to_bits() == theirs.cost.to_bits()
            && ours.rest.to_bits() == theirs.rest.to_bits()
            && spot.walked.to_bits() == theirs.distance.to_bits()
            && (spot.label, spot.stage, flags) == (theirs.label, theirs.stage, theirs.flags & !IS_END)
            && ours.before == numbers.get(&theirs.before).copied()
            && is_same_edge;
        if !is_same {
            return Err(format!("step {number}: {ours:?} and not {theirs:?}"));
        }
    }
    if ours.len() == theirs.len() { Ok(()) } else { Err(format!("{} steps and not {}", ours.len(), theirs.len())) }
}

fn is_same_point(ground: &Ground, ours: &PathPoint, theirs: &GamePoint, [is_station, digs]: [bool; 2]) -> bool {
    const IS_STATION: u8 = 8;
    const IN_WATER: u8 = 0x10;
    let (mesh, triangle) = match ours.footing {
        Footing::Triangle(at) => (ground.number(at.mesh()), at.triangle()),
        Footing::Mesh(mesh) => (mesh.id.0, u16::MAX),
        Footing::Unknown => (0, u16::MAX),
    };
    // In a cell with one mesh only, the game says that one for each place, also for those beside it.
    let is_known = theirs.info != 0 && !(ours.footing == Footing::Unknown && theirs.triangle == u16::MAX);
    let their_mesh = if is_known { Maps::id(theirs.info) } else { 0 };
    (mesh, triangle) == (their_mesh, theirs.triangle)
        && bits(ours.position) == bits(theirs.position)
        && bits(ours.tangent) == bits(theirs.tangent)
        && ours.is_in_water == (theirs.flags[1] & IN_WATER != 0)
        && is_station == (theirs.flags[1] & IS_STATION != 0)
        && (ours.action.is_some() || digs) == (theirs.action != 0)
}

/// Says what is different between two ways.
pub fn compare(ground: &Ground, ours: &Way, theirs: &GameWay, is_goal_known: bool) -> Result<(), String> {
    for (number, (ours, theirs)) in ours.tries.iter().zip(&theirs.searches).enumerate() {
        compare_steps(ground, ours, theirs).map_err(|problem| format!("try {number}: {problem}"))?;
    }
    if ours.tries.len() != theirs.searches.len() {
        return Err(format!("{} tries and not {}", ours.tries.len(), theirs.searches.len()));
    }
    if (ours.path.outcome != Outcome::Nowhere) != theirs.is_done {
        return Err(format!("{:?} and not {}", ours.path.outcome, theirs.is_done));
    }
    if !theirs.is_done {
        return Ok(());
    }
    if ours.path.points.len() != theirs.points.len() {
        return Err(format!("{:#?} and not {:#?}", ours.path.points, theirs.points));
    }
    for (number, (point, theirs)) in ours.path.points.iter().zip(&theirs.points).enumerate() {
        let is_special = [ours.stations.contains(&number), ours.digs_in.contains(&number)];
        if !is_same_point(ground, point, theirs, is_special) {
            return Err(format!("point {number} {is_special:?}: {point:?} and not {theirs:?}"));
        }
    }
    if ours.path.stops.len() != theirs.stops.len() {
        return Err(format!("{} stops and not {}", ours.path.stops.len(), theirs.stops.len()));
    }
    for (number, (ours, theirs)) in ours.path.stops.iter().zip(&theirs.stops).enumerate() {
        let mesh = if theirs.spot.mesh == 0 { 0 } else { Maps::id(theirs.spot.mesh) };
        let is_same = bits(ours.position) == bits(theirs.spot.position)
            && ours.mesh.map_or(0, |mesh| mesh.id.0) == mesh
            && ours.triangle.unwrap_or(u16::MAX) == theirs.spot.triangle
            && ours.door.is_some() == (theirs.action != 0);
        if !is_same {
            return Err(format!("stop {number}: {ours:?} and not {theirs:?}"));
        }
    }
    let loaded = ours.path.loaded.as_ref().map_or([-1, -1], |loaded| [*loaded.start() as i32, *loaded.end() as i32]);
    if loaded != theirs.loaded {
        return Err(format!("loaded {loaded:?} and not {:?}", theirs.loaded));
    }
    if is_goal_known && theirs.radius >= 0.0 && ours.goal.radius.to_bits() != theirs.radius.to_bits() {
        return Err(format!("radius {} and not {}", ours.goal.radius, theirs.radius));
    }
    let _ = Vec3::ZERO;
    Ok(())
}
