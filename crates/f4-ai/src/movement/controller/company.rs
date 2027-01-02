//! All parts of somebody together, as their path concerns all of them.

use f4_forms::FormId;
use f4_navigation::{
    Action,
    avoid::{
        Mover, Verdict, ahead,
        clearance::{Journey, Route},
        others::{self, Crowd},
        outline::MovingBall,
    },
    controller::{
        drift::Drift,
        last::LastStep,
        planning::Planner,
        trip::{Following, News, Party, TripStage},
    },
    follow::{
        self, Course, Event, PathAnimations,
        facing::FaceTarget,
        seen::{Correcting, on_path, uncorrected},
        track::Track,
        traveler::{TravelStage, stops_around},
        walker::{Follower, Stopped, may_start_anywhere},
    },
    walk::{Body, angles::direction_from_body, choice::Path, speed::SLOWEST},
};
use glam::Vec3;

use super::{
    Deed, Errand, Parts, Person, Scene,
    messages::{Jump, Mailbox, Message},
    modes::Modes,
    parts::{Part, Stage},
    scene::AmongOthers,
    sets::{Seen, Set},
};
use crate::movement::agents::{saved::Spot, warp::Arrival};

/// How a jump down a ledge is.
const LEDGE: Jump = Jump { height: 16.0, is_limited: true };

/// Somebody as the parts see them in a frame. This is worked out once for each way to see them.
#[derive(Clone, Copy, Debug)]
pub(super) struct View {
    pub(super) body: Body,
    /// Where they have to look, if they have to.
    pub(super) target: Option<FaceTarget>,
}

/// All parts of somebody, with what they have to know in a frame.
pub(super) struct Company<'c, 's, M: PathAnimations, H> {
    pub(super) set: Option<Set>,
    pub(super) modes: &'c Modes,
    pub(super) stage: TripStage,
    pub(super) parts: &'c mut Parts<M::Animation>,
    pub(super) planner: &'c mut Planner,
    pub(super) drift: &'c Drift,
    pub(super) last: &'c LastStep,
    pub(super) mail: &'c mut Mailbox,
    pub(super) person: &'c Person<'c>,
    pub(super) scene: &'c mut Scene<'s, M, H>,
}

