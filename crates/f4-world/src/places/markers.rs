//! Places on the map that one sees the name of on coming near.

use f4_core::settings;
use f4_save::ReferenceChanges;
use glam::Vec3;

use crate::{ReferenceKey, References, extra::MapMarker};

settings! {
    /// How places are found.
    pub struct Discovery {
        /// How near one has to come to a place that does not say how large it is.
        distance: i32 = Game("iMapMarkerRevealDistance", 1000),
        /// Experience for each place. Perks change it.
        experience: i32 = Game("iXPRewardDiscoverMapMarker", 10),
    }
}

/// What the player sees on coming to a place on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// Its name, as they know it already.
    Known,
    /// That they found it. The map shows it from now on.
    Discovered,
}

impl References {
    /// What the player sees of a place on the map if they are at `player`, or nothing if they are not at the place or
    /// it is not there for now.
    ///
    /// The marker has to be in the world that the player is in.
    pub fn arrive_at(&mut self, marker: ReferenceKey, player: Vec3, settings: &Discovery) -> Option<Arrival> {
        const KNOWN: u8 = MapMarker::IS_VISIBLE | MapMarker::CAN_TRAVEL;
        /// A radius below this is none.
        const LEAST_RADIUS: f32 = 0.001;

        let flags = self.extra.map_markers.get(marker)?.flags;
        let radius = self.extra.radii.get(marker).copied().unwrap_or(0.0);
        let radius = if radius.abs() < LEAST_RADIUS { settings.distance as f32 } else { radius };
        let reference = self.get_mut(marker).filter(|reference| !reference.is_disabled())?;
        if reference.position.distance_squared(player) >= radius * radius {
            return None;
        }
        if flags & KNOWN == KNOWN {
            return Some(Arrival::Known);
        }
        reference.changes |= ReferenceChanges::GAME_ONLY;
        self.extra.map_markers.get_mut(marker)?.flags |= KNOWN;
        Some(Arrival::Discovered)
    }
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;
    use glam::Vec3;

    use super::{Arrival, Discovery};
    use crate::{Reference, References, extra::MapMarker};

    #[test]
    fn places_are_found_once() {
        let mut references = References::default();
        let marker = references.add(Reference::object(FormId(1))).unwrap();
        references.extra.map_markers.insert(marker, MapMarker { flags: MapMarker::IS_VISIBLE });
        let settings = Discovery::default();
        let mut arrive = |x: f32| references.arrive_at(marker, Vec3::new(x, 0.0, 0.0), &settings);
        // 1000 units if it does not say how large it is.
        assert_eq!([1000.0, 999.0, 0.0].map(&mut arrive), [None, Some(Arrival::Discovered), Some(Arrival::Known)]);
        references.extra.radii.insert(marker, 10.0);
        assert_eq!(references.arrive_at(marker, Vec3::new(11.0, 0.0, 0.0), &settings), None);
        references.get_mut(marker).unwrap().set_disabled(true);
        assert_eq!(references.arrive_at(marker, Vec3::ZERO, &settings), None);
    }
}
