//! What the stages do, without the game.

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;

use super::{
    drift::Drift,
    gaze::{Gaze, GazeSettings, GazeStage, Importance},
    last::LastStep,
    planning::{Planner, Proposal, Scene, Vigor, Weighted},
    trip::{Answer, Asked, Following, News, Party, Trip, TripStage},
};
use crate::{
    avoid::{Mover, Size, Trouble, Verdict, choice::ChoiceSettings},
    follow::{
        Going, Look,
        facing::{FaceTarget, FacingSettings, Viewer},
        walker::Stopped,
    },
    walk::{Body, Motion, Step, correction::Nudge},
};

/// A request by its number.
#[derive(Clone, Debug, PartialEq)]
struct Request {
    number: u32,
    is_fixed: bool,
    takes_part: bool,
}

impl Asked for Request {
    fn is_valid(&self) -> bool {
        self.number != 0
    }

    fn takes_part_of_way(&self) -> bool {
        self.takes_part
    }

    fn is_fixed(&self) -> bool {
        self.is_fixed
    }

    fn gives_up_at_once(&self) -> bool {
        false
    }

    fn takes_advice(&self) -> bool {
        true
    }
}

fn request(number: u32) -> Request {
    Request { number, is_fixed: false, takes_part: false }
}

/// Notes what a trip wants. Paths are letters.
struct Notes {
    told: Vec<String>,
    stopped: Stopped,
}

impl Notes {
    fn new() -> Self {
        Self { told: Vec::new(), stopped: Stopped::OnTheWay }
    }

    fn note(&mut self, what: impl Into<String>) {
        self.told.push(what.into());
    }

    fn take(&mut self) -> String {
        std::mem::take(&mut self.told).join(", ")
    }
}

impl Party<Request, char> for Notes {
    fn search(&mut self, request: &Request, round: u32) -> bool {
        self.note(format!("search {} in round {round}", request.number));
        true
    }

    fn complete(&mut self, _: &mut Request) {}

    fn renew(&mut self, request: &mut Request) -> bool {
        request.number += 100;
        true
    }

    fn begin(&mut self, _: &Request, path: &char) {
        self.note(format!("begin {path}"));
    }

    fn end(&mut self) {
        self.note("end");
    }

    fn arrive(&mut self, _: &Request) {
        self.note("arrive");
    }

    fn stop(&mut self, now_or_never: bool) -> Stopped {
        self.note(format!("stop {now_or_never}"));
        self.stopped
    }

    fn pause(&mut self) {
        self.note("pause");
    }

    fn send(&mut self, news: News<Request, char>) {
        self.note(match news {
            News::New { path, .. } => format!("new {path}"),
            News::Arrived { .. } => "arrived".into(),
            News::Failed { path, .. } => format!("failed {path:?}"),
            News::Fixed(is_fixed) => format!("fixed {is_fixed}"),
        });
    }
}

#[test]
fn a_trip_goes_from_asking_to_arriving() {
    let (mut trip, mut notes) = (Trip::default(), Notes::new());
    assert!(!trip.ask(request(0), &mut notes));
    assert!(trip.ask(request(1), &mut notes));
    assert_eq!((trip.stage(), notes.take().as_str()), (TripStage::Searches, "search 1 in round 1"));
    // An answer to an older search does not count.
    trip.answer(0, Answer::Found('a'), &mut notes);
    assert_eq!(trip.stage(), TripStage::Searches);
    trip.answer(1, Answer::Found('b'), &mut notes);
    assert_eq!((trip.path(), notes.take().as_str()), (Some(&'b'), "begin b, new b"));
    trip.heed(Following::GoesOn, &mut notes);
    trip.heed(Following::HasArrived, &mut notes);
    assert_eq!((trip.stage(), notes.take().as_str()), (TripStage::Arrived, "arrive, arrived"));

    trip.ask(request(2), &mut notes);
    notes.take();
    // Who did not say so does not go a part of the way.
    trip.answer(2, Answer::Part('c'), &mut notes);
    assert_eq!((trip.stage(), notes.take().as_str()), (TripStage::Nothing, "end, failed None"));
}