impl<M: PathAnimations, H> Company<'_, '_, M, H> {
    /// The parts that run in a stage.
    pub(super) fn running(&self, stage: Stage) -> &'static [Part] {
        self.set.map_or(&[], |set| set.parts(stage))
    }

    pub(super) fn runs(&self, part: Part) -> bool {
        self.set.is_some_and(|set| set.has(part))
    }

    /// Somebody as a part sees them.
    pub(super) fn seen_by(&self, part: Part) -> Body {
        let body = *self.person.body;
        let drift = self.drift;
        let correcting = Correcting {
            angles: drift.total.rotation,
            translation: drift.total.translation,
            velocity: drift.velocity(),
            turn: drift.turn(),
        };
        match self.set.map_or(Seen::AsTheyAre, |set| set.seen_by(part)) {
            Seen::AsTheyAre => body,
            Seen::Uncorrected => uncorrected(&body, &correcting),
            Seen::OnPath => {
                let view = View { body, target: None };
                let now = self.now(&view);
                let follower = &self.parts.follower.part;
                let path = follower.path(&now, &self.scene.settings.follow.follow);
                on_path(&body, &correcting, path.closest(body.position).map(|(place, _)| place.position))
            }
        }
    }

    /// The same with what they have to look at. A script decides that if it says where they go.
    pub(super) fn view(&self, part: Part) -> View {
        let mut body = self.seen_by(part);
        let (settings, parts) = (self.scene.settings, &*self.parts);
        let target = if self.runs(Part::Ordered) {
            body.must_face = parts.ordered.facing(&body.speeds, &settings.order).is_some();
            parts.ordered.heading.map(|heading| FaceTarget::heading(heading, 0.0))
        } else if self.runs(Part::Gaze) {
            let (viewer, path) = (&self.person.viewer, self.direction());
            let facing = &settings.follow.facing;
            body.must_face = !parts.gaze.can_be_ignored(&body, viewer, path, &settings.gaze, facing);
            parts.gaze.target
        } else {
            body.must_face = false;
            None
        };
        View { body, target }
    }

    /// Where the path leads at the place where they are, if they follow one.
    pub(super) fn direction(&self) -> Option<Vec3> {
        if !self.runs(Part::Follower) {
            return None;
        }
        let view = View { body: *self.person.body, target: None };
        let now = self.now(&view);
        self.parts.follower.part.path(&now, &self.scene.settings.follow.follow).direction()
    }

    pub(super) fn now<'n>(&self, view: &'n View) -> follow::Now<'n> {
        let Person { viewer, size, current_speed, hold, time, seconds, .. } = *self.person;
        follow::Now {
            body: &view.body,
            viewer,
            target: view.target,
            path_radius: size.path_radius,
            radius: size.radius,
            current_speed,
            hold,
            moves_freely: self.modes.mode().moves_freely(),
            time,
            seconds,
        }
    }

    pub(super) fn mover<'n>(&self, body: &'n Body) -> Mover<'n> {
        mover(self.person, body)
    }

    /// Lets the one who follows a path on foot do something, with the world around them.
    pub(super) fn with_follower<R>(
        &mut self,
        act: impl FnOnce(&mut Follower<M::Animation>, &follow::Now<'_>, &mut follow::Surroundings<'_, M>) -> R,
    ) -> R {
        let view = self.view(Part::Follower);
        let now = self.now(&view);
        let balls = self.balls(&view.body);
        let scene = &mut *self.scene;
        let mut around = AmongOthers { around: &mut *scene.around, balls, position: view.body.position };
        let mut surroundings = follow::Surroundings {
            around: &mut around,
            animations: Some(&mut *scene.animations),
            settings: &scene.settings.follow,
        };
        act(&mut self.parts.follower.part, &now, &mut surroundings)
    }

    /// The others whom they dodge.
    pub(super) fn balls(&self, body: &Body) -> Vec<MovingBall> {
        let dodges = self.person.evades && self.running(Stage::Plans).contains(&Part::Others);
        let others = &self.parts.others.part;
        if dodges { others.balls(&self.mover(body), self.scene.crowd) } else { Vec::new() }
    }

    /// Asks [`others::Others`] something about how they get ahead.
    fn with_others<R>(
        &mut self,
        ask: impl FnOnce(&mut others::Others<FormId>, &Mover<'_>, &others::Going<'_>, &dyn Crowd<FormId>) -> R,
    ) -> R {
        let view = self.view(Part::Follower);
        let now = self.now(&view);
        let follower = self.runs(Part::Follower).then_some(&self.parts.follower.part);
        let path = follower.map(|follower| follower.path(&now, &self.scene.settings.follow.follow));
        let going = others::Going {
            path: path.as_ref().map(|path| path as &dyn Path),
            to_stop: follower.and_then(|follower| follower.stop_distance()).unwrap_or(0.0),
            // Not how fast they really got ahead: who is stopped by something still looks as far.
            current_speed: self.last.step.motion.speed,
            dodges: self.person.evades,
            blocked: self.planner.evasion.blocked,
            is_on_way: self.stage == TripStage::Follows,
        };
        let mover = self.mover(self.person.body);
        ask(&mut self.parts.others.part, &mover, &going, self.scene.crowd)
    }
}

impl<M: PathAnimations, H> Company<'_, '_, M, H> {
    /// Tells a part about a path.
    pub(super) fn begin_part(&mut self, part: Part, errand: &Errand, course: &Course) {
        let settings = self.scene.settings;
        let (task, search, drive) = (&errand.task, &errand.search, errand.drive());
        match part {
            // Who goes on along the same path, after something else moved them, does not begin it again.
            Part::Follower if self.parts.follower.part.course() == Some(course) => {}
            Part::Follower => {
                self.parts.follower.begin(errand, course);
                let position = self.person.body.position;
                self.with_follower(|follower, now, surroundings| {
                    // A new path begins where they really are, also if they are seen elsewhere.
                    let body = Body { position, ..*now.body };
                    follower.set_path(*task, course.clone(), &follow::Now { body: &body, ..*now }, surroundings);
                });
            }
            Part::Flyer => {
                self.parts.flyer.begin(errand, course);
                self.parts.flyer.part.set_path(*task, course.clone());
            }
            Part::Traveler => {
                self.parts.traveler.begin(errand, course);
                self.parts.traveler.part.set_path(*task, course.clone());
            }
            Part::Others => {
                self.parts.others.begin(errand, course);
                self.parts.others.part.set_path(errand.others.clone());
            }
            Part::Bounds => {
                self.parts.bounds.begin(errand, course);
                self.parts.bounds.part.set_path(drive.pace, drive.deceleration);
            }
            Part::Progress => {
                self.parts.progress.begin(errand, course);
                let mover = self.mover(self.person.body);
                self.parts.progress.part.set_path(search.walker.radius, Some(drive), &mover, &settings.progress);
            }
            Part::Clearance => {
                self.parts.clearance.begin(errand, course);
                self.parts.clearance.part.set_path(
                    Some(drive.deceleration),
                    search.walker.closed_doors,
                    &settings.clearance,
                );
            }
            Part::Ahead => self.parts.ahead.begin(errand, course),
            _ => {}
        }
    }

