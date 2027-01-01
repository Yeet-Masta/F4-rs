//! Whom the head turns to, and why.

use f4_core::settings::settings;
use f4_world::ReferenceKey;
use glam::Vec3;

settings! {
    /// How long somebody keeps to a target.
    pub struct LookSettings {
        /// Seconds for which a target without a special reason is kept.
        keep_time: f32 = Game("fAIHoldDefaultHeadTrackTimer", 5.0),
        /// Seconds by which the head follows the eyes to a new target.
        head_delay: f32 = Game("fTimeBetweenHeadtrackSelectAndEyeMove", 0.4),
    }
}

/// Why somebody looks at something. The later ones count more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// They have nothing better to look at.
    Default,
    /// Something that they do, such as to greet somebody. Only actors are looked at for this.
    Action,
    /// They fight.
    Combat,
    /// They talk.
    Dialogue,
    /// A script or a scene wants it.
    Script,
    /// A procedure of their package wants it.
    Procedure,
}

impl Reason {
    /// All reasons, and the one that counts most is the last.
    pub const ALL: [Self; 6] =
        [Self::Default, Self::Action, Self::Combat, Self::Dialogue, Self::Script, Self::Procedure];
}

/// Whose attention it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    /// Somebody who can turn to every target.
    Anybody,
    /// The player in first person, who only looks at whom they talk to.
    FirstPerson {
        /// Whom they talk to.
        talks_to: Option<ReferenceKey>,
    },
}

/// What somebody looks at: at most one target for each reason, of which one counts.
///
/// Functions that change a target say whether another one counts now. If so, the eyes go there at once, by
/// [`Eyes::look_at_new_target`](super::Eyes::look_at_new_target), and the head later, by [`HeadDelay::start`].
#[derive(Clone, Debug, Default)]
pub struct Attention {
    targets: [Option<ReferenceKey>; Reason::ALL.len()],
    /// The target that counted when a target changed last.
    counts: Option<ReferenceKey>,
    /// Seconds until another default target may be chosen.
    keep: f32,
}

impl Attention {
    /// The target that counts, whoever the viewer is.
    pub fn target(&self) -> Option<ReferenceKey> {
        self.reason().and_then(|reason| self.target_for(reason))
    }

    /// Why they look at the target that counts.
    pub fn reason(&self) -> Option<Reason> {
        Reason::ALL.into_iter().rev().find(|&reason| self.target_for(reason).is_some())
    }

    /// The target for one reason.
    pub fn target_for(&self, reason: Reason) -> Option<ReferenceKey> {
        self.targets[reason as usize]
    }

    /// The target that the eyes and the head have gone to.
    pub fn followed(&self) -> Option<ReferenceKey> {
        self.counts
    }

    /// Looks at `target` for some reason.
    #[must_use = "the eyes and the head have to follow"]
    pub fn look_at(&mut self, reason: Reason, target: ReferenceKey, viewer: Viewer) -> bool {
        self.targets[reason as usize] = Some(target);
        self.follow(viewer)
    }

    /// Looks at `target` because a script wants it, and at nothing else.
    #[must_use = "the eyes and the head have to follow"]
    pub fn look_only_at(&mut self, target: ReferenceKey, viewer: Viewer) -> bool {
        let forgot = self.forget_all(viewer);
        self.look_at(Reason::Script, target, viewer) || forgot
    }

    /// Ends a reason to look at something.
    #[must_use = "the eyes and the head have to follow"]
    pub fn end(&mut self, reason: Reason, viewer: Viewer) -> bool {
        self.targets[reason as usize] = None;
        if reason == Reason::Script {
            self.keep = 0.0;
        }
        self.follow(viewer)
    }

    /// Ends a reason to look at something, but goes on looking there until there is something better.
    #[must_use = "the eyes and the head have to follow"]
    pub fn end_slowly(&mut self, reason: Reason, viewer: Viewer, settings: &LookSettings) -> bool {
        if let Some(target) = self.targets[reason as usize].take() {
            self.targets[Reason::Default as usize] = Some(target);
        }
        let keeps = match reason {
            Reason::Dialogue => true,
            Reason::Procedure => self.target_for(Reason::Default).is_some(),
            Reason::Default | Reason::Action | Reason::Combat | Reason::Script => false,
        };
        if keeps {
            self.keep = settings.keep_time;
        }
        self.follow(viewer)
    }

    /// Ends all reasons.
    #[must_use = "the eyes and the head have to follow"]
    pub fn forget_all(&mut self, viewer: Viewer) -> bool {
        self.targets = Default::default();
        self.follow(viewer)
    }

    /// Stops looking at whatever is not `there` any more. To be called in each frame.
    #[must_use = "the eyes and the head have to follow"]
    pub fn forget_missing(&mut self, viewer: Viewer, there: impl Fn(ReferenceKey) -> bool) -> bool {
        let mut is_missing = false;
        for target in &mut self.targets {
            is_missing |= target.take_if(|&mut target| !there(target)).is_some();
        }
        is_missing && self.follow(viewer)
    }

