//! Doors that lead to one of several rooms.

use std::collections::HashMap;

use f4_forms::{FormId, Link, furnishing::Door};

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
