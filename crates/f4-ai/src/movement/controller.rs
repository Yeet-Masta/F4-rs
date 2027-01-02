//! Who or what moves somebody, and with which parts.
//!
//! A [`Controller`] has all [`Parts`] that can move somebody: some follow a path, some look after it, some steer, and some
//! correct what an animation does. Which of them run together is a [`Set`], by who or what moves somebody at the moment:
//! they themselves, an animation, the hands of the player, or a script ([`modes`]). In each frame they run in five
//! [stages](parts::Stage):
//!
//! 1. What looks after the path says whether somebody can go on along it. The gravest [`Verdict`] counts.
//! 2. What plans makes proposals: where to go, where to look and how quickly to change. The ways are added up, and of the
//!    rest, what weighs most counts. Then somebody gets around those who are in the way ([`Planner`]).
//! 3. What steers makes a step out of the plan. Each part changes what the one before has made.
//! 4. What nudges moves somebody beside their own steps. This is added up ([`Drift`]).
//! 5. The step is remembered, as the next one goes on from there ([`LastStep`]).
//!
//! What others have to know waits in a [`Mailbox`] until the frame is over.

mod change;
mod company;
mod errand;
mod frame;
pub mod messages;
pub mod modes;
pub mod parts;
mod path;
mod saved;
mod scene;
pub mod sets;

use f4_core::settings::settings;
use f4_forms::FormId;
use f4_navigation::{
    avoid::{bounds::Bounds, clearance::Clearance, others::Others, progress::Progress},
    controller::{
        drift::Drift,
        gaze::Gaze,
        last::LastStep,
        planning::Planner,
        trip::{Answer, Trip},
    },
    follow::{Course, PathAnimations, flyer::Flyer, traveler::Traveler, walker::Follower},
    walk::{
        Body,
        animated::Handover,
        correction::{Approach, Correction, Glide},
        flight::Planned,
        player::{Control, Player, PlayerSteering},
        steering::Steering,
    },
};

use glam::Vec3;

use self::{
    company::Company,
    messages::{Mailbox, Message, Play},
    modes::{Drive, Mode, Modes, Now},
    parts::Part,
    sets::{Detail, Set},
};
pub use self::{
    errand::{Errand, Keeper, Terms},
    saved::{FOLLOWER, Papers},
    scene::{AnimationNow, Deed, Guides, LegsNow, Lifts, Outcome, Person, Scene, Settings, Wings},
};
use crate::movement::agents::{forced::Forced, ordered::Ordered, sprint::Sprint, warp::Warp};

settings! {
    /// What a controller does by itself.
    pub struct ControlSettings {
        /// Whether animations are corrected so that they end where they should.
        corrects_animations: bool = Ini("bUseTweenedAnimations:Pathfinding", true),
    }
}

/// A field for each part that somebody can have. Those without a state are missing.
///
/// `A` tells one animation from another.
#[derive(Clone, Debug)]
pub struct Parts<A> {
    /// Follows a path on the ground or in water.
    pub follower: Keeper<Follower<A>>,
    /// Follows a path in the air.
    pub flyer: Keeper<Flyer>,
    /// Follows a path where nothing is loaded.
    pub traveler: Keeper<Traveler>,
    /// Keeps out of the way of others.
    pub others: Keeper<Others<FormId>>,
    /// Keeps somebody on the meshes.
    pub bounds: Keeper<Bounds>,
    /// Notices when somebody does not get ahead.
    pub progress: Keeper<Progress>,
    /// Looks whether there is room ahead, and opens doors.
    pub clearance: Keeper<Clearance>,
    /// Asks for another path once more of the way is loaded.
    pub ahead: Keeper<()>,
    /// Looks at what somebody is told to look at.
    pub gaze: Gaze,
    /// Goes and looks as a script says, in the world.
    pub ordered: Ordered,
    /// Puts somebody elsewhere who cannot get through.
    pub warp: Warp,
    /// Remembers the plan for who chooses animations.
    pub planned: Planned,
    /// Gets faster, slower and turns as legs can.
    pub steering: Steering,
    /// Steers as the hands of the player want.
    pub player: PlayerSteering,
    /// Moves somebody as a script says, seen from their body.
    pub forced: Forced,
    /// Begins and stops to sprint.
    pub sprint: Sprint,
    /// Lets an animation move somebody.
    pub animation: Handover,
    /// Corrects an animation by a fixed way.
    pub glide: Glide,
    /// Corrects an animation so that it ends at a place.
    pub approach: Approach,
}

impl<A> Parts<A> {
    fn new(me: FormId) -> Self {
        Self {
            follower: Keeper::new(Follower::default()),
            flyer: Keeper::default(),
            traveler: Keeper::default(),
            others: Keeper::new(Others::new(me)),
            bounds: Keeper::default(),
            progress: Keeper::default(),
            clearance: Keeper::default(),
            ahead: Keeper::default(),
            gaze: Gaze::default(),
            ordered: Ordered::default(),
            warp: Warp::default(),
            planned: Planned::default(),
            steering: Steering::default(),
            player: PlayerSteering::new(Control::Whole, 1.0),
            forced: Forced::default(),
            sprint: Sprint::default(),
            animation: Handover::default(),
            glide: Glide::default(),
            approach: Approach::default(),
        }
    }