#[test]
fn the_gravest_verdict_counts() {
    let (mut trip, mut notes) = (Trip::default(), Notes::new());
    trip.take(request(1), 'a', &mut notes);
    notes.take();
    assert!(!trip.judge(&[Verdict::Continue, Verdict::Wait, Verdict::Stop], &mut notes));
    assert_eq!(notes.take(), "pause");
    assert!(!trip.judge(&[Verdict::Repath, Verdict::Wait], &mut notes));
    assert_eq!(notes.take(), "stop false, search 101 in round 1");
    trip.answer(1, Answer::Found('b'), &mut notes);
    notes.take();
    let trouble = Trouble { position: Vec3::ZERO, radius: 32.0 };
    assert!(trip.judge(&[Verdict::Fail(Some(trouble)), Verdict::Repath], &mut notes));
    assert_eq!(notes.take(), "stop true, end, failed Some('b')");
    assert!(!trip.judge(&[Verdict::Fail(None)], &mut notes));

    // Nobody looks after a path that is given.
    trip.take(Request { is_fixed: true, ..request(3) }, 'c', &mut notes);
    assert_eq!(notes.take(), "begin c, new c, fixed true");
    assert!(!trip.judge(&[Verdict::Fail(None)], &mut notes));
    trip.cancel(&mut notes);
    assert_eq!((trip.request(), notes.take().as_str()), (None, "end, failed Some('c'), fixed false"));
}

#[test]
fn a_search_begins_anew_after_loading() {
    let (mut trip, mut notes) = (Trip::default(), Notes::new());
    trip.ask(request(1), &mut notes);
    notes.take();
    trip.resume(|_| true, &mut notes);
    assert_eq!((trip.stage(), notes.take().as_str()), (TripStage::Searches, "search 1 in round 2"));
    trip.answer(2, Answer::Found('a'), &mut notes);
    notes.take();
    trip.resume(|_| true, &mut notes);
    assert_eq!((trip.stage(), notes.take().as_str()), (TripStage::Follows, ""));
    trip.resume(|&path| path != 'a', &mut notes);
    assert_eq!((trip.stage(), notes.take().as_str()), (TripStage::Nothing, "end, failed Some('a')"));
}

fn body() -> Body {
    // To the left and right, ahead and back, and how they turn: standing, walking, running and sprinting.
    let ways = [0.0, 100.0, 300.0, 400.0];
    let turns = [1.0, 2.0, 4.0, 4.0];
    Body { speeds: [ways, ways, ways, ways, turns, turns, turns], can_turn: true, ..Body::default() }
}

#[test]
fn a_plan_joins_what_the_parts_want() {
    let body = body();
    let mover = Mover { body: &body, direction: Vec3::Y, size: Size::default(), seconds: 0.1 };
    let go = |heading: f32, pace| Some(Weighted::fully(Going { direction: Vec3::Z * heading, pace }));
    let look = |weight, heading: f32| Some(Weighted { weight, value: Look::At(Vec3::Z * heading) });
    let vigor = Vigor { acceleration: 0.5, turn: Vec3::splat(0.25), ..Vigor::default() };
    let parts = [
        Proposal { going: go(0.0, 1.0), look: look(0.5, 0.0), ..Proposal::default() },
        Proposal { going: go(FRAC_PI_2, 1.0), look: look(1.0, 2.0), ..Proposal::default() },
        Proposal { look: look(1.0, 3.0), vigor: Some(Weighted { weight: 0.1, value: vigor }), ..Proposal::default() },
    ];
    let (mut planner, scene, settings) = (Planner::default(), Scene::default(), ChoiceSettings::default());
    let plan = planner.next(&parts, &mover, &scene, &settings);
    // North and east at a pace of 1 are northeast at the root of 2, which is 0.414 of the way from walking to running.
    assert!((plan.motion.direction.z - std::f32::consts::FRAC_PI_4).abs() < 1e-5, "{plan:?}");
    assert!((plan.motion.speed - 182.84).abs() < 0.01, "{plan:?}");
    // The first of those that count most.
    assert_eq!(plan.facing, Vec3::Z * 2.0);
    assert_eq!((plan.limits.acceleration, plan.limits.deceleration), (150.0, 300.0));
    // A quarter of the fastest turn at that pace, which is 2.828.
    assert!((plan.limits.turn.z - 0.707).abs() < 1e-3, "{plan:?}");

    planner.pauses = true;
    assert_eq!(planner.next(&parts, &mover, &scene, &settings).motion.speed, 0.0);
    assert!(!planner.pauses);
    assert_eq!(planner.next(&[], &mover, &scene, &settings).limits.acceleration, 0.0);
}

