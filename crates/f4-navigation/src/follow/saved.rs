//! What saves keep of somebody who follows a path.
//!
//! As in [`walk::saved`](crate::walk::saved), the same code writes and reads. Paths and what somebody wants from them are
//! larger things that saves have a format of their own for, so a [`PathArchive`] takes them as a whole.

use glam::Vec3;

use super::{
    Course, PathAnimations, Task,
    arc::FlightArc,
    facing::{FaceTarget, LookAt},
    flyer::{FlyStage, Flyer},
    shortcut::Shortcut,
    traveler::{TravelStage, Traveler},
    walker::{Chosen, Follower, Glide, Playing, Speed, Stage, Until, Walk},
};
use crate::walk::{
    choice::Candidate,
    correction::Movement,
    saved::{Archive, Saved},
    transitions::Purpose,
};

/// A save that also has paths and animations. `A` tells one animation from another.
pub trait PathArchive<A>: Archive {
    /// What somebody is to do.
    fn task(&mut self, task: &mut Option<Task>);

    /// Their path.
    fn course(&mut self, course: &mut Option<Course>);

    /// That this is the one whom an animation tells that it is over.
    fn listener(&mut self);

    /// An animation, by its name and number.
    fn animation(&mut self, animation: &mut Option<A>);

    /// An animation, by its number only.
    fn animation_number(&mut self, animation: &mut Option<A>);
}

/// From this version on, a speed can be one in game units instead of a pace.
const WITH_UNITS: u32 = 28;
/// From this version on, saves know which animation was chosen.
const WITH_CHOICE: u32 = 22;
/// What stands for no number.
const NONE: u32 = u32::MAX;

/// Shows a value that is a number in the file. A number that stands for nothing leaves it as it is.
fn visit_number<T: Copy>(
    value: &mut T,
    number: impl Fn(T) -> u32,
    from: impl Fn(u32) -> Option<T>,
    archive: &mut impl Archive,
) {
    let mut whole = number(*value);
    archive.whole(&mut whole);
    *value = from(whole).unwrap_or(*value);
}

/// The number of something, if it has one.
fn visit_option(value: &mut Option<u32>, archive: &mut impl Archive) {
    let mut whole = value.unwrap_or(NONE);
    archive.whole(&mut whole);
    *value = (whole != NONE).then_some(whole);
}

impl Saved for Speed {
    fn visit(&mut self, archive: &mut impl Archive) {
        let mut number = self.number();
        archive.number(&mut number);
        let mut is_pace = matches!(self, Self::Pace(_));
        if archive.version() >= WITH_UNITS {
            archive.flag(&mut is_pace);
        } else {
            is_pace = false;
        }
        *self = if is_pace { Self::Pace(number) } else { Self::Units(number) };
    }
}

impl Saved for Option<FaceTarget> {
    fn visit(&mut self, archive: &mut impl Archive) {
        let (mut heading, mut point) = (0.0, Vec3::ZERO);
        let mut kind = match self.map(|target| target.at) {
            None => {
                point = Vec3::MAX;
                0
            }
            Some(LookAt::Heading(there)) => {
                heading = there;
                1
            }
            Some(LookAt::Point(there)) => {
                point = there;
                2
            }
            Some(LookAt::Level(there)) => {
                point = there;
                3
            }
        };
        let (mut left, mut right) = self.map_or((f32::MAX, f32::MAX), |target| (target.left, target.right));
        archive.whole(&mut kind);
        archive.number(&mut heading);
        point.visit(archive);
        archive.number(&mut left);
        archive.number(&mut right);
        let at = match kind {
            1 => Some(LookAt::Heading(heading)),
            2 => Some(LookAt::Point(point)),
            3 => Some(LookAt::Level(point)),
            _ => None,
        };
        *self = at.map(|at| FaceTarget { at, left, right });
    }
}

