//! What the parts of somebody do in a frame, one after the other.

use f4_navigation::{
    avoid::{
        Verdict,
        choice::{Goal, Obstacles},
    },
    controller::{
        drift::Push,
        last::LastStep,
        planning::{self, Proposal, Weighted},
        trip::TripStage,
    },
    follow::{Going, Look, PathAnimations},
    walk::{
        Plan, Step,
        animated::go_on,
        choice::Path,
        correction::Nudge,
        flight::{self, Flight, Planned},
        player::Player,
        steering::{self, Blend, Freedom},
    },
};
use glam::Vec3;

use super::{
    Controller, Deed, Errand, Keeper, Outcome, Parts, Person, Scene, Settings,
    company::mover,
    messages::Message,
    parts::{Part, Stage},
    path::Ways,
};
use crate::movement::agents::{
    attached,
    sprint::{Runner, SprintPath},
    stairs,
};

/// The frame of somebody who is near.
impl<A: Copy> Controller<A> {
    /// Lets all parts do what they do in a frame, and says how somebody moves.
    ///
    /// The mail has to be delivered after that.
    pub fn next<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        person: &Person<'_>,
        plays_idle: bool,
        scene: &mut Scene<'_, M, H>,
    ) -> Outcome {
        self.modes.begin_frame();
        let mut outcome = Outcome::default();
        self.look_after_path(person, scene, &mut outcome.deeds);
        let (mut plan, drift) = self.plan(person, scene);
        (outcome.step, outcome.blend) = self.step(&mut plan, person, scene, &mut outcome.deeds);
        outcome.push = self.nudge(drift, person, scene);
        self.last = LastStep::new(outcome.step, person.body, person.seconds);
        let set = self.modes.end_frame(self.now(plays_idle));
        self.enter(set, person, scene);
        outcome
    }

    /// The same for somebody far away, for whom more time has gone by. They do not walk, but are put to where they would
    /// have got to.
    pub fn travel<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) -> Vec<Deed> {
        let mut deeds = Vec::new();
        self.look_after_path(person, scene, &mut deeds);
        if self.set.is_some_and(|set| !set.is_far()) {
            self.last = LastStep::new(Step::default(), person.body, person.seconds);
        }
        let Person { body, place, seconds, .. } = *person;
        let places = scene.places;
        let (_, mut company) = self.company(person, scene);
        let (events, course) = if company.runs(Part::Traveler) {
            let course = company.parts.traveler.course.clone();
            (company.parts.traveler.part.next(body, place, seconds, places), course)
        } else if company.runs(Part::Flyer) {
            let course = company.parts.flyer.course.clone();
            (company.parts.flyer.part.jump_ahead(body, seconds).into_iter().collect(), course)
        } else {
            return deeds;
        };
        events.into_iter().for_each(|event| company.tell(event, course.as_ref()));
        deeds
    }

    /// Takes a path that was found, and looks whether they can go on along the one that they have.
    fn look_after_path<M: PathAnimations<Animation = A>, H>(
        &mut self,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
        deeds: &mut Vec<Deed>,
    ) {
        let (answer, last) = (self.answer.take(), self.last);
        let (trip, mut company) = self.company(person, scene);
        if let Some((round, answer)) = answer {
            trip.answer(round, answer, &mut company);
        }
        let following = company.following();
        trip.heed(following, &mut company);
        if trip.stage() != TripStage::Follows {
            return;
        }
        let running = company.running(Stage::Paths);
        let verdicts: Vec<_> = running.iter().map(|&part| company.verdict(part, &last, deeds)).collect();
        if trip.judge(&verdicts, &mut company) {
            deeds.extend(verdicts.into_iter().filter_map(|verdict| match verdict {
                Verdict::Fail(trouble) => trouble.map(Deed::Avoid),
                _ => None,
            }));
        }
    }

    /// Makes one plan out of what the parts want. Gives also how far somebody is to be moved back to their path.
    fn plan<M: PathAnimations<Animation = A>, H>(
        &mut self,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) -> (Plan, Vec3) {
        let (_, mut company) = self.company(person, scene);
        let settings = company.scene.settings;
        let (mut proposals, mut drift) = (Vec::new(), Vec3::ZERO);
        for part in company.running(Stage::Plans) {
            let proposal = match part {
                Part::Follower => {
                    let Keeper { errand, course, .. } = &company.parts.follower;
                    let (vigor, course) = (errand.as_ref().map(Errand::vigor), course.clone());
                    let steps = company.with_follower(|follower, now, surroundings| follower.next(now, surroundings));
                    steps.events.into_iter().for_each(|event| company.tell(event, course.as_ref()));
                    drift = steps.drift;
                    // Whoever follows a path and wants anything also says how quickly they change.
                    let vigor = vigor.filter(|_| steps.wish.look.is_some()).map(Weighted::fully);
                    Proposal { vigor, ..Proposal::from(steps.wish) }
                }
                Part::Flyer => {
                    let view = company.view(Part::Flyer);
                    let now = company.now(&view);
                    let (most, facing) = (person.flight.most, &settings.follow.facing);
                    Proposal::from(company.parts.flyer.part.next(&now, most, &settings.fly, facing))
                }
                Part::Gaze => {
                    let (body, path) = (company.seen_by(Part::Gaze), company.direction());
                    let facing = &settings.follow.facing;
                    company.parts.gaze.next(&body, &person.viewer, path, &settings.gaze, facing)
                }
                Part::Ordered => order(company.parts, person, settings),
                Part::Warp => {
                    let warp = &mut company.parts.warp;
                    let arrival = company.scene.lifts.next(warp, person.seconds, person.body.angles);
                    arrival.into_iter().for_each(|arrival| company.mail.post(Message::Warp(arrival)));
                    Proposal::default()
                }
                // The others and the edges are asked for below.
                _ => Proposal::default(),
            };
            proposals.push(proposal);
        }

        let body = company.seen_by(Part::Follower);
        let balls = company.balls(&body);
        let has_bounds = company.running(Stage::Plans).contains(&Part::Bounds);
        let outlines = if has_bounds { company.parts.bounds.part.outlines() } else { &[] };
        let follower = company.runs(Part::Follower).then_some(&company.parts.follower.part);
        let goal = follower.and_then(|follower| follower.goal());
        let surroundings = planning::Scene {
            vigor: person.vigor,
            evades: person.evades,
            path: company.direction(),
            goal: goal.map(|(position, radius)| Goal { position, radius }),
            obstacles: Obstacles { balls: &balls, outlines },
        };
        let mover = company.mover(&body);
        (company.planner.next(&proposals, &mover, &surroundings, &settings.choice), drift)
    }

    /// Makes a step out of the plan. Each part changes what the one before has made, and some change the plan.
    fn step<M: PathAnimations<Animation = A>, H: Player>(
        &mut self,
        plan: &mut Plan,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
        deeds: &mut Vec<Deed>,
    ) -> (Step, Option<Blend>) {
        let last = self.last.step;
        let (_, company) = self.company(person, scene);
        let settings = company.scene.settings;
        let mode = company.modes.mode();
        let follows = company.runs(Part::Follower);
        let (mut step, mut blend) = (Step::default(), None);
        for &part in company.running(Stage::Steps) {
            let view = company.view(part);
            let now = company.now(&view);
            let body = &view.body;
            let parts = &mut *company.parts;
            match part {
                Part::Planned => parts.planned = Planned::new(plan, body),
                Part::Follower => {
                    if let Some(goal) = plan.goal {
                        let mut wanted = Step { motion: plan.motion, ..Step::default() };
                        parts.follower.part.slow_for_curves(&mut wanted, &plan.limits, &now, goal.distance);
                        plan.motion = wanted.motion;
                    }
                }
                Part::Flyer => step.motion.speed = parts.flyer.part.speed(&now, &settings.fly),
                Part::FlightTurn => {
                    let flight = Flight { gain: person.flight.gain, hovers: person.flight.hovers };
                    step.turn = flight::turn(plan, body, flight, &settings.flight);
                }
                Part::PlannedMotion => step.motion.direction = flight::seen_from(body, plan.motion.direction),
                Part::Stairs => {
                    let mover = mover(person, person.body);
                    parts.progress.part.set_ignored(person.is_on_stairs, &mover, &settings.progress);
                    if person.is_on_stairs {
                        stairs::keep_going(plan, parts.progress.part.is_blocked(&settings.progress), &settings.stairs);
                    }
                }
                Part::Sprint => {
                    let moves_freely = company.set.is_some_and(|set| !set.lets_animation_move());
                    let follower = Some(&parts.follower.part).filter(|_| moves_freely && follows);
                    let ways = follower.map(|follower| {
                        let walked = follower.path(&now, &settings.follow.follow);
                        Ways { follower, walked, now: &now }
                    });
                    let path = ways.as_ref().map(|ways| ways as &dyn SprintPath);
                    let runner = Runner {
                        body,
                        width: person.size.width,
                        is_running: person.legs.is_running,
                        can_run: person.legs.can_run,
                        is_lame: person.legs.is_lame,
                        path,
                    };
                    deeds.extend(parts.sprint.next(plan, &runner, &settings.sprint).map(Deed::Sprint));
                }
                Part::Steering => {
                    let follower = follows.then_some(&parts.follower.part);
                    let path = follower.map(|follower| follower.path(&now, &settings.follow.follow));
                    let task = follower.and_then(|follower| follower.task());
                    let surroundings = steering::Surroundings {
                        animations: &mut *company.scene.animations,
                        freedom: Freedom { moves_freely: mode.moves_freely(), turns_freely: mode.turns_freely() },
                        path: path.as_ref().map(|path| path as &dyn Path),
                        errand: task.map(|task| steering::Errand { usual: Some(task.usual), end_pace: task.end_pace }),
                        last: Some(last),
                    };
                    let steering = &mut parts.steering;
                    blend = steering.next(plan, body, surroundings, &settings.follow.walk, &mut step).or(blend);
                }
                Part::Player => {
                    if let Some(hands) = company.scene.hands.as_deref_mut() {
                        let all = (&settings.player, &settings.follow.walk.choice);
                        (step, blend) =
                            parts.player.next(body, hands, &mut *company.scene.animations, person.seconds, all);
                    }
                }
                Part::Forced => step = parts.forced.next(body, person.seconds),
                Part::Animation => {
                    parts.animation.update(person.animation.blends);
                    step = go_on(body, mode.turns_freely(), step);
                }
                // What the hands of the player do beside walking belongs to who reads the keys.
                _ => {}
            }
        }
        (step, blend)
    }

    /// Adds up what moves somebody beside their own steps.
    fn nudge<M: PathAnimations<Animation = A>, H>(
        &mut self,
        drift: Vec3,
        person: &Person<'_>,
        scene: &mut Scene<'_, M, H>,
    ) -> Push {
        let settings = scene.settings;
        let Person { body, seconds, viewer, .. } = *person;
        if self.parts.approach.keeps_facing {
            let (_, company) = self.company(person, scene);
            let view = company.view(Part::Gaze);
            if let Some(target) = view.target.filter(|_| view.body.must_face) {
                self.parts.approach.face(target.angles(body, &viewer, &settings.follow.facing));
            }
        }
        let parts = &mut self.parts;
        let nudge = |part: &Part| match part {
            Part::Follower => Nudge { translation: drift, rotation: Vec3::ZERO },
            Part::Glide => parts.glide.next(seconds),
            Part::Approach => {
                let correction = &settings.follow.walk.correction;
                parts.approach.next(body, person.animation.rest, seconds, correction)
            }
            Part::Player => parts.player.turn_further(&mut *scene.animations, seconds, &settings.player),
            Part::Attached => {
                person.carried_to.map_or_else(Nudge::default, |part| attached::follow(body.position, part))
            }
            // Steering has a place here as well, but never moves anybody.
            _ => Nudge::default(),
        };
        let nudges: Vec<_> = self.set.map_or(&[][..], |set| set.parts(Stage::Nudges)).iter().map(nudge).collect();
        self.drift.next(&nudges, body, seconds)
    }
}

/// What a script wants.
fn order<A>(parts: &Parts<A>, person: &Person<'_>, settings: &Settings) -> Proposal {
    /// How much it counts where they are to look.
    const LOOK: f32 = 0.5;
    let ordered = &parts.ordered;
    let look = ordered.facing(&person.body.speeds, &settings.order).map_or(Look::Ahead, Look::At);
    let going = Going { direction: ordered.motion.direction, pace: ordered.motion.speed };
    Proposal {
        going: Some(Weighted::fully(going)),
        look: Some(Weighted { weight: LOOK, value: look }),
        ..Proposal::default()
    }
}
