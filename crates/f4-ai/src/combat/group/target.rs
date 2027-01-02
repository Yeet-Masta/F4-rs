//! What a group knows of somebody whom it fights.

use bitflags::bitflags;
use f4_core::settings::settings;
use f4_world::{
    ActorKey,
    time::{Clock, TimeStamp},
};
use glam::Vec3;

use super::{is_later, strength::Strength};
use crate::{
    combat::state::{Place, Report, Trace, Traces},
    detection::{Awareness, Levels},
};

/// No place at all.
pub(super) const NOWHERE: Place = Place { position: Vec3::ZERO, space: None };

/// Where somebody was at some time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sighting {
    /// Where.
    pub place: Place,
    /// When.
    pub at: TimeStamp,
}

impl Sighting {
    /// Never seen.
    pub const NEVER: Self = Self { place: NOWHERE, at: TimeStamp::NEVER };

    pub(super) fn now(place: Place, clock: Clock) -> Self {
        Self { place, at: TimeStamp::now(clock) }
    }

    /// Whether it ever was.
    pub fn is_any(&self) -> bool {
        self.at != TimeStamp::NEVER
    }

    /// The place, if that was less than so many seconds ago.
    pub fn place_within(&self, seconds: f32, clock: Clock) -> Option<Place> {
        (self.at.elapsed(clock) < seconds).then_some(self.place)
    }

    fn keep_later(&mut self, other: &Self) {
        if is_later(other.at, self.at) {
            *self = *other;
        }
    }

    fn trace(&self) -> Trace {
        Trace { place: self.place.position, at: self.at }
    }
}

bitflags! {
    /// What is true of a target for now. Saves have the same bits.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(super) struct Marks: u32 {
        /// The group knows where the target is.
        const KNOWN = 1 << 16;
        /// The group lost the target.
        const LOST = 1 << 17;
        /// The member who notices most has the target before their eyes.
        const IN_SIGHT = 1 << 18;
        /// Nothing is between that member and the target.
        const UNOBSTRUCTED = 1 << 19;
        /// The group has an idea of where the target is.
        const SUSPECTED = 1 << 20;
        /// It is certain that the target is there.
        const CONFIRMED = 1 << 21;
        /// Somebody went to look at the last trace.
        const INVESTIGATED = 1 << 22;
    }
}

settings! {
    /// How long a group knows where its target is, and when it gives up.
    pub struct KnowledgeSettings {
        /// So many seconds after the target was noticed the group still knows where it is.
        known_time: f32 = Game("fCombatDetectionKnownTimeLimit", 10.0),
        /// If the target has not gone farther than this.
        known_distance: f32 = Game("fCombatDetectionKnownDistanceLimit", 768.0),
        /// After so many seconds without knowing where it is, the target is lost.
        lost_time: f32 = Game("fCombatDetectionLostTimeLimit", 10.0),
        /// Who is so near to where the target was sees that it is gone.
        check_distance: f32 = Game("fCombatDetectionLostCheckKnownDistance", 256.0),
        /// For so many seconds the group suspects a target that it knew.
        suspected_time: f32 = Game("fCombatDetectionSuspectedKnownTimeLimit", 5.0),
        /// For so many seconds it suspects a target that attacked.
        suspected_attack_time: f32 = Game("fCombatDetectionSuspectedAttackTimeLimit", 15.0),
        /// How far from the last trace a target may be to be the one that is suspected there.
        suspected_distance: f32 = Game("fCombatDetectionSuspectedDistanceLimit", 192.0),
        /// An attack confirms a target that has been suspected for so many seconds.
        confirmed_time: f32 = Game("fCombatDetectionConfirmedAttackTime", 3.0),
        /// An attack sooner after the last one than this is no news.
        attack_time: f32 = Game("fCombatDetectionAttackDuplicateTimeThreshold", 1.0),
        /// Unless it came from farther away than this.
        attack_distance: f32 = Game("fCombatDetectionAttackDuplicateDistanceThreshold", 192.0),
        /// A noise sooner after the last one than this is no news.
        event_time: f32 = Game("fCombatDetectionEventDuplicateTimeThreshold", 3.0),
        /// Unless it came from farther away than this.
        event_distance: f32 = Game("fCombatDetectionEventDuplicateDistanceThreshold", 64.0),
        /// A group that flees forgets a lost target after so many seconds without a trace.
        fleeing_forget_time: f32 = Game("fCombatDetectionFleeingLostRemoveTime", 30.0),
        /// Any other group forgets it after so many, if nobody fights it.
        forget_time: f32 = Game("fCombatDetectionLostRemoveTime", 30.0),
        /// After so many it also forgets one whom somebody fights.
        far_forget_time: f32 = Game("fCombatDetectionLostRemoveDistanceTime", 60.0),
        /// If nobody is as near to the target as this.
        far_forget_distance: f32 = Game("fCombatDetectionLostRemoveDistance", 4096.0),
    }
}

