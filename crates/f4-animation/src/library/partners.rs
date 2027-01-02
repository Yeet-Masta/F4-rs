//! Two people in one animation, such as a handshake or a bite.
//!
//! Each of them plays an event of their own, and both events have the same [`scene`](Mark::scene). The editor wrote down,
//! for each graph with its folders, where whoever plays an event begins, seen from a point that the whole scene shares: the
//! files in `AnimTextData\SyncAnimData`. So [`Partners::reply`] finds what the other one has to play, and [`Mark::place`]
//! where they stand compared with each other.
//!
//! People are rarely just there when a scene begins, so [`draw_together`] moves both bit by bit while it plays.

use std::{collections::HashMap, f32::consts::PI};

use f4_core::{
    maths::{
        Transform, direction, heading,
        rotation::{AngleOrder, from_angles, to_angles},
    },
    name::Name,
};
use f4_formats::{Result, reader::Reader};
use glam::{Mat3, Quat, Vec3};

use super::{
    GraphId,
    events::{expected, finish},
    lines::{next, real, whole},
    version,
};

/// The first version whose files name graphs.
const NAMES_GRAPHS: u32 = 2;
/// The first version whose files name the graphs behind the events, so that several can have the same ones.
const SHARES_EVENTS: u32 = 3;
/// The first version that leaves out what the original does not use: a line behind the scene, and three behind the turn.
const IS_SHORT: u32 = 4;

/// What one of the people in a scene has to know.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// The number of the scene. All events with the same one belong together.
    pub scene: u32,
    /// Where whoever plays the event begins, seen from a point that the scene shares.
    pub place: Transform,
}

/// An event of a scene, with its mark.
type Part = (Name, Mark);

/// What somebody else has to do so that an animation for two can begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Nothing: the event is for one alone.
    Alone,
    /// The event is for two, but the other one has no animation for it. So it must not begin.
    Impossible,
    /// They have to play this event.
    With(Name),
}

/// Which events of graphs belong together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Partners {
    graphs: HashMap<GraphId, Vec<Part>>,
}

impl Partners {
    /// Adds what a file says about graphs, or replaces what was known about them. `DirList.txt` in the same folder is none
    /// of these files.
    ///
    /// Files of the first version do not say which graph they are for, so nothing comes of them.
    ///
    /// # Errors
    ///
    /// If there is less or more in the file than it says, or if a place or a turn lacks a number. Nothing has changed then.
    pub fn add(&mut self, data: &[u8]) -> Result<()> {
        let mut reader = Reader::new(data);
        let version = version(&mut reader)?;
        let count = if version >= NAMES_GRAPHS { whole(&next(&mut reader)?) } else { 1 };
        let mut added = Vec::new();
        for _ in 0..count {
            // The game's own file says that it has one list more than it does.
            if reader.left() == 0 {
                break;
            }
            let mut graphs = Vec::new();
            if version == NAMES_GRAPHS {
                graphs.push(GraphId::read(&expected(&mut reader)?));
            }
            let parts = read_parts(version, &mut reader)?;
            if version >= SHARES_EVENTS {
                for _ in 0..whole(&next(&mut reader)?) {
                    graphs.push(GraphId::read(&expected(&mut reader)?));
                }
            }
            added.extend(graphs.into_iter().map(|graph| (graph, parts.clone())));
        }
        finish(reader)?;
        self.graphs.extend(added);
        Ok(())
    }

    /// The mark of whoever plays an event with a graph, if it is for two. If a graph has the event more than once, the last
    /// one counts.
    pub fn mark(&self, graph: GraphId, event: Name) -> Option<&Mark> {
        self.parts(graph).iter().find(|(name, _)| *name == event).map(|(_, mark)| mark)
    }

    /// The mark of somebody with several graphs: the first one that has the event counts. The player's graphs for the view
    /// through their eyes come first.
    pub fn mark_of(&self, graphs: &[GraphId], event: Name) -> Option<&Mark> {
        graphs.iter().find_map(|&graph| self.mark(graph, event))
    }

    /// What somebody with the graphs of `other` has to do, if somebody with `graphs` wants to play `event`.
    ///
    /// The first graph of the other one that knows the scene counts. If it has several events for it, this is the one that
    /// begins farthest away.
    pub fn reply(&self, graphs: &[GraphId], event: Name, other: &[GraphId]) -> Reply {
        let Some(mark) = self.mark_of(graphs, event) else { return Reply::Alone };
        other.iter().find_map(|&graph| self.farthest(graph, mark)).map_or(Reply::Impossible, Reply::With)
    }

    /// The events of a graph that are for two, in the order of its file.
    pub fn events_of(&self, graph: GraphId) -> impl Iterator<Item = Name> {
        self.parts(graph).iter().map(|(name, _)| *name)
    }

    /// The graphs that have any, in no order.
    pub fn graphs(&self) -> impl Iterator<Item = GraphId> {
        self.graphs.keys().copied()
    }

    fn parts(&self, graph: GraphId) -> &[Part] {
        self.graphs.get(&graph).map_or(&[], Vec::as_slice)
    }

    /// The event of a graph for the same scene that begins farthest from a mark, and the first one of several.
    fn farthest(&self, graph: GraphId, mark: &Mark) -> Option<Name> {
        let mut best: Option<(f32, Name)> = None;
        for (name, other) in self.parts(graph).iter().filter(|(_, other)| other.scene == mark.scene) {
            let distance = other.place.translation.distance(mark.place.translation);
            if best.is_none_or(|(farthest, _)| distance > farthest) {
                best = Some((distance, *name));
            }
        }
        best.map(|(_, name)| name)
    }
}

