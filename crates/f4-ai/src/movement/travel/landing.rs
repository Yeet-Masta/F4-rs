//! Where somebody who flies comes down in a world: at a marker for landing, or at one for crashing.

use f4_core::{maths::Sphere, settings::settings};
use f4_world::ReferenceKey;
use glam::Vec3;

settings! {
    /// Where those who fly come down.
    pub struct LandingSettings {
        /// How much room others have to leave around a marker, beside their own size, in game units.
        clear_radius: f32 = Game("fDragonLandingZoneClearRadius", 256.0),
    }
}

/// What a marker is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MarkerKind {
    /// To land and take off again.
    Land,
    /// To crash.
    Crash {
        /// Whether the running game has the fifth of its own flags for its reference. Then nobody crashes there. What sets
        /// it is not known.
        is_ruled_out: bool,
    },
}

/// A marker in a world that is not disabled or deleted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marker {
    /// The marker.
    pub reference: ReferenceKey,
    /// Where it is.
    pub position: Vec3,
    /// What it is for.
    pub kind: MarkerKind,
    /// Whether its cell is loaded. Otherwise nobody can be in the way.
    pub is_loaded: bool,
}

/// What somebody is about to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Descent {
    /// To land.
    Land,
    /// To crash.
    Crash,
    /// Whichever is closer.
    Either,
}

/// The closest markers of both kinds, each with the square of its distance.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Closest {
    land: Option<(ReferenceKey, f32)>,
    crash: Option<(ReferenceKey, f32)>,
}

impl Closest {
    /// Looks for the closest markers around a position. Of two that are as far away, the first counts. `people` are all
    /// who are near the player, with their size.
    pub fn find(markers: &[Marker], position: Vec3, people: &[Sphere], settings: &LandingSettings) -> Self {
        let mut found = Self::default();
        for marker in markers {
            let way = marker.position - position;
            let distance = way.x * way.x + way.y * way.y + way.z * way.z;
            let best = match marker.kind {
                MarkerKind::Land => &mut found.land,
                MarkerKind::Crash { is_ruled_out: true } => continue,
                MarkerKind::Crash { is_ruled_out: false } => &mut found.crash,
            };
            if best.is_none_or(|(_, least)| distance < least) && marker.is_clear(people, settings) {
                *best = Some((marker.reference, distance));
            }
        }
        found
    }

    /// The marker to go to.
    pub fn marker(&self, descent: Descent) -> Option<ReferenceKey> {
        let closer = match descent {
            Descent::Land => self.land,
            Descent::Crash => self.crash,
            Descent::Either => match (self.land, self.crash) {
                (Some(land), Some(crash)) if crash.1 <= land.1 => Some(crash),
                (land, crash) => land.or(crash),
            },
        };
        closer.map(|(marker, _)| marker)
    }
}

impl Marker {
    fn is_clear(&self, people: &[Sphere], settings: &LandingSettings) -> bool {
        let is_away = |person: &Sphere| {
            let reach = person.radius + settings.clear_radius;
            (person.center - self.position).length_squared() >= reach * reach
        };
        !self.is_loaded || people.iter().all(is_away)
    }
}

#[cfg(test)]
mod tests {
    use slotmap::SlotMap;

    use super::*;

    #[test]
    fn the_closest_free_marker_counts() {
        let mut keys = SlotMap::<ReferenceKey, ()>::with_key();
        let [near, far, wreck, used] = [(); 4].map(|()| keys.insert(()));
        let marker = |reference, x, kind| Marker { reference, position: Vec3::new(x, 0.0, 0.0), kind, is_loaded: true };
        let crash = |is_ruled_out| MarkerKind::Crash { is_ruled_out };
        let mut markers = [
            marker(far, 5000.0, MarkerKind::Land),
            marker(near, 2000.0, MarkerKind::Land),
            marker(used, 500.0, crash(true)),
            marker(wreck, 3000.0, crash(false)),
        ];
        let settings = LandingSettings::default();
        let find = |markers: &[Marker], people: &[Sphere]| {
            let closest = Closest::find(markers, Vec3::ZERO, people, &settings);
            [Descent::Land, Descent::Crash, Descent::Either].map(|descent| closest.marker(descent))
        };
        assert_eq!(find(&markers, &[]), [Some(near), Some(wreck), Some(near)]);
        // 256 units have to be free, beside the size of who stands there.
        let person = |x| Sphere { center: Vec3::new(x, 0.0, 0.0), radius: 40.0 };
        assert_eq!(find(&markers, &[person(2295.0)]), [Some(far), Some(wreck), Some(wreck)]);
        assert_eq!(find(&markers, &[person(2296.0)]), [Some(near), Some(wreck), Some(near)]);
        // Nobody knows who is where it is not loaded.
        markers[1].is_loaded = false;
        assert_eq!(find(&markers, &[person(2000.0)]), [Some(near), Some(wreck), Some(near)]);
        // As far away, a crash comes first.
        markers[3].position.x = -2000.0;
        assert_eq!(find(&markers, &[])[2], Some(wreck));
        assert_eq!(find(&[], &[]), [None; 3]);
    }
}
