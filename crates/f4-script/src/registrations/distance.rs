//! Who wants to know when two things come near each other, or get away from each other.

use f4_forms::FormId;

use super::{Listener, REFERENCE, object};
use crate::{Handle, Request, Value};

/// On which side of a distance two things have to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Nearer, or just as far.
    Nearer,
    /// Farther away, or just as far.
    Farther,
}

/// Where something is, as far as distances need it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// It is this reference, or an alias that this one fills.
    Reference(FormId),
    /// It is an alias that nothing fills.
    Empty,
    /// It is gone.
    Gone,
}

/// What has to be known about the world to measure distances.
pub trait Places {
    /// What a reference or an alias is now.
    fn spot(&self, thing: Handle) -> Spot;

    /// The square of the distance between two references, or [`f32::MAX`] if there is no way to measure it.
    fn distance_squared(&self, one: FormId, other: FormId) -> f32;
}

/// Scripts that are told once when two things are near each other, or far from each other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Distances(Vec<Watched>);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Watched {
    listener: Listener,
    things: [Handle; 2],
    side: Side,
    distance_squared: f32,
}

impl Watched {
    fn is_between(&self, one: Handle, other: Handle) -> bool {
        self.things == [one, other] || self.things == [other, one]
    }

    /// What the script is told, if the two are on the right side.
    ///
    /// If one of them is gone, the other one counts as far away. If both are, or if one is an alias that nothing fills,
    /// nothing is told.
    fn check(&self, places: &impl Places) -> Option<Request> {
        let [one, other] = self.things.map(|thing| match places.spot(thing) {
            Spot::Reference(reference) => Some(Some(reference)),
            Spot::Gone => Some(None),
            Spot::Empty => None,
        });
        let (one, other) = (one?, other?);
        let distance_squared = match (one, other) {
            (Some(one), Some(other)) => places.distance_squared(one, other),
            (None, None) => return None,
            _ => f32::MAX,
        };
        let is_far = distance_squared == f32::MAX;
        let event = match self.side {
            Side::Nearer if !is_far && distance_squared <= self.distance_squared => "OnDistanceLessThan",
            Side::Farther if is_far || distance_squared >= self.distance_squared => "OnDistanceGreaterThan",
            Side::Nearer | Side::Farther => return None,
        };
        let [one, other] = [one, other].map(|reference| object(reference.map(Handle::Form), REFERENCE));
        Some(self.listener.tell(event, vec![one, other, Value::Number(distance_squared.sqrt())]))
    }
}

impl Distances {
    /// Tells a script once when two things are at most this far from each other, or at least. If it already waits for
    /// that, only the new distance counts. This is `RegisterForDistanceLessThanEvent` and its opposite.
    pub fn register(&mut self, listener: Listener, [one, other]: [Handle; 2], side: Side, distance: f32) {
        let distance_squared = distance * distance;
        let mut all = self.0.iter_mut();
        match all.find(|old| old.listener == listener && old.is_between(one, other) && old.side == side) {
            Some(old) => old.distance_squared = distance_squared,
            None => self.0.push(Watched { listener, things: [one, other], side, distance_squared }),
        }
    }

    /// Lets a script no longer wait for two things. This is `UnregisterForDistanceEvents`.
    pub fn unregister(&mut self, listener: Listener, [one, other]: [Handle; 2]) {
        remove_fast(&mut self.0, |watched| watched.listener == listener && watched.is_between(one, other));
    }

    /// Lets a script no longer wait for any distance.
    pub fn unregister_all(&mut self, listener: Listener) {
        remove_fast(&mut self.0, |watched| watched.listener == listener);
    }

    /// Lets nobody wait for a thing that is gone.
    pub(super) fn forget_thing(&mut self, thing: Handle) {
        self.0.retain(|watched| !watched.things.contains(&thing));
    }

    pub(super) fn rename(&mut self, from: Handle, to: Handle) {
        for thing in self.0.iter_mut().flat_map(|watched| &mut watched.things).filter(|thing| **thing == from) {
            *thing = to;
        }
    }

    pub(super) fn listeners_mut(&mut self) -> impl Iterator<Item = &mut Listener> {
        self.0.iter_mut().map(|watched| &mut watched.listener)
    }

    /// Measures all distances, and tells those whose things are near or far enough. Once in each frame.
    pub fn update(&mut self, places: &impl Places, requests: &mut Vec<Request>) {
        remove_fast(&mut self.0, |watched| {
            let told = watched.check(places);
            let is_told = told.is_some();
            requests.extend(told);
            is_told
        });
    }
}

/// Removes all that are not wanted. The last one takes the place of each, and is the next that is looked at. That
/// decides the order of the others, which scripts can notice.
pub(super) fn remove_fast<T>(items: &mut Vec<T>, mut is_unwanted: impl FnMut(&T) -> bool) {
    let mut place = 0;
    while let Some(item) = items.get(place) {
        if is_unwanted(item) {
            items.swap_remove(place);
        } else {
            place += 1;
        }
    }
}
