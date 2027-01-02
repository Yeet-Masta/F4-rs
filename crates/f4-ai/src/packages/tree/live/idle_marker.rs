//! Doing something at an idle marker, such as sweeping the floor.

use f4_forms::{Link, furnishing::IdleMarker, idle::Idle};
use f4_navigation::walk::angles::wrapped;
use f4_world::ReferenceKey;

use super::{Deed, Habits, Resident, Walk, WalkManner, between};
use crate::packages::{choose::Closeness, places::Kind, range::Moment, tree::Outcome};

/// Somebody at an idle marker, or on the way to it. `P` is a way.
#[derive(Clone, Debug, PartialEq)]
pub struct AtMarker<P> {
    /// The marker. Nothing if it is not chosen yet.
    pub marker: Option<ReferenceKey>,
    /// Whether they have not begun yet.
    pub is_new: bool,
    /// What they do there now.
    pub idle: Option<Link<Idle>>,
    /// Which of the possible idles that is. Below zero if they did none yet.
    pub number: i32,
    /// Before this, they do not begin with another one.
    pub next_at: Moment,
    /// Their way.
    pub path: Option<P>,
    /// For how many frames in a row no way was found.
    pub failures: u32,
    /// Whether they are there already, and do not go.
    pub is_there: bool,
}

impl<P> Default for AtMarker<P> {
    fn default() -> Self {
        Self {
            marker: None,
            is_new: true,
            idle: None,
            number: -1,
            next_at: Moment::LONG_AGO,
            path: None,
            failures: 0,
            is_there: false,
        }
    }
}

/// Idles of the marker come one after the other, and not by chance.
const IN_SEQUENCE: u8 = 1 << 0;
/// People do only one of them.
const ONLY_ONCE: u8 = 1 << 2;

impl<P: Clone + PartialEq> AtMarker<P> {
    /// Somebody who begins at a marker.
    pub fn new(marker: Option<ReferenceKey>) -> Self {
        Self { marker, ..Self::default() }
    }

    /// Goes on for a frame, with the input of the procedure that says which marker it is.
    pub fn go_on<R: Resident<Path = P>>(&mut self, input: Option<u8>, person: &mut R, habits: &Habits) -> Outcome {
        if self.marker.is_none_or(|marker| person.presence(marker).is_none()) {
            self.marker = input.and_then(|input| person.target(input));
            if self.marker.is_none() {
                return Outcome::Failed;
            }
        }
        self.spend_time(person, habits)
    }

    /// Goes on for a frame, once the marker is known.
    pub fn spend_time<R: Resident<Path = P>>(&mut self, person: &mut R, habits: &Habits) -> Outcome {
        match person.closeness() {
            Some(Closeness::High | Closeness::MiddleHigh) => self.go_on_nearby(person, habits),
            Some(Closeness::MiddleLow | Closeness::Low) => {
                self.go_on_far_away(person, habits);
                Outcome::Continues
            }
            None => Outcome::Continues,
        }
    }

    /// Ends it.
    pub fn stop(&self, person: &mut impl Resident<Path = P>) {
        person.act(Deed::StopIdle);
        person.act(Deed::AimIdle(None));
    }

    /// The person is asked to do something else. They wait for as long as the marker says.
    pub fn renew_idle(&mut self, person: &impl Resident) {
        if person.presence(person.me()).is_none() {
            return;
        }
        if let Some(marker) = self.marker.filter(|&marker| person.presence(marker).is_some()) {
            let now = person.now();
            let has_waited = self.next_at > Moment::LONG_AGO && self.next_at.seconds_left(now) <= 0.0;
            if has_waited {
                let wait = person.idle_marker(marker).map_or(0.0, |record| record.animations.wait);
                self.next_at = Moment::after(now, if wait > 0.0 { wait } else { -1.0 });
            }
        }
        self.idle = None;
    }

    fn go_on_nearby<R: Resident<Path = P>>(&mut self, person: &mut R, habits: &Habits) -> Outcome {
        /// For how many frames somebody hopes for another way.
        const PATIENCE: u32 = 60;

        person.act(Deed::StopFacing);
        self.is_new = false;
        let is_marker =
            |&marker: &ReferenceKey| person.presence(marker).is_some_and(|presence| presence.kind == Kind::IdleMarker);
        let Some(marker) = self.marker.filter(is_marker) else { return Outcome::Failed };
        person.act(Deed::Target(Some(marker)));
        if self.path != person.path() {
            self.path = None;
        }
        if self.path.is_some() && person.has_path_failed() && self.failures < PATIENCE {
            self.failures += 1;
            return Outcome::Failed;
        }
        self.failures = 0;
        if self.is_there {
            self.stay(marker, person, habits)
        } else if self.path.is_some() && person.is_walking() {
            hurry(marker, person, habits);
            Outcome::Continues
        } else if self.path.is_some() && person.has_arrived() {
            self.stay(marker, person, habits)
        } else {
            if person.allows_path(true) {
                self.walk(marker, person, habits);
                self.idle = None;
            }
            Outcome::Continues
        }
    }