    /// Tells a part that there is no path any more.
    pub(super) fn end_part(&mut self, part: Part) {
        let parts = &mut *self.parts;
        match part {
            Part::Follower => {
                parts.follower.end();
                parts.follower.part.clear_path(Some(&mut *self.scene.animations));
            }
            Part::Flyer => {
                parts.flyer.end();
                parts.flyer.part.clear_path();
            }
            Part::Traveler => {
                parts.traveler.end();
                parts.traveler.part.clear_path();
            }
            Part::Others => {
                parts.others.end();
                parts.others.part.clear_path();
            }
            Part::Bounds => parts.bounds.end(),
            Part::Progress => {
                parts.progress.end();
                parts.progress.part.clear_path();
            }
            Part::Clearance => {
                parts.clearance.end();
                parts.clearance.part.clear_path(&self.scene.settings.clearance);
            }
            Part::Ahead => parts.ahead.end(),
            _ => {}
        }
    }

    /// Whether the one who follows the path is at its end, or cannot go on.
    pub(super) fn following(&self) -> Following {
        let (has_arrived, was_interrupted) = if self.runs(Part::Follower) {
            let follower = &self.parts.follower.part;
            (follower.has_arrived(), follower.was_interrupted())
        } else if self.runs(Part::Flyer) {
            (self.parts.flyer.part.has_arrived(), false)
        } else if self.runs(Part::Traveler) {
            (self.parts.traveler.part.has_arrived(), self.parts.traveler.part.was_interrupted())
        } else {
            (false, false)
        };
        if has_arrived {
            Following::HasArrived
        } else if was_interrupted {
            Following::WasInterrupted
        } else {
            Following::GoesOn
        }
    }

    /// What a part says about the path.
    pub(super) fn verdict(&mut self, part: Part, deeds: &mut Vec<Deed>) -> Verdict {
        let settings = self.scene.settings;
        match part {
            Part::Follower => {
                let view = self.view(Part::Follower);
                let needs_path = self.parts.follower.part.needs_path(&self.now(&view), &settings.follow);
                if needs_path { Verdict::Repath } else { Verdict::Continue }
            }
            Part::Traveler if self.parts.traveler.part.needs_path() => Verdict::Repath,
            Part::Others => {
                self.with_others(|others, mover, going, crowd| others.next(mover, going, crowd, &settings.others))
            }
            Part::Bounds => {
                let follower = Some(&self.parts.follower.part).filter(|follower| follower.is_walking());
                let course = follower.and_then(|follower| follower.course());
                let track = course.map(|course| Track::new(&course.path.points));
                let mover = self.mover(self.person.body);
                let (verdict, survey) = self.parts.bounds.part.next(&mover, track, &settings.bounds);
                deeds.extend(survey.map(Deed::Survey));
                verdict
            }
            Part::Progress => {
                let mover = self.mover(self.person.body);
                // Who crept was not going anywhere.
                let wanted = (self.last.step.motion.speed > SLOWEST).then(|| self.last.destination());
                let verdict = self.parts.progress.part.next(&mover, wanted, &settings.progress);
                if matches!(verdict, Verdict::Fail(_)) && settings.progress.tells_others {
                    self.mail.post(Message::Blocked);
                }
                verdict
            }
            Part::Clearance => self.look_ahead(deeds),
            Part::Ahead => self.parts.ahead.course.as_ref().map_or(Verdict::Continue, |course| {
                let Person { body, place, .. } = *self.person;
                let between = stops_around(&course.path.stops, body.position, place, self.scene.places);
                ahead::look(&course.path, place, between, self.scene.cells)
            }),
            _ => Verdict::Continue,
        }
    }

    /// Looks whether something is in the way, and opens doors.
    fn look_ahead(&mut self, deeds: &mut Vec<Deed>) -> Verdict {
        let settings = self.scene.settings;
        let view = self.view(Part::Follower);
        let now = self.now(&view);
        let Parts { follower, clearance, .. } = &mut *self.parts;
        let follows = self.set.is_some_and(|set| set.has(Part::Follower));
        let path = follower.part.path(&now, &settings.follow.follow);
        let ahead: Vec<_> = follower.part.ahead().map(|(_, point, distance)| (point, distance)).collect();
        let journey = if follows {
            Journey::Follows(Route { path: &path, stop: follower.part.stop_place(), ahead: &ahead })
        } else {
            Journey::Carried(clearance.course.as_ref().map(|course| Track::new(&course.path.points)))
        };
        let Person { body, footing, is_attached, .. } = *self.person;
        let mover = mover(self.person, body);
        let advice = clearance.part.next(&mover, footing, is_attached, &journey, self.scene.doors, &settings.clearance);
        deeds.extend(advice.probe.map(Deed::Probe));
        deeds.extend(advice.opens.map(Deed::Open));
        advice.verdict
    }

