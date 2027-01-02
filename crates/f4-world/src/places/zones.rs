//! What happened in areas with enemies.

use std::collections::HashMap;

use f4_forms::{Link, zone::EncounterZone, zone_state::ZoneState};

/// All areas with enemies that something changed about.
#[derive(Clone, Debug, Default)]
pub struct Zones {
    states: HashMap<Link<EncounterZone>, ZoneState>,
}

impl Zones {
    /// What is known of an area. Nothing is, of one where the player never was.
    pub fn get(&self, zone: Link<EncounterZone>) -> ZoneState {
        self.states.get(&zone).copied().unwrap_or_default()
    }

    /// What is known of an area, to change it.
    pub fn get_or_add(&mut self, zone: Link<EncounterZone>) -> &mut ZoneState {
        self.states.entry(zone).or_default()
    }
}