/// Somebody whom a group fights, and what the group knows of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    /// Who it is.
    pub actor: ActorKey,
    /// How strong they are against the group.
    pub strength: Strength,
    /// How much the group notices of them at the moment.
    pub levels: Levels,
    /// How well they are hidden. As long as there are any points left, the group does not know for sure that it saw
    /// them.
    pub stealth_points: f32,
    /// Where they were while the group knew it last.
    pub known: Sighting,
    /// Where they were when somebody noticed them last.
    pub detected: Sighting,
    /// Where they were when nothing was between them and a member last.
    pub seen: Sighting,
    /// Where the part of them was at that time that could be seen.
    pub visible_place: Place,
    /// From where they attacked last, as far as the group knows.
    pub attacked: Sighting,
    /// Where they made a noise last.
    pub heard: Sighting,
    /// Since when the group has an idea of where they are.
    pub suspected_at: TimeStamp,
    /// Since when they are lost.
    pub lost_at: TimeStamp,
    /// The member who notices most of them.
    pub(super) observer: Option<ActorKey>,
    /// How many members fight them.
    pub attackers: u16,
    pub(super) marks: Marks,
}

impl Target {
    /// Somebody of whom nothing is known. `most_points` is how many stealth points there can be.
    pub(super) fn new(actor: ActorKey, most_points: f32) -> Self {
        Self {
            actor,
            strength: Strength::UNKNOWN,
            levels: Levels::NOTHING,
            // With all points, a group that searches would forget them at once.
            stealth_points: most_points - 1.0,
            known: Sighting::NEVER,
            detected: Sighting::NEVER,
            seen: Sighting::NEVER,
            visible_place: NOWHERE,
            attacked: Sighting::NEVER,
            heard: Sighting::NEVER,
            suspected_at: TimeStamp::NEVER,
            lost_at: TimeStamp::NEVER,
            observer: None,
            attackers: 0,
            marks: Marks::empty(),
        }
    }

    /// Whether the group knows where they are.
    pub fn is_known(&self) -> bool {
        self.marks.contains(Marks::KNOWN)
    }

    /// Whether the group lost them.
    pub fn is_lost(&self) -> bool {
        self.marks.contains(Marks::LOST)
    }

    /// Whether the group has an idea of where they are.
    pub fn is_suspected(&self) -> bool {
        self.marks.contains(Marks::SUSPECTED)
    }

    /// Whether it is certain that they are there.
    pub fn is_confirmed(&self) -> bool {
        self.marks.contains(Marks::CONFIRMED)
    }

    /// Whether somebody went to look at their last trace.
    pub fn is_investigated(&self) -> bool {
        self.marks.contains(Marks::INVESTIGATED)
    }

    /// Whether the group noticed them or was attacked by them in this fight.
    pub fn is_observed(&self) -> bool {
        self.detected.is_any() || self.attacked.is_any()
    }

    /// How much the group sees of them. Somebody who is hidden or lost is at most suspicious. What is only heard does
    /// not count.
    pub fn level(&self) -> i16 {
        let level = self.levels.sight;
        if level > 0 && (self.stealth_points > 0.0 || self.is_lost()) { 0 } else { level }
    }

