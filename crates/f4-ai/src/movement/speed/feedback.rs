//! What animations hear about how somebody really gets along, which a wall or a crowd can change.

use std::f32::consts::TAU;

use f4_core::{
    maths::{heading, raw_heading},
    settings::settings,
};
use f4_navigation::walk::angles::wrapped;
use glam::Vec3;

settings! {
    /// When animations follow what somebody wants, and when what they do.
    pub struct FeedbackSettings {
        /// By how much the speed has to be off, in game units per second.
        speed: f32 = Ini("fMotionFeedbackMinSpeedDelta:Animation", 25.0),
        /// By how much the direction has to be off, in degrees.
        angle: f32 = Ini("fMotionFeedbackMinAngleDelta:Animation", 20.0),
        /// Who is slower stands.
        least_speed: f32 = Ini("fMotionFeedbackMinSpeed:Animation", 5.0),
        /// For how many seconds somebody has to get along as they want until it counts as undisturbed.
        calm: f32 = Ini("fMotionFeedbackMinTime:Animation", 0.5),
        /// Whether people give any.
        is_on: bool = Ini("bFeedbackToGraphFromCharacterController:Animation", true),
        /// Whether the player does.
        is_on_for_player: bool = Ini("bPlayerGraphFeedback:Controls", false),
    }
}

/// How somebody got along in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passage {
    /// How far they wanted to go along the axes of the world.
    pub wanted: Vec3,
    /// How far they got.
    pub got: Vec3,
    /// In which direction they go, seen from the body.
    pub direction: f32,
    /// The heading of the body.
    pub heading: f32,
}

/// What animations hear.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    /// How fast somebody goes, in game units per second.
    pub speed: f32,
    /// In which direction, seen from the body.
    pub direction: f32,
}

/// For how many seconds somebody has got along as they wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feedback(pub f32);

impl Feedback {
    /// Takes a frame, and says what animations hear of it: what somebody really does, or after some time without
    /// trouble what they want. Nothing if no time has passed.
    pub fn next(&mut self, passage: &Passage, seconds: f32, settings: &FeedbackSettings) -> Option<Seen> {
        if seconds.is_nan() || seconds <= 0.0 {
            return None;
        }
        let Some(heading) = heading(passage.got) else { return Some(Seen::default()) };
        let per_second = 1.0 / seconds;

        self.0 += seconds;
        if passage.is_disturbed(per_second, settings) {
            self.0 = 0.0;
        }
        Some(if self.0 < settings.calm {
            let speed = level_square(passage.got).sqrt() * per_second;
            let turn = wrapped(heading - passage.heading - passage.direction);
            passage.as_it_was(speed, turn, seconds, settings)
        } else {
            passage.as_wanted(per_second, settings)
        })
    }
}

impl Passage {
    /// Whether they got along otherwise than they wanted to.
    fn is_disturbed(&self, per_second: f32, settings: &FeedbackSettings) -> bool {
        /// Nobody has a direction who went less than a tenth of a unit. This is the square.
        const LEAST: f32 = 0.1 * 0.1;

        let difference = (self.got - self.wanted) * per_second;
        let turned = [self.got, self.wanted].map(|way| raw_heading(way).filter(|_| level_square(way) > LEAST));
        let turned = match turned {
            [Some(got), Some(wanted)] => wrapped(got - wanted),
            _ => 0.0,
        };
        level_square(difference) > settings.speed * settings.speed || turned.abs() > settings.angle.to_radians()
    }

    /// What they did. The direction changes by a full turn per second at most.
    fn as_it_was(&self, speed: f32, turn: f32, seconds: f32, settings: &FeedbackSettings) -> Seen {
        if speed < settings.least_speed {
            return Seen { speed: 0.0, direction: self.direction };
        }
        let most = TAU * seconds;
        Seen { speed, direction: turn.clamp(-most, most) + self.direction }
    }

    /// What they want.
    fn as_wanted(&self, per_second: f32, settings: &FeedbackSettings) -> Seen {
        let speed = self.wanted.length() * per_second;
        let direction = if speed > settings.least_speed {
            // Straight up or down has no direction.
            heading(self.wanted).map_or(0.0, |heading| heading - self.heading)
        } else {
            self.direction
        };
        Seen { speed, direction }
    }
}

/// The square of a length without its height.
fn level_square(way: Vec3) -> f32 {
    way.y * way.y + way.x * way.x
}