impl Stage {
    fn from_number(number: u32) -> Option<Self> {
        const ALL: [Stage; 17] = [
            Stage::Rests,
            Stage::Begins,
            Stage::PlaysStart,
            Stage::TurnsToPath,
            Stage::Walks,
            Stage::PlaysEnd,
            Stage::TurnsAtGoal,
            Stage::Stops,
            Stage::Interrupted,
            Stage::Arrives,
            Stage::WaitsForPath,
            Stage::Arrived,
            Stage::WalksToEnd,
            Stage::WaitsForAnimation,
            Stage::CutsCorner,
            Stage::TurnsOnPath,
            Stage::TurnsNearEnd,
        ];
        ALL.into_iter().find(|stage| *stage as u32 == number)
    }
}

impl Until {
    fn number(this: Option<Self>) -> u32 {
        match this {
            None => NONE,
            Some(Self::Mark) => 0,
            Some(Self::Goal) => 1,
            Some(Self::Still) => 2,
        }
    }

    fn visit(this: &mut Option<Self>, archive: &mut impl Archive) {
        let mut number = Self::number(*this);
        archive.whole(&mut number);
        *this = match number {
            0 => Some(Self::Mark),
            1 => Some(Self::Goal),
            2 => Some(Self::Still),
            _ => None,
        };
    }
}

impl Playing {
    fn visit(&mut self, archive: &mut impl Archive) {
        const ALL: [Playing; 6] =
            [Playing::Never, Playing::Plays, Playing::Over, Playing::Ended, Playing::Starting, Playing::EndedAtOnce];
        visit_number(self, |it| it as u32, |number| ALL.get(number as usize).copied(), archive);
    }
}

impl Saved for Walk {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.next_speed.visit(archive);
        archive.number(&mut self.next);
        Until::visit(&mut self.until, archive);
        archive.flag(&mut self.leads_back);
        archive.flag(&mut self.is_goal);
        self.goal.visit(archive);
    }
}

impl Saved for Glide {
    fn visit(&mut self, archive: &mut impl Archive) {
        self.angles.visit(archive);
        archive.number(&mut self.pace);
        let mut until = self.until_still.then_some(Until::Still);
        Until::visit(&mut until, archive);
        self.until_still = until == Some(Until::Still);
    }
}

impl Saved for Shortcut {
    fn visit(&mut self, archive: &mut impl Archive) {
        visit_option(&mut self.from, archive);
        visit_option(&mut self.to, archive);
        archive.flag(&mut self.is_free);
    }
}

impl<A: Copy> Follower<A> {
    /// Shows all that a save keeps. After reading, [`Self::restore`] has to follow once the animations are there.
    pub fn visit(&mut self, archive: &mut impl PathArchive<A>) {
        visit_number(&mut self.stage, |stage| stage as u32, Stage::from_number, archive);
        archive.task(&mut self.task);
        archive.course(&mut self.course);
        self.last_direction.visit(archive);
        self.spot.position.visit(archive);
        archive.number(&mut self.spot.mark);
        archive.listener();
        archive.number(&mut self.edge);
        archive.number(&mut self.next);
        self.next_speed.visit(archive);
        visit_option(&mut self.next_action, archive);
        let mut held = u32::from(self.is_held);
        archive.whole(&mut held);
        self.is_held = held != 0;
        self.drift.visit(archive);
        // A turn beside the walk, which nothing ever sets.
        let mut unused = Vec3::ZERO;
        unused.visit(archive);
        self.visit_choice(archive);
        archive.number(&mut self.walk_end);
        archive.number(&mut self.goal_end);

        let mut has_animation = self.animation.is_some();
        archive.flag(&mut has_animation);
        if has_animation {
            archive.animation_number(&mut self.animation);
        } else {
            self.animation = None;
        }
        self.playing.visit(archive);
        self.walk.visit(archive);
        self.turn.visit(archive);
        self.glide.visit(archive);
        self.shortcut.visit(archive);
    }