    /// What a member should know of them.
    pub fn report(&self) -> Report {
        Report {
            is_detected: self.level() > 0,
            is_lost: self.is_lost(),
            is_known: self.is_known(),
            is_suspected: self.is_suspected(),
            is_investigated: self.is_investigated(),
            is_confirmed: self.is_confirmed(),
            detected_at: self.detected.at,
        }
    }

    /// Where they were last.
    pub fn traces(&self) -> Traces {
        Traces { known: self.known.trace(), attacked: self.attacked.trace() }
    }

    /// How many seconds ago the group knew where they were: none if it does now.
    pub fn seconds_since_known(&self, clock: Clock) -> f32 {
        if self.is_known() { 0.0 } else { self.known.at.elapsed(clock) }
    }

    /// How many seconds ago there was a trace of them that makes them suspicious.
    pub fn seconds_since_suspected(&self, clock: Clock) -> f32 {
        self.seconds_since_known(clock).min(self.attacked.at.elapsed(clock))
    }

    /// Where the group suspects them: where they were known or from where they attacked, whichever was later. Nothing
    /// if both are older than so many seconds.
    pub fn suspected_place(&self, seconds: f32, clock: Clock) -> Option<Place> {
        // Of two that are as late, this takes the other one than `last_trace` does.
        let last = if is_later(self.attacked.at, self.known.at) { &self.attacked } else { &self.known };
        last.place_within(seconds, clock)
    }

    /// Whether they are confirmed, and their last trace is about where they really are, which is `place`.
    pub fn is_suspected_at(&self, place: &Place, settings: &KnowledgeSettings, clock: Clock) -> bool {
        let is_near = |suspected: Place| {
            suspected.distance_squared(place).is_some_and(|it| it < settings.suspected_distance.powi(2))
        };
        self.is_confirmed() && self.suspected_place(settings.suspected_attack_time, clock).is_some_and(is_near)
    }

    /// The later one of where they were known and from where they attacked.
    pub(super) fn last_trace(&self) -> &Sighting {
        if is_later(self.known.at, self.attacked.at) { &self.known } else { &self.attacked }
    }

    /// Notes where they are, as the group knows it.
    pub(super) fn set_known(&mut self, place: Place, clock: Clock) {
        self.known = Sighting::now(place, clock);
        self.marks.remove(Marks::INVESTIGATED);
    }

    /// Notes from where they attacked.
    pub(super) fn set_attacked(&mut self, place: Place, most_points: f32, clock: Clock) {
        self.attacked = Sighting::now(place, clock);
        self.marks.remove(Marks::INVESTIGATED);
        self.stealth_points = self.stealth_points.min(most_points);
    }

    /// Notes that the group lost them, or found them again.
    pub(super) fn set_lost(&mut self, is_lost: bool, clock: Clock) {
        if self.is_lost() == is_lost {
            return;
        }
        self.marks.set(Marks::LOST, is_lost);
        self.lost_at = if is_lost { TimeStamp::now(clock) } else { TimeStamp::NEVER };
        if is_lost {
            self.marks.remove(Marks::KNOWN);
        }
    }

    /// Notes whether the group has an idea of where they are.
    pub(super) fn set_suspected(&mut self, is_suspected: bool, clock: Clock) {
        if self.is_suspected() != is_suspected {
            self.marks.set(Marks::SUSPECTED, is_suspected);
            self.suspected_at = if is_suspected { TimeStamp::now(clock) } else { TimeStamp::NEVER };
        }
    }

    /// Notes who notices most of them, and how well that one sees them.
    pub(super) fn set_observer(&mut self, observer: ActorKey, in_sight: bool, unobstructed: bool) {
        self.observer = Some(observer);
        self.marks.set(Marks::IN_SIGHT, in_sight);
        self.marks.set(Marks::UNOBSTRUCTED, unobstructed);
    }

    /// Forgets how much is noticed at the moment.
    pub(super) fn clear_levels(&mut self) {
        self.levels = Levels::NOTHING;
        self.observer = None;
        self.marks.remove(Marks::IN_SIGHT | Marks::UNOBSTRUCTED);
    }