    /// Keeps the default target for some time from now.
    pub fn keep_default(&mut self, settings: &LookSettings) {
        self.keep = settings.keep_time;
    }

    /// Lets time pass for [`can_choose_default`](Self::can_choose_default).
    pub fn pass_time(&mut self, seconds: f32) {
        self.keep -= seconds;
    }

    /// Whether another default target may be chosen now.
    pub fn can_choose_default(&self) -> bool {
        self.keep < 0.0 && self.reason().is_none_or(|reason| reason == Reason::Default)
    }

    /// Whether nothing keeps them from turning to somebody for an [action](Reason::Action).
    pub fn can_act(&self) -> bool {
        self.reason().is_none_or(|reason| reason == Reason::Default)
    }

    /// Finds out whether another target counts now, and remembers it.
    fn follow(&mut self, viewer: Viewer) -> bool {
        let target = self.target().filter(|&target| match viewer {
            Viewer::Anybody => true,
            Viewer::FirstPerson { talks_to } => talks_to == Some(target),
        });
        std::mem::replace(&mut self.counts, target) != target
    }
}

/// The place that the head turns to. It gets a new one a little later than the eyes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeadDelay {
    place: Vec3,
    turns: bool,
    waiting: Option<Waiting>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Waiting {
    left: f32,
    place: Vec3,
}

impl HeadDelay {
    /// The place that the head turns to, if it turns to any.
    pub fn place(&self) -> Option<Vec3> {
        self.turns.then_some(self.place)
    }

    /// Keeps the head where it is for a moment, as there is a new target.
    ///
    /// If it waits already, the time goes on from there.
    pub fn start(&mut self, settings: &LookSettings) {
        let left = self.waiting.map_or(settings.head_delay, |waiting| waiting.left);
        self.waiting = Some(Waiting { left, place: Vec3::ZERO });
    }

    /// Turns the head to where the target is now, once the wait is over. To be called in each frame.
    ///
    /// The place changes only for somebody who `is_processed`, which means that their AI runs.
    pub fn turn_to(&mut self, place: Vec3, is_processed: bool) {
        if let Some(waiting) = &mut self.waiting {
            waiting.place = place;
        } else {
            self.turns = true;
            if is_processed {
                self.place = place;
            }
        }
    }

    /// Lets time pass.
    pub fn update(&mut self, seconds: f32, is_processed: bool) {
        let Some(waiting) = &mut self.waiting else { return };
        waiting.left -= seconds;
        if waiting.left < 0.0 {
            if self.turns && is_processed {
                self.place = waiting.place;
            }
            self.waiting = None;
        }
    }

    /// Lets go of the target.
    pub fn stop(&mut self) {
        self.turns = false;
        self.waiting = None;
    }
}

#[cfg(test)]
mod tests {
    use slotmap::SlotMap;

    use super::*;

    fn two_targets() -> [ReferenceKey; 2] {
        let mut references = SlotMap::with_key();
        [references.insert(()), references.insert(())]
    }

    #[test]
    fn the_last_reason_counts_most() {
        let [friend, door] = two_targets();
        let mut attention = Attention::default();
        assert!(attention.look_at(Reason::Procedure, door, Viewer::Anybody));
        assert!(!attention.look_at(Reason::Dialogue, friend, Viewer::Anybody));
        assert_eq!((attention.target(), attention.reason()), (Some(door), Some(Reason::Procedure)));
        assert!(attention.end(Reason::Procedure, Viewer::Anybody));
        assert_eq!(attention.target(), Some(friend));
        assert!(attention.forget_missing(Viewer::Anybody, |key| key != friend));
        assert_eq!(attention.target(), None);
    }

    #[test]
    fn who_was_spoken_to_is_looked_at_a_little_longer() {
        let [friend, _] = two_targets();
        let mut attention = Attention::default();
        assert!(attention.look_at(Reason::Dialogue, friend, Viewer::Anybody));
        assert!(!attention.end_slowly(Reason::Dialogue, Viewer::Anybody, &LookSettings::default()));
        assert_eq!(attention.target_for(Reason::Default), Some(friend));
        attention.pass_time(5.0);
        assert!(!attention.can_choose_default());
        attention.pass_time(0.1);
        assert!(attention.can_choose_default());
    }

    #[test]
    fn in_first_person_only_the_partner_counts() {
        let [friend, door] = two_targets();
        let viewer = Viewer::FirstPerson { talks_to: Some(friend) };
        let mut attention = Attention::default();
        assert!(!attention.look_at(Reason::Default, door, viewer));
        assert!(attention.look_at(Reason::Dialogue, friend, viewer));
        assert_eq!(attention.followed(), Some(friend));
    }

    #[test]
    fn the_head_follows_later() {
        let mut head = HeadDelay::default();
        head.start(&LookSettings::default());
        head.turn_to(Vec3::X, true);
        assert_eq!(head.place(), None);
        head.update(0.5, true);
        head.turn_to(Vec3::Y, true);
        assert_eq!(head.place(), Some(Vec3::Y));
        head.stop();
        assert_eq!(head.place(), None);
    }
}