    fn go_on_far_away<R: Resident<Path = P>>(&mut self, person: &mut R, habits: &Habits) {
        if let Some(marker) = self.marker.filter(|&marker| person.presence(marker).is_some()) {
            if self.path != person.path() {
                self.path = None;
            }
            if self.path.is_none() {
                self.walk(marker, person, habits);
            }
        }
        self.idle = None;
    }

    fn walk<R: Resident<Path = P>>(&mut self, marker: ReferenceKey, person: &mut R, habits: &Habits) {
        let Some(presence) = person.presence(marker) else { return };
        self.path = Some(person.go(&Walk {
            position: presence.position,
            space: presence.space,
            radius: habits.arrival.marker,
            is_area: false,
            facing: Some((presence.angle.z, habits.arrival.marker_angle.to_radians())),
            manner: WalkManner::Ordinary,
        }));
    }

    /// Does what one does there.
    fn stay<R: Resident<Path = P>>(&mut self, marker: ReferenceKey, person: &mut R, habits: &Habits) -> Outcome {
        let reach = habits.arrival.marker;
        let is_near =
            between(person.me(), marker, person).is_some_and(|way| way.truncate().length_squared() <= reach * reach);
        if !is_near {
            self.stop(person);
            self.path = None;
            return Outcome::Continues;
        }
        let is_busy = self.idle.is_some() && !person.wants_new_idle();
        if is_busy || person.is_paralyzed() || self.next_at.seconds_left(person.now()) > 0.0 {
            return Outcome::Continues;
        }
        if person.path().is_some() && (person.waits_for_path() || !person.has_arrived()) {
            return Outcome::Continues;
        }

        let heading = |key| person.presence(key).map_or(0.0, |presence| presence.angle.z);
        let (wanted, own) = (heading(marker), heading(person.me()));
        let tolerance = habits.arrival.marker_angle.to_radians();
        if wrapped(wanted - own).abs() > tolerance {
            if person.turn(wanted, tolerance) {
                self.path = person.path();
            }
            return Outcome::Continues;
        }

        if self.next_at <= Moment::LONG_AGO {
            self.next_at = Moment::after(person.now(), 0.0);
        }
        let record = person.idle_marker(marker).cloned().unwrap_or_default();
        let did_something = self.idle.is_some();
        let mut outcome = if did_something { Outcome::Succeeded } else { Outcome::Continues };
        if person.idle().is_some() {
            person.act(Deed::StopIdle);
        } else if did_something && record.animations.flags & ONLY_ONCE != 0 {
            // They only stand there from now on.
        } else if record.animations.list.is_empty() {
            person.act(Deed::AimIdle(Some(marker)));
            if let Some(archetype) = record.archetype {
                person.act(Deed::ChangeArchetype(archetype));
                outcome = Outcome::Succeeded;
            } else if let Some(flavor) = record.flavor {
                person.act(Deed::ChangeFlavor(flavor));
                outcome = Outcome::Succeeded;
            } else if !person.play(None) {
                self.idle = None;
            }
        } else {
            self.do_something(marker, &record, person);
        }
        outcome
    }

    /// Chooses one of the idles of the marker, and begins it.
    fn do_something(&mut self, marker: ReferenceKey, record: &IdleMarker, person: &mut impl Resident<Path = P>) {
        let idles = person.possible_idles(marker);
        let count = idles.len() as u32;
        if count == 0 {
            return;
        }
        let number = if record.animations.flags & IN_SEQUENCE != 0 {
            u32::try_from(self.number + 1).ok().filter(|&next| next < count).unwrap_or(0)
        } else {
            person.random().below(count)
        };
        self.number = number as i32;
        self.idle = idles.get(number as usize).copied();
        if self.idle.is_some() && !person.play(self.idle) {
            self.idle = None;
        }
    }
}

/// Goes on to the marker. Somebody who is far from it goes as fast as their package wants it.
fn hurry(marker: ReferenceKey, person: &mut impl Resident, habits: &Habits) {
    /// At this distance, people slow down.
    const NEAR: f32 = 128.0;

    let distance_squared = between(person.me(), marker, person).map_or(f32::MAX, |way| way.length_squared());
    person.act(if distance_squared > NEAR * NEAR {
        Deed::Approach { distance_squared, radius: habits.arrival.marker }
    } else {
        Deed::Walk
    });
}
