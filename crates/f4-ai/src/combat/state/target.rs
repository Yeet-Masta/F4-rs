//! What a fighter knows of their target.

use f4_core::settings::settings;
use f4_world::time::{Clock, TimeStamp};
use glam::Vec3;

use super::is_later;
use crate::detection::{Awareness, BodyPart};

/// What the whole group knows of a target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    /// Whether somebody of the group notices the target.
    pub is_detected: bool,
    /// Whether the group has lost the target.
    pub is_lost: bool,
    /// Whether the group knows where the target is.
    pub is_known: bool,
    /// Whether the group has an idea of where the target is.
    pub is_suspected: bool,
    /// Whether somebody of the group went to look.
    pub is_investigated: bool,
    /// Whether it is certain that the target is there.
    pub is_confirmed: bool,
    /// When somebody of the group noticed the target last.
    pub detected_at: TimeStamp,
}

impl Report {
    /// Nothing is known, as of somebody who is not a target of the group.
    pub const NOTHING: Self = Self {
        is_detected: false,
        is_lost: false,
        is_known: false,
        is_suspected: false,
        is_investigated: false,
        is_confirmed: false,
        detected_at: TimeStamp::NEVER,
    };
}

/// Where somebody was at some time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trace {
    /// Where.
    pub place: Vec3,
    /// When.
    pub at: TimeStamp,
}

/// Where the group had its target last.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traces {
    /// Where somebody saw them.
    pub seen: Trace,
    /// Where somebody noticed them.
    pub detected: Trace,
    /// Where they were while the group knew it.
    pub known: Trace,
    /// Whether the group has an idea of where they are.
    pub is_suspected: bool,
}

settings! {
    /// How long a fighter remembers that they saw their target.
    pub struct VisibilitySettings {
        /// How much better the fighter sees the target each second while nothing is between them. 1 is the best.
        growth: f32 = Game("fCombatTargetVisibilityGrowthRate", 0.15),
        /// How much worse each second while something is.
        decay: f32 = Game("fCombatTargetVisibilityDecayRate", 0.1),
        /// For so many seconds it matters where the fighter saw the target last.
        valid: f32 = Game("fCombatTargetValidLastSeenTime", 60.0),
    }

    /// When a fighter really fights their target, and does not only look for them.
    pub struct Engagement {
        /// So many seconds after the fighter saw the target, whatever happens.
        min_time: f32 = Game("fCombatTargetEngagedLastSeenTimeMin", 3.0),
        /// So many seconds if the target is still near that place.
        max_time: f32 = Game("fCombatTargetEngagedLastSeenTimeMax", 8.0),
        /// How near that is.
        distance: f32 = Game("fCombatTargetEngagedLastSeenDistance", 128.0),
    }
}

/// What a fighter knows of their target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetSight {
    /// What the group knows.
    pub report: Report,
    /// Whether the target is before the fighter's eyes.
    pub is_in_sight: bool,
    /// Whether nothing is between them, wherever the fighter looks.
    pub is_unobstructed: bool,
    /// Whether something is between them, also if the group does not know where the target is.
    pub is_obstructed: bool,
    /// The part of the target that is not hidden.
    pub visible_part: Option<BodyPart>,
    /// Where the target was when the fighter saw them last.
    pub seen_place: Vec3,
    /// Where the visible part was at that time.
    pub visible_place: Vec3,
    /// When that was.
    pub seen_at: TimeStamp,
    /// When something was between them last.
    pub obstructed_at: TimeStamp,
    /// How well the fighter sees the target, from 0 to 1. It changes slowly.
    pub visibility: f32,
}

impl TargetSight {
    /// Nothing is known, as after a change of the target.
    const CHANGED: Self = Self {
        report: Report::NOTHING,
        is_in_sight: false,
        is_unobstructed: false,
        is_obstructed: true,
        visible_part: None,
        seen_place: Vec3::ZERO,
        visible_place: Vec3::ZERO,
        seen_at: TimeStamp::NEVER,
        obstructed_at: TimeStamp::NEVER,
        visibility: 1.0,
    };

    /// Nothing is known at the beginning of a fight, when the target counts as lost.
    pub const UNKNOWN: Self = Self { report: Report { is_lost: true, ..Report::NOTHING }, ..Self::CHANGED };

    /// Forgets everything, as the fighter has another target now.
    pub fn forget(&mut self) {
        *self = Self::CHANGED;
    }

    /// Takes in what the group and the fighter noticed of the target. Says whether the fighter sees them.
    pub fn notice(&mut self, report: Report, awareness: &Awareness, clock: Clock) -> bool {
        self.report = report;
        self.is_obstructed = !awareness.unobstructed;
        self.is_in_sight = report.is_known && awareness.in_sight;
        self.is_unobstructed = report.is_known && awareness.unobstructed;
        self.visible_part = awareness.visible_part.filter(|_| report.is_known);
        if self.is_unobstructed {
            self.seen_at = TimeStamp::now(clock);
            self.seen_place = awareness.unobstructed_place;
            self.visible_place = awareness.visible_place;
        }
        if self.is_obstructed {
            self.obstructed_at = TimeStamp::now(clock);
        }
        self.is_unobstructed
    }

