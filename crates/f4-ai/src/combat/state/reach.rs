//! Whom and what a fighter cannot reach.

use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use crate::packages::places::Space;

/// A position in a room or a world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The position.
    pub position: Vec3,
    /// What it is in, if that is known.
    pub space: Option<Space>,
}

impl Place {
    /// The square of the distance between two places. There is none between rooms and worlds.
    pub fn distance_squared(&self, other: &Self) -> Option<f32> {
        (self.space == other.space).then(|| (other.position - self.position).length_squared())
    }
}

/// Somebody to whom the fighter does not come near enough.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnreachableTarget {
    /// Who it is, if they are still there.
    pub target: Option<ActorKey>,
    /// Where they were at that time. Very old saves do not have it.
    pub place: Option<Place>,
    /// How near the fighter wanted to come.
    pub distance: f32,
    /// Since when it has been so.
    pub since: TimeStamp,
}

/// A place to which the fighter found no way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnreachablePlace {
    /// The place.
    pub place: Place,
    /// When that was.
    pub at: TimeStamp,
}

/// What came of a change to whom a fighter cannot reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReachChange {
    /// Nothing is different.
    None,
    /// The fighter cannot reach them, and did not know it yet.
    Added,
    /// The distance is another one, or they can be reached now.
    Changed,
}

/// Whom and what a fighter cannot reach.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reach {
    /// The people.
    pub targets: Vec<UnreachableTarget>,
    /// The places.
    pub places: Vec<UnreachablePlace>,
}

impl Reach {
    /// What is known of somebody who cannot be reached.
    pub fn of(&self, target: ActorKey) -> Option<&UnreachableTarget> {
        self.targets.iter().find(|unreachable| unreachable.target == Some(target))
    }

    /// How near the fighter would have to come to somebody and cannot, or 0 if nothing is known against it.
    pub fn distance(&self, target: ActorKey) -> f32 {
        self.of(target).map_or(0.0, |unreachable| unreachable.distance)
    }

    /// Notes that the fighter cannot come so near to somebody. If that is known for a larger distance, it stays as it
    /// is.
    pub fn add(&mut self, target: ActorKey, place: Place, distance: f32, clock: Clock) -> ReachChange {
        let known = self.of(target).map_or(distance, |unreachable| unreachable.distance);
        self.set(target, place, if known > distance { known } else { distance }, clock)
    }

    /// Notes how near the fighter cannot come to somebody, whatever was known. With 0 they can be reached.
    pub fn set(&mut self, target: ActorKey, place: Place, distance: f32, clock: Clock) -> ReachChange {
        let index = self.targets.iter().position(|unreachable| unreachable.target == Some(target));
        let is_out_of_reach = distance > 0.0;
        let Some(index) = index else {
            if !is_out_of_reach {
                // The original also chooses weapons again here, though nothing has changed.
                return ReachChange::Changed;
            }
            let since = TimeStamp::now(clock);
            self.targets.push(UnreachableTarget { target: Some(target), place: Some(place), distance, since });
            return ReachChange::Added;
        };
        let known = &mut self.targets[index];
        let is_changed = known.distance != distance;
        if is_out_of_reach {
            (known.place, known.distance) = (Some(place), distance);
        } else {
            self.targets.remove(index);
        }
        if is_changed { ReachChange::Changed } else { ReachChange::None }
    }

    /// Notes that there is no way to a place.
    pub fn add_place(&mut self, place: Place, clock: Clock) {
        self.places.push(UnreachablePlace { place, at: TimeStamp::now(clock) });
    }

    /// Whether there was no way to a place that is not farther from this one than `radius`. Without a radius, 128 units
    /// count.
    ///
    /// Places are forgotten after ten seconds.
    pub fn is_unreachable(&mut self, place: &Place, radius: Option<f32>, clock: Clock) -> bool {
        /// Seconds for which a place counts.
        const MEMORY: f32 = 10.0;
        const RADIUS: f32 = 128.0;

        let radius = radius.unwrap_or(RADIUS);
        let mut index = 0;
        while let Some(unreachable) = self.places.get(index) {
            if unreachable.at.elapsed(clock) > MEMORY {
                self.places.swap_remove(index);
            } else if unreachable.place.distance_squared(place).is_some_and(|distance| distance < radius * radius) {
                return true;
            } else {
                index += 1;
            }
        }
        false
    }

    /// Forgets the people, as when the fighter is far from the player.
    pub fn forget_targets(&mut self) {
        self.targets.clear();
    }
}

#[cfg(test)]
mod tests {
    use f4_world::{ActorKey, time::Clock};
    use glam::Vec3;
    use slotmap::KeyData;

    use super::{Place, Reach, ReachChange};

    fn actor(number: u64) -> ActorKey {
        ActorKey::from(KeyData::from_ffi(number))
    }

    #[test]
    fn the_larger_distance_counts() {
        let clock = Clock::default();
        let place = Place { position: Vec3::ZERO, space: None };
        let mut reach = Reach::default();
        assert_eq!(reach.add(actor(1), place, 100.0, clock), ReachChange::Added);
        assert_eq!(reach.add(actor(1), place, 50.0, clock), ReachChange::None);
        assert_eq!((reach.distance(actor(1)), reach.distance(actor(2))), (100.0, 0.0));
        assert_eq!(reach.set(actor(1), place, 50.0, clock), ReachChange::Changed);
        assert_eq!(reach.set(actor(1), place, 0.0, clock), ReachChange::Changed);
        assert!(reach.targets.is_empty());
    }

    #[test]
    fn places_are_forgotten() {
        let mut clock = Clock::default();
        let at = |x| Place { position: Vec3::X * x, space: None };
        let mut reach = Reach::default();
        reach.add_place(at(0.0), clock);
        assert_eq!([127.0, 128.0].map(|x| reach.is_unreachable(&at(x), None, clock)), [true, false]);
        assert!(!reach.is_unreachable(&at(5.0), Some(5.0), clock));
        clock.advance(10.0);
        assert!(reach.is_unreachable(&at(0.0), None, clock));
        clock.advance(0.5);
        assert!(!reach.is_unreachable(&at(0.0), None, clock));
    }
}