    /// Passes on what happens to a part that follows a path.
    pub(super) fn tell_all(&mut self, part: Part, events: impl IntoIterator<Item = Event>) {
        events.into_iter().for_each(|event| self.tell(part, event));
    }

    fn tell(&mut self, part: Part, event: Event) {
        match event {
            Event::Approaches(door) => self.mail.post(Message::ApproachesDoor(Some(door))),
            // What flies tells this like anything else.
            Event::Warps(warp) if part == Part::Flyer => self.mail.post(Message::Warp(arrival(&warp))),
            Event::Warps(warp) => self.mail.post_warp(arrival(&warp)),
            Event::Acts(point) => {
                let course = match part {
                    Part::Flyer => &self.parts.flyer.course,
                    Part::Traveler => &self.parts.traveler.course,
                    _ => &self.parts.follower.course,
                };
                let message = course.as_ref().and_then(|course| action(course, point));
                message.into_iter().for_each(|message| self.mail.post(message));
            }
        }
    }
}

/// Somebody as the helpers see them that look after a path.
pub(super) fn mover<'n>(person: &Person<'_>, body: &'n Body) -> Mover<'n> {
    let direction = direction_from_body(body.angles, body.motion.direction, true);
    Mover { body, direction, size: person.size, seconds: person.seconds }
}

/// Where somebody is put, as a message says it.
fn arrival(warp: &follow::Warp) -> Arrival {
    Arrival { spot: Spot::new(warp.position, warp.place), angles: warp.angles }
}

/// What somebody does at a point of their path, or at a stop if nothing is loaded.
fn action(course: &Course, number: usize) -> Option<Message> {
    let path = &course.path;
    let action = path.points.get(number).and_then(|point| point.action);
    let door = path.stops.get(number).filter(|_| path.points.is_empty()).and_then(|stop| stop.door);
    match action.or(door.map(Action::Door))? {
        Action::Jump => Some(Message::Jump(LEDGE)),
        Action::Door(door) => Some(Message::UsesDoor(Some(door))),
    }
}

impl<M: PathAnimations, H> Party<Errand, Course> for Company<'_, '_, M, H> {
    fn search(&mut self, errand: &Errand, round: u32) -> bool {
        self.scene.guides.search(errand, round)
    }

    fn complete(&mut self, errand: &mut Errand) {
        let before = errand.clone();
        for part in self.running(Stage::Paths) {
            match part {
                Part::Follower => {
                    let Person { body, place, .. } = *self.person;
                    if may_start_anywhere(&errand.task, body, Some(place)) {
                        errand.search.request.start.heading = None;
                    }
                }
                Part::Others => {
                    let settings = self.scene.settings;
                    let wanted = errand.others.clone();
                    let hazards = self.with_others(|others, mover, going, crowd| {
                        others.hazards(&wanted, mover, going, crowd, &settings.others)
                    });
                    errand.search.request.hazards.extend(hazards);
                }
                Part::Progress => {
                    errand.search.request.hazards.extend(self.parts.progress.part.take_hazards());
                }
                _ => {}
            }
        }
        self.parts.replace_errand(&before, errand);
    }

    fn renew(&mut self, errand: &mut Errand) -> bool {
        let before = errand.clone();
        let makes_sense = self.scene.guides.renew(errand);
        self.parts.replace_errand(&before, errand);
        makes_sense
    }

    fn begin(&mut self, errand: &Errand, course: &Course) {
        self.stage = TripStage::Follows;
        for &part in self.running(Stage::Paths) {
            self.begin_part(part, errand, course);
        }
        self.scene.guides.accept(errand, course);
    }

    fn end(&mut self) {
        for &part in self.running(Stage::Paths) {
            self.end_part(part);
        }
    }

    fn arrive(&mut self, _: &Errand) {
        if self.running(Stage::Paths).contains(&Part::Others) {
            self.parts.others.part.finish_path();
        }
    }

    fn stop(&mut self, now_or_never: bool) -> Stopped {
        if self.runs(Part::Follower) {
            return self
                .with_follower(|follower, now, surroundings| follower.stop_walking(now, surroundings, now_or_never));
        }
        if self.runs(Part::Traveler) && now_or_never && self.parts.traveler.part.stage() == TravelStage::Travels {
            self.parts.traveler.part.stop();
            return Stopped::OnTheWay;
        }
        Stopped::Not
    }

    fn pause(&mut self) {
        self.planner.pauses = true;
    }

    fn send(&mut self, news: News<Errand, Course>) {
        self.mail.post(Message::Path(news));
    }
}