    /// Lets all parts that were told of an errand know what has changed about it since then. There is only one of it, which
    /// saves also show.
    fn replace_errand(&mut self, before: &Errand, now: &Errand) {
        let Self { follower, flyer, traveler, others, bounds, progress, clearance, ahead, .. } = self;
        let all = [
            &mut follower.errand,
            &mut flyer.errand,
            &mut traveler.errand,
            &mut others.errand,
            &mut bounds.errand,
            &mut progress.errand,
            &mut clearance.errand,
            &mut ahead.errand,
        ];
        for errand in all.into_iter().flatten().filter(|errand| *errand == before) {
            errand.clone_from(now);
        }
    }
}

/// Moves somebody. `A` tells one animation from another.
#[derive(Clone, Debug)]
pub struct Controller<A> {
    me: FormId,
    modes: Modes,
    /// The parts that run now.
    set: Option<Set>,
    /// The path that they are on.
    trip: Trip<Errand, Course>,
    /// The answer to a search, until the next frame.
    answer: Option<(u32, Answer<Course>)>,
    /// All parts.
    pub parts: Parts<A>,
    planner: Planner,
    drift: Drift,
    /// What is to come of the animation that moves them.
    correction: Option<Correction>,
    last: LastStep,
    /// What waits for the end of the frame.
    pub mail: Mailbox,
    /// The animation that is to play once it is loaded.
    waiting: Option<Play>,
}

impl<A: Copy> Controller<A> {
    /// A controller without any parts, for somebody.
    pub fn new(me: FormId) -> Self {
        Self {
            me,
            modes: Modes::default(),
            set: None,
            trip: Trip::default(),
            answer: None,
            parts: Parts::new(me),
            planner: Planner::default(),
            drift: Drift::default(),
            correction: None,
            last: LastStep::default(),
            mail: Mailbox::default(),
            waiting: None,
        }
    }

    /// Who or what moves them, and which parts they have.
    pub fn modes(&self) -> &Modes {
        &self.modes
    }

    /// The parts that run now.
    pub fn set(&self) -> Option<Set> {
        self.set
    }

    /// The path that they are on.
    pub fn trip(&self) -> &Trip<Errand, Course> {
        &self.trip
    }

    /// How they are moved beside their own steps.
    pub fn drift(&self) -> &Drift {
        &self.drift
    }

    /// The step that they made in the last frame.
    pub fn last(&self) -> &LastStep {
        &self.last
    }

    /// Notes how far they were really moved in the last frame, seen from the body.
    pub fn note_way(&mut self, way: Vec3) {
        self.last.way = Some(way);
    }

    /// What matters now for the choice of a set.
    fn now(&self, plays_idle: bool) -> Now {
        Now { plays_idle, animated: Set::animated(self.correction.as_ref()) }
    }

    /// Takes the answer to a search, which counts from the next frame on.
    pub fn take_path(&mut self, round: u32, answer: Answer<Course>) {
        self.answer = Some((round, answer));
    }
}

/// Changes that somebody else decides. Those who have `plays_idle` say whether an animation plays that a path can
/// interrupt.
impl<A: Copy> Controller<A> {
    fn company<'c, 's, M: PathAnimations<Animation = A>, H>(
        &'c mut self,
        person: &'c Person<'c>,
        scene: &'c mut Scene<'s, M, H>,
    ) -> (&'c mut Trip<Errand, Course>, Company<'c, 's, M, H>) {
        let company = Company {
            set: self.set,
            modes: &self.modes,
            stage: self.trip.stage(),
            parts: &mut self.parts,
            planner: &mut self.planner,
            drift: &self.drift,
            last: &self.last,
            mail: &mut self.mail,
            person,
            scene,
        };
        (&mut self.trip, company)
    }

    /// Asks for a path, instead of what was asked for before. Says whether the search could begin.
    pub fn ask<M: PathAnimations<Animation = A>, H>(
        &mut self,
        errand: Errand,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) -> bool {
        let (trip, mut company) = self.company(person, scene);
        trip.ask(errand, &mut company)
    }

    /// Follows a path that somebody else has found.
    pub fn follow<M: PathAnimations<Animation = A>, H>(
        &mut self,
        errand: Errand,
        course: Course,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        let (trip, mut company) = self.company(person, scene);
        trip.take(errand, course, &mut company);
    }

    /// Searches for the same path again, as something has changed.
    pub fn ask_again<M: PathAnimations<Animation = A>, H>(&mut self, person: &Person<'_>, scene: &mut Scene<'_, M, H>) {
        let (trip, mut company) = self.company(person, scene);
        trip.ask_again(&mut company);
    }

    /// Forgets the path, and what was asked for.
    pub fn cancel<M: PathAnimations<Animation = A>, H>(&mut self, person: &Person<'_>, scene: &mut Scene<'_, M, H>) {
        let (trip, mut company) = self.company(person, scene);
        trip.cancel(&mut company);
    }