fn read_parts(version: u32, reader: &mut Reader) -> Result<Vec<Part>> {
    let mut parts: Vec<Part> = Vec::new();
    for _ in 0..whole(&expected(reader)?) {
        let (name, mark) = read_part(version, reader)?;
        // What comes later about the same event also counts for the first time that it was there.
        if let Some((_, first)) = parts.iter_mut().find(|(known, _)| *known == name) {
            *first = mark;
        }
        parts.push((name, mark));
    }
    Ok(parts)
}

fn read_part(version: u32, reader: &mut Reader) -> Result<Part> {
    let name = Name::new(&expected(reader)?);
    // The original reads a longer number and keeps its lower half.
    let scene = GraphId::read(&next(reader)?).0 as u32;
    if version < IS_SHORT {
        next(reader)?;
    }
    let translation = Vec3::from(numbers(reader)?);
    let [w, x, y, z] = numbers(reader)?;
    if version < IS_SHORT {
        for _ in 0..3 {
            next(reader)?;
        }
    }
    let rotation = Mat3::from_quat(Quat::from_xyzw(x, y, z, w));
    Ok((name, Mark { scene, place: Transform { rotation, translation, scale: 1.0 } }))
}

/// The numbers in a line, which are as many as there should be.
fn numbers<const N: usize>(reader: &mut Reader) -> Result<[f32; N]> {
    let line = expected(reader)?;
    let numbers: Vec<f32> = line.split_ascii_whitespace().map(real).collect();
    numbers.try_into().map_err(|_| reader.invalid(format!("there should be {N} numbers in '{line}'")))
}

/// Where somebody has to be, seen from the one who leads, after both have played a part of their animations.
///
/// Each of them has their [place](Mark::place) at the start, and how far the animation has led them from there.
pub fn seen_from_leader(leader: [&Transform; 2], other: [&Transform; 2]) -> Transform {
    let [leader, other] = [leader, other].map(|[start, way]| *start * *way);
    leader.inverse() * other
}

/// Somebody in a scene, while [`draw_together`] moves them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Where they are in the world.
    pub place: Transform,
    /// How much higher they are than one step ago, because of what is below their feet.
    pub rise: f32,
}

/// Moves the one who leads and somebody else towards where the animation wants them to be: `wanted` is the place of the
/// other, [seen from the one who leads](seen_from_leader).
///
/// Both do half of it, and less in the first half second. `time` says for how many seconds the scene has played. `fall` is
/// how much higher both get in this step because nobody has ground below the feet, which is a negative number or 0.
pub fn draw_together(leader: &mut Body, other: &mut Body, wanted: &Transform, time: f32, fall: f32) {
    /// Farther apart than this, they turn towards each other. Nearer, they turn as the animation wants it.
    const FAR: f32 = 5.0;

    let blend = (time.max(0.0) * 2.0).min(1.0) * 0.5;
    let to_leader = leader.place.translation - other.place.translation;
    let (way, height) = (to_leader.with_z(0.0), -to_leader.z);
    let (distance, towards) = (way.length(), direction(way));
    let excess = distance - wanted.translation.truncate().length();
    let gain = gain(excess, blend);

    let step = (towards * excess).with_z(wanted.translation.z - height) * gain;
    // Uneven ground takes both down alike, but never up.
    let sink = ((leader.rise + other.rise) * 0.5).min(0.0) + fall;
    other.place.translation += step + Vec3::Z * sink;
    leader.place.translation += Vec3::Z * sink - step;

    if distance > FAR {
        turn_to_each_other(leader, other, wanted, towards, blend * 0.5);
    } else {
        let angles = |rotation: &Mat3| to_angles(AngleOrder::Zxy, rotation);
        let desired = angles(&(leader.place.rotation * wanted.rotation));
        let about_z = (desired.z - angles(&other.place.rotation).z) * 0.5 * blend;
        let turn = from_angles(AngleOrder::Xyz, desired.with_z(about_z));
        other.place.rotation *= turn;
        leader.place.rotation *= turn.transpose();
    }
}

/// Which part of the way two people go in one step: less if they are far from where they should be, but not too little.
fn gain(excess: f32, most: f32) -> f32 {
    const LEAST: f32 = 0.2;
    /// The distance at which nothing would be left of it.
    const REACH: f32 = 50.0;
    (1.0 - excess.abs() / REACH).max(LEAST).min(most)
}

/// Turns two people by a part of what is missing until they see each other as the animation wants it. `towards` leads from
/// the other one to the one who leads.
fn turn_to_each_other(leader: &mut Body, other: &mut Body, wanted: &Transform, towards: Vec3, part: f32) {
    let angles = |rotation: &Mat3| to_angles(AngleOrder::Zxy, rotation);
    let leader_heading = heading(towards).unwrap_or(0.0) + PI - heading(wanted.translation).unwrap_or(0.0);
    let other_heading = leader_heading + angles(&wanted.rotation).z;
    for (body, heading) in [(other, other_heading), (leader, leader_heading)] {
        let current = angles(&body.place.rotation);
        let about_z = half_turn_at_most(heading - current.z) * part;
        // Whoever leans gets the same angles once more. Nobody in a scene does.
        body.place.rotation *= from_angles(AngleOrder::Xyz, current.with_z(about_z));
    }
}

/// The same angle, from half a turn to the left to half a turn to the right.
fn half_turn_at_most(angle: f32) -> f32 {
    if angle > PI {
        (angle + PI) % (2.0 * PI) - PI
    } else if angle < -PI {
        (angle + PI) % (2.0 * PI) + PI
    } else {
        angle
    }
}

#[cfg(test)]
mod tests;
