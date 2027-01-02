//! What the plugins' animations do to somebody, as a [`Candidate`].

use f4_core::settings::settings;
use glam::Vec3;

use super::{
    angles::all_wrapped,
    choice::{Candidate, Release},
    correction::{Movement, Window},
    smoothing::higher,
};

settings! {
    /// When animations can be corrected.
    pub struct ClipSettings {
        /// How many seconds before its end an animation cannot be corrected any more.
        last_moments: f32 = Ini("fTweenerAnimDurationOffset:Pathfinding", 0.1),
    }
}

/// What an animation can announce while it plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    /// The way can be corrected from now on.
    CorrectionStart,
    /// The way cannot be corrected any more.
    CorrectionEnd,
    /// The turn can be corrected from now on.
    TurnCorrectionStart,
    /// The turn cannot be corrected any more.
    TurnCorrectionEnd,
    /// Somebody can turn by themselves from now on.
    Release,
    /// A foot is on the ground. With these, animations of walking go on with the right foot.
    Footstep(Footstep),
}

/// Which foot comes down in an animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Footstep {
    /// The left one.
    Left,
    /// The right one.
    Right,
    /// The left one for the second time.
    SecondLeft,
    /// The right one for the second time.
    SecondRight,
}

impl Event {
    /// The name that it has in animations.
    pub fn name(self) -> &'static str {
        match self {
            Self::CorrectionStart => "PathTweenerStart",
            Self::CorrectionEnd => "PathTweenerEnd",
            Self::TurnCorrectionStart => "PathTweenerRotateStart",
            Self::TurnCorrectionEnd => "PathTweenerRotateEnd",
            Self::Release => "StartAllowRotation",
            Self::Footstep(Footstep::Left) => "SyncLeft",
            Self::Footstep(Footstep::Right) => "SyncRight",
            Self::Footstep(Footstep::SecondLeft) => "SyncLeft2",
            Self::Footstep(Footstep::SecondRight) => "SyncRight2",
        }
    }
}

/// How an animation moves somebody of a certain size from its start to its end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Whole {
    /// How far it moves them.
    pub translation: Vec3,
    /// How far it turns them.
    pub rotation: Vec3,
    /// How fast it moves at its start and its end.
    pub velocities: [Vec3; 2],
    /// How fast it turns at its start and its end.
    pub turns: [Vec3; 2],
    /// How long it takes, in seconds.
    pub duration: f32,
}

/// An animation that can move somebody.
pub trait Clip {
    /// What it does in total. There is nothing for one that does not move anybody.
    fn whole(&self) -> Option<Whole>;

    /// How far it has turned somebody after some seconds.
    fn angles_at(&self, seconds: f32) -> Option<Vec3>;

    /// How it moves somebody after some seconds.
    fn release_at(&self, seconds: f32) -> Release;

    /// When it announces something, in seconds from its start.
    fn event(&self, event: Event) -> Option<f32>;
}

/// What an animation would do as an answer to a request. Nothing if it does not move anybody, or if it has to be corrected
/// and is too short for that.
pub fn candidate<A>(
    animation: A,
    clip: &impl Clip,
    is_corrected: bool,
    settings: &ClipSettings,
) -> Option<Candidate<A>> {
    let Whole { translation, rotation, velocities, turns, duration } = clip.whole()?;
    let average_turn = average_turn(clip, rotation, duration)?;
    if is_corrected && settings.last_moments >= duration {
        return None;
    }
    let [window, turn_window] = windows(clip, duration, settings);
    let [start_velocity, end_velocity] = velocities;
    let [start_turn, end_turn] = turns;
    let movement = Movement {
        translation,
        rotation,
        start_velocity,
        end_velocity,
        start_turn,
        end_turn,
        duration,
        window,
        turn_window,
    };
    let release = clip.event(Event::Release).map(|seconds| clip.release_at(seconds));
    let steps = [Footstep::Left, Footstep::Right, Footstep::SecondLeft, Footstep::SecondRight]
        .map(|step| clip.event(Event::Footstep(step)));
    Some(Candidate { animation, movement, average_turn, release, steps })
}

/// How fast an animation turns. It is measured in two halves, so that one of more than half a turn is not mixed up with one
/// to the other side.
fn average_turn(clip: &impl Clip, rotation: Vec3, duration: f32) -> Option<Vec3> {
    let half = duration * 0.5;
    if half <= 0.0 {
        return None;
    }
    let middle = clip.angles_at(half)?;
    let [first, second] = [middle, rotation - middle].map(|turn| all_wrapped(turn) * (1.0 / half));
    Some((first + second) * 0.5)
}

/// When the way and the turn can be corrected. An animation can say so, or it is always but for its end.
fn windows(clip: &impl Clip, duration: f32, settings: &ClipSettings) -> [Window; 2] {
    let until = duration - settings.last_moments;
    let start = clip.event(Event::CorrectionStart).unwrap_or(0.0);
    let end = clip.event(Event::CorrectionEnd).unwrap_or(higher(until, 0.0));
    let turn_window = Window {
        start: clip.event(Event::TurnCorrectionStart).unwrap_or(start),
        end: clip.event(Event::TurnCorrectionEnd).unwrap_or(end),
    };
    let window = if start >= end {
        Window { start: 0.0, end: if until > 0.0 { until } else { duration } }
    } else {
        Window { start, end }
    };
    [window, turn_window]
}

#[cfg(test)]
mod tests {
    use std::f32::consts::PI;

    use glam::Vec3;

    use super::{Clip, ClipSettings, Event, Release, Whole, candidate};
    use crate::walk::correction::Window;

    /// Turns three quarters to the right in two seconds.
    struct Turn(Vec<(Event, f32)>);

    impl Clip for Turn {
        fn whole(&self) -> Option<Whole> {
            Some(Whole { rotation: Vec3::Z * -0.5 * PI, duration: 2.0, ..Whole::default() })
        }

        fn angles_at(&self, seconds: f32) -> Option<Vec3> {
            Some(Vec3::Z * 0.75 * PI * seconds)
        }

        fn release_at(&self, seconds: f32) -> Release {
            Release { translation: Vec3::Y * seconds, ..Release::default() }
        }

        fn event(&self, event: Event) -> Option<f32> {
            self.0.iter().find(|(other, _)| *other == event).map(|(_, seconds)| *seconds)
        }
    }

    #[test]
    fn long_turns_keep_their_side() {
        let turn = candidate((), &Turn(vec![]), true, &ClipSettings::default()).unwrap();
        assert!((turn.average_turn.z - 0.75 * PI).abs() < 1e-5, "{}", turn.average_turn);
        assert_eq!(turn.movement.window, Window { start: 0.0, end: 1.9 });
        assert_eq!(turn.release, None);
    }

    #[test]
    fn animations_say_when_they_can_be_corrected() {
        let events = vec![(Event::CorrectionStart, 0.5), (Event::CorrectionEnd, 0.25), (Event::Release, 1.5)];
        let turn = candidate((), &Turn(events), true, &ClipSettings::default()).unwrap();
        assert_eq!(turn.movement.window, Window { start: 0.0, end: 1.9 }, "an end before the start does not count");
        assert_eq!(turn.movement.turn_window, Window { start: 0.5, end: 0.25 });
        assert_eq!(turn.release.map(|release| release.translation.y), Some(1.5));
        assert!(candidate((), &Turn(vec![]), true, &ClipSettings { last_moments: 2.0 }).is_none());
    }
}