    /// Gives somebody all parts, as they have come close. What they did far away is forgotten, but for a flight. Nothing
    /// runs until [`Self::drive`] says who moves them.
    pub fn come_near(&mut self, can_fly: bool) {
        if self.modes.come_near(can_fly) {
            self.replace_parts(can_fly);
        }
    }

    /// Takes nearly all parts from somebody who is far away now.
    pub fn go_away(&mut self, can_fly: bool) {
        if self.modes.go_away(can_fly) {
            self.replace_parts(can_fly);
            self.forget_idle();
        }
    }

    fn replace_parts(&mut self, can_fly: bool) {
        let old = std::mem::replace(&mut self.parts, Parts::new(self.me));
        if can_fly {
            self.parts.flyer = old.flyer;
        }
        // The stages for steps are new, and begin with the next set.
        if self.modes.detail() == Some(Detail::Near) {
            (self.drift, self.correction, self.last) = (Drift::default(), None, LastStep::default());
        }
        // Of a flight that goes on, no more runs until the next set than far away.
        self.set = self.set.filter(|set| can_fly && set.has(Part::Flyer)).map(|_| Set::FliesFar);
    }

    /// Lets other parts run if `choose` says so. Once an animation begins to move somebody, it is also corrected.
    fn change<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        plays_idle: bool,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
        choose: impl FnOnce(&mut Modes, Now) -> Option<Set>,
    ) {
        let (before, now) = (self.modes.mode(), self.now(plays_idle));
        let set = choose(&mut self.modes, now);
        self.enter(set, person, scene);
        if set.is_some() && self.modes.mode() == Mode::Animated && before != Mode::Animated {
            self.correct(person.body, scene.settings);
        }
    }

    /// Changes who or what moves somebody, at the end of the frame if one runs.
    pub fn drive<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        drive: Drive,
        plays_idle: bool,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        self.change(plays_idle, person, scene, |modes, now| modes.drive(drive, now));
    }

    /// Lets something carry somebody along.
    pub fn attach<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        self.change(false, person, scene, |modes, _| modes.attach());
    }

    /// Lets the hands of the player move somebody, or the AI. An animation that was to begin does not.
    pub fn set_played<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        is_played: bool,
        plays_idle: bool,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        if self.modes.is_played() != is_played {
            self.forget_idle();
            self.change(plays_idle, person, scene, |modes, now| modes.set_played(is_played, now));
        }
    }

    /// Lets somebody begin or stop to fly.
    pub fn set_flying<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        flies: bool,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        self.change(false, person, scene, |modes, now| modes.set_flying(flies, now));
    }

    /// Lets a script step for somebody, or ends that.
    pub fn set_forced<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        is_forced: bool,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        if !is_forced {
            self.parts.forced.clear();
        }
        self.change(false, person, scene, |modes, now| modes.set_forced(is_forced, now));
    }

    /// Lets a script say where somebody goes, or ends that.
    pub fn set_ordered<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        is_ordered: bool,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        if !is_ordered {
            self.parts.ordered = Ordered::default();
        }
        self.change(false, person, scene, |modes, now| modes.set_ordered(is_ordered, now));
    }

    /// Notes that somebody follows a path that is given, or does not any more. That is what [`News::Fixed`] asks for.
    ///
    /// [`News::Fixed`]: f4_navigation::controller::trip::News::Fixed
    pub fn set_fixed_path<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        has_fixed_path: bool,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        self.change(false, person, scene, |modes, now| modes.set_fixed_path(has_fixed_path, now));
    }

    /// Notes what is to come of the next animation that moves somebody. [`Self::drive`] has to follow, which chooses the
    /// parts for that.
    pub fn set_correction(&mut self, correction: Option<Correction>) {
        self.correction = correction;
    }

    /// Begins to correct the animation that moves somebody now. If another one moved them before, this has to follow
    /// [`Self::drive`]. Otherwise that does it.
    pub fn correct(&mut self, body: &Body, settings: &Settings) {
        let Some(correction) = self.correction.take().filter(|_| settings.control.corrects_animations) else { return };
        let course = correction.course(body, &settings.follow.walk.correction);
        if self.set.is_some_and(|set| set.has(Part::Glide)) {
            self.parts.glide = Glide::new(&course);
        } else if self.set.is_some_and(|set| set.has(Part::Approach)) {
            self.parts.approach = Approach::new(&course, self.parts.approach.keeps_facing, body);
        }
    }

    /// Lets somebody play an animation that is to move them. It waits until it is loaded, and another one that waited
    /// does not play any more.
    pub fn play(&mut self, play: Play) {
        self.waiting = Some(play.clone());
        self.mail.post(Message::Play(Box::new(play)));
    }

    /// The animation that they were last told to play, until they [forget it](Self::forget_idle).
    pub fn waits_for(&self) -> Option<&Play> {
        self.waiting.as_ref()
    }

    /// Forgets the animation that was to play, and what was to come of it. Whoever loads animations has to stop that.
    pub fn forget_idle(&mut self) {
        (self.waiting, self.correction) = (None, None);
    }
}

#[cfg(test)]
mod tests;
