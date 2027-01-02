//! How other parts begin to move somebody.

use f4_navigation::{
    controller::{gaze::Importance, trip::TripStage},
    follow::PathAnimations,
    walk::{
        animated::Handover,
        correction::{Approach, Correction, Glide},
        player::Player,
    },
};

use super::{
    Controller, Person, Scene,
    parts::{Part, Stage},
    sets::Set,
};

impl<A: Copy> Controller<A> {
    /// Lets other parts run from now on, or the same ones anew.
    pub(super) fn enter<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        set: Option<Set>,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        let Some(set) = set else { return };
        let before = self.set.replace(set);
        let had = |part: Part| before.is_some_and(|before| before.has(part));
        self.leave(before, set, scene);
        let (body, settings) = (person.body, scene.settings);

        if set.has(Part::Follower) && !had(Part::Follower) {
            let (_, mut company) = self.company(person, scene);
            company.with_follower(|follower, now, surroundings| follower.resume(now, surroundings));
        }
        if set.has(Part::Animation) && !had(Part::Animation) {
            self.parts.animation = Handover::begin();
        }
        self.tell_new_parts(before, set, person, scene);

        self.planner.evasion.blocked = 0.0;
        if !set.is_far() {
            (self.last.position, self.last.angles) = (body.position, body.angles);
            self.drift.restart();
        }
        let animates = set.lets_animation_move();
        let correction = self.correction;
        let (_, company) = self.company(person, scene);
        let mover = company.mover(body);
        let parts = company.parts;
        let animations = &mut *company.scene.animations;
        if set.has(Part::Follower) {
            parts.follower.part.enter(animates, Some(&mut *animations));
        }
        if set.has(Part::Others) {
            parts.others.part.set_hazards_only(animates);
        }
        if set.has(Part::Progress) {
            parts.progress.part.restart(&mover, &settings.progress);
        }
        if set.has(Part::Gaze) {
            let importance = if animates { Importance::Always } else { Importance::Usual };
            parts.gaze.enter(importance, matches!(set, Set::Walks | Set::AnimatedTurning));
        }
        if set.has(Part::Sprint) {
            parts.sprint.is_off = animates;
        }
        if set.has(Part::Steering) {
            parts.steering.resume(!animates, animations, body);
        }
        if let Some(control) = set.control() {
            parts.player.resume(control, animations);
        }
        if set.has(Part::Forced) {
            parts.forced.take_over(body);
        }
        let course = correction.map(|correction| correction.course(body, &settings.follow.walk.correction));
        if set.has(Part::Glide) {
            parts.glide = course.as_ref().map(Glide::new).unwrap_or_default();
        }
        if set.has(Part::Approach) {
            let keeps_facing = matches!(correction, Some(Correction::ToGoal { keeps_facing: true, .. }));
            parts.approach = course.as_ref().map(|course| Approach::new(course, keeps_facing, body));
        }
    }

    /// Ends the parts that do not run any more.
    fn leave<M: PathAnimations<Animation = A>, H>(
        &mut self,
        before: Option<Set>,
        set: Set,
        scene: &mut Scene<'_, M, H>,
    ) {
        let ends = |part: Part| before.is_some_and(|before| before.has(part)) && !set.has(part);
        if ends(Part::Clearance) {
            self.parts.clearance.part.clear_path(&scene.settings.clearance);
        }
        if ends(Part::Animation) {
            self.parts.animation.end();
        }
    }

    /// Tells the parts that are new about the path, or that there is none.
    fn tell_new_parts<M: PathAnimations<Animation = A>, H>(
        &mut self,
        before: Option<Set>,
        set: Set,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) {
        let (trip, mut company) = self.company(person, scene);
        let path = (trip.stage() == TripStage::Follows).then(|| trip.request().zip(trip.path())).flatten();
        let old = before.map_or(&[][..], |before| before.parts(Stage::Paths));
        for part in set.parts(Stage::Paths).iter().filter(|part| !old.contains(part)) {
            match path {
                Some((errand, course)) => company.begin_part(*part, errand, course),
                None => company.end_part(*part),
            }
        }
    }
}