#[test]
fn who_looks_at_something_turns_until_they_face_it() {
    let (mut body, viewer) = (body(), Viewer::default());
    let (settings, facing) = (GazeSettings::default(), FacingSettings::default());
    let mut gaze = Gaze::default();
    gaze.enter(Importance::Usual, true);
    gaze.look_at(Some(FaceTarget::heading(1.0, 0.2)), 0.5, 2.0);
    let mut next = |body: &Body| (gaze.next(body, &viewer, None, &settings, &facing).look.unwrap().value, gaze.stage);
    // Within the tolerance, they stay as they are.
    body.angles.z = 0.9;
    assert_eq!(next(&body), (Look::At(Vec3::Z * 0.9), GazeStage::Rests));
    body.angles.z = 0.7;
    assert_eq!(next(&body), (Look::At(Vec3::Z), GazeStage::Turns));
    // Once they turn, the tolerance does not matter any more.
    body.angles.z = 0.9;
    assert_eq!(next(&body), (Look::At(Vec3::Z), GazeStage::Turns));
    body.angles.z = 0.99;
    assert_eq!(next(&body).1, GazeStage::Rests);
}

#[test]
fn nudges_are_added_up() {
    let mut drift = Drift::default();
    let nudge = Nudge { translation: Vec3::X * 2.0, rotation: Vec3::ZERO };
    let turn = Nudge { translation: Vec3::ZERO, rotation: Vec3::Z * FRAC_PI_2 };
    let push = drift.next(&[nudge, turn], &body(), 0.5);
    // They look to the east after the frame, so they were moved ahead.
    assert!(push.velocity.abs_diff_eq(Vec3::Y * 4.0, 1e-5), "{push:?}");
    assert_eq!(push.turn, Vec3::Z * (FRAC_PI_2 * 2.0));
    drift.next(&[nudge], &body(), 0.5);
    assert_eq!(drift.total.translation, Vec3::X * 4.0);
    // Without any part that nudges, the last one is still known.
    assert_eq!(drift.next(&[], &body(), 0.5).velocity, Vec3::ZERO);
    assert_eq!(drift.velocity().length(), 4.0);
}

#[test]
fn a_step_leads_somewhere() {
    let body = Body { position: Vec3::splat(10.0), angles: Vec3::Z * FRAC_PI_2, ..body() };
    let step = Step { motion: Motion { direction: Vec3::ZERO, speed: 100.0 }, turn: Vec3::ZERO };
    let mut last = LastStep::new(step, &body, 0.5);
    // Ahead is to the east.
    assert!(last.destination().abs_diff_eq(Vec3::new(60.0, 10.0, 10.0), 1e-4), "{}", last.destination());
    last.way = Some(Vec3::new(0.0, 20.0, 0.0));
    assert!(last.destination().abs_diff_eq(Vec3::new(30.0, 10.0, 10.0), 1e-4), "{}", last.destination());
}
