//! To look at somebody, or at one after the other.

use f4_core::{maths, settings::settings};
use f4_formats::Result;
use f4_save::{Reader, Writer};
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{Given, User, apart, load_time, save_time};
use crate::packages::tree::Outcome;

settings! {
    /// How exactly people turn to what they look at.
    pub struct Facing {
        /// How many degrees do not matter.
        tolerance: f32 = Game("fDefaultAngleTolerance", 5.0),
    }
}

/// Somebody who can look at others.
pub trait Onlooker: User {
    /// The time on the clock of the AI, in seconds.
    fn now(&self) -> f32;
    /// Where they are.
    fn position(&self) -> Vec3;
    /// Where something is.
    fn position_of(&self, reference: ReferenceKey) -> Vec3;

    /// Turns their head to somebody because the procedure wants it.
    fn look_at(&mut self, reference: ReferenceKey);
    /// Lets their body follow their head while they are in a scene.
    fn follow_head(&mut self);
    /// Ends both. They may look at somebody else at once.
    fn look_away(&mut self);
    /// Turns their body to a position, until no more than `tolerance` is missing, in radians.
    fn turn_to(&mut self, position: Vec3, tolerance: f32);
}

/// How somebody is to look at the first input.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Order {
    /// Whether the body follows the head in a scene.
    pub follows_head: bool,
    /// After how many seconds they look at the next one, at least and at most. If both are 0, they never do.
    pub pause: (f32, f32),
    /// Whether they turn their whole body, and are done then.
    pub turns_body: bool,
}

impl From<Given<'_>> for Order {
    fn from(given: Given<'_>) -> Self {
        let seconds = |place| given.float(place).unwrap_or(0.0).max(0.0);
        Self { follows_head: given.is_on(1), pause: (seconds(2), seconds(3)), turns_body: given.is_on(4) }
    }
}

/// What is remembered of somebody who looks at others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaze {
    /// When they look at the next one, on the clock of the AI.
    pub next_at: f32,
    /// Whether they look at somebody already.
    pub has_begun: bool,
}

impl Default for Gaze {
    fn default() -> Self {
        Self { next_at: f32::MIN, has_begun: false }
    }
}

impl Gaze {
    /// Goes on for a frame.
    pub fn go_on(&mut self, order: &Order, settings: &Facing, person: &mut impl Onlooker) -> Outcome {
        if !person.closeness().is_some_and(|closeness| closeness.is_near()) {
            return Outcome::Continues;
        }
        let had_begun = std::mem::replace(&mut self.has_begun, true);
        let (least, most) = order.pause;
        let now = person.now();
        if self.next_at - now <= 0.0 && (least > 0.0 || most > 0.0) {
            self.next_at = now + person.random().between(least, most);
            if had_begun {
                person.next_target(0);
                while person.target(0).is_none() && person.has_next_target(0) {
                    person.next_target(0);
                }
            }
        }
        let Some(target) = person.target(0) else { return Outcome::Succeeded };
        person.look_at(target.reference);
        if order.turns_body {
            if !person.is_walking() {
                let (position, tolerance) = (person.position_of(target.reference), settings.tolerance.to_radians());
                // What is exactly where they are is in no direction, and the original then takes a huge number.
                let heading = maths::heading(position - person.position()).unwrap_or(f32::MAX);
                if apart(heading - person.heading()).abs() < tolerance {
                    return Outcome::Succeeded;
                }
                person.turn_to(position, tolerance);
            }
        } else if order.follows_head {
            person.follow_head();
        }
        Outcome::Continues
    }

    /// Ends it, as they do something else now.
    pub fn stop(self, person: &mut impl Onlooker) {
        person.look_away();
    }

    /// Writes what is remembered. `now` is the time on the clock of the AI.
    pub fn save(&self, now: f32, writer: &mut Writer<'_>) {
        save_time(self.next_at, now, writer);
        writer.bytes([u8::from(self.has_begun)]);
    }

    /// Reads what is remembered. `now` is the time on the clock of the AI.
    ///
    /// # Errors
    ///
    /// If the data ends too early.
    pub fn load(now: f32, reader: &mut Reader<'_>) -> Result<Self> {
        Ok(Self { next_at: load_time(now, reader)?, has_begun: reader.read::<u8>()? != 0 })
    }
}
