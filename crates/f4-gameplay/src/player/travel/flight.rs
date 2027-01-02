//! What changes while the player flies over the land, as with a vertibird.

use f4_ai::life::Flight;

/// Whether the player flies fast. Cells come so quickly then that only what is large is loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FastFlight {
    is_fast: bool,
}

/// What has to be done once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlightChange {
    /// There is the weather `VertibirdWeather_DO` from now on, if there is such a default object.
    Begins,
    /// The usual weather comes back, and what was left out of the cells around is loaded.
    Ends,
}

impl FastFlight {
    /// Whether the player flies fast.
    pub fn is_fast(self) -> bool {
        self.is_fast
    }

    /// Looks what the player does in this frame. `mount` says how what they ride on is flying.
    pub fn update(&mut self, is_in_room: bool, mount: Option<Flight>, is_loading_save: bool) -> Option<FlightChange> {
        let was_fast = std::mem::replace(&mut self.is_fast, !is_in_room && mount == Some(Flight::Cruising));
        if is_in_room {
            // The weather stays as it is then. Nobody can fly into a room.
            return None;
        }
        match (was_fast, self.is_fast) {
            (false, true) => Some(FlightChange::Begins),
            (true, false) if !is_loading_save => Some(FlightChange::Ends),
            _ => None,
        }
    }
}
