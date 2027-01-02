//! Places that nobody could get through, so that others do not try there either.

use std::collections::HashMap;

use f4_core::settings::settings;
use f4_forms::{Link, navigation::Navigation};
use glam::Vec3;

settings! {
    /// When two places are the same.
    pub struct PlaceSettings {
        /// Places of the same kind that are closer than this are one.
        same_distance: f32 = Ini("fNodeDistanceThreshold:Pathfinding", 25.0),
    }
}

/// A place to stay away from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AvoidedPlace {
    /// The middle.
    pub position: Vec3,
    /// How far it reaches.
    pub radius: f32,
    /// Only places of the same kind are joined, and taken away by each other. Whoever gives up on a path adds places of
    /// kind 0. What other kinds stand for is not known.
    pub kind: u32,
}

impl AvoidedPlace {
    /// Whether a position is inside, or on the edge.
    pub fn contains(&self, position: Vec3) -> bool {
        self.radius * self.radius >= self.position.distance_squared(position)
    }
}

/// All places to stay away from, by the mesh that they are on.
#[derive(Clone, Debug, Default)]
pub struct AvoidedPlaces {
    by_mesh: HashMap<Link<Navigation>, Vec<AvoidedPlace>>,
}

impl AvoidedPlaces {
    /// Adds a place. If there is one like it, that grows instead until it reaches around both.
    pub fn add(&mut self, mesh: Link<Navigation>, place: AvoidedPlace, settings: &PlaceSettings) {
        let places = self.by_mesh.entry(mesh).or_default();
        let Some(same) = find(places, &place, settings) else {
            places.push(place);
            return;
        };
        let same = &mut places[same];
        same.radius = same.radius.max(same.position.distance(place.position) + place.radius);
    }

    /// Takes the first place like this one away, whatever its radius is. Says whether there was one.
    pub fn remove(&mut self, mesh: Link<Navigation>, place: &AvoidedPlace, settings: &PlaceSettings) -> bool {
        let Some(places) = self.by_mesh.get_mut(&mesh) else { return false };
        let found = find(places, place, settings);
        if let Some(found) = found {
            places.remove(found);
        }
        found.is_some()
    }

    /// Forgets all places on some meshes, as their cell goes away.
    pub fn forget(&mut self, meshes: &[Link<Navigation>]) {
        for mesh in meshes {
            self.by_mesh.remove(mesh);
        }
    }

    /// Forgets all places.
    pub fn clear(&mut self) {
        self.by_mesh.clear();
    }

    /// The places on a mesh, in the order in which they were added.
    pub fn on_mesh(&self, mesh: Link<Navigation>) -> &[AvoidedPlace] {
        self.by_mesh.get(&mesh).map_or(&[], Vec::as_slice)
    }

    /// Whether a position is in any of the places.
    pub fn contain(&self, position: Vec3) -> bool {
        self.by_mesh.values().flatten().any(|place| place.contains(position))
    }
}

/// Where the first place like another one is in a list.
fn find(places: &[AvoidedPlace], other: &AvoidedPlace, settings: &PlaceSettings) -> Option<usize> {
    let closest = settings.same_distance * settings.same_distance;
    places
        .iter()
        .position(|place| place.kind == other.kind && other.position.distance_squared(place.position) < closest)
}

#[cfg(test)]
mod tests {
    use f4_forms::FormId;

    use super::*;

    fn place(x: f32, kind: u32) -> AvoidedPlace {
        AvoidedPlace { position: Vec3::X * x, radius: 10.0, kind }
    }

    #[test]
    fn places_of_one_kind_that_are_close_become_one() {
        let (mut places, settings) = (AvoidedPlaces::default(), PlaceSettings::default());
        let mesh = Link::new(FormId(0x800));
        for place in [place(0.0, 0), place(24.0, 0), place(25.0, 0), place(1.0, 7)] {
            places.add(mesh, place, &settings);
        }
        let grown = AvoidedPlace { radius: 34.0, ..place(0.0, 0) };
        assert_eq!(places.on_mesh(mesh), [grown, place(25.0, 0), place(1.0, 7)]);
        assert!(places.contain(Vec3::X * -34.0) && !places.contain(Vec3::X * -34.1));

        assert!(places.remove(mesh, &place(3.0, 7), &settings) && !places.remove(mesh, &place(3.0, 7), &settings));
        places.forget(&[mesh]);
        assert!(places.on_mesh(mesh).is_empty() && !places.contain(Vec3::ZERO));
    }
}