    /// Lets time pass for how well the fighter sees the target. That stays the same for somebody in cover who does not
    /// look out of it.
    pub fn update_visibility(&mut self, seconds: f32, settings: &VisibilitySettings) {
        let rate = if self.is_unobstructed { settings.growth } else { -settings.decay };
        self.visibility = (self.visibility + seconds * rate).clamp(0.0, 1.0);
    }

    /// Where the fighter saw a part of the target last, if that was not too long ago.
    ///
    /// `visible_now` gives where the visible part is at this moment, if the target is still there.
    pub fn last_visible_place(
        &self,
        visible_now: impl FnOnce(Option<BodyPart>) -> Option<Vec3>,
        settings: &VisibilitySettings,
        clock: Clock,
    ) -> Option<Vec3> {
        if self.seen_at.elapsed(clock) >= settings.valid {
            return None;
        }
        let now = if self.is_in_sight { visible_now(self.visible_part) } else { None };
        Some(now.unwrap_or(self.visible_place))
    }

    /// Where the target is, as far as the group knows: `target` is where they really are, and `last_known` where they
    /// were when the group knew it last.
    pub fn known_place(&self, target: Vec3, last_known: Option<Vec3>) -> Option<Vec3> {
        if self.report.is_known { Some(target) } else { last_known }
    }

    /// Where the target could be: where they are if the group knows it, or the last trace if the group has an idea.
    pub fn suspected_place(&self, target: Vec3, traces: Option<&Traces>) -> Option<Vec3> {
        if self.report.is_known {
            return Some(target);
        }
        let traces = traces.filter(|traces| traces.is_suspected)?;
        let is_seen_last = is_later(traces.seen.at, traces.detected.at);
        Some(if is_seen_last { traces.seen.place } else { traces.detected.place })
    }

    /// Where the fighter believes the target to be. Without any trace that is where the target is.
    pub fn place(&self, target: Vec3, traces: Option<&Traces>) -> Vec3 {
        let Some(Traces { detected, known, .. }) = traces.filter(|_| !self.report.is_known) else { return target };
        if detected.at == TimeStamp::NEVER && known.at == TimeStamp::NEVER {
            target
        } else if is_later(detected.at, known.at) {
            detected.place
        } else {
            known.place
        }
    }

    /// Whether the fighter really fights the target. `target` is where the target is.
    pub fn is_engaged(&self, is_in_cover: bool, target: Vec3, settings: &Engagement, clock: Clock) -> bool {
        let Report { is_known, is_lost, .. } = self.report;
        let elapsed = self.seen_at.elapsed(clock);
        let is_near = || (target - self.seen_place).length_squared() < settings.distance * settings.distance;
        elapsed < settings.min_time
            || is_known && !self.is_obstructed
            || !is_lost && is_in_cover
            || is_known && elapsed < settings.max_time && is_near()
    }

    /// Whether the fighter saw the target a moment ago.
    pub fn was_seen_recently(&self, clock: Clock) -> bool {
        const RECENTLY: f32 = 15.0;
        self.seen_at.elapsed(clock) < RECENTLY
    }
}

#[cfg(test)]
mod tests {
    use f4_world::time::{Clock, TimeStamp};
    use glam::Vec3;

    use super::{Report, TargetSight, Trace, Traces};
    use crate::detection::{Awareness, BodyPart};

    #[test]
    fn what_a_fighter_sees_only_counts_if_the_group_knows_it() {
        let mut clock = Clock::default();
        clock.advance(5.0);
        let seen = Awareness {
            in_sight: true,
            unobstructed: true,
            visible_part: Some(BodyPart::Head),
            unobstructed_place: Vec3::X,
            visible_place: Vec3::Y,
            ..Awareness::default()
        };
        let mut target = TargetSight::UNKNOWN;
        assert!(!target.notice(Report::NOTHING, &seen, clock));
        assert_eq!((target.is_obstructed, target.visible_part, target.seen_at), (false, None, TimeStamp::NEVER));

        assert!(target.notice(Report { is_known: true, ..Report::NOTHING }, &seen, clock));
        assert_eq!((target.seen_place, target.visible_place), (Vec3::X, Vec3::Y));
        assert_eq!((target.visible_part, target.seen_at), (Some(BodyPart::Head), TimeStamp::now(clock)));
    }

    #[test]
    fn the_last_trace_says_where_the_target_could_be() {
        let trace = |place, seconds| Trace { place, at: TimeStamp::from_now(seconds, Clock::default()) };
        let traces = Traces {
            seen: trace(Vec3::X, 1.0),
            detected: trace(Vec3::Y, 2.0),
            known: trace(Vec3::Z, 3.0),
            is_suspected: true,
        };
        let target = TargetSight::UNKNOWN;
        assert_eq!(target.suspected_place(Vec3::ONE, Some(&traces)), Some(Vec3::Y));
        assert_eq!(target.place(Vec3::ONE, Some(&traces)), Vec3::Z);
        assert_eq!(target.place(Vec3::ONE, Some(&Traces::default())), Vec3::ONE);
        assert_eq!(target.suspected_place(Vec3::ONE, Some(&Traces { is_suspected: false, ..traces })), None);
    }
}