    /// The animation that was chosen for the start or the end, without what it does.
    fn visit_choice(&mut self, archive: &mut impl PathArchive<A>) {
        let mut has_choice = self.chosen.is_some();
        if archive.version() >= WITH_CHOICE {
            archive.flag(&mut has_choice);
        } else {
            has_choice = false;
        }
        if !has_choice {
            self.chosen = None;
            return;
        }
        let mut animation = self.chosen.as_ref().map(|chosen| chosen.candidate.animation);
        let (mut correction, mut heading, mut uses_goal_heading, mut is_facing) =
            self.chosen.as_ref().map_or((None, 0.0, false, false), |chosen| {
                (chosen.correction, chosen.heading, chosen.uses_goal_heading, chosen.is_facing)
            });
        correction.visit(archive);
        archive.animation(&mut animation);
        archive.number(&mut heading);
        archive.flag(&mut uses_goal_heading);
        archive.flag(&mut is_facing);
        let old = self.chosen.as_ref().map(|chosen| chosen.candidate);
        self.chosen = animation.map(|animation| {
            let (average_turn, release, steps) = Default::default();
            let empty = Candidate { animation, movement: Movement::default(), average_turn, release, steps };
            let candidate = old.map_or(empty, |old| Candidate { animation, ..old });
            Chosen { candidate, correction, heading, uses_goal_heading, is_facing }
        });
    }

    /// Goes on after a save was read: looks up what the chosen animation does, and forgets a path that leads nowhere.
    pub fn restore<P: PathAnimations<Animation = A>>(&mut self, mut animations: Option<&mut P>) {
        self.walk.has_animation = false;
        if self.course.as_ref().is_some_and(|course| !course.is_valid()) {
            self.clear_path(animations.as_deref_mut());
        }
        let (Some(animations), Some(chosen)) = (animations, &mut self.chosen) else { return };
        let purpose = if self.stage == Stage::Begins { Purpose::PathStart } else { Purpose::Transition };
        match animations.restore(chosen.candidate.animation, purpose) {
            Some(candidate) => chosen.candidate = candidate,
            None => self.chosen = None,
        }
        self.walk.has_animation = self.stage == Stage::WalksToEnd && self.chosen.is_some();
    }
}

impl Saved for FlightArc {
    fn visit(&mut self, archive: &mut impl Archive) {
        let mut count = self.points().len() as u32;
        archive.whole(&mut count);
        // The count is not trusted: a curve has few points.
        let most = (count as usize).min(Self::MOST_POINTS.max(self.points().len()));
        let mut points = self.points().to_vec();
        points.resize(most, Vec3::ZERO);
        points.iter_mut().for_each(|point| point.visit(archive));
        let mut samples = self.sample_count() as u32;
        archive.whole(&mut samples);
        if points != self.points() || samples as usize != self.sample_count() {
            *self = if points.is_empty() {
                Self::default()
            } else {
                Self::new(points, (samples as usize).min(MOST_SAMPLES))
            };
        }
    }
}

/// At how many places an arc can be measured. The game always does so at 256.
const MOST_SAMPLES: usize = 4096;

impl Flyer {
    /// Shows all that a save keeps.
    pub fn visit<A>(&mut self, archive: &mut impl PathArchive<A>) {
        let from = |number| match number {
            0 => Some(FlyStage::Rests),
            1 => Some(FlyStage::Flies),
            2 => Some(FlyStage::TurnsAtGoal),
            3 => Some(FlyStage::Arrived),
            _ => None,
        };
        visit_number(&mut self.stage, |stage| stage as u32, from, archive);
        archive.number(&mut self.length);
        archive.number(&mut self.behind);
        archive.task(&mut self.task);
        archive.course(&mut self.course);
        archive.number(&mut self.on_arc);
        archive.whole(&mut self.next);
        archive.whole(&mut self.arc_start);
        self.arc.visit(archive);
        self.target.visit(archive);
    }
}

impl Traveler {
    /// Shows all that a save keeps. A path that leads nowhere is forgotten.
    pub fn visit<A>(&mut self, archive: &mut impl PathArchive<A>) {
        let from = |number| match number {
            0 => Some(TravelStage::Rests),
            1 => Some(TravelStage::Travels),
            2 => Some(TravelStage::Arrived),
            3 => Some(TravelStage::Lost),
            _ => None,
        };
        visit_number(&mut self.stage, |stage| stage as u32, from, archive);
        archive.task(&mut self.task);
        archive.course(&mut self.course);
        if self.course.as_ref().is_some_and(|course| !course.is_valid()) {
            self.clear_path();
        }
    }
}