    /// Notes that somebody noticed them at a place.
    pub(super) fn set_detected(&mut self, place: Place, awareness: &Awareness, clock: Clock) {
        self.detected = Sighting::now(place, clock);
        self.marks.insert(Marks::KNOWN | Marks::CONFIRMED);
        if awareness.unobstructed {
            self.seen = Sighting::now(place, clock);
            self.visible_place = Place { position: awareness.visible_place, space: place.space };
        }
    }

    /// Takes in what another group knows of the same person. What happened later counts.
    ///
    /// As in the original, what is true at the moment comes from the other group, also if this one knows better.
    pub fn merge(&mut self, other: &Self) {
        self.strength.merge(&other.strength);
        self.levels.merge(other.levels);
        self.stealth_points = self.stealth_points.min(other.stealth_points);
        self.detected.keep_later(&other.detected);
        if is_later(other.seen.at, self.seen.at) {
            (self.seen, self.visible_place) = (other.seen, other.visible_place);
        }
        self.known.keep_later(&other.known);
        self.suspected_at = self.suspected_at.later(other.suspected_at);
        self.lost_at = self.lost_at.later(other.lost_at);
        self.attacked.keep_later(&other.attacked);
        self.heard.keep_later(&other.heard);
        self.attackers = self.attackers.wrapping_add(other.attackers);
        self.marks = other.marks;
    }
}

#[cfg(test)]
mod tests {
    use f4_world::{
        ActorKey,
        time::{Clock, TimeStamp},
    };
    use glam::Vec3;
    use slotmap::KeyData;

    use super::{KnowledgeSettings, Place, Target};
    use crate::detection::Levels;

    fn at(seconds: f32) -> Clock {
        let mut clock = Clock::default();
        clock.advance(seconds);
        clock
    }

    fn target() -> Target {
        Target::new(ActorKey::from(KeyData::from_ffi(1 << 32 | 1)), 100.0)
    }

    fn place(x: f32) -> Place {
        Place { position: Vec3::X * x, space: None }
    }

    #[test]
    fn who_is_hidden_is_only_suspicious() {
        let mut target = target();
        assert_eq!((target.stealth_points, target.level()), (99.0, Levels::NONE));
        target.levels = Levels { sight: 30, sound: 90 };
        assert_eq!(target.level(), 0);
        target.stealth_points = 0.0;
        assert_eq!(target.level(), 30);
        target.set_lost(true, at(1.0));
        assert_eq!(target.level(), 0);
        target.levels.sight = -4;
        assert_eq!(target.level(), -4);
    }

    #[test]
    fn what_was_seen_later_counts() {
        let (mut ours, mut theirs) = (target(), target());
        ours.set_known(place(1.0), at(5.0));
        ours.set_attacked(place(2.0), 65.0, at(2.0));
        theirs.set_known(place(3.0), at(4.0));
        theirs.set_attacked(place(4.0), 50.0, at(6.0));
        theirs.set_lost(true, at(7.0));
        (ours.attackers, theirs.attackers) = (1, 2);

        ours.merge(&theirs);
        assert_eq!((ours.known.place, ours.attacked.place), (place(1.0), place(4.0)));
        assert_eq!((ours.stealth_points, ours.attackers, ours.is_lost()), (50.0, 3, true));
        assert_eq!(ours.lost_at, TimeStamp::now(at(7.0)));
    }

    #[test]
    fn only_a_confirmed_target_is_suspected_somewhere() {
        let (mut target, settings) = (target(), KnowledgeSettings::default());
        target.set_attacked(place(0.0), 65.0, at(10.0));
        assert!(!target.is_suspected_at(&place(100.0), &settings, at(11.0)));
        target.marks.insert(super::Marks::CONFIRMED);
        assert!(target.is_suspected_at(&place(100.0), &settings, at(11.0)));
        // Farther away than 192 units, or after 15 seconds, it is somebody else or somewhere else.
        assert!(!target.is_suspected_at(&place(192.0), &settings, at(11.0)));
        assert!(!target.is_suspected_at(&place(100.0), &settings, at(25.0)));
    }
}
