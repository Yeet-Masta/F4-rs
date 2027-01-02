//! Where people look on their way.

use f4_core::settings::settings;
use glam::Vec3;

settings! {
    /// How far ahead people look on their way.
    pub struct PathSettings {
        /// Least distance along the path, in game units, beside how long they are.
        least_distance: f32 = Ini("fMinPathLookAtPointDist:HeadTracking", 128.0),
        /// Greatest distance along the path, in game units.
        greatest_distance: f32 = Ini("fMaxPathLookAtPointDist:HeadTracking", 512.0),
        /// They look where they will be in this many seconds.
        seconds_ahead: f32 = Ini("fPathLookAtPointTime:HeadTracking", 2.0),
        /// How far below the height of their eyes they look.
        below_eyes: f32 = Ini("fLookAtPointZOffset:Pathfinding", 30.0),
    }
}

/// The path that somebody follows.
pub trait Path {
    /// The point that lies this far ahead along the path. `None` if there is no path, or it is not as long.
    fn point_ahead(&self, distance: f32) -> Option<Vec3>;

    /// The end of the path.
    fn goal(&self) -> Option<Goal>;
}

/// The end of a path.
#[derive(Clone, Copy, Debug)]
pub struct Goal {
    /// Where it is.
    pub place: Vec3,
    /// How far it is until there.
    pub distance: f32,
}

/// How somebody moves.
#[derive(Clone, Copy, Debug)]
pub struct Walker {
    /// How fast they are, in game units per second.
    pub speed: f32,
    /// How long they are, in the direction in which they move.
    pub length: f32,
    /// The height of their eyes in the world.
    pub eyes: f32,
    /// The height of their feet in the world. In water, it is that of the place where they swim.
    pub feet: f32,
}

impl PathSettings {
    /// The place ahead on their path that people look at, if they have no target.
    pub fn look_ahead(&self, walker: &Walker, path: &impl Path) -> Option<Vec3> {
        self.place_on_path(self.least_distance + walker.length, walker, path)
    }

    /// The place ahead on a path at which to look, which is at least `least_distance` away.
    ///
    /// Close to the end of the path it is the end, until that is too close as well.
    pub fn place_on_path(&self, least_distance: f32, walker: &Walker, path: &impl Path) -> Option<Vec3> {
        let distance = walker.speed * self.seconds_ahead;
        let distance = if distance > self.greatest_distance {
            self.greatest_distance
        } else if distance < least_distance {
            least_distance
        } else {
            distance
        };
        let end = || path.goal().filter(|goal| goal.distance >= least_distance).map(|goal| goal.place);
        let place = path.point_ahead(distance).or_else(end)?;
        Some(place.with_z(place.z + (walker.eyes - walker.feet - self.below_eyes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A way to the east, of this length.
    struct Way(f32);

    impl Path for Way {
        fn point_ahead(&self, distance: f32) -> Option<Vec3> {
            (distance <= self.0).then_some(Vec3::X * distance)
        }

        fn goal(&self) -> Option<Goal> {
            Some(Goal { place: Vec3::X * self.0, distance: self.0 })
        }
    }

    #[test]
    fn people_look_ahead_as_far_as_they_get() {
        let settings = PathSettings::default();
        let look = |speed: f32, length: f32| {
            let walker = Walker { speed, length: 20.0, eyes: 130.0, feet: 20.0 };
            settings.look_ahead(&walker, &Way(length))
        };
        let at = |distance: f32| Some(Vec3::new(distance, 0.0, 80.0));
        assert_eq!(look(100.0, 1000.0), at(200.0));
        assert_eq!(look(10.0, 1000.0), at(148.0));
        assert_eq!(look(900.0, 1000.0), at(512.0));
        // The end of the way, until it is closer than the least distance.
        assert_eq!(look(100.0, 150.0), at(150.0));
        assert_eq!(look(100.0, 147.0), None);
    }
}
