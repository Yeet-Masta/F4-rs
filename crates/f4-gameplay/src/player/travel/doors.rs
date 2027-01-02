//! Doors: what is loaded ahead behind them, walking out of them, and those that lead to one of several rooms.

use std::collections::HashMap;

use f4_core::settings::settings;
use f4_forms::{FormId, Link, cell::Cell, furnishing::Door, world::World};
use f4_world::{ReferenceKey, cells::Place};

settings! {
    /// What is loaded before the player goes through a door.
    pub struct AheadSettings {
        /// Whether anything is.
        is_on: bool = Ini("bPreloadLinkedAreas:General", false),
        /// How near a door has to be for that, in game units.
        distance: f32 = Ini("fTeleportPreloadDistance:General", 4096.0),
    }
}

/// A door near the player that leads somewhere else and is not disabled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearDoor {
    /// How far away it is.
    pub distance: f32,
    /// What is behind it.
    pub leads_to: Place,
}

/// What should be there as long as the player is near these doors.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ahead {
    /// The square of land behind the nearest door that leads outside. It is loaded with those around it.
    pub square: Option<Place>,
    /// Whether the square of land is forgotten that was needed longest ago. This goes on until none is left.
    pub forgets_square: bool,
    /// The rooms that are loaded or stay loaded, the most important ones first. All others are forgotten.
    pub rooms: Vec<Link<Cell>>,
}

/// Says what should be there near doors. Do not ask while the player [flies fast](super::FastFlight) or is in a small
/// room that only joins two others.
///
/// `room` is where the player is, if they are in one, and `world` the one whose squares are still loaded. At most
/// `most_rooms` rooms are there at a time.
pub fn areas_behind(
    doors: &[NearDoor],
    room: Option<Link<Cell>>,
    world: Option<Link<World>>,
    most_rooms: usize,
    settings: &AheadSettings,
) -> Ahead {
    let mut doors: Vec<_> = doors.iter().filter(|door| door.distance < settings.distance).collect();
    doors.sort_by(|one, other| one.distance.total_cmp(&other.distance));
    let mut ahead = Ahead { rooms: room.into_iter().collect(), ..Ahead::default() };
    for door in &doors {
        match door.leads_to {
            Place::Room(behind) if !ahead.rooms.contains(&behind) && ahead.rooms.len() < most_rooms => {
                ahead.rooms.push(behind);
            }
            // Who is outside has the land around them already. Otherwise only the nearest such door counts.
            Place::Square(to, _) if room.is_some() && ahead.square.is_none() && !ahead.forgets_square => {
                if world.is_none_or(|world| world == to) {
                    ahead.square = Some(door.leads_to);
                } else {
                    ahead.forgets_square = true;
                }
            }
            Place::Room(_) | Place::Square(..) => {}
        }
    }
    if doors.is_empty() {
        ahead.forgets_square = room.is_some() && world.is_some();
    }
    ahead
}

/// Something that happens as the player walks out of a door by themselves, after a loading screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DoorStep {
    /// The player is led, and cannot be steered.
    Lead,
    /// They do not sprint.
    StopSprinting,
    /// They do not go on by themselves as they did before, if that was on.
    StopWalkingOn,
    /// They go through things.
    PassThrough,
    /// The door opens.
    Open(ReferenceKey),
    /// What they did is over.
    EndPackage,
    /// They do not look at anything.
    LookAhead,
    /// They travel to the door, without changing that for anything else.
    GoTo(ReferenceKey),
}

/// How the player walks out of a door.
pub fn walk_out_of(door: ReferenceKey) -> [DoorStep; 8] {
    use DoorStep::*;
    [Lead, StopSprinting, StopWalkingOn, PassThrough, Open(door), EndPackage, LookAhead, GoTo(door)]
}

/// Which of its rooms each such door led to last, so that it does not lead to the same one again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastRooms(HashMap<FormId, u8>);

impl LastRooms {
    /// The number of the room that doors of this kind led to last.
    pub fn get(&self, door: Link<Door>) -> Option<u8> {
        self.0.get(&door.id).copied()
    }

    /// Remembers where a door of this kind led to.
    pub fn set(&mut self, door: Link<Door>, room: u8) {
        self.0.insert(door.id, room);
    }
}
